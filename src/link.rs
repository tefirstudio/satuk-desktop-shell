#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;

use iced::futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use satuk::bindings::Action;
use satuk::ipc::{Client, socket_path};
use satuk::protocol::{Body, Command, Notice, Reply, WindowInfo, WindowOp, WorkspaceInfo};
use satuk::window::WindowId;

pub const RETRY_WAIT: Duration = Duration::from_secs(2);
pub const MAX_TRIES: u32 = 6;

static LINK: OnceLock<Sender<Signal>> = OnceLock::new();
static SOCKET: OnceLock<PathBuf> = OnceLock::new();

pub enum LinkCommand {
    Execute(Action),
    Window { id: u64, op: WindowOp },
    Resync,
    Retry,
    Shutdown,
}

#[derive(Clone, Debug)]
pub enum LinkEvent {
    Online,
    Closed,
    Windows(Vec<WindowInfo>),
    Workspaces(Vec<WorkspaceInfo>),
    Focus(Option<u64>),
}

enum Signal {
    User(LinkCommand),
    Failed,
    Gone,
}

struct Session {
    commands: Sender<LinkCommand>,
}

pub fn resolve(explicit: Option<&str>) -> Option<PathBuf> {
    resolve_with(explicit, |name| std::env::var(name).ok())
}

fn resolve_with(explicit: Option<&str>, get: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(value) = explicit.filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(value));
    }
    if let Some(value) = get("SATUK_SOCKET").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(value));
    }
    socket_path(get)
}

pub fn dispatch(command: LinkCommand) {
    if let Some(link) = LINK.get() {
        let _ = link.send(Signal::User(command));
    }
}

pub fn prepare(socket: Option<PathBuf>) {
    if let Some(socket) = socket {
        let _ = SOCKET.set(socket);
    }
}

pub fn spawn() -> UnboundedReceiver<LinkEvent> {
    let (events, receiver) = unbounded::<LinkEvent>();
    let Some(socket) = SOCKET.get().cloned() else {
        return receiver;
    };
    let (signals, incoming) = channel::<Signal>();
    let _ = LINK.set(signals.clone());
    thread::spawn(move || supervise(socket, signals, incoming, events));
    receiver
}

