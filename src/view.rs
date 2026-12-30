#![forbid(unsafe_code)]

use iced::widget::{
    button, column, container, row, scrollable, text, text_input, toggler, tooltip,
};
use iced::{Alignment, Element, Length, alignment};

use crate::locale::Texts;
use crate::modules::{self, Group};
use crate::overview::{COLUMNS, TILE_GAP, TILE_HEIGHT, TILE_WIDTH};
use crate::panel::{Message, PANEL_HEIGHT};
use crate::state::{PanelState, ShellState};
use crate::taskbar::{TASK_GAP, TASK_WIDTH};
use crate::timefmt::{clock_text, date_text};
use satuk::config::Module;

pub type View<'a> = Element<'a, Message, iced::Theme, iced::Renderer>;

pub fn panel_view<'a>(state: &'a ShellState, panel: &'a PanelState) -> View<'a> {
    let left = group_row(state, panel, Group::Left, alignment::Horizontal::Left);
    let center = group_row(state, panel, Group::Center, alignment::Horizontal::Center);
    let right = group_row(state, panel, Group::Right, alignment::Horizontal::Right);
    let bar = row(vec![left, center, right])
        .width(Length::Fill)
        .height(Length::Fixed(PANEL_HEIGHT as f32))
        .align_y(Alignment::Center);
    container(bar)
        .width(Length::Fill)
        .height(Length::Fixed(panel.height as f32))
        .style(|theme| container::Style {
            background: Some(iced::Background::Color(theme.palette().background)),
            ..container::Style::default()
        })
        .into()
}

fn group_row<'a>(
    state: &'a ShellState,
    panel: &'a PanelState,
    group: Group,
    alignment: alignment::Horizontal,
) -> View<'a> {
    let modules = match group {
        Group::Left => &panel.left,
        Group::Center => &panel.center,
        Group::Right => &panel.right,
    };
    let mut items: Vec<View<'_>> = modules
        .iter()
        .filter_map(|module| module_view(state, *module))
        .collect();
    if group == Group::Right {
        items.push(quick_button(state));
        if modules::has_taskbar(state) {
            items.push(overview_button(state));
        }
    }
    container(row(items).spacing(4).align_y(Alignment::Center))
        .width(Length::Fill)
        .height(Length::Fixed(PANEL_HEIGHT as f32))
        .align_x(alignment)
        .align_y(alignment::Vertical::Center)
        .into()
}

fn module_view<'a>(state: &'a ShellState, module: Module) -> Option<View<'a>> {
    match module {
        Module::Launcher => Some(launcher_button(state)),
        Module::Workspaces => Some(workspace_row(state)),
        Module::WindowTitle => Some(window_title_view(state)),
        Module::Taskbar => Some(taskbar_view(state)),
        Module::Network => Some(unavailable_module(state, "shell.panel.network.short")),
        Module::Volume => Some(unavailable_module(state, "shell.panel.volume.short")),
        Module::Battery => Some(unavailable_module(state, "shell.panel.battery.short")),
        Module::Clock => Some(clock_view(state)),
        _ => None,
    }
}

fn launcher_button<'a>(state: &'a ShellState) -> View<'a> {
    let label = state.texts.text("shell.panel.launcher");
    button(
        container(text(label).size(12))
            .height(Length::Fixed(PANEL_HEIGHT as f32))
            .align_y(alignment::Vertical::Center),
    )
    .padding(4)
    .on_press(Message::LauncherPressed)
    .into()
}

fn workspace_row<'a>(state: &'a ShellState) -> View<'a> {
    let hint = state.texts.text("shell.panel.workspaces");
    let mut buttons: Vec<View<'_>> = Vec::new();
    for number in 1..=state.workspace_count {
        let active = number == state.active_workspace;
        let label = text(format!("{number}")).size(12);
        buttons.push(
            button(
                container(label)
                    .height(Length::Fixed(PANEL_HEIGHT as f32))
                    .align_y(alignment::Vertical::Center),
            )
            .padding(4)
            .style(
                move |theme: &iced::Theme, _status| iced::widget::button::Style {
                    background: active.then(|| iced::Background::Color(theme.palette().primary)),
                    ..iced::widget::button::Style::default()
                },
            )
            .on_press(Message::WorkspaceSelected(number))
            .into(),
        );
    }
    tooltip(
        container(row(buttons).spacing(2))
            .height(Length::Fixed(PANEL_HEIGHT as f32))
            .align_y(alignment::Vertical::Center),
        text(hint).size(12),
        tooltip::Position::Bottom,
    )
    .into()
}

