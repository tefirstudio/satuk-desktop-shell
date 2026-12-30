#![forbid(unsafe_code)]

use satuk::protocol::WindowInfo;

pub const TASK_WIDTH: f32 = 140.0;
pub const TASK_GAP: f32 = 4.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub id: u64,
    pub app: String,
    pub title: String,
    pub workspace: u32,
    pub focused: bool,
    pub minimized: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub app: String,
    pub tasks: Vec<Task>,
}

impl Group {
    pub fn title(&self) -> &str {
        self.tasks
            .iter()
            .find(|task| task.focused)
            .or_else(|| self.tasks.first())
            .map(|task| task.title.as_str())
            .unwrap_or("")
    }

    pub fn focused(&self) -> bool {
        self.tasks.iter().any(|task| task.focused)
    }

    pub fn on_active_workspace(&self, active: u32) -> usize {
        self.tasks
            .iter()
            .filter(|task| task.workspace == active)
            .count()
    }

    pub fn badge(&self, active: u32) -> Option<String> {
        if self.tasks.len() < 2 {
            return None;
        }
        Some(format!(
            "{}/{}",
            self.on_active_workspace(active),
            self.tasks.len()
        ))
    }

    pub fn target(&self, active: u32) -> Option<u64> {
        self.tasks
            .iter()
            .find(|task| task.focused)
            .or_else(|| {
                self.tasks
                    .iter()
                    .find(|task| task.workspace == active && !task.minimized)
            })
            .or_else(|| self.tasks.iter().find(|task| task.workspace == active))
            .or_else(|| self.tasks.iter().find(|task| !task.minimized))
            .or_else(|| self.tasks.first())
            .map(|task| task.id)
    }
}

pub fn tasks_from(list: &[WindowInfo]) -> Vec<Task> {
    list.iter()
        .map(|info| Task {
            id: info.id,
            app: info.app.clone(),
            title: info.title.clone(),
            workspace: info.workspace,
            focused: info.focused,
            minimized: info.minimized,
        })
        .collect()
}

