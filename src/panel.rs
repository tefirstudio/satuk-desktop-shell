#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use iced::event::{self, Status};
use iced::futures::channel::mpsc;
use iced::keyboard::{Key, key};
use iced::window::{self, Mode, Position};
use iced::{Point, Subscription, Task, Theme, daemon};
use satuk::protocol::WindowOp;

use crate::dock::{self, DockReport, LAUNCHER_TITLE, OVERVIEW_TITLE, PANEL_TITLE, QUICK_TITLE};
use crate::entries as entry_tools;
use crate::launcher::valid_launch_id;
use crate::link::{self, LinkCommand, LinkEvent};
use crate::locale::Texts;
use crate::modules;
use crate::state::{self, ShellState};
use crate::timefmt;
use crate::view::{self, View};

pub const PANEL_HEIGHT: u32 = 32;
pub const LAUNCHER_WIDTH: u32 = 440;
pub const LAUNCHER_HEIGHT: u32 = 560;
pub const QUICK_WIDTH: u32 = 320;
pub const QUICK_HEIGHT: u32 = 300;
pub const OVERVIEW_WIDTH: u32 = 544;
pub const OVERVIEW_HEIGHT: u32 = 460;

#[derive(Clone, Debug)]
pub struct Shell {
    pub state: ShellState,
    pub screen: (u32, u32),
    pub panel_window: Option<window::Id>,
    pub launcher_window: Option<window::Id>,
    pub quick_window: Option<window::Id>,
    pub overview_window: Option<window::Id>,
    pub dock_report: Option<DockReport>,
    pub dock_error: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct BootContext {
    pub screen: (u32, u32),
    pub open_launcher: bool,
    pub open_overview: bool,
}

#[derive(Clone, Debug)]
pub enum Message {
    PanelOpened(window::Id),
    LauncherOpened(window::Id),
    QuickOpened(window::Id),
    OverviewOpened(window::Id),
    DockConfigured(Result<DockReport, String>),
    ClockTicked(i64),
    LauncherPressed,
    QuickPressed,
    OverviewPressed,
    WorkspaceSelected(u32),
    TaskClick(usize),
    TaskEnter,
    OverviewTileSelected(usize),
    OverviewSubmit,
    OverviewEscape,
    LauncherQuery(String),
    LauncherResultSelected(usize),
    LauncherSubmit,
    LauncherEscape,
    LauncherMoveUp,
    LauncherMoveDown,
    QuickToggled(&'static str),
    KeyPressed {
        key: Key,
        window: window::Id,
        captured: bool,
    },
    LaunchFinished(Result<String, String>),
    Link(LinkEvent),
    LinkRetry,
}

pub fn build_shell(context: BootContext) -> Shell {
    let texts = Texts::system();
    let get_env = |name: &str| std::env::var(name).ok();
    let home = get_env("HOME").map(PathBuf::from);
    let config_path = state::config_path(get_env, home.clone());
    let config_text = config_path.and_then(|path| std::fs::read_to_string(path).ok());
    let (config, _diagnostics) = state::config_from_text(config_text.as_deref());
    let path_list = entry_tools::path_dirs(|name| std::env::var(name).ok());
    let exists = move |candidate: &str| -> bool {
        if candidate.contains('/') {
            Path::new(candidate).exists()
        } else {
            path_list
                .iter()
                .any(|dir| Path::new(&format!("{dir}/{candidate}")).exists())
        }
    };
    let entries = state::collect_entries(&texts, get_env, home, exists);
    let now = now_epoch();
    let shell_state = ShellState::build(&config, texts, entries, now);
    Shell {
        state: shell_state,
        screen: context.screen,
        panel_window: None,
        launcher_window: None,
        quick_window: None,
        overview_window: None,
        dock_report: None,
        dock_error: None,
    }
}

pub fn boot(context: BootContext) -> (Shell, Task<Message>) {
    let mut shell = build_shell(context);
    let (width, _) = context.screen;
    let (id, open_task) = window::open(window::Settings {
        size: iced::Size::new(width as f32, PANEL_HEIGHT as f32),
        position: Position::Specific(Point::new(0.0, 0.0)),
        resizable: false,
        decorations: false,
        visible: false,
        exit_on_close_request: false,
        ..window::Settings::default()
    });
    shell.panel_window = Some(id);
    let mut tasks = vec![open_task.map(move |_| Message::PanelOpened(id))];
    if context.open_launcher {
        tasks.push(open_launcher(&mut shell));
    }
    if context.open_overview {
        tasks.push(open_overview(&mut shell));
    }
    (shell, Task::batch(tasks))
}

fn open_launcher(shell: &mut Shell) -> Task<Message> {
    if shell.launcher_window.is_some() {
        return Task::none();
    }
    let language = shell.state.language;
    let entries = shell.state.entries.clone();
    shell.state.launcher.open(&entries, language);
    shell.state.last_launch_error = None;
    let panel_height = shell
        .state
        .top_panels()
        .first()
        .map(|panel| panel.height)
        .unwrap_or(PANEL_HEIGHT) as f32;
    let (id, open_task) = window::open(window::Settings {
        size: iced::Size::new(LAUNCHER_WIDTH as f32, LAUNCHER_HEIGHT as f32),
        position: Position::Specific(Point::new(0.0, panel_height)),
        resizable: false,
        decorations: false,
        exit_on_close_request: false,
        ..window::Settings::default()
    });
    shell.launcher_window = Some(id);
    open_task.map(move |_| Message::LauncherOpened(id))
}

fn close_launcher(shell: &mut Shell) -> Task<Message> {
    modules::launcher_close(&mut shell.state);
    match shell.launcher_window.take() {
        Some(id) => window::close::<Message>(id).discard(),
        None => Task::none(),
    }
}

fn open_quick(shell: &mut Shell) -> Task<Message> {
    if shell.quick_window.is_some() {
        return Task::none();
    }
    let x = shell.screen.0.saturating_sub(QUICK_WIDTH) as f32;
    let panel_height = shell
        .state
        .top_panels()
        .first()
        .map(|panel| panel.height)
        .unwrap_or(PANEL_HEIGHT) as f32;
    let (id, open_task) = window::open(window::Settings {
        size: iced::Size::new(QUICK_WIDTH as f32, QUICK_HEIGHT as f32),
        position: Position::Specific(Point::new(x, panel_height)),
        resizable: false,
        decorations: false,
        exit_on_close_request: false,
        ..window::Settings::default()
    });
    shell.quick_window = Some(id);
    open_task.map(move |_| Message::QuickOpened(id))
}

fn close_quick(shell: &mut Shell) -> Task<Message> {
    match shell.quick_window.take() {
        Some(id) => window::close::<Message>(id).discard(),
        None => Task::none(),
    }
}

fn open_overview(shell: &mut Shell) -> Task<Message> {
    if shell.overview_window.is_some() {
        return Task::none();
    }
    modules::overview_open(&mut shell.state);
    let x = shell.screen.0.saturating_sub(OVERVIEW_WIDTH) as f32 / 2.0;
    let y = shell.screen.1.saturating_sub(OVERVIEW_HEIGHT) as f32 / 2.0;
    let (id, open_task) = window::open(window::Settings {
        size: iced::Size::new(OVERVIEW_WIDTH as f32, OVERVIEW_HEIGHT as f32),
        position: Position::Specific(Point::new(x, y)),
        resizable: false,
        decorations: false,
        exit_on_close_request: false,
        ..window::Settings::default()
    });
    shell.overview_window = Some(id);
    open_task.map(move |_| Message::OverviewOpened(id))
}

fn close_overview(shell: &mut Shell) -> Task<Message> {
    modules::overview_close(&mut shell.state);
    match shell.overview_window.take() {
        Some(id) => window::close::<Message>(id).discard(),
        None => Task::none(),
    }
}

fn switch_workspace(shell: &mut Shell, number: u32) -> Task<Message> {
    modules::select_workspace_from_click(&mut shell.state, number);
    link::dispatch(LinkCommand::Execute(modules::workspace_action(number)));
    Task::none()
}

fn focus_task(target: Option<u64>) -> Task<Message> {
    if let Some(id) = target {
        link::dispatch(LinkCommand::Window {
            id,
            op: WindowOp::Focus,
        });
    }
    Task::none()
}

pub fn update(shell: &mut Shell, message: Message) -> Task<Message> {
    match message {
        Message::PanelOpened(id) => {
            if shell.panel_window != Some(id) {
                return Task::none();
            }
            let width = shell.screen.0;
            let job = dock::configure_panel_by_title(
                PANEL_TITLE,
                width,
                PANEL_HEIGHT,
                std::process::id(),
            );
            Task::perform(async move { job }, Message::DockConfigured)
        }
        Message::DockConfigured(result) => {
            match result {
                Ok(report) => {
                    shell.dock_report = Some(report);
                    shell.dock_error = None;
                }
                Err(error) => {
                    shell.dock_error = Some(error);
                }
            }
            match shell.panel_window {
                Some(id) => window::set_mode::<Message>(id, Mode::Windowed).discard(),
                None => Task::none(),
            }
        }
        Message::LauncherOpened(_id) => Task::none(),
        Message::QuickOpened(_id) => Task::none(),
        Message::OverviewOpened(_id) => Task::none(),
        Message::ClockTicked(epoch) => {
            modules::update_clock(&mut shell.state, epoch);
            Task::none()
        }
        Message::LauncherPressed => {
            if shell.launcher_window.is_some() {
                close_launcher(shell)
            } else {
                open_launcher(shell)
            }
        }
        Message::QuickPressed => {
            if shell.quick_window.is_some() {
                close_quick(shell)
            } else {
                open_quick(shell)
            }
        }
        Message::OverviewPressed => {
            if shell.overview_window.is_some() {
                close_overview(shell)
            } else {
                open_overview(shell)
            }
        }
        Message::WorkspaceSelected(number) => switch_workspace(shell, number),
        Message::TaskClick(index) => focus_task(modules::taskbar_target(&shell.state, index)),
        Message::TaskEnter => focus_task(modules::taskbar_selected_target(&shell.state)),
        Message::OverviewTileSelected(index) => {
            match modules::overview_select(&mut shell.state, index) {
                Some(number) => switch_workspace(shell, number),
                None => Task::none(),
            }
        }
        Message::OverviewSubmit => match modules::overview_submit(&shell.state) {
            Some(number) => switch_workspace(shell, number),
            None => Task::none(),
        },
        Message::OverviewEscape => close_overview(shell),
        Message::LauncherQuery(query) => {
            let language = shell.state.language;
            let entries = shell.state.entries.clone();
            shell.state.launcher.set_query(&query, &entries, language);
            Task::none()
        }
        Message::LauncherResultSelected(entry_index) => {
            if let Some(position) = shell
                .state
                .launcher
                .results
                .iter()
                .position(|index| *index == entry_index)
            {
                shell.state.launcher.selected = position;
            }
            Task::none()
        }
        Message::LauncherMoveUp => {
            shell.state.launcher.move_up();
            Task::none()
        }
        Message::LauncherMoveDown => {
            shell.state.launcher.move_down();
            Task::none()
        }
        Message::LauncherEscape => close_launcher(shell),
        Message::LauncherSubmit => {
            let entries = shell.state.entries.clone();
            let picked = shell
                .state
                .launcher
                .selected_entry(&entries)
                .map(|entry| entry.id.clone());
            match picked {
                Some(id) if valid_launch_id(&id) => {
                    let close = close_launcher(shell);
                    let launch = Task::perform(launch_entry(id), Message::LaunchFinished);
                    Task::batch([close, launch])
                }
                Some(id) => {
                    shell.state.last_launch_error = Some(
                        shell
                            .state
                            .texts
                            .format("shell.launch.failed", &[("id", id.as_str())]),
                    );
                    Task::none()
                }
                None => {
                    shell.state.last_launch_error =
                        Some(shell.state.texts.text("shell.launch.unavailable"));
                    Task::none()
                }
            }
        }
        Message::LaunchFinished(result) => {
            match result {
                Ok(_) => shell.state.last_launch_error = None,
                Err(detail) => {
                    shell.state.last_launch_error = Some(
                        shell
                            .state
                            .texts
                            .format("shell.launch.failed", &[("id", detail.as_str())]),
                    );
                }
            }
            Task::none()
        }
        Message::QuickToggled(id) => {
            modules::quick_settings_toggle(&mut shell.state, id);
            Task::none()
        }
        Message::Link(event) => match event {
            LinkEvent::Online => {
                modules::link_online(&mut shell.state, true);
                Task::none()
            }
            LinkEvent::Closed => {
                modules::link_online(&mut shell.state, false);
                Task::none()
            }
            LinkEvent::Windows(list) => {
                modules::apply_windows(&mut shell.state, &list);
                Task::none()
            }
            LinkEvent::Workspaces(list) => {
                modules::apply_workspaces(&mut shell.state, &list);
                Task::none()
            }
            LinkEvent::Focus(_) => Task::none(),
        },
        Message::LinkRetry => {
            link::dispatch(LinkCommand::Retry);
            Task::none()
        }
        Message::KeyPressed {
            key,
            window: source,
            captured,
        } => handle_key(shell, key, source, captured),
    }
}

fn handle_key(shell: &mut Shell, key: Key, source: window::Id, captured: bool) -> Task<Message> {
    if let Key::Named(key::Named::Super) = &key
        && !captured
    {
        if shell.launcher_window.is_some() {
            return close_launcher(shell);
        }
        return open_launcher(shell);
    }
    if shell.launcher_window == Some(source)
        && let Key::Named(named) = &key
    {
        return match named {
            key::Named::ArrowUp if !captured => {
                shell.state.launcher.move_up();
                Task::none()
            }
            key::Named::ArrowDown if !captured => {
                shell.state.launcher.move_down();
                Task::none()
            }
            key::Named::Enter if !captured => update(shell, Message::LauncherSubmit),
            key::Named::Escape => close_launcher(shell),
            _ => Task::none(),
        };
    }
    if shell.quick_window == Some(source)
        && let Key::Named(key::Named::Escape) = &key
    {
        return close_quick(shell);
    }
    if shell.overview_window == Some(source)
        && let Key::Named(named) = &key
    {
        return match named {
            key::Named::ArrowLeft if !captured => {
                modules::overview_move_left(&mut shell.state);
                Task::none()
            }
            key::Named::ArrowRight if !captured => {
                modules::overview_move_right(&mut shell.state);
                Task::none()
            }
            key::Named::ArrowUp if !captured => {
                modules::overview_move_up(&mut shell.state);
                Task::none()
            }
            key::Named::ArrowDown if !captured => {
                modules::overview_move_down(&mut shell.state);
                Task::none()
            }
            key::Named::Enter if !captured => update(shell, Message::OverviewSubmit),
            key::Named::Escape => close_overview(shell),
            _ => Task::none(),
        };
    }
    if shell.panel_window == Some(source)
        && modules::has_taskbar(&shell.state)
        && let Key::Named(named) = &key
    {
        return match named {
            key::Named::ArrowLeft if !captured => {
                modules::taskbar_move_left(&mut shell.state);
                Task::none()
            }
            key::Named::ArrowRight if !captured => {
                modules::taskbar_move_right(&mut shell.state);
                Task::none()
            }
            key::Named::Enter if !captured => update(shell, Message::TaskEnter),
            key::Named::Escape => {
                modules::taskbar_clear(&mut shell.state);
                Task::none()
            }
            _ => Task::none(),
        };
    }
    Task::none()
}

async fn launch_entry(id: String) -> Result<String, String> {
    let output = std::process::Command::new("gtk-launch").arg(&id).output();
    match output {
        Ok(output) if output.status.success() => Ok(id),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            Err(format!("{id}: {stderr}"))
        }
        Err(error) => Err(format!("{id}: {error}")),
    }
}

pub fn view(shell: &Shell, id: window::Id) -> View<'_> {
    if shell.panel_window == Some(id) {
        match shell.state.top_panels().first() {
            Some(panel) => view::panel_view(&shell.state, panel),
            None => view::empty_view(),
        }
    } else if shell.launcher_window == Some(id) {
        view::launcher_view(&shell.state)
    } else if shell.quick_window == Some(id) {
        view::quick_view(&shell.state)
    } else if shell.overview_window == Some(id) {
        view::overview_view(&shell.state)
    } else {
        view::empty_view()
    }
}

