#![forbid(unsafe_code)]

use crate::state::{PanelState, ShellState};
use satuk::bindings::Action;
use satuk::config::Module;
use satuk::protocol::{WindowInfo, WorkspaceInfo};

pub const DEFAULT_PANEL_HEIGHT: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleStatus {
    Ready,
    Unavailable,
}

pub fn panel_modules_for(panel: &PanelState, group: Group) -> Vec<Module> {
    match group {
        Group::Left => panel.left.clone(),
        Group::Center => panel.center.clone(),
        Group::Right => panel.right.clone(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Left,
    Center,
    Right,
}

pub fn module_status(module: Module, online: bool) -> ModuleStatus {
    match module {
        Module::Network | Module::Volume | Module::Battery => ModuleStatus::Unavailable,
        Module::WindowTitle | Module::Taskbar if online => ModuleStatus::Ready,
        Module::WindowTitle | Module::Taskbar => ModuleStatus::Unavailable,
        _ => ModuleStatus::Ready,
    }
}

pub fn update_clock(state: &mut ShellState, epoch: i64) -> bool {
    if epoch.div_euclid(60) == state.clock_epoch.div_euclid(60) {
        return false;
    }
    state.clock_epoch = epoch;
    true
}

pub fn set_active_workspace(state: &mut ShellState, workspace: u32) -> bool {
    if workspace == 0 || workspace > state.workspace_count || workspace == state.active_workspace {
        return false;
    }
    state.active_workspace = workspace;
    true
}

pub fn update_window_title(state: &mut ShellState, title: Option<String>) {
    state.window_title = title;
}

pub fn select_workspace_from_click(state: &mut ShellState, number: u32) -> bool {
    set_active_workspace(state, number)
}

pub fn workspace_action(number: u32) -> Action {
    Action::WorkspaceSelect(number)
}

pub fn link_online(state: &mut ShellState, online: bool) -> bool {
    if state.link_online == online {
        return false;
    }
    state.link_online = online;
    if !online {
        state.window_title = None;
    }
    true
}

pub fn apply_workspaces(state: &mut ShellState, list: &[WorkspaceInfo]) -> bool {
    let count = list
        .iter()
        .map(|found| found.number)
        .max()
        .unwrap_or(0)
        .max(1);
    let visible = list
        .iter()
        .find(|found| found.visible)
        .map(|found| found.number);
    let mut changed = count != state.workspace_count;
    state.workspace_count = count;
    if let Some(number) = visible
        && number >= 1
        && number <= count
        && number != state.active_workspace
    {
        state.active_workspace = number;
        changed = true;
    }
    changed
}

pub fn apply_windows(state: &mut ShellState, list: &[WindowInfo]) -> bool {
    let focused = list
        .iter()
        .find(|found| found.focused)
        .map(|found| found.title.clone());
    let changed = state.window_title != focused;
    update_window_title(state, focused);
    let tasks_changed = state.taskbar.apply(list);
    changed || tasks_changed
}

pub fn launcher_open(state: &mut ShellState) {
    let language = state.language;
    let entries = state.entries.clone();
    state.launcher.open(&entries, language);
}

pub fn launcher_close(state: &mut ShellState) {
    state.launcher.close();
}

pub fn quick_settings_toggle(state: &mut ShellState, id: &str) -> bool {
    state.quick.toggle(id)
}

pub fn has_taskbar(state: &ShellState) -> bool {
    state.panels.iter().any(|panel| {
        panel.left.contains(&Module::Taskbar)
            || panel.center.contains(&Module::Taskbar)
            || panel.right.contains(&Module::Taskbar)
    })
}

pub fn taskbar_groups(state: &ShellState) -> Vec<crate::taskbar::Group> {
    state.taskbar.groups()
}

pub fn taskbar_move_left(state: &mut ShellState) {
    state.taskbar.move_left();
}

pub fn taskbar_move_right(state: &mut ShellState) {
    state.taskbar.move_right();
}

pub fn taskbar_clear(state: &mut ShellState) {
    state.taskbar.clear();
}

pub fn taskbar_target(state: &ShellState, index: usize) -> Option<u64> {
    if !state.link_online {
        return None;
    }
    taskbar_groups(state)
        .get(index)
        .and_then(|group| group.target(state.active_workspace))
}

pub fn taskbar_selected_target(state: &ShellState) -> Option<u64> {
    if !state.link_online {
        return None;
    }
    state.taskbar.activate(state.active_workspace)
}

pub fn overview_tiles(state: &ShellState) -> Vec<crate::overview::Tile> {
    crate::overview::tiles(state.workspace_count, &state.taskbar.tasks)
}

pub fn overview_open(state: &mut ShellState) {
    let count = overview_tiles(state).len();
    let active = state.active_workspace;
    state.overview.open(count, active);
}

pub fn overview_close(state: &mut ShellState) {
    state.overview.close();
}

pub fn overview_move_left(state: &mut ShellState) {
    state.overview.move_left();
}

pub fn overview_move_right(state: &mut ShellState) {
    let count = overview_tiles(state).len();
    state.overview.move_right(count);
}

pub fn overview_move_up(state: &mut ShellState) {
    state.overview.move_up();
}

pub fn overview_move_down(state: &mut ShellState) {
    let count = overview_tiles(state).len();
    state.overview.move_down(count);
}

pub fn overview_submit(state: &ShellState) -> Option<u32> {
    let tiles = overview_tiles(state);
    state
        .overview
        .submit(tiles.len())
        .and_then(|index| tiles.get(index))
        .map(|tile| tile.number)
}

pub fn overview_select(state: &mut ShellState, index: usize) -> Option<u32> {
    let number = overview_tiles(state).get(index).map(|tile| tile.number);
    if number.is_some() {
        state.overview.selected = Some(index);
    }
    number
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locale::Language;
    use crate::state::ShellState;
    use crate::timefmt::{ClockStyle, clock_text, epoch_of};
    use satuk::config::Config;

    fn shell() -> ShellState {
        ShellState::from_config(&Config::default())
    }

    #[test]
    fn default_config_builds_top_panel() {
        let state = shell();
        assert_eq!(state.panels.len(), 1);
        assert_eq!(state.panels[0].edge, satuk::config::Edge::Top);
        assert_eq!(state.panels[0].height, DEFAULT_PANEL_HEIGHT);
        assert_eq!(
            panel_modules_for(&state.panels[0], Group::Left),
            vec![Module::Launcher, Module::Workspaces]
        );
        assert_eq!(
            panel_modules_for(&state.panels[0], Group::Center),
            vec![Module::WindowTitle]
        );
        assert_eq!(
            panel_modules_for(&state.panels[0], Group::Right),
            vec![
                Module::Network,
                Module::Volume,
                Module::Battery,
                Module::Clock
            ]
        );
    }

    #[test]
    fn service_modules_start_unavailable() {
        assert_eq!(
            module_status(Module::Network, false),
            ModuleStatus::Unavailable
        );
        assert_eq!(
            module_status(Module::Volume, false),
            ModuleStatus::Unavailable
        );
        assert_eq!(
            module_status(Module::Battery, false),
            ModuleStatus::Unavailable
        );
        assert_eq!(module_status(Module::Clock, false), ModuleStatus::Ready);
        assert_eq!(
            module_status(Module::WindowTitle, false),
            ModuleStatus::Unavailable
        );
        assert_eq!(
            module_status(Module::WindowTitle, true),
            ModuleStatus::Ready
        );
        assert_eq!(
            module_status(Module::Taskbar, false),
            ModuleStatus::Unavailable
        );
        assert_eq!(module_status(Module::Taskbar, true), ModuleStatus::Ready);
    }

    #[test]
    fn the_taskbar_module_is_off_by_default() {
        let mut state = shell();
        assert!(!has_taskbar(&state));
        assert!(taskbar_groups(&state).is_empty());
        assert_eq!(taskbar_target(&state, 0), None);
        assert_eq!(taskbar_selected_target(&state), None);
        let panel = satuk::config::Panel {
            left: vec![Module::Taskbar],
            ..satuk::config::Panel::default()
        };
        state.panels = vec![crate::state::PanelState::from(&panel)];
        assert!(has_taskbar(&state));
        assert_eq!(
            panel_modules_for(&state.panels[0], Group::Left),
            vec![Module::Taskbar]
        );
    }

    #[test]
    fn taskbar_commands_need_an_online_link() {
        let mut state = shell();
        state.taskbar.tasks = vec![crate::taskbar::Task {
            id: 7,
            app: "editor".to_string(),
            title: "Editor".to_string(),
            workspace: 1,
            focused: false,
            minimized: false,
        }];
        assert_eq!(taskbar_target(&state, 0), None);
        state.taskbar.move_right();
        assert_eq!(taskbar_selected_target(&state), None);
        assert!(link_online(&mut state, true));
        assert_eq!(taskbar_target(&state, 0), Some(7));
        assert_eq!(taskbar_selected_target(&state), Some(7));
        assert_eq!(taskbar_target(&state, 3), None);
    }

    #[test]
    fn the_window_list_reaches_the_taskbar() {
        let mut state = shell();
        let windows = vec![window(7, "Editor", false), window(9, "Terminal", true)];
        assert!(apply_windows(&mut state, &windows));
        assert_eq!(state.taskbar.tasks.len(), 2);
        assert_eq!(taskbar_groups(&state)[0].tasks.len(), 2);
        assert_eq!(taskbar_groups(&state)[0].title(), "Terminal");
        let unchanged = vec![window(7, "Editor", false), window(9, "Terminal", true)];
        assert!(!apply_windows(&mut state, &unchanged));
        let shrunk = vec![window(7, "Editor", false)];
        assert!(apply_windows(&mut state, &shrunk));
        assert_eq!(state.taskbar.tasks.len(), 1);
        assert_eq!(overview_tiles(&state).len(), 4);
        assert_eq!(overview_tiles(&state)[0].titles, vec!["Editor".to_string()]);
        assert!(overview_tiles(&state)[1].titles.is_empty());
    }

    #[test]
    fn the_overview_selects_and_submits_tiles() {
        let mut state = shell();
        assert_eq!(overview_submit(&state), None);
        overview_open(&mut state);
        assert!(state.overview.open);
        assert_eq!(state.overview.selected, Some(0));
        assert_eq!(overview_submit(&state), Some(1));
        overview_move_right(&mut state);
        assert_eq!(state.overview.selected, Some(1));
        assert_eq!(overview_submit(&state), Some(2));
        overview_move_down(&mut state);
        overview_move_up(&mut state);
        overview_move_left(&mut state);
        assert_eq!(state.overview.selected, Some(0));
        assert_eq!(overview_select(&mut state, 3), Some(4));
        assert_eq!(state.overview.selected, Some(3));
        assert_eq!(overview_select(&mut state, 9), None);
        assert_eq!(state.overview.selected, Some(3));
        overview_close(&mut state);
        assert!(!state.overview.open);
        assert_eq!(overview_submit(&state), None);
    }

    #[test]
    fn clock_updates_only_on_minute_change() {
        let mut state = shell();
        state.clock_epoch = 600;
        assert!(!update_clock(&mut state, 601));
        assert!(!update_clock(&mut state, 610));
        assert!(update_clock(&mut state, 660));
        assert_eq!(state.clock_epoch, 660);
    }

    #[test]
    fn rendered_clock_changes_exactly_at_minute_boundary() {
        let epoch = epoch_of(2026, 12, 30, 14, 5);
        let before = clock_text(epoch, Language::English, ClockStyle::Hours24);
        let same_minute = clock_text(epoch + 59, Language::English, ClockStyle::Hours24);
        let next_minute = clock_text(epoch + 60, Language::English, ClockStyle::Hours24);
        assert_eq!(before, "14:05");
        assert_eq!(same_minute, before);
        assert_eq!(next_minute, "14:06");
        let mut state = shell();
        state.clock_epoch = epoch;
        assert!(!update_clock(&mut state, epoch + 59));
        assert_eq!(
            clock_text(state.clock_epoch, state.language, state.clock_style),
            before
        );
        assert!(update_clock(&mut state, epoch + 60));
        assert_eq!(
            clock_text(state.clock_epoch, state.language, state.clock_style),
            next_minute
        );
    }

    #[test]
    fn workspace_bounds_are_respected() {
        let mut state = shell();
        assert_eq!(state.workspace_count, 4);
        assert!(!set_active_workspace(&mut state, 0));
        assert!(!set_active_workspace(&mut state, 5));
        assert!(set_active_workspace(&mut state, 3));
        assert_eq!(state.active_workspace, 3);
        assert!(!set_active_workspace(&mut state, 3));
    }

    #[test]
    fn title_updates_even_to_none() {
        let mut state = shell();
        update_window_title(&mut state, Some("Editor".to_string()));
        assert_eq!(state.window_title.as_deref(), Some("Editor"));
        update_window_title(&mut state, None);
        assert!(state.window_title.is_none());
    }

    #[test]
    fn quick_toggle_routes_to_state() {
        let mut state = shell();
        assert!(quick_settings_toggle(&mut state, "wifi"));
        assert!(state.quick.is_enabled("wifi"));
        assert!(!quick_settings_toggle(&mut state, "missing"));
    }

    fn window(id: u64, title: &str, focused: bool) -> WindowInfo {
        WindowInfo {
            id,
            app: "satuk".to_string(),
            instance: "satuk".to_string(),
            title: title.to_string(),
            kind: satuk::window::Kind::Normal,
            workspace: 1,
            output: None,
            floating: false,
            rect: None,
            fullscreen: false,
            maximized: false,
            minimized: false,
            sticky: false,
            urgent: false,
            focused,
            visible: true,
        }
    }

    fn workspaces(count: u32, active: u32) -> Vec<WorkspaceInfo> {
        (1..=count)
            .map(|number| WorkspaceInfo {
                id: number,
                number,
                name: String::new(),
                output: None,
                layout: satuk::layout::LayoutMode::Split,
                visible: number == active && active > 0,
                windows: 0,
            })
            .collect()
    }

    #[test]
    fn workspaces_follow_the_server_list() {
        let mut state = shell();
        assert_eq!(state.workspace_count, 4);
        assert!(apply_workspaces(&mut state, &workspaces(4, 3)));
        assert_eq!(state.active_workspace, 3);
        assert_eq!(state.workspace_count, 4);
        assert!(!apply_workspaces(&mut state, &workspaces(4, 3)));
        assert!(apply_workspaces(&mut state, &workspaces(2, 1)));
        assert_eq!(state.active_workspace, 1);
        assert_eq!(state.workspace_count, 2);
        assert!(!apply_workspaces(&mut state, &workspaces(2, 0)));
        assert_eq!(state.active_workspace, 1);
    }

    #[test]
    fn the_title_follows_the_focused_window() {
        let mut state = shell();
        assert!(apply_windows(
            &mut state,
            &[window(4, "Files", false), window(9, "Editor", true)]
        ));
        assert_eq!(state.window_title.as_deref(), Some("Editor"));
        assert!(apply_windows(&mut state, &[window(4, "Files", true)]));
        assert_eq!(state.window_title.as_deref(), Some("Files"));
        assert!(apply_windows(&mut state, &[window(4, "Files", false)]));
        assert!(state.window_title.is_none());
        assert!(!apply_windows(&mut state, &[window(4, "Files", false)]));
    }

    #[test]
    fn the_link_flip_clears_the_title_once() {
        let mut state = shell();
        assert!(!link_online(&mut state, false));
        assert!(link_online(&mut state, true));
        assert!(state.link_online);
        update_window_title(&mut state, Some("Editor".to_string()));
        assert!(link_online(&mut state, false));
        assert!(!state.link_online);
        assert!(state.window_title.is_none());
    }

    #[test]
    fn a_workspace_click_maps_to_the_select_action() {
        assert_eq!(workspace_action(2), Action::WorkspaceSelect(2));
        assert_eq!(workspace_action(4), Action::WorkspaceSelect(4));
        let mut state = shell();
        assert!(select_workspace_from_click(&mut state, 2));
        assert_eq!(state.active_workspace, 2);
    }
}