fn window_title_view<'a>(state: &'a ShellState) -> View<'a> {
    let fallback = if state.link_online {
        "shell.panel.window.unavailable"
    } else {
        "shell.panel.window.offline"
    };
    let label = match &state.window_title {
        Some(title) => text(title.clone()).size(12),
        None => text(state.texts.text(fallback))
            .size(12)
            .style(|theme: &iced::Theme| iced::widget::text::Style {
                color: Some(theme.extended_palette().secondary.weak.color),
            }),
    };
    container(label)
        .width(Length::Fill)
        .height(Length::Fixed(PANEL_HEIGHT as f32))
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Center)
        .into()
}

fn unavailable_module<'a>(state: &'a ShellState, short_key: &'a str) -> View<'a> {
    let short = state.texts.text(short_key);
    let unavailable = state.texts.text(unavailable_key(short_key));
    let label = text(short)
        .size(12)
        .style(|theme: &iced::Theme| iced::widget::text::Style {
            color: Some(theme.extended_palette().secondary.weak.color),
        });
    tooltip(
        container(label)
            .height(Length::Fixed(PANEL_HEIGHT as f32))
            .align_y(alignment::Vertical::Center),
        text(unavailable).size(12),
        tooltip::Position::Bottom,
    )
    .into()
}

fn quick_button<'a>(state: &'a ShellState) -> View<'a> {
    let short = state.texts.text("shell.panel.quick.short");
    let label = state.texts.text("shell.panel.quick");
    tooltip(
        button(
            container(text(short).size(12))
                .height(Length::Fixed(PANEL_HEIGHT as f32))
                .align_y(alignment::Vertical::Center),
        )
        .padding(4)
        .on_press(Message::QuickPressed),
        text(label).size(12),
        tooltip::Position::Bottom,
    )
    .into()
}

fn unavailable_key(short_key: &str) -> &'static str {
    match short_key {
        "shell.panel.volume.short" => "shell.panel.volume",
        "shell.panel.battery.short" => "shell.panel.battery",
        _ => "shell.panel.network",
    }
}

fn clock_view<'a>(state: &'a ShellState) -> View<'a> {
    let clock = clock_text(state.clock_epoch, state.language, state.clock_style);
    let full = format!(
        "{} {} {}",
        state.texts.text("shell.panel.clock"),
        clock,
        date_text(state.clock_epoch, state.language)
    );
    tooltip(
        container(text(clock).size(12))
            .height(Length::Fixed(PANEL_HEIGHT as f32))
            .align_y(alignment::Vertical::Center),
        text(full).size(12),
        tooltip::Position::Bottom,
    )
    .into()
}

