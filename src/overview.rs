#![forbid(unsafe_code)]

use crate::taskbar::Task;

pub const COLUMNS: usize = 2;
pub const TILE_WIDTH: f32 = 250.0;
pub const TILE_HEIGHT: f32 = 170.0;
pub const TILE_GAP: f32 = 12.0;
pub const GRID_LEFT: f32 = 16.0;
pub const GRID_TOP: f32 = 56.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    pub number: u32,
    pub titles: Vec<String>,
}

pub fn tiles(count: u32, tasks: &[Task]) -> Vec<Tile> {
    (1..=count)
        .map(|number| Tile {
            number,
            titles: tasks
                .iter()
                .filter(|task| task.workspace == number)
                .map(|task| task.title.clone())
                .collect(),
        })
        .collect()
}

pub fn column_of(index: usize) -> usize {
    index % COLUMNS
}

pub fn row_of(index: usize) -> usize {
    index / COLUMNS
}

pub fn origin(index: usize) -> (f32, f32) {
    (
        GRID_LEFT + column_of(index) as f32 * (TILE_WIDTH + TILE_GAP),
        GRID_TOP + row_of(index) as f32 * (TILE_HEIGHT + TILE_GAP),
    )
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OverviewState {
    pub open: bool,
    pub selected: Option<usize>,
}

impl OverviewState {
    pub fn open(&mut self, count: usize, active: u32) {
        self.open = true;
        self.selected = if count == 0 {
            None
        } else {
            Some((active as usize).saturating_sub(1).min(count - 1))
        };
    }

    pub fn close(&mut self) {
        self.open = false;
        self.selected = None;
    }

    pub fn move_left(&mut self) {
        if let Some(index) = self.selected
            && column_of(index) > 0
        {
            self.selected = Some(index - 1);
        }
    }

    pub fn move_right(&mut self, count: usize) {
        if let Some(index) = self.selected
            && column_of(index) + 1 < COLUMNS
        {
            let next = index + 1;
            if next < count {
                self.selected = Some(next);
            }
        }
    }

    pub fn move_up(&mut self) {
        if let Some(index) = self.selected
            && row_of(index) > 0
        {
            self.selected = Some(index - COLUMNS);
        }
    }

    pub fn move_down(&mut self, count: usize) {
        if let Some(index) = self.selected {
            let next = index + COLUMNS;
            if next < count {
                self.selected = Some(next);
            }
        }
    }

    pub fn submit(&self, count: usize) -> Option<usize> {
        if !self.open {
            return None;
        }
        self.selected.filter(|index| *index < count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(id: u64, workspace: u32, title: &str) -> Task {
        Task {
            id,
            app: "app".to_string(),
            title: title.to_string(),
            workspace,
            focused: false,
            minimized: false,
        }
    }

    #[test]
    fn tiles_list_one_entry_per_workspace_with_its_titles() {
        let tasks = vec![
            task(7, 1, "Editor"),
            task(8, 3, "Terminal"),
            task(9, 3, "Notes"),
        ];
        let found = tiles(4, &tasks);
        assert_eq!(found.len(), 4);
        assert_eq!(found[0].number, 1);
        assert_eq!(found[0].titles, vec!["Editor".to_string()]);
        assert_eq!(found[1].number, 2);
        assert!(found[1].titles.is_empty());
        assert_eq!(
            found[2].titles,
            vec!["Terminal".to_string(), "Notes".to_string()]
        );
        assert!(tiles(0, &tasks).is_empty());
    }

    #[test]
    fn the_grid_positions_follow_the_tile_constants() {
        assert_eq!(column_of(0), 0);
        assert_eq!(column_of(1), 1);
        assert_eq!(column_of(2), 0);
        assert_eq!(row_of(2), 1);
        assert_eq!(row_of(3), 1);
        assert_eq!(origin(0), (GRID_LEFT, GRID_TOP));
        assert_eq!(origin(1), (GRID_LEFT + TILE_WIDTH + TILE_GAP, GRID_TOP));
        assert_eq!(origin(2), (GRID_LEFT, GRID_TOP + TILE_HEIGHT + TILE_GAP));
    }

    #[test]
    fn opening_selects_the_active_workspace_tile() {
        let mut state = OverviewState::default();
        state.open(4, 3);
        assert!(state.open);
        assert_eq!(state.selected, Some(2));
        state.open(4, 9);
        assert_eq!(state.selected, Some(3));
        state.open(0, 1);
        assert_eq!(state.selected, None);
    }

    #[test]
    fn closing_clears_the_open_state() {
        let mut state = OverviewState::default();
        state.open(4, 1);
        state.close();
        assert!(!state.open);
        assert_eq!(state.selected, None);
        assert_eq!(state.submit(4), None);
    }

    #[test]
    fn arrows_walk_the_grid_without_leaving_it() {
        let mut state = OverviewState::default();
        state.open(4, 1);
        state.move_left();
        assert_eq!(state.selected, Some(0));
        state.move_right(4);
        assert_eq!(state.selected, Some(1));
        state.move_right(4);
        assert_eq!(state.selected, Some(1));
        state.move_down(4);
        assert_eq!(state.selected, Some(3));
        state.move_down(4);
        assert_eq!(state.selected, Some(3));
        state.move_right(4);
        assert_eq!(state.selected, Some(3));
        state.move_up();
        assert_eq!(state.selected, Some(1));
        state.move_left();
        assert_eq!(state.selected, Some(0));
        state.move_up();
        assert_eq!(state.selected, Some(0));
    }

    #[test]
    fn submit_switches_only_within_the_live_tiles() {
        let mut state = OverviewState::default();
        assert_eq!(state.submit(4), None);
        state.open(4, 2);
        assert_eq!(state.submit(4), Some(1));
        state.close();
        assert_eq!(state.submit(4), None);
        state.open(4, 1);
        state.move_down(4);
        assert_eq!(state.submit(2), None);
        assert_eq!(state.submit(4), Some(2));
        state.move_up();
        state.move_right(4);
        assert_eq!(state.submit(4), Some(1));
    }
}
