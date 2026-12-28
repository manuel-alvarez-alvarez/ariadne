//! The extraction of an agent archive, which is untrusted data.
//!
//! No link exists in the tree while a file is written: the links of the
//! archive are kept until every file is out, and each one must then resolve
//! inside the tree. So no write can go through a link, whatever the order of
//! the items is.
//!
//! The readers of the formats hold names and headers in memory, and read past
//! the items that are skipped. So the limits are on the bytes that these
//! readers get ([`Metered`]), and not only on the files that come out.

use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::ffi::OsString;
use std::fs::{self, DirBuilder, File, Permissions};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt, symlink};
use std::path::{Component, Path, PathBuf};

use tokio_util::sync::CancellationToken;

use super::{ArchiveLimits, Failure};

/// The links that one path may go through before it counts as a cycle.
const MAX_LINKS: usize = 40;

/// The longest target of a link in a zip archive.
const MAX_LINK_TARGET: u64 = 4096;

/// What a kept link counts beside its two paths.
const LINK_COST: u64 = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Format {
    Zip,
    TarGz,
    TarBz2,
    /// A raw binary: the download is the program.
    Raw,
}

impl Format {
    /// The format that the end of the URL path selects, without the query.
    pub(super) fn of(url: &str) -> Self {
        let path = url.split(['?', '#']).next().unwrap_or_default();
        let path = path.to_ascii_lowercase();
        let ends = |ends: &[&str]| ends.iter().any(|end| path.ends_with(end));
        if ends(&[".zip"]) {
            Self::Zip
        } else if ends(&[".tar.gz", ".tgz"]) {
            Self::TarGz
        } else if ends(&[".tar.bz2", ".tbz2"]) {
            Self::TarBz2
        } else {
            Self::Raw
        }
    }
}

/// Extract `archive` into the new directory `out`, and find its program
/// `cmd`: the path of the program, relative to `out`.
pub(super) fn extract(
    archive: &Path,
    format: Format,
    out: &Path,
    cmd: &str,
    limits: ArchiveLimits,
    stop: &CancellationToken,
) -> Result<PathBuf, Failure> {
    let program = program_path(cmd)?;
    private_dir(out)?;
    let meter = Meter {
        stop,
        left: Cell::new(u64::MAX),
        over: Cell::new(false),
    };
    let mut tree = Tree {
        root: out.canonicalize()?,
        links: BTreeMap::new(),
        left: limits.extracted,
        links_left: limits.metadata,
        limits,
        meter: &meter,
    };
    let file = File::open(archive)?;
    match format {
        Format::Zip => tree.zip(file)?,
        Format::TarGz => tree.tar(flate2::read::MultiGzDecoder::new(file))?,
        Format::TarBz2 => tree.tar(bzip2::read::MultiBzDecoder::new(file))?,
        Format::Raw => {
            let to = tree.root.join(&program);
            tree.parent(&to)?;
            fs::rename(archive, to)?;
        }
    }
    tree.link()?;
    let file = tree.root.join(&program);
    if !file.is_file() {
        return Err(Failure::Failed(format!("cmd not found: {cmd}")));
    }
    let mode = fs::metadata(&file)?.permissions().mode();
    fs::set_permissions(&file, Permissions::from_mode(mode | 0o755))?;
    Ok(program)
}

/// The path of `cmd`, with each `\` read as `/` and one leading `./`
/// removed.
fn program_path(cmd: &str) -> Result<PathBuf, Failure> {
    let cmd = cmd.replace('\\', "/");
    let cmd = cmd.strip_prefix("./").unwrap_or(&cmd);
    match relative(Path::new(cmd)) {
        Some(path) if !path.as_os_str().is_empty() => Ok(path),
        _ => Err(Failure::failed("unsafe cmd")),
    }
}

/// `path` without its `.` parts, or None where it is absolute or has a `..`
/// part.
fn relative(path: &Path) -> Option<PathBuf> {
    path.components()
        .filter(|part| !matches!(part, Component::CurDir))
        .map(|part| match part {
            Component::Normal(name) => Some(name),
            _ => None,
        })
        .collect()
}

fn unsafe_archive() -> Failure {
    Failure::failed("unsafe archive")
}

fn invalid(error: impl std::fmt::Display) -> Failure {
    Failure::Failed(format!("archive is not valid: {error}"))
}

fn private_dir(path: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(path)
}

