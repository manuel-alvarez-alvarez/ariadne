//! The images and files of a draft (sessions-terminals-and-logs, "Attachments
//! from attach"): the `@` completion of the paths of the session, the image
//! path that a paste or `ctrl-v` attaches, and the list of attachments above
//! the input box.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::text::{Line, Span};

use ariadne_api::sessions::InputAttachment;

use super::{Action, App, Zone};
use crate::theme::{DIM, OPTION_IDLE, OPTION_PICKED, PICKED};
use crate::wrap;

/// What the console says where the agent takes no image.
const NO_IMAGES: &str = "the agent of this session takes no images";
/// What `ctrl-v` says where no image path ends at the cursor.
const NO_PATH: &str = "write the path of a png, jpg, gif or webp image, then press ctrl-v";
/// What Enter says on attachments with no text.
pub(super) const NEEDS_TEXT: &str = "write a message to send with the attachments";

/// The extensions of the image files that the console attaches.
const IMAGES: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// `raw` less the quotes round it, where one kind of quote is at both ends
/// and nowhere between.
fn unquoted(raw: &str) -> Option<&str> {
    ['\'', '"'].into_iter().find_map(|quote| {
        raw.strip_prefix(quote)?
            .strip_suffix(quote)
            .filter(|inner| !inner.contains(quote))
    })
}

/// One image or file of the draft, and the name its row shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Attached {
    pub name: String,
    pub attachment: InputAttachment,
}

/// The `@` word at the cursor: where it starts, and the text after the `@`.
pub(super) struct FileToken {
    row: usize,
    start: usize,
    query: String,
}

/// `raw` as a path: a terminal writes a dragged file with quotes round it, or
/// with a backslash before each space.
fn unescape(raw: &str) -> String {
    let raw = raw.trim();
    if let Some(inner) = unquoted(raw) {
        return inner.to_string();
    }
    let mut path = String::new();
    let mut characters = raw.chars();
    while let Some(character) = characters.next() {
        match character {
            '\\' => path.extend(characters.next()),
            _ => path.push(character),
        }
    }
    path
}

fn is_image(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| IMAGES.iter().any(|one| extension.eq_ignore_ascii_case(one)))
}

/// The image path that a pasted `text` is, where it is nothing else: a quoted
/// path from the root or the home, or a word with no space that lacks its
/// backslash.
fn pasted_path(text: &str) -> Option<String> {
    let text = text.trim();
    if text.contains(['\n', '\r']) {
        return None;
    }
    // Quotes round other text are prose, as a terminal quotes a whole path.
    if let Some(path) = unquoted(text) {
        return Some(path.to_string())
            .filter(|path| path.starts_with(['/', '~']) && is_image(path));
    }
    if text.replace("\\ ", "").contains(char::is_whitespace) {
        return None;
    }
    Some(unescape(text)).filter(|path| is_image(path))
}

impl App {
    pub(super) fn takes_images(&self) -> bool {
        self.view
            .as_ref()
            .is_some_and(|view| view.session().prompt_capabilities.image)
    }

    /// Whether the input box takes an attachment now: the daemon refuses one
    /// while a permission waits, and a question takes text alone.
    pub(super) fn takes_attachments(&self) -> bool {
        self.attaches && self.permission().is_none() && self.question().is_none()
    }

    /// Say `text` once, however often the same key asks.
    pub(super) fn say(&mut self, text: &str) {
        if self.notices.last().is_none_or(|last| last != text) {
            self.failed(text);
        }
    }

    /// What a paste of an image path asks for. `None` where the paste is
    /// text for the box.
    pub(super) fn pasted_image(&mut self, text: &str) -> Option<Action> {
        if !self.takes_attachments() {
            return None;
        }
        let path = pasted_path(text)?;
        if !self.takes_images() {
            self.say(NO_IMAGES);
            return None;
        }
        Some(Action::AttachImage {
            path,
            pasted: Some(text.to_string()),
        })
    }