pub fn launcher_view<'a>(state: &'a ShellState) -> View<'a> {
    let texts = state.texts.clone();
    let query = state.launcher.query.clone();
    let results = state.launcher.results.clone();
    let selected = state.launcher.selected;
    let entries = state.entries.clone();

    let mut results_column: Vec<View<'_>> = Vec::new();
    if results.is_empty() {
        results_column.push(
            container(text(texts.text("shell.launcher.empty")).size(13))
                .width(Length::Fill)
                .padding(8)
                .into(),
        );
    }
    for (position, entry_index) in results.iter().enumerate().take(12) {
        let Some(entry) = entries.get(*entry_index) else {
            continue;
        };
        let label = entry.localized_display();
        let is_selected = position == selected;
        let row_text =
            text(label)
                .size(13)
                .style(move |theme: &iced::Theme| iced::widget::text::Style {
                    color: if is_selected {
                        Some(theme.palette().primary)
                    } else {
                        Some(theme.palette().text)
                    },
                });
        results_column.push(
            button(
                container(row_text)
                    .width(Length::Fill)
                    .align_x(alignment::Horizontal::Left)
                    .padding(8),
            )
            .width(Length::Fill)
            .padding(0)
            .on_press(Message::LauncherResultSelected(*entry_index))
            .into(),
        );
    }

    let hint =
        match &state.last_launch_error {
            Some(error) => text(error.clone()).size(12).style(|theme: &iced::Theme| {
                iced::widget::text::Style {
                    color: Some(theme.palette().danger),
                }
            }),
            None => text(texts.text("shell.launcher.hint")).size(12),
        };

    let input = text_input(
        texts.text("shell.launcher.placeholder").as_str(),
        query.as_str(),
    )
    .on_input(Message::LauncherQuery)
    .on_submit(Message::LauncherSubmit)
    .size(14)
    .padding(8)
    .width(Length::Fill);

    let content = column(vec![
        container(text(texts.text("shell.launcher.title")).size(14))
            .align_x(alignment::Horizontal::Left)
            .padding(8)
            .into(),
        container(input)
            .width(Length::Fill)
            .align_x(alignment::Horizontal::Left)
            .padding(8)
            .into(),
        scrollable(column(results_column))
            .width(Length::Fill)
            .height(Length::FillPortion(1))
            .into(),
        container(hint)
            .align_x(alignment::Horizontal::Left)
            .padding(8)
            .into(),
    ])
    .spacing(4);

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|theme| container::Style {
            background: Some(iced::Background::Color(theme.palette().background)),
            ..container::Style::default()
        })
        .into()
}

pub fn quick_view<'a>(state: &'a ShellState) -> View<'a> {
    let texts = state.texts.clone();
    let mut items: Vec<View<'_>> = Vec::new();
    items.push(
        container(text(texts.text("shell.quick.title")).size(14))
            .align_x(alignment::Horizontal::Left)
            .padding(8)
            .into(),
    );
    items.push(
        container(text(texts.text("shell.quick.unavailable")).size(12))
            .align_x(alignment::Horizontal::Left)
            .padding(8)
            .into(),
    );
    for toggle in &state.quick.toggles {
        let id = toggle.id;
        items.push(
            container(
                toggler(toggle.enabled)
                    .label(texts.text(toggle.label_key))
                    .on_toggle(move |_| Message::QuickToggled(id)),
            )
            .width(Length::Fill)
            .align_x(alignment::Horizontal::Left)
            .padding([4, 8])
            .into(),
        );
    }
    container(column(items).spacing(4))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|theme| container::Style {
            background: Some(iced::Background::Color(theme.palette().background)),
            ..container::Style::default()
        })
        .into()
}

fn taskbar_view<'a>(state: &'a ShellState) -> View<'a> {
    if !state.link_online {
        let label = text(state.texts.text("shell.panel.taskbar.offline"))
            .size(12)
            .style(|theme: &iced::Theme| iced::widget::text::Style {
                color: Some(theme.extended_palette().secondary.weak.color),
            });
        return tooltip(
            container(label)
                .height(Length::Fixed(PANEL_HEIGHT as f32))
                .align_y(alignment::Vertical::Center),
            text(state.texts.text("shell.panel.taskbar")).size(12),
            tooltip::Position::Bottom,
        )
        .into();
    }
    let active = state.active_workspace;
    let found = state.taskbar.groups();
    let items: Vec<View<'_>> = found
        .iter()
        .enumerate()
        .map(|(index, group)| task_button(index, group, active))
        .collect();
    container(row(items).spacing(TASK_GAP))
        .height(Length::Fixed(PANEL_HEIGHT as f32))
        .align_y(alignment::Vertical::Center)
        .into()
}

fn task_button<'a>(index: usize, group: &crate::taskbar::Group, active: u32) -> View<'a> {
    let focused = group.focused();
    let dim = group
        .tasks
        .iter()
        .find(|task| task.focused)
        .or_else(|| group.tasks.first())
        .map(|task| task.minimized)
        .unwrap_or(false);
    let label = text(group.title().to_string())
        .size(12)
        .style(move |theme: &iced::Theme| iced::widget::text::Style {
            color: Some(if dim {
                theme.extended_palette().secondary.weak.color
            } else {
                theme.palette().text
            }),
        });
    let mut line: Vec<View<'_>> = vec![container(label).into()];
    if let Some(badge) = group.badge(active) {
        line.push(container(text(badge).size(11)).into());
    }
    button(
        container(row(line).spacing(4))
            .width(Length::Fill)
            .height(Length::Fixed(24.0))
            .align_y(alignment::Vertical::Center),
    )
    .width(Length::Fixed(TASK_WIDTH))
    .height(Length::Fixed(PANEL_HEIGHT as f32))
    .padding(4)
    .style(
        move |theme: &iced::Theme, _status| iced::widget::button::Style {
            background: focused.then(|| iced::Background::Color(theme.palette().primary)),
            ..iced::widget::button::Style::default()
        },
    )
    .on_press(Message::TaskClick(index))
    .into()
}