pub fn title(shell: &Shell, id: window::Id) -> String {
    if shell.panel_window == Some(id) {
        PANEL_TITLE.to_string()
    } else if shell.launcher_window == Some(id) {
        LAUNCHER_TITLE.to_string()
    } else if shell.quick_window == Some(id) {
        QUICK_TITLE.to_string()
    } else if shell.overview_window == Some(id) {
        OVERVIEW_TITLE.to_string()
    } else {
        PANEL_TITLE.to_string()
    }
}

pub fn theme(_shell: &Shell, _id: window::Id) -> Theme {
    Theme::Dark
}

pub fn subscription(_shell: &Shell) -> Subscription<Message> {
    Subscription::batch([minute_tick(), key_events(), session_link()])
}

fn session_link() -> Subscription<Message> {
    Subscription::run(link::spawn).map(Message::Link)
}

fn minute_tick() -> Subscription<Message> {
    Subscription::run(minute_stream).map(Message::ClockTicked)
}

fn minute_stream() -> mpsc::UnboundedReceiver<i64> {
    let (sender, receiver) = mpsc::unbounded::<i64>();
    std::thread::spawn(move || {
        let mut next = timefmt::next_minute(now_epoch());
        loop {
            let now = sleep_until_epoch(next);
            if sender.unbounded_send(now).is_err() {
                break;
            }
            next = timefmt::next_minute(now);
        }
    });
    receiver
}

fn key_events() -> Subscription<Message> {
    event::listen_with(|event, status, window| match event {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, .. }) => {
            let captured = matches!(status, Status::Captured);
            Some(Message::KeyPressed {
                key,
                window,
                captured,
            })
        }
        iced::Event::Window(iced::window::Event::Focused) => Some(Message::LinkRetry),
        _ => None,
    })
}

pub fn now_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn sleep_until_epoch(target: i64) -> i64 {
    loop {
        let now = now_epoch();
        if now >= target {
            return now;
        }
        std::thread::sleep(std::time::Duration::from_secs((target - now) as u64));
    }
}

pub fn run(open_launcher: bool, open_overview: bool, socket: Option<&str>) -> i32 {
    let screen = match dock::screen_geometry() {
        Ok(screen) => screen,
        Err(error) => {
            eprintln!("satuk-shell: {error}");
            return 1;
        }
    };
    link::prepare(link::resolve(socket));
    let context = BootContext {
        screen,
        open_launcher,
        open_overview,
    };
    let result = daemon(move || boot(context), update, view)
        .title(title)
        .theme(theme)
        .subscription(subscription)
        .run();
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("satuk-shell: {error}");
            1
        }
    }
}