fn supervise(
    socket: PathBuf,
    signals: Sender<Signal>,
    incoming: Receiver<Signal>,
    events: UnboundedSender<LinkEvent>,
) {
    loop {
        let mut session = None;
        let mut tries = 0;
        while session.is_none() {
            tries += 1;
            session = Session::start(&socket, &signals, &events);
            if session.is_some() {
                break;
            }
            let _ = events.unbounded_send(LinkEvent::Closed);
            if tries >= MAX_TRIES {
                break;
            }
            match incoming.recv_timeout(RETRY_WAIT) {
                Ok(Signal::User(LinkCommand::Retry)) => tries = 0,
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        let Some(active) = session else {
            if !stay_ready(&incoming) {
                return;
            }
            continue;
        };
        let _ = active.commands.send(LinkCommand::Resync);
        if !run_session(&active, &incoming, &events) {
            return;
        }
    }
}

fn stay_ready(incoming: &Receiver<Signal>) -> bool {
    loop {
        match incoming.recv() {
            Ok(Signal::User(LinkCommand::Retry)) => return true,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
}

fn run_session(
    session: &Session,
    incoming: &Receiver<Signal>,
    events: &UnboundedSender<LinkEvent>,
) -> bool {
    while let Ok(signal) = incoming.recv() {
        match signal {
            Signal::User(command) => {
                let _ = session.commands.send(command);
            }
            Signal::Failed | Signal::Gone => {
                let _ = events.unbounded_send(LinkEvent::Closed);
                let _ = session.commands.send(LinkCommand::Shutdown);
                return true;
            }
        }
    }
    false
}

impl Session {
    fn start(
        socket: &Path,
        signals: &Sender<Signal>,
        events: &UnboundedSender<LinkEvent>,
    ) -> Option<Session> {
        let queries = Client::connect(socket).ok()?;
        let notices = Client::connect(socket).ok()?;
        let (commands, queue) = channel::<LinkCommand>();
        let query_signals = signals.clone();
        let query_events = events.clone();
        let notice_signals = signals.clone();
        let notice_events = events.clone();
        let notice_commands = commands.clone();
        thread::spawn(move || serve_queries(queries, queue, query_signals, query_events));
        thread::spawn(move || {
            serve_notices(notices, notice_commands, notice_signals, notice_events)
        });
        Some(Session { commands })
    }
}

fn serve_queries(
    mut client: Client,
    queue: Receiver<LinkCommand>,
    signals: Sender<Signal>,
    events: UnboundedSender<LinkEvent>,
) {
    while let Ok(command) = queue.recv() {
        let mut batch = vec![command];
        while let Ok(next) = queue.try_recv() {
            batch.push(next);
        }
        let mut pending = false;
        let mut alive = true;
        for item in batch {
            match item {
                LinkCommand::Shutdown => {
                    alive = false;
                    break;
                }
                LinkCommand::Retry => pending = true,
                LinkCommand::Resync => pending = true,
                LinkCommand::Execute(action) => {
                    pending = true;
                    if client.request(Command::Execute { action }).is_err() {
                        let _ = signals.send(Signal::Failed);
                        return;
                    }
                }
                LinkCommand::Window { id, op } => {
                    pending = true;
                    if client
                        .request(Command::Window {
                            window: WindowId(id),
                            op,
                        })
                        .is_err()
                    {
                        let _ = signals.send(Signal::Failed);
                        return;
                    }
                }
            }
        }
        if !alive {
            return;
        }
        if pending && resync(&mut client, &events).is_err() {
            let _ = signals.send(Signal::Failed);
            return;
        }
    }
    let _ = signals.send(Signal::Gone);
}

fn resync(client: &mut Client, events: &UnboundedSender<LinkEvent>) -> Result<(), ()> {
    for command in [Command::Windows, Command::Workspaces, Command::Focus] {
        match client.request(command) {
            Ok(Reply::Ok { body, .. }) => match body {
                Body::Windows(list) => {
                    let _ = events.unbounded_send(LinkEvent::Windows(list));
                }
                Body::Workspaces(list) => {
                    let _ = events.unbounded_send(LinkEvent::Workspaces(list));
                }
                Body::Focus(focus) => {
                    let _ = events.unbounded_send(LinkEvent::Focus(focus));
                }
                _ => {}
            },
            Ok(_) => {}
            Err(_) => return Err(()),
        }
    }
    Ok(())
}

fn serve_notices(
    mut client: Client,
    commands: Sender<LinkCommand>,
    signals: Sender<Signal>,
    events: UnboundedSender<LinkEvent>,
) {
    if client.subscribe().is_err() {
        let _ = signals.send(Signal::Failed);
        return;
    }
    let _ = events.unbounded_send(LinkEvent::Online);
    loop {
        match client.next_notice() {
            Ok(Some(Notice::Effects(_))) => {
                let _ = commands.send(LinkCommand::Resync);
            }
            Ok(Some(Notice::Closed)) | Ok(None) | Err(_) => {
                let _ = signals.send(Signal::Failed);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::resolve_with;

    fn values<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        let table: std::collections::BTreeMap<String, String> = pairs
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        move |name: &str| table.get(name).cloned()
    }

    #[test]
    fn explicit_socket_wins_over_environment() {
        let get = values(&[
            ("SATUK_SOCKET", "/run/other.sock"),
            ("XDG_RUNTIME_DIR", "/run/user/1000"),
            ("DISPLAY", ":10"),
        ]);
        assert_eq!(
            resolve_with(Some("/chosen/session.sock"), &get),
            Some(PathBuf::from("/chosen/session.sock"))
        );
    }

    #[test]
    fn the_environment_variable_outranks_the_derivation() {
        let get = values(&[
            ("SATUK_SOCKET", "/run/session.sock"),
            ("XDG_RUNTIME_DIR", "/run/user/1000"),
            ("DISPLAY", ":10"),
        ]);
        assert_eq!(
            resolve_with(None, &get),
            Some(PathBuf::from("/run/session.sock"))
        );
    }

    #[test]
    fn the_derivation_falls_back_to_the_display() {
        let get = values(&[("XDG_RUNTIME_DIR", "/run/user/1000"), ("DISPLAY", ":10")]);
        assert_eq!(
            resolve_with(None, &get),
            Some(PathBuf::from("/run/user/1000/satuk-desktop/x11--10.sock"))
        );
    }

    #[test]
    fn empty_values_are_ignored() {
        let get = values(&[("SATUK_SOCKET", ""), ("XDG_RUNTIME_DIR", "")]);
        assert_eq!(resolve_with(None, &get), None);
        assert_eq!(resolve_with(Some(""), &get), None);
        let get = values(&[]);
        assert_eq!(resolve_with(Some(""), &get), None);
    }
}
