#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use crate::locale::Language;
use crate::timefmt::lower;

pub const DEFAULT_DATA_DIRS: &str = "/usr/local/share:/usr/share";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopEntry {
    pub id: String,
    pub name: String,
    pub localized_name: String,
    pub generic: String,
    pub localized_generic: String,
    pub exec: String,
    pub try_exec: Option<String>,
    pub only_show_in: Vec<String>,
    pub not_show_in: Vec<String>,
    pub no_display: bool,
    pub hidden: bool,
}

#[derive(Clone, Debug, Default)]
struct RawEntry {
    kind: Option<String>,
    name: Option<String>,
    icon: Option<String>,
    localized_name: Option<String>,
    generic: Option<String>,
    localized_generic: Option<String>,
    exec: Option<String>,
    try_exec: Option<String>,
    no_display: bool,
    hidden: bool,
    only_show_in: Vec<String>,
    not_show_in: Vec<String>,
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

fn parse_boolean(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("true")
}

fn primary_tag(tag: &str) -> Option<String> {
    let base = tag.split(['-', '_', '@']).next()?;
    if base.len() < 2 || !base.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    Some(base.to_ascii_lowercase())
}

fn localized_value(key: &str, base: &str, value: &str, language: &str) -> Option<String> {
    let rest = key.strip_prefix(base)?;
    let tag = rest.strip_prefix('[')?.strip_suffix(']')?;
    let primary = primary_tag(tag)?;
    if primary == language {
        Some(value.to_string())
    } else {
        None
    }
}

fn parse_desktop_text(text: &str, language: &str) -> Option<RawEntry> {
    let mut raw = RawEntry::default();
    let mut in_entry = false;
    let mut seen_section = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if seen_section {
                break;
            }
            in_entry = trimmed == "[Desktop Entry]";
            seen_section = true;
            continue;
        }
        if !in_entry {
            continue;
        }
        let (key, value) = match trimmed.split_once('=') {
            Some(parts) => parts,
            None => continue,
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "Type" => raw.kind = Some(value.to_string()),
            "Name" => raw.name = Some(value.to_string()),
            "Icon" => raw.icon = Some(value.to_string()),
            "GenericName" => raw.generic = Some(value.to_string()),
            "Exec" => raw.exec = Some(value.to_string()),
            "TryExec" => raw.try_exec = Some(value.to_string()),
            "NoDisplay" => raw.no_display = parse_boolean(value),
            "Hidden" => raw.hidden = parse_boolean(value),
            "OnlyShowIn" => raw.only_show_in = split_list(value),
            "NotShowIn" => raw.not_show_in = split_list(value),
            _ => {
                if key.starts_with("Name[")
                    && let Some(found) = localized_value(key, "Name", value, language)
                {
                    raw.localized_name = Some(found);
                } else if key.starts_with("GenericName[")
                    && let Some(found) = localized_value(key, "GenericName", value, language)
                {
                    raw.localized_generic = Some(found);
                }
            }
        }
    }
    if !seen_section || !in_entry {
        return None;
    }
    Some(raw)
}

fn quoted_command(text: &str) -> Option<String> {
    let rest = text.strip_prefix('"')?;
    let end = rest.find('"')?;
    let command = rest[..end].trim();
    if command.is_empty() {
        None
    } else {
        Some(command.to_string())
    }
}

pub fn exec_command(exec: &str) -> Option<String> {
    let trimmed = exec.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(found) = quoted_command(trimmed) {
        return Some(found);
    }
    let token = trimmed.split_whitespace().next()?;
    if token.starts_with('%') {
        return None;
    }
    let command = token.trim_matches('"');
    if command.is_empty() {
        None
    } else {
        Some(command.to_string())
    }
}

pub fn exec_ok(exec: &str, exists: impl Fn(&str) -> bool, path_dirs: &[String]) -> bool {
    let Some(command) = exec_command(exec) else {
        return true;
    };
    if command.contains('/') {
        exists(&command)
    } else {
        path_dirs
            .iter()
            .any(|dir| exists(&format!("{dir}/{command}")))
    }
}