fn overview_button<'a>(state: &'a ShellState) -> View<'a> {
    let short = state.texts.text("shell.panel.overview.short");
    let label = state.texts.text("shell.panel.overview");
    tooltip(
        button(
            container(text(short).size(12))
                .width(Length::Fill)
                .height(Length::Fixed(24.0))
                .align_y(alignment::Vertical::Center),
        )
        .width(Length::Fixed(64.0))
        .height(Length::Fixed(PANEL_HEIGHT as f32))
        .padding(4)
        .on_press(Message::OverviewPressed),
        text(label).size(12),
        tooltip::Position::Bottom,
    )
    .into()
}

pub fn overview_view<'a>(state: &'a ShellState) -> View<'a> {
    let texts = state.texts.clone();
    let tiles = modules::overview_tiles(state);
    let active = state.active_workspace;
    let selected = state.overview.selected;
    let mut lines: Vec<View<'_>> = Vec::new();
    for line in 0..tiles.len().div_ceil(COLUMNS) {
        let mut cells: Vec<View<'_>> = Vec::new();
        for spot in 0..COLUMNS {
            let index = line * COLUMNS + spot;
            match tiles.get(index) {
                Some(tile) => cells.push(overview_tile(&texts, tile, index, selected, active)),
                None => cells.push(
                    container(text(""))
                        .width(Length::Fixed(TILE_WIDTH))
                        .height(Length::Fixed(TILE_HEIGHT))
                        .into(),
                ),
            }
        }
        lines.push(row(cells).spacing(TILE_GAP).into());
    }
    let content = column(vec![
        container(text(texts.text("shell.overview.title")).size(14))
            .width(Length::Fill)
            .height(Length::Fixed(28.0))
            .align_y(alignment::Vertical::Center)
            .into(),
        scrollable(column(lines).spacing(TILE_GAP))
            .width(Length::Fill)
            .into(),
        container(text(texts.text("shell.overview.hint")).size(12))
            .height(Length::Fixed(24.0))
            .align_y(alignment::Vertical::Center)
            .into(),
    ])
    .spacing(TILE_GAP)
    .padding(16);

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|theme| container::Style {
            background: Some(iced::Background::Color(theme.palette().background)),
            ..container::Style::default()
        })
        .into()
}

fn overview_tile<'a>(
    texts: &Texts,
    tile: &crate::overview::Tile,
    index: usize,
    selected: Option<usize>,
    active: u32,
) -> View<'a> {
    let active_tile = tile.number == active;
    let is_selected = selected == Some(index);
    let mut lines: Vec<View<'_>> = vec![container(text(tile.number.to_string()).size(18)).into()];
    if tile.titles.is_empty() {
        lines.push(container(text(texts.text("shell.overview.empty")).size(12)).into());
    }
    for title in tile.titles.iter().take(4) {
        lines.push(container(text(title.clone()).size(12)).into());
    }
    button(
        container(column(lines).spacing(4).padding(8))
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fixed(TILE_WIDTH))
    .height(Length::Fixed(TILE_HEIGHT))
    .style(
        move |theme: &iced::Theme, _status| iced::widget::button::Style {
            background: active_tile.then(|| iced::Background::Color(theme.palette().primary)),
            border: if is_selected {
                iced::border::Border {
                    color: theme.palette().text,
                    width: 2.0,
                    radius: iced::border::Radius::from(2.0),
                }
            } else {
                iced::border::Border::default()
            },
            ..iced::widget::button::Style::default()
        },
    )
    .on_press(Message::OverviewTileSelected(index))
    .into()
}

pub fn empty_view() -> View<'static> {
    container(text("")).into()
}
