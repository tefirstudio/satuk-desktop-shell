#![forbid(unsafe_code)]

use crate::entries::DesktopEntry;
use crate::locale::Language;
use crate::timefmt::lower;

pub const LAUNCH_ID_LIMIT: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LauncherState {
    pub open: bool,
    pub query: String,
    pub selected: usize,
    pub results: Vec<usize>,
}

pub fn score_entry(query: &str, entry: &DesktopEntry, language: Language) -> Option<u32> {
    let needle = lower(language, query);
    if needle.is_empty() {
        return Some(0);
    }
    let name = lower(language, &entry.localized_display());
    let generic = lower(language, &entry.localized_generic_name());
    if name.starts_with(&needle) {
        return Some(0);
    }
    if generic.starts_with(&needle) {
        return Some(1);
    }
    if name.contains(&needle) {
        return Some(2);
    }
    if generic.contains(&needle) {
        return Some(3);
    }
    None
}

pub fn ranked_results(query: &str, entries: &[DesktopEntry], language: Language) -> Vec<usize> {
    let mut scored: Vec<(u32, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            if !entry.is_launchable() {
                return None;
            }
            score_entry(query, entry, language).map(|score| (score, index))
        })
        .collect();
    scored.sort_by(|a, b| {
        a.0.cmp(&b.0).then_with(|| {
            lower(language, &entries[a.1].localized_display())
                .cmp(&lower(language, &entries[b.1].localized_display()))
        })
    });
    scored.into_iter().map(|(_, index)| index).collect()
}

impl LauncherState {
    pub fn new(entries: &[DesktopEntry], language: Language) -> LauncherState {
        LauncherState {
            results: ranked_results("", entries, language),
            ..LauncherState::default()
        }
    }

    pub fn open(&mut self, entries: &[DesktopEntry], language: Language) {
        self.open = true;
        self.query.clear();
        self.results = ranked_results("", entries, language);
        self.selected = 0;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.selected = 0;
    }

    pub fn set_query(&mut self, query: &str, entries: &[DesktopEntry], language: Language) {
        self.query = query.to_string();
        self.results = ranked_results(query, entries, language);
        self.selected = 0;
    }

    pub fn move_up(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }

    pub fn move_down(&mut self) {
        if self.selected + 1 < self.results.len() {
            self.selected += 1;
        }
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.results.get(self.selected).copied()
    }

    pub fn selected_entry<'a>(&self, entries: &'a [DesktopEntry]) -> Option<&'a DesktopEntry> {
        self.selected_index().and_then(|index| entries.get(index))
    }

    pub fn submit(&mut self) -> Option<usize> {
        if !self.open {
            return None;
        }
        self.selected_index()
    }
}

pub fn valid_launch_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= LAUNCH_ID_LIMIT
        && id.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, name: &str, generic: &str) -> DesktopEntry {
        DesktopEntry {
            id: id.to_string(),
            name: name.to_string(),
            localized_name: String::new(),
            generic: generic.to_string(),
            localized_generic: String::new(),
            exec: "true".to_string(),
            try_exec: None,
            only_show_in: Vec::new(),
            not_show_in: Vec::new(),
            no_display: false,
            hidden: false,
        }
    }

    fn catalog() -> Vec<DesktopEntry> {
        vec![
            entry("htop", "htop", "Process viewer"),
            entry("satuk-files", "Dosyalar", "Dosya yöneticisi"),
            entry("chromium", "Chromium", "Web browser"),
            entry("kate", "Kate", "Text editor"),
            entry("note", "Note", "Plain notes"),
            entry("tennis", "Tennis", "Racket sport"),
        ]
    }

    fn names_of(entries: &[DesktopEntry], results: &[usize]) -> Vec<String> {
        results
            .iter()
            .map(|index| entries[*index].localized_display())
            .collect()
    }

    #[test]
    fn empty_query_lists_everything_sorted_by_name() {
        let entries = catalog();
        let state = LauncherState::new(&entries, Language::English);
        assert_eq!(state.results.len(), 6);
        assert_eq!(names_of(&entries, &state.results)[0], "Chromium");
    }

    #[test]
    fn prefix_outranks_generic_then_substring() {
        let entries = catalog();
        let results = ranked_results("te", &entries, Language::English);
        assert_eq!(names_of(&entries, &results), vec!["Tennis", "Kate", "Note"]);
        let generic = ranked_results("process", &entries, Language::English);
        assert_eq!(names_of(&entries, &generic), vec!["htop"]);
    }

    #[test]
    fn turkish_matching_folds_dotted_i() {
        let entries = vec![entry("calendar", "Mayıs", "")];
        let results = ranked_results("MAYIS", &entries, Language::Turkish);
        assert_eq!(results, vec![0]);
        let results = ranked_results("mayis", &entries, Language::English);
        assert!(results.is_empty());
        let entries = vec![entry("satuk-files", "Dosyalar", "Dosya yöneticisi")];
        let results = ranked_results("DOSYA", &entries, Language::Turkish);
        assert_eq!(results, vec![0]);
        let results = ranked_results("yÖnetİcİ", &entries, Language::Turkish);
        assert_eq!(results, vec![0]);
        let results = ranked_results("kasım", &entries, Language::English);
        assert!(results.is_empty());
    }

    #[test]
    fn navigation_clamps_at_bounds() {
        let entries = catalog();
        let mut state = LauncherState::new(&entries, Language::English);
        state.open(&entries, Language::English);
        state.move_up();
        assert_eq!(state.selected, 0);
        state.move_down();
        state.move_down();
        assert_eq!(state.selected, 2);
        for _ in 0..8 {
            state.move_down();
        }
        assert_eq!(state.selected, 5);
        for _ in 0..10 {
            state.move_up();
        }
        assert_eq!(state.selected, 0);
    }

    #[test]
    fn query_change_resets_selection() {
        let entries = catalog();
        let mut state = LauncherState::new(&entries, Language::English);
        state.open(&entries, Language::English);
        for _ in 0..3 {
            state.move_down();
        }
        state.set_query("web", &entries, Language::English);
        assert_eq!(state.selected, 0);
        let picked = state.selected_entry(&entries).map(|entry| entry.id.clone());
        assert_eq!(picked, Some("chromium".to_string()));
    }

    #[test]
    fn submit_only_when_open() {
        let entries = catalog();
        let mut state = LauncherState::new(&entries, Language::English);
        assert!(state.submit().is_none());
        state.open(&entries, Language::English);
        assert_eq!(state.submit(), Some(2));
    }

    #[test]
    fn close_clears_query_and_selection() {
        let entries = catalog();
        let mut state = LauncherState::new(&entries, Language::English);
        state.open(&entries, Language::English);
        state.set_query("ka", &entries, Language::English);
        state.move_down();
        state.close();
        assert!(!state.open);
        assert!(state.query.is_empty());
        assert_eq!(state.selected, 0);
        state.open(&entries, Language::English);
        assert_eq!(state.results.len(), 6);
        assert_eq!(state.selected, 0);
    }

    #[test]
    fn launch_ids_are_validated() {
        assert!(valid_launch_id("htop"));
        assert!(valid_launch_id("org.satuk.Files"));
        assert!(valid_launch_id("io.snapcraft.SessionAgent"));
        assert!(!valid_launch_id(""));
        assert!(!valid_launch_id("two words"));
        assert!(!valid_launch_id("../etc/passwd"));
        assert!(!valid_launch_id("x;rm -rf /"));
        assert!(!valid_launch_id(&"a".repeat(201)));
    }
}