pub fn build_entry(file_stem: &str, text: &str, language: &str) -> Option<DesktopEntry> {
    let raw = parse_desktop_text(text, language)?;
    if raw.kind.as_deref() != Some("Application") {
        return None;
    }
    let name = raw.name.filter(|value| !value.trim().is_empty())?;
    if raw
        .icon
        .as_deref()
        .is_some_and(|value| value.trim().is_empty())
    {
        return None;
    }
    Some(DesktopEntry {
        id: file_stem.to_string(),
        name,
        localized_name: raw.localized_name.unwrap_or_default(),
        generic: raw.generic.unwrap_or_default(),
        localized_generic: raw.localized_generic.unwrap_or_default(),
        exec: raw.exec.unwrap_or_default(),
        try_exec: raw.try_exec.filter(|value| !value.is_empty()),
        only_show_in: raw.only_show_in,
        not_show_in: raw.not_show_in,
        no_display: raw.no_display,
        hidden: raw.hidden,
    })
}

pub fn entry_visible(entry: &DesktopEntry, current_desktops: &[String]) -> bool {
    if entry.no_display || entry.hidden {
        return false;
    }
    let desktops: BTreeSet<String> = current_desktops
        .iter()
        .map(|name| name.to_ascii_lowercase())
        .collect();
    if !entry.only_show_in.is_empty()
        && !entry
            .only_show_in
            .iter()
            .any(|name| desktops.contains(&name.to_ascii_lowercase()))
    {
        return false;
    }
    if entry
        .not_show_in
        .iter()
        .any(|name| desktops.contains(&name.to_ascii_lowercase()))
    {
        return false;
    }
    true
}

pub fn try_exec_ok(try_exec: &str, exists: impl Fn(&str) -> bool, path_dirs: &[String]) -> bool {
    if try_exec.contains('/') {
        return exists(try_exec);
    }
    path_dirs
        .iter()
        .any(|dir| exists(&format!("{dir}/{try_exec}")))
}

pub fn path_dirs(get_env: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let list = get_env("PATH").unwrap_or_else(|| "/usr/local/bin:/usr/bin".to_string());
    list.split(':')
        .filter(|part| !part.is_empty())
        .map(|part| part.to_string())
        .collect()
}

pub fn data_dirs(get_env: impl Fn(&str) -> Option<String>, home: Option<PathBuf>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = home {
        dirs.push(home.join(".local").join("share").join("applications"));
    }
    let list = get_env("XDG_DATA_DIRS").unwrap_or_else(|| DEFAULT_DATA_DIRS.to_string());
    for part in list.split(':') {
        if part.is_empty() {
            continue;
        }
        dirs.push(Path::new(part).join("applications"));
    }
    dirs
}

pub fn discover(
    dirs: &[PathBuf],
    language: &str,
    current_desktops: &[String],
    binary_exists: impl Fn(&str) -> bool,
    path_list: &[String],
) -> Vec<DesktopEntry> {
    let mut seen: BTreeMap<String, DesktopEntry> = BTreeMap::new();
    for dir in dirs {
        let Ok(items) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut batch: Vec<(String, PathBuf)> = Vec::new();
        for item in items.flatten() {
            let path = item.path();
            let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !file_name.ends_with(".desktop") {
                continue;
            }
            batch.push((file_name.to_string(), path));
        }
        batch.sort();
        for (file_name, path) in batch {
            let id = file_name
                .strip_suffix(".desktop")
                .unwrap_or(file_name.as_str())
                .to_string();
            if seen.contains_key(&id) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Some(entry) = build_entry(&id, &text, language) {
                seen.insert(id, entry);
            }
        }
    }
    let mut entries: Vec<DesktopEntry> = Vec::new();
    for entry in seen.into_values() {
        if !entry_visible(&entry, current_desktops) {
            continue;
        }
        if let Some(try_exec) = entry.try_exec.as_deref()
            && !try_exec_ok(try_exec, &binary_exists, path_list)
        {
            continue;
        }
        if !exec_ok(&entry.exec, &binary_exists, path_list) {
            continue;
        }
        entries.push(entry);
    }
    entries.sort_by(|a, b| {
        let language = Language::from_code(language);
        lower(language, &a.localized_display()).cmp(&lower(language, &b.localized_display()))
    });
    entries
}

impl DesktopEntry {
    pub fn localized_display(&self) -> String {
        if self.localized_name.is_empty() {
            self.name.clone()
        } else {
            self.localized_name.clone()
        }
    }

    pub fn localized_generic_name(&self) -> String {
        if self.localized_generic.is_empty() {
            self.generic.clone()
        } else {
            self.localized_generic.clone()
        }
    }