fn too_large() -> Failure {
    Failure::failed("archive is too large")
}

/// What a format reader may still read.
struct Meter<'a> {
    stop: &'a CancellationToken,
    left: Cell<u64>,
    /// Whether the reader asked for more than that.
    over: Cell<bool>,
}

impl Meter<'_> {
    /// Run `read` with at most `limit` of the bytes that are left.
    fn within<T>(&self, limit: u64, read: impl FnOnce() -> T) -> T {
        let left = self.left.get();
        let limit = limit.min(left);
        self.left.set(limit);
        let result = read();
        self.left.set(left - (limit - self.left.get()));
        result
    }

    /// The cause behind an error of a format reader.
    fn failure(&self, error: impl std::fmt::Display) -> Failure {
        if self.over.get() {
            too_large()
        } else if self.stop.is_cancelled() {
            Failure::Stopped
        } else {
            invalid(error)
        }
    }
}

/// A reader that fails past the limit of its meter, and when the daemon stops.
struct Metered<'a, R> {
    reader: R,
    meter: &'a Meter<'a>,
}

impl<R: Read> Read for Metered<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.meter.stop.is_cancelled() {
            return Err(io::Error::other("stopped"));
        }
        let read = self.reader.read(buffer)?;
        match self.meter.left.get().checked_sub(read as u64) {
            Some(left) => self.meter.left.set(left),
            None => {
                self.meter.over.set(true);
                return Err(io::Error::other("too large"));
            }
        }
        Ok(read)
    }
}

impl<R: Seek> Seek for Metered<'_, R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.reader.seek(to)
    }
}

/// The directory that an archive is extracted into.
struct Tree<'a> {
    root: PathBuf,
    /// Each link of the archive and its target, by its path in the tree. It
    /// is made only when every file is out.
    links: BTreeMap<PathBuf, PathBuf>,
    /// The bytes that the files and the skipped items may still take.
    left: u64,
    /// The bytes that the kept links may still take in memory.
    links_left: u64,
    limits: ArchiveLimits,
    meter: &'a Meter<'a>,
}