    /// `ctrl-v`: attach the image whose path ends at the cursor.
    pub(super) fn attach_typed(&mut self) -> Action {
        if !self.takes_images() {
            self.say(NO_IMAGES);
            return Action::None;
        }
        match self.typed_path() {
            Some((_, path)) => Action::AttachImage { path, pasted: None },
            None => {
                self.say(NO_PATH);
                Action::None
            }
        }
    }

    fn typed_path(&self) -> Option<(usize, String)> {
        let (start, raw) = self.input.path_before_cursor()?;
        Some((start, unescape(&raw))).filter(|(_, path)| is_image(path))
    }

    fn attach(&mut self, name: String, attachment: InputAttachment) {
        let attached = Attached { name, attachment };
        if !self.attached.contains(&attached) {
            self.attached.push(attached);
        }
    }

    /// The host read the image at `path`. A path typed into the box leaves it.
    pub(super) fn image_read(&mut self, path: &str, typed: bool, image: InputAttachment) {
        if typed
            && let Some((start, held)) = self.typed_path()
            && held == path
        {
            self.input.replace_before(start, "");
            self.edited();
        }
        let name = std::path::Path::new(path)
            .file_name()
            .map_or(path.into(), |name| name.to_string_lossy());
        self.attach(name.into_owned(), image);
    }

    /// The host could not read the image: the paste is text after all.
    pub(super) fn image_refused(&mut self, pasted: Option<String>, reason: &str) {
        if let Some(text) = pasted {
            self.input.paste(&text);
            self.edited();
        }
        self.say(reason);
    }

    /// The `@` word the completion is for, while its list is open.
    fn file_token(&self) -> Option<FileToken> {
        if !self.takes_attachments() {
            return None;
        }
        let (row, start, word) = self.input.word_before_cursor();
        let query = word.strip_prefix('@')?.replace("\\ ", " ");
        (self.closed_files != Some((row, start))).then_some(FileToken { row, start, query })
    }

    /// Keep a list that Escape closed closed only while the cursor is on its
    /// `@` word.
    pub(super) fn settle_closed_files(&mut self) {
        let (row, start, word) = self.input.word_before_cursor();
        if !word.starts_with('@') || self.closed_files != Some((row, start)) {
            self.closed_files = None;
        }
    }

    /// The query whose paths the host should read, once for each query.
    pub(super) fn wants_files(&mut self) -> Option<String> {
        let Some(token) = self.file_token() else {
            self.files = None;
            self.asked_files = None;
            return None;
        };
        if self.asked_files.as_ref() == Some(&token.query) {
            return None;
        }
        self.asked_files = Some(token.query.clone());
        Some(token.query)
    }

    /// The host read the paths of `query`. An answer to a query that the box
    /// no longer asks changes nothing.
    pub(super) fn files_read(&mut self, query: String, paths: Result<Vec<String>, String>) {
        if self.asked_files.as_ref() != Some(&query) {
            return;
        }
        match paths {
            Ok(paths) => {
                self.files = Some((query, paths));
                self.suggested = 0;
                self.scrolled.set(0);
            }
            Err(reason) => self.say(&reason),
        }
    }

    /// The paths the list shows. `None` while the list is closed, or before
    /// the host has answered the query of the box.
    pub(super) fn listed_files(&self) -> Option<&[String]> {
        let token = self.file_token()?;
        self.files
            .as_ref()
            .filter(|(query, _)| *query == token.query)
            .map(|(_, paths)| paths.as_slice())
    }