pub fn groups(tasks: &[Task]) -> Vec<Group> {
    let mut found: Vec<Group> = Vec::new();
    for task in tasks {
        match found.iter_mut().find(|group| group.app == task.app) {
            Some(group) => group.tasks.push(task.clone()),
            None => found.push(Group {
                app: task.app.clone(),
                tasks: vec![task.clone()],
            }),
        }
    }
    found
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskbarState {
    pub tasks: Vec<Task>,
    pub selected: Option<usize>,
}

impl TaskbarState {
    pub fn apply(&mut self, list: &[WindowInfo]) -> bool {
        let tasks = tasks_from(list);
        if tasks == self.tasks {
            return false;
        }
        let count = groups(&tasks).len();
        if let Some(index) = self.selected
            && index >= count
        {
            self.selected = if count == 0 { None } else { Some(count - 1) };
        }
        self.tasks = tasks;
        true
    }

    pub fn groups(&self) -> Vec<Group> {
        groups(&self.tasks)
    }

    pub fn move_left(&mut self) {
        let count = self.groups().len();
        if count == 0 {
            self.selected = None;
            return;
        }
        self.selected = Some(match self.selected {
            Some(index) => index.saturating_sub(1),
            None => count - 1,
        });
    }

    pub fn move_right(&mut self) {
        let count = self.groups().len();
        if count == 0 {
            self.selected = None;
            return;
        }
        self.selected = Some(match self.selected {
            Some(index) => (index + 1).min(count - 1),
            None => 0,
        });
    }

    pub fn clear(&mut self) {
        self.selected = None;
    }

    pub fn activate(&self, active_workspace: u32) -> Option<u64> {
        let index = self.selected?;
        self.groups().get(index)?.target(active_workspace)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: u64, app: &str, title: &str, workspace: u32, focused: bool) -> Task {
        Task {
            id,
            app: app.to_string(),
            title: title.to_string(),
            workspace,
            focused,
            minimized: false,
        }
    }

    #[test]
    fn tasks_mirror_the_window_list() {
        let mut info = WindowInfo {
            id: 7,
            app: "editor".to_string(),
            instance: "editor".to_string(),
            title: "Editor".to_string(),
            kind: satuk::window::Kind::Normal,
            workspace: 2,
            output: None,
            floating: false,
            rect: None,
            fullscreen: false,
            maximized: false,
            minimized: true,
            sticky: false,
            urgent: false,
            focused: false,
            visible: false,
        };
        let tasks = tasks_from(&[info.clone()]);
        assert_eq!(
            tasks,
            vec![Task {
                id: 7,
                app: "editor".to_string(),
                title: "Editor".to_string(),
                workspace: 2,
                focused: false,
                minimized: true,
            }]
        );
        info.focused = true;
        info.minimized = false;
        assert_ne!(tasks_from(&[info]), tasks);
    }

    #[test]
    fn windows_of_one_app_group_in_first_seen_order() {
        let tasks = vec![
            task(7, "editor", "Editor", 1, false),
            task(8, "term", "Terminal", 1, true),
            task(9, "editor", "Editor notes", 2, false),
        ];
        let found = groups(&tasks);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].app, "editor");
        assert_eq!(found[0].tasks.len(), 2);
        assert_eq!(found[1].app, "term");
        assert_eq!(found[1].tasks.len(), 1);
    }

    #[test]
    fn the_group_title_follows_the_focused_window() {
        let tasks = vec![
            task(7, "editor", "Editor", 1, false),
            task(9, "editor", "Editor notes", 2, true),
        ];
        let found = groups(&tasks);
        assert_eq!(found[0].title(), "Editor notes");
        assert!(found[0].focused());
        let plain = vec![task(7, "editor", "Editor", 1, false)];
        assert_eq!(groups(&plain)[0].title(), "Editor");
        assert!(!groups(&plain)[0].focused());
    }

    #[test]
    fn badges_count_active_workspace_windows_against_the_group() {
        let tasks = vec![
            task(7, "editor", "Editor", 1, false),
            task(8, "editor", "Notes", 2, false),
            task(9, "editor", "Log", 1, true),
            task(10, "editor", "Readme", 3, false),
        ];
        let found = groups(&tasks);
        assert_eq!(found[0].badge(1).as_deref(), Some("2/4"));
        assert_eq!(found[0].badge(2).as_deref(), Some("1/4"));
        let single = groups(&[task(7, "editor", "Editor", 1, false)]);
        assert_eq!(single[0].badge(1), None);
    }

    #[test]
    fn the_target_prefers_focused_then_active_workspace() {
        let tasks = vec![
            task(7, "editor", "Editor", 2, false),
            task(8, "editor", "Notes", 1, false),
        ];
        let found = groups(&tasks);
        assert_eq!(found[0].target(1), Some(8));
        assert_eq!(found[0].target(3), Some(7));
        let with_focus = vec![
            task(7, "editor", "Editor", 2, true),
            task(8, "editor", "Notes", 1, false),
        ];
        assert_eq!(groups(&with_focus)[0].target(1), Some(7));
        let minimized_first = vec![
            Task {
                minimized: true,
                ..task(7, "editor", "Editor", 2, false)
            },
            task(8, "editor", "Notes", 3, false),
        ];
        assert_eq!(groups(&minimized_first)[0].target(3), Some(8));
        assert_eq!(groups(&minimized_first)[0].target(2), Some(7));
        let all_minimized = vec![
            Task {
                minimized: true,
                ..task(7, "editor", "Editor", 2, false)
            },
            Task {
                minimized: true,
                ..task(8, "editor", "Notes", 3, false)
            },
        ];
        assert_eq!(groups(&all_minimized)[0].target(9), Some(7));
        assert_eq!(groups(&all_minimized)[0].target(2), Some(7));
    }

    #[test]
    fn selection_walks_the_groups_and_clamps() {
        let mut state = TaskbarState {
            tasks: vec![
                task(7, "editor", "Editor", 1, false),
                task(8, "term", "Terminal", 1, false),
                task(9, "files", "Files", 1, false),
            ],
            selected: None,
        };
        state.move_left();
        assert_eq!(state.selected, Some(2));
        state.move_right();
        assert_eq!(state.selected, Some(2));
        state.move_left();
        state.move_left();
        assert_eq!(state.selected, Some(0));
        state.move_left();
        assert_eq!(state.selected, Some(0));
        state.move_right();
        assert_eq!(state.selected, Some(1));
        state.clear();
        assert_eq!(state.selected, None);
        state.move_right();
        assert_eq!(state.selected, Some(0));
        assert_eq!(state.activate(1), Some(7));
    }

    #[test]
    fn selection_survives_an_empty_task_list() {
        let mut state = TaskbarState::default();
        state.move_right();
        state.move_left();
        assert_eq!(state.selected, None);
        assert_eq!(state.activate(1), None);
    }

    #[test]
    fn activation_targets_the_selected_group() {
        let mut state = TaskbarState {
            tasks: vec![
                task(7, "editor", "Editor", 1, false),
                task(8, "term", "Terminal", 2, false),
            ],
            selected: None,
        };
        assert_eq!(state.activate(1), None);
        state.move_right();
        assert_eq!(state.activate(1), Some(7));
        state.move_right();
        assert_eq!(state.activate(2), Some(8));
        state.move_left();
        assert_eq!(state.activate(1), Some(7));
    }

    #[test]
    fn apply_reports_change_and_clamps_the_selection() {
        let mut state = TaskbarState::default();
        let mut info = WindowInfo {
            id: 7,
            app: "editor".to_string(),
            instance: "editor".to_string(),
            title: "Editor".to_string(),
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
            focused: true,
            visible: true,
        };
        let mut second = info.clone();
        second.id = 8;
        second.app = "term".to_string();
        second.title = "Terminal".to_string();
        second.focused = false;
        assert!(state.apply(&[info.clone(), second.clone()]));
        assert!(!state.apply(&[info.clone(), second.clone()]));
        state.move_right();
        state.move_right();
        assert_eq!(state.selected, Some(1));
        assert!(state.apply(&[info.clone()]));
        assert_eq!(state.selected, Some(0));
        info.focused = false;
        assert!(state.apply(&[info.clone()]));
        assert!(!state.apply(&[info]));
        assert_eq!(state.activate(1), Some(7));
    }
}