impl Tree<'_> {
    fn tar(&mut self, reader: impl Read) -> Result<(), Failure> {
        let meter = self.meter;
        meter.left.set(self.limits.extracted);
        let mut archive = tar::Archive::new(Metered { reader, meter });
        let mut entries = archive.entries().map_err(invalid)?;
        // The reader takes a long name and a PAX header whole into memory.
        while let Some(entry) = meter.within(self.limits.metadata, || entries.next()) {
            let mut entry = entry.map_err(|error| meter.failure(error))?;
            self.tar_item(&mut entry)?;
            // What is left of an item, such as the body of a skipped one, is
            // no metadata of the next.
            self.copy(&mut entry, &mut io::sink())?;
        }
        Ok(())
    }

    fn tar_item(&mut self, entry: &mut tar::Entry<impl Read>) -> Result<(), Failure> {
        let path = entry.path().map_err(invalid)?.into_owned();
        let kind = entry.header().entry_type();
        let target = entry.link_name().map_err(invalid)?.map(|t| t.into_owned());
        let mode = entry.header().mode().unwrap_or(0o644);
        let Some(path) = self.accept(&path)? else {
            return Ok(());
        };
        if kind.is_dir() {
            self.directory(&path)
        } else if kind.is_file() || kind.is_contiguous() || kind.is_gnu_sparse() {
            self.file(&path, entry, mode)
        } else if kind.is_symlink() {
            self.keep_link(path, target.ok_or_else(unsafe_archive)?)
        } else if kind.is_hard_link() {
            self.hard_link(path, &target.ok_or_else(unsafe_archive)?)
        } else {
            Ok(())
        }
    }

    fn zip(&mut self, file: File) -> Result<(), Failure> {
        let meter = self.meter;
        let file = Metered {
            reader: file,
            meter,
        };
        // The reader takes the directory of the archive whole into memory.
        let mut archive = meter
            .within(self.limits.metadata, || zip::ZipArchive::new(file))
            .map_err(|error| meter.failure(error))?;
        for index in 0..archive.len() {
            let mut entry = archive
                .by_index(index)
                .map_err(|error| meter.failure(error))?;
            let name = entry.name().map_err(invalid)?.replace('\\', "/");
            let mode = entry.unix_mode().unwrap_or(0o644);
            let Some(path) = self.accept(Path::new(&name))? else {
                continue;
            };
            if entry.is_dir() {
                self.directory(&path)?;
            } else if entry.is_symlink() {
                let mut target = String::new();
                (&mut entry)
                    .take(MAX_LINK_TARGET)
                    .read_to_string(&mut target)
                    .map_err(|error| meter.failure(error))?;
                self.keep_link(path, target.into())?;
            } else if entry.is_file() {
                self.file(&path, &mut entry, mode)?;
            }
        }
        Ok(())
    }

    /// The safe path of the next item, or None for the tree itself.
    fn accept(&self, path: &Path) -> Result<Option<PathBuf>, Failure> {
        if self.meter.stop.is_cancelled() {
            return Err(Failure::Stopped);
        }
        let path = relative(path).ok_or_else(unsafe_archive)?;
        Ok((!path.as_os_str().is_empty()).then_some(path))
    }

    fn parent(&self, path: &Path) -> io::Result<()> {
        match path.parent() {
            Some(parent) => private_dir(parent),
            None => Ok(()),
        }
    }

    fn directory(&mut self, path: &Path) -> Result<(), Failure> {
        self.links.remove(path);
        Ok(private_dir(&self.root.join(path))?)
    }

    /// Write one file. The later item of a path wins, and it never writes
    /// into a file that a hard link shares.
    fn file(&mut self, path: &Path, reader: &mut dyn Read, mode: u32) -> Result<(), Failure> {
        self.links.remove(path);
        let to = self.root.join(path);
        self.parent(&to)?;
        remove_file(&to)?;
        let mut file = File::create_new(&to)?;
        self.copy(reader, &mut file)?;
        // No bit beyond the permissions: an archive makes no setuid program.
        fs::set_permissions(&to, Permissions::from_mode((mode & 0o777) | 0o600))?;
        Ok(())
    }

    /// Copy the data of one item, kept or skipped. The bytes are counted here
    /// too, because the reader makes the holes of a sparse item itself.
    fn copy(&mut self, reader: &mut dyn Read, to: &mut dyn io::Write) -> Result<(), Failure> {
        let mut buffer = vec![0; 64 * 1024];
        loop {
            if self.meter.stop.is_cancelled() {
                return Err(Failure::Stopped);
            }
            let read = reader
                .read(&mut buffer)
                .map_err(|error| self.meter.failure(error))?;
            if read == 0 {
                return Ok(());
            }
            self.left = self.left.checked_sub(read as u64).ok_or_else(too_large)?;
            to.write_all(&buffer[..read])?;
        }
    }

    fn keep_link(&mut self, path: PathBuf, target: PathBuf) -> Result<(), Failure> {
        if target.as_os_str().is_empty() || target.is_absolute() {
            return Err(unsafe_archive());
        }
        let cost = (path.as_os_str().len() + target.as_os_str().len()) as u64 + LINK_COST;
        self.links_left = self.links_left.checked_sub(cost).ok_or_else(too_large)?;
        remove_file(&self.root.join(&path))?;
        self.links.insert(path, target);
        Ok(())
    }

    /// A hard link names an earlier item of the archive. One to a link is
    /// that link again, checked at its new place.
    fn hard_link(&mut self, path: PathBuf, target: &Path) -> Result<(), Failure> {
        let target = relative(target).ok_or_else(unsafe_archive)?;
        if target == path {
            return Ok(());
        }
        if let Some(link) = self.links.get(&target).cloned() {
            return self.keep_link(path, link);
        }
        self.links.remove(&path);
        let from = self.root.join(&target);
        let to = self.root.join(&path);
        if !from.is_file() {
            return Err(invalid(format!("no file {}", target.display())));
        }
        self.parent(&to)?;
        remove_file(&to)?;
        Ok(fs::hard_link(from, to)?)
    }

    /// Make each link, then check that each one resolves inside the tree.
    fn link(&self) -> Result<(), Failure> {
        for path in self.links.keys() {
            self.parent(&self.root.join(path))?;
        }
        for (path, target) in &self.links {
            // A directory here is one that an item went through the link
            // for, which no write does.
            symlink(target, self.root.join(path)).map_err(|_| unsafe_archive())?;
        }
        for path in self.links.keys() {
            if self.meter.stop.is_cancelled() {
                return Err(Failure::Stopped);
            }
            if !self.resolves_inside(path) {
                return Err(unsafe_archive());
            }
        }
        Ok(())
    }

    /// Whether `path` stays inside the tree with each link on the way
    /// followed. A part that does not exist counts as a plain name.
    fn resolves_inside(&self, path: &Path) -> bool {
        let parts = |path: &Path| -> Option<Vec<OsString>> {
            path.components()
                .filter(|part| !matches!(part, Component::CurDir))
                .map(|part| match part {
                    Component::Normal(name) => Some(name.to_owned()),
                    Component::ParentDir => Some("..".into()),
                    _ => None,
                })
                .collect()
        };
        let Some(start) = parts(path) else {
            return false;
        };
        let mut pending = VecDeque::from(start);
        let mut at = self.root.clone();
        let mut links = 0;
        while let Some(part) = pending.pop_front() {
            if part == ".." {
                if at == self.root {
                    return false;
                }
                at.pop();
                continue;
            }
            let next = at.join(&part);
            let Ok(target) = fs::read_link(&next) else {
                at = next;
                continue;
            };
            links += 1;
            let Some(target) = parts(&target).filter(|_| links <= MAX_LINKS) else {
                return false;
            };
            for part in target.into_iter().rev() {
                pending.push_front(part);
            }
        }
        true
    }
}

