use std::path::PathBuf;

/// Use the CLI recorded by this machine's installer, including custom prefixes.
pub(crate) fn installed_cli() -> Result<PathBuf, String> {
    let home = std::env::var_os("ARIADNE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".ariadne")))
        .ok_or("Cannot find the Ariadne home.")?;
    let record = std::fs::read_to_string(home.join("install.env")).map_err(|_| {
        "No readable installation record. Upgrade Ariadne with its original installation method."
    })?;
    let mut prefixes = record
        .lines()
        .filter_map(|line| line.strip_prefix("ARIADNE_PREFIX="));
    let prefix = prefixes
        .next()
        .ok_or("The installation record has no binary directory.")?;
    let prefix = prefix
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(prefix);
    let path = PathBuf::from(prefix);
    if prefixes.next().is_some()
        || !path.is_absolute()
        || prefix
            .chars()
            .any(|c| matches!(c, '"' | '$' | '`') || c.is_control())
    {
        return Err("The installation record has an invalid binary directory.".into());
    }
    Ok(path.join("ariadne"))
}