    pub fn is_launchable(&self) -> bool {
        !self.id.is_empty() && !self.exec.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "[Desktop Entry]\n\
Type=Application\n\
Name=Files\n\
Name[tr]=Dosyalar\n\
GenericName=File manager\n\
GenericName[tr]=Dosya yöneticisi\n\
Exec=satuk-files %U\n\
TryExec=satuk-files\n";

    const HIDDEN: &str = "[Desktop Entry]\n\
Type=Application\n\
Name=Hidden app\n\
Exec=hidden\n\
NoDisplay=true\n";

    const GNOME_ONLY: &str = "[Desktop Entry]\n\
Type=Application\n\
Name=Gnome app\n\
Exec=gnome-app\n\
OnlyShowIn=GNOME;Unity;\n";

    const NOT_SATUK: &str = "[Desktop Entry]\n\
Type=Application\n\
Name=Kde app\n\
Exec=kde-app\n\
NotShowIn=Satuk;\n";

    const UNNAMED: &str = "[Desktop Entry]\n\
Type=Application\n\
Exec=orbit\n";

    const BLANK_NAME: &str = "[Desktop Entry]\n\
Type=Application\n\
Name=   \n\
Exec=orbit\n";

    const LOCALIZED_ONLY: &str = "[Desktop Entry]\n\
Type=Application\n\
Name[tr]=Y\u{f6}r\u{fc}t\u{fc}c\u{fc}\n\
Exec=orbit\n";

    const HIDDEN_FLAG: &str = "[Desktop Entry]\n\
Type=Application\n\
Name=Ghost\n\
Exec=ghost\n\
Hidden=true\n";

    const IGNORED_FIXTURE: &str = "[Desktop Entry]\n\
Type=Application\n\
Version=1.5\n\
Name=ignored\n\
Icon=\n\
Exec=\"/home/tester/afaq153/obj-afaq/dist/bin/xpcshell\"\n";

    const LEFTOVER_FIXTURE: &str = "[Desktop Entry]\n\
Type=Application\n\
Name=Leftover\n\
Exec=/opt/gone/bin/tool\n";

    const TURKISH: &str = "[Desktop Entry]\n\
Type=Application\n\
Name=Hava Durumu\n\
Name[tr]=Hava Durumu\n\
GenericName=Weather\n\
GenericName[tr]=Meteoroloji\n\
Exec=satuk-weather %U\n\
TryExec=satuk-weather\n";

    #[test]
    fn parses_localized_names() {
        let entry = build_entry("satuk-files", SAMPLE, "tr").expect("entry");
        assert_eq!(entry.localized_display(), "Dosyalar");
        assert_eq!(entry.localized_generic_name(), "Dosya yöneticisi");
        assert_eq!(entry.try_exec.as_deref(), Some("satuk-files"));
        let english = build_entry("satuk-files", SAMPLE, "en").expect("entry");
        assert_eq!(english.localized_display(), "Files");
        assert_eq!(english.localized_generic_name(), "File manager");
    }

    #[test]
    fn hides_no_display_and_hidden_entries() {
        let entry = build_entry("hidden", HIDDEN, "en").expect("entry");
        assert!(!entry_visible(&entry, &[]));
        let ghost = build_entry("ghost", HIDDEN_FLAG, "en").expect("entry");
        assert!(ghost.hidden);
        assert!(!entry_visible(&ghost, &[]));
    }

    #[test]
    fn skips_entries_without_usable_name() {
        assert!(build_entry("orbit", UNNAMED, "en").is_none());
        assert!(build_entry("orbit", BLANK_NAME, "en").is_none());
        assert!(build_entry("orbit", LOCALIZED_ONLY, "en").is_none());
    }

    #[test]
    fn exec_commands_accept_quoted_paths_and_field_codes() {
        assert_eq!(
            exec_command("\"/path with space/bin\" --flag"),
            Some("/path with space/bin".to_string())
        );
        assert_eq!(
            exec_command("satuk-weather %U"),
            Some("satuk-weather".to_string())
        );
        assert_eq!(
            exec_command("\"/unclosed/bin"),
            Some("/unclosed/bin".to_string())
        );
        assert_eq!(exec_command("   %f "), None);
        assert_eq!(exec_command("   "), None);
        assert_eq!(exec_command("\" /empty \" %U"), Some("/empty".to_string()));
    }

    #[test]
    fn exec_targets_must_resolve_like_try_exec() {
        let dirs = vec!["/usr/bin".to_string()];
        let exists = |candidate: &str| candidate == "/usr/bin/satuk-weather";
        assert!(exec_ok("satuk-weather %U", exists, &dirs));
        assert!(exec_ok("/usr/bin/satuk-weather", exists, &dirs));
        assert!(exec_ok("%f", exists, &dirs));
        assert!(!exec_ok(
            "\"/home/tester/afaq153/obj-afaq/dist/bin/xpcshell\"",
            exists,
            &dirs
        ));
        assert!(!exec_ok("missing-tool", exists, &dirs));
    }

    #[test]
    fn empty_icons_are_not_usable_entries() {
        assert!(build_entry("a.b.c", IGNORED_FIXTURE, "en").is_none());
        let iconed = "[Desktop Entry]\n\
Type=Application\n\
Name=Files\n\
Icon=satuk-files\n\
Exec=satuk-files\n";
        assert!(build_entry("satuk-files", iconed, "en").is_some());
        let missing = "[Desktop Entry]\n\
Type=Application\n\
Name=Files\n\
Exec=satuk-files\n";
        assert!(build_entry("satuk-files", missing, "en").is_some());
    }

    #[test]
    fn discover_skips_fixture_entries_with_missing_exec_targets() {
        let base =
            std::env::temp_dir().join(format!("satuk-entries-fixtures-{}", std::process::id()));
        let dir = base.join("applications");
        std::fs::create_dir_all(&dir).expect("fixture directory");
        std::fs::write(dir.join("a.b.c.desktop"), IGNORED_FIXTURE).expect("ignored fixture");
        std::fs::write(dir.join("leftover.desktop"), LEFTOVER_FIXTURE).expect("leftover fixture");
        std::fs::write(dir.join("satuk-weather.desktop"), TURKISH).expect("turkish fixture");
        let exists = |candidate: &str| {
            candidate.ends_with("/satuk-weather") || candidate.ends_with("/bin/xpcshell")
        };
        let dirs = vec![dir.clone()];
        let entries = discover(&dirs, "tr", &[], exists, &["/usr/bin".to_string()]);
        std::fs::remove_dir_all(&base).ok();
        let ids: Vec<&str> = entries.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids, vec!["satuk-weather"]);
        let weather = &entries[0];
        assert_eq!(weather.localized_display(), "Hava Durumu");
        assert_eq!(weather.localized_generic_name(), "Meteoroloji");
    }