/// Remove the file at `path`, where there is one.
fn remove_file(path: &Path) -> Result<(), Failure> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extract_tar(
        bytes: impl Read,
        stop: &CancellationToken,
    ) -> (tempfile::TempDir, Result<(), Failure>) {
        let dir = tempfile::tempdir().unwrap();
        let meter = Meter {
            stop,
            left: Cell::new(u64::MAX),
            over: Cell::new(false),
        };
        let limits = ArchiveLimits::default();
        let result = Tree {
            root: dir.path().canonicalize().unwrap(),
            links: BTreeMap::new(),
            left: limits.extracted,
            links_left: limits.metadata,
            limits,
            meter: &meter,
        }
        .tar(bytes);
        (dir, result)
    }

    /// A skipped item of 1 GiB that asks the daemon to stop once its body is
    /// read.
    #[test]
    fn a_stop_ends_the_read_of_a_skipped_item() {
        struct Body<'a>(&'a CancellationToken, u64);
        impl Read for Body<'_> {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                self.0.cancel();
                self.1 += 1;
                assert_eq!(self.1, 1, "read on after the stop");
                buffer.fill(0);
                Ok(buffer.len())
            }
        }
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Fifo);
        header.set_path("pipe").unwrap();
        header.set_size(1 << 30);
        header.set_cksum();
        let stop = CancellationToken::new();
        let bytes = header.as_bytes().chain(Body(&stop, 0));
        let (_dir, result) = extract_tar(bytes, &stop);
        assert!(matches!(result, Err(Failure::Stopped)), "{result:?}");
    }

    /// The limit is for one item: names that each fit do not add up, and the
    /// body of a skipped item does not count as the name of the next.
    #[test]
    fn long_names_and_a_skipped_item_leave_the_next_item_whole() {
        let mut tar = tar::Builder::new(Vec::new());
        let mut skipped = tar::Header::new_gnu();
        skipped.set_entry_type(tar::EntryType::Fifo);
        skipped.set_path("pipe").unwrap();
        let body = vec![1; ArchiveLimits::default().metadata as usize + 1];
        skipped.set_size(body.len() as u64);
        skipped.set_cksum();
        tar.append(&skipped, &body[..]).unwrap();
        let long = format!("{}/{}", "d".repeat(150), "f".repeat(150));
        let mut header = tar::Header::new_gnu();
        header.set_size(4);
        header.set_mode(0o644);
        tar.append_data(&mut header, &long, &b"text"[..]).unwrap();
        tar.append_pax_extensions([("path", &b"pax/name"[..])])
            .unwrap();
        header.set_path("short").unwrap();
        header.set_cksum();
        tar.append(&header, &b"more"[..]).unwrap();
        let bytes = tar.into_inner().unwrap();

        let (dir, result) = extract_tar(&bytes[..], &CancellationToken::new());
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(fs::read(dir.path().join(long)).unwrap(), b"text");
        assert_eq!(fs::read(dir.path().join("pax/name")).unwrap(), b"more");
        assert!(!dir.path().join("pipe").exists());
    }
}
