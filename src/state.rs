#![forbid(unsafe_code)]

use std::path::PathBuf;

use crate::entries::{self, DesktopEntry};
use crate::launcher::LauncherState;
use crate::locale::{Language, Texts};
use crate::overview::OverviewState;
use crate::quick::QuickSettings;
use crate::taskbar::TaskbarState;
use crate::timefmt::ClockStyle;
use satuk::config::{Config, Edge, Panel};

pub const DEFAULT_PANEL_HEIGHT: u32 = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PanelState {
    pub id: String,
    pub output: String,
    pub edge: Edge,
    pub height: u32,
    pub floating: bool,
    pub left: Vec<satuk::config::Module>,
    pub center: Vec<satuk::config::Module>,
    pub right: Vec<satuk::config::Module>,
}

impl From<&Panel> for PanelState {
    fn from(panel: &Panel) -> PanelState {
        PanelState {
            id: panel.id.clone(),
            output: panel.output.clone(),
            edge: panel.edge,
            height: panel.height,
            floating: panel.floating,
            left: panel.left.clone(),
            center: panel.center.clone(),
            right: panel.right.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellState {
    pub panels: Vec<PanelState>,
    pub workspace_count: u32,
    pub active_workspace: u32,
    pub window_title: Option<String>,
    pub link_online: bool,
    pub network_status: crate::modules::ModuleStatus,
    pub volume_status: crate::modules::ModuleStatus,
    pub battery_status: crate::modules::ModuleStatus,
    pub clock_epoch: i64,
    pub clock_style: ClockStyle,
    pub language: Language,
    pub texts: Texts,
    pub entries: Vec<DesktopEntry>,
    pub launcher: LauncherState,
    pub quick: QuickSettings,
    pub taskbar: TaskbarState,
    pub overview: OverviewState,
    pub last_launch_error: Option<String>,
}

impl ShellState {
    pub fn from_config(config: &Config) -> ShellState {
        let texts = Texts::load("en");
        ShellState::build(config, texts, Vec::new(), 0)
    }

    pub fn build(
        config: &Config,
        texts: Texts,
        entries: Vec<DesktopEntry>,
        now_epoch: i64,
    ) -> ShellState {
        let language = texts.ui_language();
        let launcher = LauncherState::new(&entries, language);
        ShellState {
            panels: config.panels.iter().map(PanelState::from).collect(),
            workspace_count: config.workspaces.initial.max(1),
            active_workspace: 1,
            window_title: None,
            link_online: false,
            network_status: crate::modules::ModuleStatus::Unavailable,
            volume_status: crate::modules::ModuleStatus::Unavailable,
            battery_status: crate::modules::ModuleStatus::Unavailable,
            clock_epoch: now_epoch,
            clock_style: ClockStyle::Hours24,
            language,
            texts,
            entries,
            launcher,
            quick: QuickSettings::default(),
            taskbar: TaskbarState::default(),
            overview: OverviewState::default(),
            last_launch_error: None,
        }
    }

    pub fn top_panels(&self) -> Vec<&PanelState> {
        self.panels
            .iter()
            .filter(|panel| panel.edge == Edge::Top)
            .collect()
    }
}

pub fn config_from_text(text: Option<&str>) -> (Config, Option<Vec<String>>) {
    match text {
        Some(text) if !text.trim().is_empty() => match Config::parse(text) {
            Ok(config) => (config, None),
            Err(diagnostics) => {
                let messages = diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.code.clone())
                    .collect();
                (Config::default(), Some(messages))
            }
        },
        _ => (Config::default(), None),
    }
}

pub fn config_path(
    get_env: impl Fn(&str) -> Option<String>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    let base = match get_env("XDG_CONFIG_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => home?.join(".config"),
    };
    Some(base.join("satuk").join("shell.toml"))
}

pub fn collect_entries(
    texts: &Texts,
    get_env: impl Fn(&str) -> Option<String>,
    home: Option<PathBuf>,
    binary_exists: impl Fn(&str) -> bool,
) -> Vec<DesktopEntry> {
    let dirs = entries::data_dirs(&get_env, home);
    let path_list = entries::path_dirs(&get_env);
    let current_desktops: Vec<String> = get_env("XDG_CURRENT_DESKTOP")
        .map(|value| {
            value
                .split(':')
                .map(|part| part.trim().to_string())
                .filter(|part| !part.is_empty())
                .collect()
        })
        .unwrap_or_default();
    entries::discover(
        &dirs,
        texts.language(),
        &current_desktops,
        binary_exists,
        &path_list,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::ModuleStatus;

    #[test]
    fn default_state_shape() {
        let state = ShellState::from_config(&Config::default());
        assert_eq!(state.panels.len(), 1);
        assert_eq!(state.workspace_count, 4);
        assert_eq!(state.active_workspace, 1);
        assert_eq!(state.network_status, ModuleStatus::Unavailable);
        assert_eq!(state.language, Language::English);
        assert!(state.window_title.is_none());
        assert!(!state.launcher.open);
        assert_eq!(state.top_panels().len(), 1);
        assert_eq!(state.top_panels()[0].height, DEFAULT_PANEL_HEIGHT);
    }

    #[test]
    fn turkish_state_uses_turkish_texts() {
        let texts = Texts::load("tr");
        let state = ShellState::build(&Config::default(), texts, Vec::new(), 0);
        assert_eq!(state.language, Language::Turkish);
        assert_eq!(state.texts.text("shell.panel.launcher"), "Uygulamalar");
    }

    #[test]
    fn invalid_config_falls_back_to_default() {
        let (config, diagnostics) = config_from_text(Some("this is not toml"));
        assert_eq!(config.panels.len(), Config::default().panels.len());
        assert!(diagnostics.is_some());
        let (config, diagnostics) = config_from_text(None);
        assert_eq!(config.version, Config::default().version);
        assert!(diagnostics.is_none());
        let (config, diagnostics) = config_from_text(Some("   \n  "));
        assert!(diagnostics.is_none());
        assert_eq!(config.version, 1);
    }

    #[test]
    fn config_path_prefers_xdg_config_home() {
        let path = config_path(
            |name: &str| match name {
                "XDG_CONFIG_HOME" => Some("/custom/config".to_string()),
                _ => None,
            },
            Some(PathBuf::from("/home/tester")),
        );
        assert_eq!(path, Some(PathBuf::from("/custom/config/satuk/shell.toml")));
        let path = config_path(|_| None, Some(PathBuf::from("/home/tester")));
        assert_eq!(
            path,
            Some(PathBuf::from("/home/tester/.config/satuk/shell.toml"))
        );
        let path = config_path(|_| None, None);
        assert!(path.is_none());
    }

    #[test]
    fn collect_entries_reads_real_share_dir() {
        let texts = Texts::load("en");
        let entries = collect_entries(
            &texts,
            |name: &str| match name {
                "XDG_DATA_DIRS" => Some("/usr/share".to_string()),
                _ => None,
            },
            None,
            |candidate| std::path::Path::new(candidate).exists(),
        );
        assert!(!entries.is_empty());
        assert!(
            entries
                .iter()
                .all(|entry| !entry.localized_display().is_empty())
        );
    }
}