    #[test]
    fn rejects_non_applications() {
        let text = "[Desktop Entry]\nType=Link\nName=Link\n";
        assert!(build_entry("link", text, "en").is_none());
        assert!(build_entry("empty", "[Other]\nName=x\n", "en").is_none());
    }

    #[test]
    fn desktop_filters_respect_current_desktops() {
        let only_gnome = build_entry("gnome-app", GNOME_ONLY, "en").expect("entry");
        assert!(!entry_visible(&only_gnome, &[]));
        assert!(entry_visible(&only_gnome, &["GNOME".to_string()]));
        let not_satuk = build_entry("kde-app", NOT_SATUK, "en").expect("entry");
        assert!(!entry_visible(&not_satuk, &["Satuk".to_string()]));
        assert!(entry_visible(&not_satuk, &["KDE".to_string()]));
    }

    #[test]
    fn try_exec_requires_the_binary() {
        let dirs = vec!["/usr/bin".to_string()];
        let exists = |candidate: &str| candidate == "/usr/bin/htop";
        assert!(try_exec_ok("htop", exists, &dirs));
        assert!(!try_exec_ok("missing", exists, &dirs));
        assert!(try_exec_ok("/usr/bin/htop", exists, &dirs));
        assert!(!try_exec_ok("/opt/missing", exists, &dirs));
    }

    #[test]
    fn data_dir_order_prefers_home() {
        let dirs = data_dirs(
            |name: &str| match name {
                "XDG_DATA_DIRS" => Some("/opt/share:/usr/share".to_string()),
                _ => None,
            },
            Some(PathBuf::from("/home/tester")),
        );
        assert_eq!(
            dirs[0],
            PathBuf::from("/home/tester/.local/share/applications")
        );
        assert_eq!(dirs[1], PathBuf::from("/opt/share/applications"));
        assert_eq!(dirs[2], PathBuf::from("/usr/share/applications"));
        let fallback = data_dirs(|_| None, None);
        assert_eq!(fallback.len(), 2);
        assert_eq!(fallback[0], PathBuf::from("/usr/local/share/applications"));
    }

    #[test]
    fn path_dirs_default_when_missing() {
        let dirs = path_dirs(|_| None);
        assert_eq!(dirs, vec!["/usr/local/bin", "/usr/bin"]);
    }
}