    /// One key while the list of paths is open. `None` where the list is
    /// closed, or the key is one the box takes as it does without it.
    pub(super) fn file_key(&mut self, key: KeyEvent) -> Option<Action> {
        let count = self.listed_files()?.len();
        let token = self.file_token()?;
        let at = self.suggested.min(count.saturating_sub(1));
        let picked = self.listed_files()?.get(at).cloned();
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT);
        match key.code {
            KeyCode::Up => self.suggested = at.saturating_sub(1),
            KeyCode::Down => self.suggested = (at + 1).min(count.saturating_sub(1)),
            KeyCode::Esc => self.closed_files = Some((token.row, token.start)),
            // Tab goes into a directory, and Enter attaches it.
            KeyCode::Tab => {
                let path = picked?;
                if path.ends_with('/') {
                    // The space of a name does not end the `@` word.
                    let word = format!("@{}", path.replace(' ', "\\ "));
                    self.input.replace_before(token.start, &word);
                    self.edited();
                } else {
                    self.pick_file(token.start, path);
                }
            }
            KeyCode::Enter if plain => self.pick_file(token.start, picked?),
            _ => return None,
        }
        Some(Action::None)
    }

    /// Write `path` over the `@` word, and attach it.
    fn pick_file(&mut self, start: usize, path: String) {
        self.input.replace_before(start, &format!("@{path} "));
        self.edited();
        self.attach(path.clone(), InputAttachment::File { path });
    }

    /// Give the keys to the list of attachments, and back.
    pub(super) fn focus_attached(&mut self) {
        if self.zone == Zone::Attachments {
            self.zone = Zone::Input;
        } else if !self.attached.is_empty() {
            self.zone = Zone::Attachments;
            self.attached_pick = 0;
        }
    }

    pub(super) fn attached_key(&mut self, key: KeyEvent) -> Action {
        let last = self.attached.len().saturating_sub(1);
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.attached_pick = self.attached_pick.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.attached_pick = (self.attached_pick + 1).min(last);
            }
            KeyCode::Delete | KeyCode::Backspace | KeyCode::Char('d') => {
                if self.attached_pick < self.attached.len() {
                    self.attached.remove(self.attached_pick);
                }
                self.attached_pick = self.attached_pick.min(last.saturating_sub(1));
                if self.attached.is_empty() {
                    self.zone = Zone::Input;
                }
            }
            KeyCode::Esc | KeyCode::Tab => self.zone = Zone::Input,
            _ => {}
        }
        Action::None
    }

    /// A row for each attachment of the draft, and one that says which keys
    /// remove them. Where `room` rows do not hold them all, the rows are the
    /// ones round the selected one.
    pub(super) fn attached_lines(&self, width: usize, room: usize) -> Vec<Line<'static>> {
        if self.attached.is_empty() {
            return Vec::new();
        }
        let focused = self.zone == Zone::Attachments;
        let shown = room.saturating_sub(1).max(1);
        let first = match focused {
            true => (self.attached_pick + 1).saturating_sub(shown),
            false => 0,
        };
        let mut lines: Vec<_> = self
            .attached
            .iter()
            .enumerate()
            .skip(first)
            .take(shown)
            .map(|(at, attached)| {
                let here = focused && at == self.attached_pick;
                let mark = if here { OPTION_PICKED } else { OPTION_IDLE };
                let kind = match attached.attachment {
                    InputAttachment::Image { .. } => "image",
                    InputAttachment::File { .. } => "file",
                };
                let row = format!("{mark}{kind}  {}", attached.name);
                Line::from(Span::styled(
                    wrap::clip(&row, width),
                    if here { PICKED } else { DIM },
                ))
            })
            .collect();
        let more = self.attached.len() - lines.len();
        let hint = match (focused, more) {
            (true, _) => "  ↑↓ select · d remove · esc back".to_string(),
            (false, 0) => "  ctrl-r to remove an attachment".to_string(),
            (false, more) => format!("  {more} more · ctrl-r to remove an attachment"),
        };
        lines.push(Line::styled(wrap::clip(&hint, width), DIM));
        lines
    }

    /// The group of the list of keys for the attachments of this session.
    pub(super) fn attach_keys(&self) -> Vec<(&'static str, &'static str)> {
        let image = match self.takes_images() {
            true => ("ctrl-v", "attach the image path at the cursor"),
            false => ("images", "no image action: the agent takes none"),
        };
        vec![
            ("@", "attach a path of the session"),
            image,
            ("ctrl-r d", "remove an attachment"),
        ]
    }
}

/// Whether `key` gives the list of attachments the keys.
pub(super) fn opens_attached(key: KeyEvent) -> bool {
    key.code == KeyCode::Char('r') && key.modifiers == KeyModifiers::CONTROL
}
