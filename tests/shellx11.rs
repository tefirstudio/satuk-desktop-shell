#![forbid(unsafe_code)]

use std::env;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{JoinHandle, spawn as spawn_thread};
use std::time::{Duration, Instant};

use satuk::bindings::Action;
use satuk::config::Config;
use satuk::desktop::Desktop;
use satuk::event::Event;
use satuk::geometry::{Rect, Scale, Size};
use satuk::ipc::{Client, Server, socket_path};
use satuk::output::{Output, OutputId};
use satuk::protocol::{Body, Reply};
use satuk::window::{Kind, WindowId, WindowSpec};
use satukshell::overview::{TILE_HEIGHT, TILE_WIDTH};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{self, AtomEnum, ConnectionExt, GetPropertyReply, MapState};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

const BINARY: &str = env!("CARGO_BIN_EXE_satuk-shell");
const DISPLAY_BASE: u32 = 240;
const WAIT: Duration = Duration::from_secs(15);
const PANEL_TITLE: &str = "satuk-shell-panel";
const LAUNCHER_TITLE: &str = "satuk-shell-launcher";
const QUICK_TITLE: &str = "satuk-shell-quick";
const OVERVIEW_TITLE: &str = "satuk-shell-overview";
const TASKBAR_CONFIG: &str = "version = 1\n\n[[panels]]\nleft = [\"taskbar\"]\nright = []\n";
const OVERVIEW_WIDTH: u32 = 544;
const OVERVIEW_HEIGHT: u32 = 460;
const WIDTH: usize = 1024;
const HEIGHT: usize = 32;
const PRIMARY: [u8; 3] = [0x58, 0x65, 0xf2];
const TEXT: [u8; 3] = [229, 229, 229];
const TITLE_LEFT: i32 = 170;

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Harness {
    xvfb: Child,
    shell: Option<Child>,
}

impl Drop for Harness {
    fn drop(&mut self) {
        if let Some(shell) = self.shell.as_mut() {
            let _ = shell.kill();
            let _ = shell.wait();
        }
        let _ = self.xvfb.kill();
        let _ = self.xvfb.wait();
    }
}

struct Stage {
    xvfb: Child,
    conn: RustConnection,
    display: String,
    lib_dir: PathBuf,
}

enum Feed {
    Open { id: u64, app: String, title: String },
    Close(u64),
    Workspace(u32),
    Stop,
}

struct Room {
    socket: PathBuf,
    root: Option<PathBuf>,
    feed: Sender<Feed>,
    subscribers: Arc<AtomicU32>,
    worker: Option<JoinHandle<()>>,
}

impl Drop for Room {
    fn drop(&mut self) {
        self.stop();
        if let Some(root) = self.root.take() {
            std::fs::remove_dir_all(&root).ok();
        }
    }
}

impl Room {
    fn start() -> Room {
        let dir = env::temp_dir().join(format!(
            "satuk-shell-room-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).expect("room directory");
        let mut room = Room::start_at(dir.join("session").join("satuk.sock"));
        room.root = Some(dir);
        room
    }

    fn start_at(socket: PathBuf) -> Room {
        let (feed, orders) = channel::<Feed>();
        let subscribers = Arc::new(AtomicU32::new(0));
        let seen = subscribers.clone();
        let path = socket.clone();
        let worker = spawn_thread(move || serve(path, orders, seen));
        Room {
            socket,
            root: None,
            feed,
            subscribers,
            worker: Some(worker),
        }
    }

    fn open(&self, id: u64, title: &str) {
        self.open_app(id, "satuk", title);
    }

    fn open_app(&self, id: u64, app: &str, title: &str) {
        self.feed
            .send(Feed::Open {
                id,
                app: app.to_string(),
                title: title.to_string(),
            })
            .expect("room feed");
    }

    fn close(&self, id: u64) {
        self.feed.send(Feed::Close(id)).expect("room feed");
    }

    fn workspace(&self, number: u32) {
        self.feed.send(Feed::Workspace(number)).expect("room feed");
    }

    fn stop(&mut self) {
        let _ = self.feed.send(Feed::Stop);
        if let Some(worker) = self.worker.take() {
            worker.join().expect("room worker must finish");
        }
    }
}

fn serve(path: PathBuf, orders: Receiver<Feed>, seen: Arc<AtomicU32>) {
    let screen = Output::new(
        OutputId(0),
        "DP-1",
        Rect::new(0, 0, 1024, 768),
        Scale::new(1.0),
    );
    let mut desktop = Desktop::new(Config::default(), vec![screen]).0;
    let Ok(mut server) = Server::bind_with(&path, |_name: &str| None) else {
        return;
    };
    let mut effects = Vec::new();
    let mut pending = Vec::new();
    let mut events = Vec::new();
    loop {
        let mut stop = false;
        while let Ok(order) = orders.try_recv() {
            match order {
                Feed::Open { id, app, title } => {
                    pending.push(Event::WindowAdded(WindowSpec {
                        id: WindowId(id),
                        app: app.clone(),
                        instance: app.clone(),
                        title,
                        kind: Kind::Normal,
                        transient: None,
                        min: Size::default(),
                        floating: None,
                        tiled: None,
                        flags: Default::default(),
                    }));
                }
                Feed::Close(id) => pending.push(Event::WindowRemoved(WindowId(id))),
                Feed::Workspace(number) => {
                    pending.push(Event::Action(Action::WorkspaceSelect(number)))
                }
                Feed::Stop => stop = true,
            }
        }
        for event in pending.drain(..) {
            effects.extend(desktop.apply(event));
        }
        events.clear();
        effects.extend(server.poll(&mut desktop, &mut events));
        if !effects.is_empty() {
            server.broadcast(&effects);
            effects.clear();
        }
        seen.store(server.subscriber_count() as u32, Ordering::SeqCst);
        if stop {
            seen.store(0, Ordering::SeqCst);
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn lib_candidates() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(override_dir) = env::var("SATUK_SHELL_X11_LIB_DIR") {
        candidates.push(PathBuf::from(override_dir));
    }
    if let Ok(paths) = env::var("LD_LIBRARY_PATH") {
        candidates.extend(env::split_paths(&paths));
    }
    let arch = env::consts::ARCH;
    for base in ["/usr/lib", "/lib"] {
        candidates.push(PathBuf::from(format!("{base}/{arch}-linux-gnu")));
        candidates.push(PathBuf::from(format!("{base}/{arch}-linux-musl")));
    }
    for base in ["/usr/lib64", "/usr/lib", "/lib64", "/lib", "/usr/local/lib"] {
        candidates.push(PathBuf::from(base.to_string()));
    }
    for revision in ["184", "177"] {
        candidates.push(PathBuf::from(format!(
            "/snap/gnome-46-2404/{revision}/usr/lib/x86_64-linux-gnu"
        )));
    }
    candidates
        .into_iter()
        .find(|dir| dir.join("libxkbcommon-x11.so.0").exists())
}

fn stage() -> Stage {
    let Some(lib_dir) = lib_candidates() else {
        panic!("libxkbcommon-x11.so.0 is required; set SATUK_SHELL_X11_LIB_DIR");
    };
    let offset = 10 * NEXT.fetch_add(1, Ordering::SeqCst);
    for number in DISPLAY_BASE + offset..DISPLAY_BASE + offset + 8 {
        let mut xvfb = Command::new("Xvfb")
            .arg(format!(":{number}"))
            .arg("-screen")
            .arg("0")
            .arg("1024x768x24")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("Xvfb must be installed");
        let display = format!(":{number}");
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut connection = None;
        while Instant::now() < deadline {
            if let Ok((conn, _screen)) = x11rb::connect(Some(display.as_str())) {
                connection = Some(conn);
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let Some(conn) = connection else {
            let _ = xvfb.kill();
            let _ = xvfb.wait();
            continue;
        };
        return Stage {
            xvfb,
            conn,
            display,
            lib_dir,
        };
    }
    panic!("no free display number for Xvfb");
}

fn launch(stage: &Stage, args: &[&str], language: &str, envs: &[(&str, &str)]) -> Child {
    let mut command = Command::new(BINARY);
    for arg in args {
        command.arg(arg);
    }
    command
        .env("DISPLAY", &stage.display)
        .env("LC_ALL", language)
        .env("LANG", language)
        .env("LD_LIBRARY_PATH", &stage.lib_dir);
    for name in [
        "XDG_RUNTIME_DIR",
        "SATUK_SOCKET",
        "SATUK_NAMESPACE",
        "WAYLAND_DISPLAY",
    ] {
        command.env_remove(name);
    }
    for (name, value) in envs {
        command.env(name, value);
    }
    command
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("satuk-shell binary must run")
}

fn start_harness(open_launcher: bool, language: &str) -> (Harness, RustConnection) {
    let mut args: Vec<&str> = Vec::new();
    if open_launcher {
        args.push("--launcher");
    }
    start_args(&args, language)
}

fn start_args(args: &[&str], language: &str) -> (Harness, RustConnection) {
    let stage = stage();
    let shell = launch(&stage, args, language, &[]);
    let conn = stage.conn;
    (
        Harness {
            xvfb: stage.xvfb,
            shell: Some(shell),
        },
        conn,
    )
}

fn start_linked(socket: &Path) -> (Harness, RustConnection) {
    start_configured(socket, &write_config(""), &[])
}

struct ConfigDir {
    root: PathBuf,
}

impl Drop for ConfigDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).ok();
    }
}

fn write_config(text: &str) -> ConfigDir {
    let root = env::temp_dir().join(format!(
        "satuk-shell-config-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(root.join("satuk")).expect("config directory");
    std::fs::write(root.join("satuk").join("shell.toml"), text).expect("config file");
    ConfigDir { root }
}

fn start_configured(socket: &Path, config: &ConfigDir, args: &[&str]) -> (Harness, RustConnection) {
    let stage = stage();
    let socket_text = socket.display().to_string();
    let config_text = config.root.display().to_string();
    let shell = launch(
        &stage,
        args,
        "C",
        &[
            ("SATUK_SOCKET", &socket_text),
            ("XDG_CONFIG_HOME", &config_text),
        ],
    );
    let conn = stage.conn;
    (
        Harness {
            xvfb: stage.xvfb,
            shell: Some(shell),
        },
        conn,
    )
}

fn root_window(conn: &RustConnection) -> u32 {
    conn.setup().roots[0].root
}

fn tree_windows(conn: &RustConnection) -> Vec<u32> {
    let root = root_window(conn);
    match conn.query_tree(root) {
        Ok(cookie) => match cookie.reply() {
            Ok(reply) => reply.children,
            Err(_) => Vec::new(),
        },
        Err(_) => Vec::new(),
    }
}

fn property(
    conn: &RustConnection,
    window: u32,
    name: &str,
    type_: AtomEnum,
) -> Option<GetPropertyReply> {
    let atom = conn
        .intern_atom(false, name.as_bytes())
        .ok()?
        .reply()
        .ok()?
        .atom;
    conn.get_property(false, window, atom, type_, 0, u32::MAX)
        .ok()?
        .reply()
        .ok()
}

fn wm_name(conn: &RustConnection, window: u32) -> Option<String> {
    if let (Some(property_atom), Some(type_atom)) =
        (intern(conn, "_NET_WM_NAME"), intern(conn, "UTF8_STRING"))
        && let Ok(reply) = conn.get_property(false, window, property_atom, type_atom, 0, u32::MAX)
        && let Ok(text) = String::from_utf8(reply.reply().ok()?.value)
        && !text.is_empty()
    {
        return Some(text);
    }
    let reply = property(conn, window, "WM_NAME", AtomEnum::STRING)?;
    String::from_utf8(reply.value)
        .ok()
        .filter(|text| !text.is_empty())
}

fn intern(conn: &RustConnection, name: &str) -> Option<u32> {
    conn.intern_atom(false, name.as_bytes())
        .ok()?
        .reply()
        .ok()
        .map(|reply| reply.atom)
}

fn window_with_name(conn: &RustConnection, title: &str) -> Option<u32> {
    tree_windows(conn)
        .into_iter()
        .find(|window| wm_name(conn, *window).as_deref() == Some(title))
}

fn wait_for_window(conn: &RustConnection, title: &str) -> Option<u32> {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if let Some(window) = window_with_name(conn, title) {
            return Some(window);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    None
}

fn wait_mapped(conn: &RustConnection, title: &str) -> u32 {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(window) = window_with_name(conn, title)
            && conn
                .get_window_attributes(window)
                .ok()
                .and_then(|cookie| cookie.reply().ok())
                .is_some_and(|found| found.map_state == MapState::VIEWABLE)
        {
            return window;
        }
        if Instant::now() >= deadline {
            panic!("{title} never mapped");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn wait_gone(conn: &RustConnection, title: &str) -> bool {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if window_with_name(conn, title).is_none() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

fn atoms_of(conn: &RustConnection, window: u32, name: &str) -> Vec<String> {
    let Some(reply) = property(conn, window, name, AtomEnum::ATOM) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for chunk in reply.value.chunks(4) {
        if chunk.len() == 4 {
            let atom = u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            if let Ok(cookie) = conn.get_atom_name(atom)
                && let Ok(reply) = cookie.reply()
            {
                let name = String::from_utf8_lossy(&reply.name)
                    .trim_end_matches('\0')
                    .to_string();
                names.push(name);
            }
        }
    }
    names
}

fn cardinal(conn: &RustConnection, window: u32, name: &str) -> Vec<u32> {
    let Some(reply) = property(conn, window, name, AtomEnum::CARDINAL) else {
        return Vec::new();
    };
    reply
        .value
        .chunks(4)
        .filter(|chunk| chunk.len() == 4)
        .map(|chunk| u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

fn geometry(conn: &RustConnection, window: u32) -> Option<(i32, i32, u32, u32)> {
    let reply = conn.get_geometry(window).ok()?.reply().ok()?;
    Some((
        reply.x as i32,
        reply.y as i32,
        reply.width as u32,
        reply.height as u32,
    ))
}

fn fake(conn: &RustConnection, type_: u8, detail: u8, x: i16, y: i16) {
    let root = root_window(conn);
    conn.xtest_fake_input(type_, detail, 0, root, x, y, 0)
        .expect("XTEST fake input");
    let _ = conn.flush();
}

fn click(conn: &RustConnection, x: i16, y: i16) {
    fake(conn, xproto::MOTION_NOTIFY_EVENT, 0, x, y);
    std::thread::sleep(Duration::from_millis(120));
    fake(conn, xproto::BUTTON_PRESS_EVENT, 1, x, y);
    std::thread::sleep(Duration::from_millis(80));
    fake(conn, xproto::BUTTON_RELEASE_EVENT, 1, x, y);
    std::thread::sleep(Duration::from_millis(250));
}

fn keycode_for(conn: &RustConnection, keysym: u32) -> Option<u8> {
    let min = conn.setup().min_keycode;
    let count = conn.setup().max_keycode - min + 1;
    let reply = conn.get_keyboard_mapping(min, count).ok()?.reply().ok()?;
    let per = reply.keysyms_per_keycode as usize;
    for (index, chunk) in reply.keysyms.chunks(per).enumerate() {
        if chunk.contains(&keysym) {
            return Some(min + index as u8);
        }
    }
    None
}

fn focus_window(conn: &RustConnection, window: u32) {
    conn.set_input_focus(xproto::InputFocus::PARENT, window, 0u32)
        .expect("set input focus");
    let _ = conn.flush();
    std::thread::sleep(Duration::from_millis(150));
}

fn press_key(conn: &RustConnection, keysym: u32) -> bool {
    let Some(keycode) = keycode_for(conn, keysym) else {
        return false;
    };
    fake(conn, xproto::KEY_PRESS_EVENT, keycode, 0, 0);
    std::thread::sleep(Duration::from_millis(80));
    fake(conn, xproto::KEY_RELEASE_EVENT, keycode, 0, 0);
    std::thread::sleep(Duration::from_millis(250));
    true
}

fn shutdown_shell(harness: &mut Harness) {
    if let Some(mut shell) = harness.shell.take() {
        let _ = shell.kill();
        let _ = shell.wait();
    }
}

fn frame(conn: &RustConnection, window: u32) -> Option<Vec<[u8; 3]>> {
    let image = conn
        .get_image(
            xproto::ImageFormat::Z_PIXMAP,
            window,
            0,
            0,
            WIDTH as u16,
            HEIGHT as u16,
            0xffffffff,
        )
        .ok()?
        .reply()
        .ok()?;
    let mut pixels = Vec::with_capacity(WIDTH * HEIGHT);
    for chunk in image.data.as_chunks::<4>().0 {
        pixels.push([chunk[2], chunk[1], chunk[0]]);
    }
    Some(pixels)
}

fn near(found: [u8; 3], wanted: [u8; 3]) -> bool {
    found[0].abs_diff(wanted[0]) <= 12
        && found[1].abs_diff(wanted[1]) <= 12
        && found[2].abs_diff(wanted[2]) <= 12
}

fn accent_span(conn: &RustConnection, window: u32) -> Option<(f32, i32)> {
    let pixels = frame(conn, window)?;
    let mut per_column = [0usize; WIDTH];
    for (index, pixel) in pixels.iter().enumerate() {
        if near(*pixel, PRIMARY) {
            per_column[index % WIDTH] += 1;
        }
    }
    let mut right: i32 = 0;
    let mut found = false;
    for x in (40..300).rev() {
        if per_column[x] >= 15 {
            right = x as i32;
            found = true;
            break;
        }
    }
    if !found {
        return None;
    }
    let mut left = right;
    while left > 40 && per_column[(left - 1) as usize] >= 8 {
        left -= 1;
    }
    let span = right - left + 1;
    if !(6..=60).contains(&span) {
        return None;
    }
    Some(((left + right) as f32 / 2.0, right))
}

fn title_marks(conn: &RustConnection, window: u32, from: i32) -> Option<(usize, i32, i32)> {
    let pixels = frame(conn, window)?;
    let mut count = 0;
    let mut left = i32::MAX;
    let mut right = i32::MIN;
    for (index, pixel) in pixels.iter().enumerate() {
        let x = (index % WIDTH) as i32;
        if x < from || x > 700 {
            continue;
        }
        if near(*pixel, TEXT) {
            count += 1;
            left = left.min(x);
            right = right.max(x);
        }
    }
    if count < 8 {
        return None;
    }
    Some((count, left, right))
}

fn wait_dock(conn: &RustConnection, window: u32) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        let window_type = atoms_of(conn, window, "_NET_WM_WINDOW_TYPE");
        let strut = cardinal(conn, window, "_NET_WM_STRUT_PARTIAL");
        if window_type
            .iter()
            .any(|name| name == "_NET_WM_WINDOW_TYPE_DOCK")
            && strut.len() == 12
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("the panel never became a configured dock window");
}

fn wait_accent(conn: &RustConnection, window: u32, what: &str) -> (f32, i32) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if let Some(found) = accent_span(conn, window) {
            return found;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("{what} never rendered");
}

fn wait_accent_away(conn: &RustConnection, window: u32, from: f32, what: &str) -> f32 {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if let Some((found, _)) = accent_span(conn, window)
            && (found - from).abs() > 6.0
        {
            return found;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("{what} never moved the indicator away from {from}");
}

fn wait_title(conn: &RustConnection, window: u32, from: i32, what: &str) -> (usize, i32, i32) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if let Some(found) = title_marks(conn, window, from) {
            return found;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("{what} never rendered");
}

fn wait_title_gone(conn: &RustConnection, window: u32, from: i32, what: &str) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if title_marks(conn, window, from).is_none() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("{what} never fell back to the unavailable state");
}

fn wait_subscribers(room: &Room, wanted: u32) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if room.subscribers.load(Ordering::SeqCst) == wanted {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("the shell never reached {wanted} session subscribers");
}

fn visible_workspace(socket: &Path) -> u32 {
    let mut client = Client::connect(socket).expect("the query client connects");
    match client.request(satuk::protocol::Command::Workspaces) {
        Ok(Reply::Ok {
            body: Body::Workspaces(list),
            ..
        }) => list
            .into_iter()
            .find(|found| found.visible)
            .map(|found| found.number)
            .unwrap_or(0),
        found => panic!("unexpected workspaces reply: {found:?}"),
    }
}

fn wait_active(room: &Room, number: u32) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if visible_workspace(&room.socket) == number {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("the server never showed workspace {number}");
}

fn windows_with_focus(socket: &Path) -> Vec<(u64, bool)> {
    let mut client = Client::connect(socket).expect("the query client connects");
    match client.request(satuk::protocol::Command::Windows) {
        Ok(Reply::Ok {
            body: Body::Windows(list),
            ..
        }) => list
            .into_iter()
            .map(|found| (found.id, found.focused))
            .collect(),
        found => panic!("unexpected windows reply: {found:?}"),
    }
}

fn wait_windows_with_focus(socket: &Path, wanted: &[(u64, bool)]) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if windows_with_focus(socket).as_slice() == wanted {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("the server never reached the window list {wanted:?}");
}

fn focused_window(socket: &Path) -> Option<u64> {
    let mut client = Client::connect(socket).expect("the query client connects");
    match client.request(satuk::protocol::Command::Focus) {
        Ok(Reply::Ok {
            body: Body::Focus(focus),
            ..
        }) => focus,
        found => panic!("unexpected focus reply: {found:?}"),
    }
}

fn wait_focused(socket: &Path, wanted: Option<u64>) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if focused_window(socket) == wanted {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("the server never focused window {wanted:?}");
}

fn wait_window_ids(socket: &Path, wanted: &[u64]) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        let ids: Vec<u64> = windows_with_focus(socket)
            .into_iter()
            .map(|found| found.0)
            .collect();
        if ids.as_slice() == wanted {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("the server never reached the window ids {wanted:?}");
}

fn primary_spans(conn: &RustConnection, window: u32, limit: usize) -> Vec<(i32, i32)> {
    let Some(pixels) = frame(conn, window) else {
        return Vec::new();
    };
    let mut per_column = [0usize; WIDTH];
    for (index, pixel) in pixels.iter().enumerate() {
        if near(*pixel, PRIMARY) {
            per_column[index % WIDTH] += 1;
        }
    }
    let mut spans = Vec::new();
    let mut start: Option<usize> = None;
    for (x, count) in per_column.iter().enumerate().take(limit) {
        let hit = *count >= 15;
        match (start, hit) {
            (None, true) => start = Some(x),
            (Some(found), false) => {
                spans.push((found as i32, x as i32 - 1));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(found) = start {
        spans.push((found as i32, limit as i32 - 1));
    }
    spans
}

fn wait_task_accent(conn: &RustConnection, window: u32, span: (i32, i32), what: &str) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if primary_spans(conn, window, 460)
            .iter()
            .any(|found| found.0 >= span.0 && found.1 <= span.1)
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("{what} never rendered");
}

fn accent_in_region(
    conn: &RustConnection,
    window: u32,
    width: u32,
    height: u32,
    index: usize,
) -> bool {
    let Some(image) = conn
        .get_image(
            xproto::ImageFormat::Z_PIXMAP,
            window,
            0,
            0,
            width as u16,
            height as u16,
            0xffffffff,
        )
        .ok()
        .and_then(|cookie| cookie.reply().ok())
    else {
        return false;
    };
    let (ox, oy) = satukshell::overview::origin(index);
    let stride = width as usize * 4;
    let left = ox as usize;
    let top = oy as usize;
    let right = left + TILE_WIDTH as usize;
    let bottom = top + TILE_HEIGHT as usize;
    for y in (top..bottom.min(height as usize)).step_by(6) {
        for x in (left..right.min(width as usize)).step_by(6) {
            let offset = y * stride + x * 4;
            if offset + 4 > image.data.len() {
                continue;
            }
            let chunk = &image.data[offset..offset + 4];
            if near([chunk[2], chunk[1], chunk[0]], PRIMARY) {
                return true;
            }
        }
    }
    false
}

fn wait_tile_accent(
    conn: &RustConnection,
    window: u32,
    width: u32,
    height: u32,
    index: usize,
    what: &str,
) {
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        if accent_in_region(conn, window, width, height, index) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("{what} never rendered");
}

fn tile_center(conn: &RustConnection, window: u32, index: usize) -> (i16, i16) {
    let (x, y, _, _) = geometry(conn, window).expect("overview geometry");
    let (ox, oy) = satukshell::overview::origin(index);
    (
        (x + ox as i32 + TILE_WIDTH as i32 / 2) as i16,
        (y + oy as i32 + TILE_HEIGHT as i32 / 2) as i16,
    )
}

#[test]
fn panel_is_a_dock_window_with_struts() {
    let (mut harness, conn) = start_harness(false, "C");
    let panel = wait_mapped(&conn, PANEL_TITLE);
    assert_eq!(wm_name(&conn, panel).as_deref(), Some(PANEL_TITLE));
    wait_dock(&conn, panel);
    let window_type = atoms_of(&conn, panel, "_NET_WM_WINDOW_TYPE");
    assert!(
        window_type
            .iter()
            .any(|name| name == "_NET_WM_WINDOW_TYPE_DOCK"),
        "window type must be dock, got {window_type:?}"
    );
    let state = atoms_of(&conn, panel, "_NET_WM_STATE");
    assert!(state.iter().any(|name| name == "_NET_WM_STATE_STICKY"));
    assert!(state.iter().any(|name| name == "_NET_WM_STATE_ABOVE"));
    let partial = cardinal(&conn, panel, "_NET_WM_STRUT_PARTIAL");
    assert_eq!(partial, vec![0, 0, 32, 0, 0, 0, 0, 0, 0, 1023, 0, 0]);
    let strut = cardinal(&conn, panel, "_NET_WM_STRUT");
    assert_eq!(strut, vec![0, 0, 32, 0]);
    let (x, y, width, height) = geometry(&conn, panel).expect("geometry");
    assert_eq!((x, y), (0, 0));
    assert_eq!((width, height), (1024, 32));
    let class = property(&conn, panel, "WM_CLASS", AtomEnum::STRING).expect("WM_CLASS");
    let text = String::from_utf8_lossy(&class.value).to_string();
    assert!(text.contains("satuk-shell"));
    shutdown_shell(&mut harness);
}

#[test]
fn launcher_button_opens_and_escape_closes() {
    let (mut harness, conn) = start_harness(false, "C");
    wait_mapped(&conn, PANEL_TITLE);
    click(&conn, 30, 16);
    let launcher = wait_for_window(&conn, LAUNCHER_TITLE)
        .expect("launcher window must open from the panel button");
    let (_lx, ly, lw, lh) = geometry(&conn, launcher).expect("launcher geometry");
    assert_eq!((lw, lh), (440, 560));
    assert!(ly >= 32);
    fake(&conn, xproto::MOTION_NOTIFY_EVENT, 0, 220, 300);
    focus_window(&conn, launcher);
    assert!(press_key(&conn, 0xff1b), "Xvfb keymap lacks Escape");
    assert!(
        wait_gone(&conn, LAUNCHER_TITLE),
        "escape must close the launcher"
    );
    shutdown_shell(&mut harness);
}

#[test]
fn quick_settings_button_opens_toggles_window() {
    let (mut harness, conn) = start_harness(false, "C");
    wait_mapped(&conn, PANEL_TITLE);
    click(&conn, 995, 16);
    let quick = wait_for_window(&conn, QUICK_TITLE)
        .expect("quick settings window must open from its button");
    let (qx, qy, qw, qh) = geometry(&conn, quick).expect("quick geometry");
    assert_eq!((qw, qh), (320, 300));
    assert!(qy >= 32);
    assert!(qx + qw as i32 <= 1024);
    fake(&conn, xproto::MOTION_NOTIFY_EVENT, 0, 160, 150);
    focus_window(&conn, quick);
    assert!(press_key(&conn, 0xff1b), "Xvfb keymap lacks Escape");
    assert!(
        wait_gone(&conn, QUICK_TITLE),
        "escape must close the quick settings window"
    );
    shutdown_shell(&mut harness);
}

#[test]
fn launcher_flag_opens_the_launcher_at_boot() {
    let (mut harness, conn) = start_harness(true, "C");
    wait_for_window(&conn, PANEL_TITLE).expect("panel window");
    wait_for_window(&conn, LAUNCHER_TITLE).expect("--launcher must open the launcher window");
    shutdown_shell(&mut harness);
}

#[test]
fn super_key_toggles_the_launcher() {
    let (mut harness, conn) = start_harness(false, "C");
    let panel = wait_mapped(&conn, PANEL_TITLE);
    click(&conn, 512, 16);
    focus_window(&conn, panel);
    assert!(press_key(&conn, 0xffeb), "Xvfb keymap lacks Super_L");
    wait_for_window(&conn, LAUNCHER_TITLE).expect("super key must open the launcher");
    focus_window(&conn, panel);
    press_key(&conn, 0xffeb);
    assert!(
        wait_gone(&conn, LAUNCHER_TITLE),
        "super key must close the launcher"
    );
    shutdown_shell(&mut harness);
}

#[test]
fn turkish_session_renders_colored_panel() {
    let (mut harness, conn) = start_harness(false, "tr_TR.UTF-8");
    let panel = wait_mapped(&conn, PANEL_TITLE);
    let deadline = Instant::now() + WAIT;
    let mut colors = std::collections::HashSet::new();
    while Instant::now() < deadline {
        colors.clear();
        if let Some(pixels) = frame(&conn, panel) {
            for pixel in pixels {
                colors.insert(pixel);
            }
        }
        if colors.len() > 4 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        colors.len() > 4,
        "panel must render modules, found {} colors",
        colors.len()
    );
    shutdown_shell(&mut harness);
}

#[test]
fn the_panel_follows_the_session_server() {
    let room = Room::start();
    let (mut harness, conn) = start_linked(&room.socket);
    let panel = wait_mapped(&conn, PANEL_TITLE);
    wait_subscribers(&room, 1);

    let (first, _) = wait_accent(&conn, panel, "the workspace indicator");
    assert!(
        (60.0..260.0).contains(&first),
        "the active indicator must sit in the left group: {first}"
    );

    room.open(7, "Editor");
    let (_, left, right) = wait_title(&conn, panel, TITLE_LEFT, "the focused title");
    let short = right - left;

    room.open(9, "Terminal beta gamma delta epsilon");
    let deadline = Instant::now() + WAIT;
    let long = loop {
        if let Some((_, left, right)) = title_marks(&conn, panel, TITLE_LEFT) {
            let found = right - left;
            if found > short + 80 {
                break found;
            }
        }
        assert!(
            Instant::now() < deadline,
            "the title never grew past {short}"
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(
        long > short,
        "the newly focused window must widen the title"
    );

    room.workspace(3);
    wait_active(&room, 3);
    let third = wait_accent_away(&conn, panel, first, "the server switch to workspace 3");
    assert!(
        third > first,
        "the indicator must move right: {first} -> {third}"
    );

    let pitch = (third - first) / 2.0;
    let target = first + pitch;
    click(&conn, target.round() as i16, 16);
    wait_active(&room, 2);
    let second = wait_accent_away(&conn, panel, third, "the workspace click");
    assert!(
        (second - target).abs() <= 5.0,
        "the indicator must sit on the clicked workspace: {second} vs {target}"
    );
    assert_eq!(visible_workspace(&room.socket), 2);
    shutdown_shell(&mut harness);
}

#[test]
fn the_shell_survives_the_server_going_away() {
    let mut room = Room::start();
    let (mut harness, conn) = start_linked(&room.socket);
    let panel = wait_mapped(&conn, PANEL_TITLE);
    wait_subscribers(&room, 1);

    let (first, _) = wait_accent(&conn, panel, "the workspace indicator");
    room.workspace(2);
    wait_active(&room, 2);
    let second = wait_accent_away(&conn, panel, first, "the server switch to workspace 2");
    let pitch = second - first;
    room.workspace(1);
    wait_active(&room, 1);
    wait_accent_away(&conn, panel, second, "the return to workspace 1");

    room.open(5, "Editor");
    wait_title(&conn, panel, TITLE_LEFT, "the focused title");

    room.stop();
    wait_title_gone(&conn, panel, TITLE_LEFT, "the focused title");
    assert!(
        window_with_name(&conn, PANEL_TITLE).is_some(),
        "the panel must stay mapped after the server dies"
    );
    assert!(
        !room.socket.exists(),
        "the socket must be gone with the server"
    );
    assert_eq!(room.subscribers.load(Ordering::SeqCst), 0);

    let target = first + 2.0 * pitch;
    click(&conn, target.round() as i16, 16);
    let deadline = Instant::now() + WAIT;
    let local = loop {
        if let Some((found, _)) = accent_span(&conn, panel) {
            assert!(
                (found - target).abs() <= 5.0,
                "the offline click must update the local indicator: {found} vs {target}"
            );
            break found;
        }
        assert!(
            Instant::now() < deadline,
            "the indicator disappeared while offline"
        );
        std::thread::sleep(Duration::from_millis(100));
    };

    std::thread::sleep(Duration::from_millis(11500));
    assert!(
        window_with_name(&conn, PANEL_TITLE).is_some(),
        "the panel must survive the whole retry window"
    );

    let fresh = Room::start_at(room.socket.clone());
    focus_window(&conn, panel);
    wait_subscribers(&fresh, 1);

    fresh.workspace(4);
    wait_active(&fresh, 4);
    wait_accent_away(&conn, panel, local, "the recovery switch to workspace 4");
    shutdown_shell(&mut harness);
    drop(fresh);
}

#[test]
fn the_socket_path_comes_from_the_runtime_directory() {
    let dir = env::temp_dir().join(format!(
        "satuk-shell-runtime-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).expect("runtime directory");
    let stage = stage();
    let runtime = dir.display().to_string();
    let display = stage.display.clone();
    let derived = socket_path(move |name| match name {
        "XDG_RUNTIME_DIR" => Some(runtime.clone()),
        "DISPLAY" => Some(display.clone()),
        _ => None,
    })
    .expect("the derived socket path");
    let room = Room::start_at(derived);
    let shell = launch(
        &stage,
        &[],
        "C",
        &[("XDG_RUNTIME_DIR", &dir.display().to_string())],
    );
    let mut harness = Harness {
        xvfb: stage.xvfb,
        shell: Some(shell),
    };
    let panel = wait_for_window(&stage.conn, PANEL_TITLE).expect("panel window must appear");
    wait_subscribers(&room, 1);
    let (first, _) = wait_accent(&stage.conn, panel, "the workspace indicator");
    assert!((60.0..220.0).contains(&first));
    shutdown_shell(&mut harness);
    drop(room);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_taskbar_lists_windows_and_focuses_the_clicked_one() {
    let room = Room::start();
    let config = write_config(TASKBAR_CONFIG);
    let (mut harness, conn) = start_configured(&room.socket, &config, &[]);
    let panel = wait_mapped(&conn, PANEL_TITLE);
    wait_subscribers(&room, 1);

    room.open_app(7, "editor", "Editor");
    room.open_app(9, "term", "Terminal beta");
    wait_windows_with_focus(&room.socket, &[(7, false), (9, true)]);
    wait_task_accent(&conn, panel, (144, 288), "the focused Terminal entry");

    click(&conn, 70, 16);
    wait_focused(&room.socket, Some(7));
    wait_task_accent(&conn, panel, (0, 140), "the clicked Editor entry");

    focus_window(&conn, panel);
    assert!(press_key(&conn, 0xff53), "Xvfb keymap lacks Right");
    assert!(press_key(&conn, 0xff53), "Xvfb keymap lacks Right");
    assert!(press_key(&conn, 0xff0d), "Xvfb keymap lacks Return");
    wait_focused(&room.socket, Some(9));
    wait_task_accent(
        &conn,
        panel,
        (144, 288),
        "the keyboard activated Terminal entry",
    );

    room.close(9);
    wait_window_ids(&room.socket, &[7]);
    click(&conn, 214, 16);
    click(&conn, 70, 16);
    wait_focused(&room.socket, Some(7));
    wait_task_accent(&conn, panel, (0, 140), "the remaining Editor entry");
    shutdown_shell(&mut harness);
}

#[test]
fn the_overview_opens_from_the_panel_and_switches_workspaces() {
    let room = Room::start();
    let config = write_config(TASKBAR_CONFIG);
    let (mut harness, conn) = start_configured(&room.socket, &config, &[]);
    wait_mapped(&conn, PANEL_TITLE);
    wait_subscribers(&room, 1);

    click(&conn, 992, 16);
    let overview = wait_for_window(&conn, OVERVIEW_TITLE)
        .expect("overview window must open from the panel button");
    let (ox, oy, ow, oh) = geometry(&conn, overview).expect("overview geometry");
    assert_eq!((ow, oh), (OVERVIEW_WIDTH, OVERVIEW_HEIGHT));
    assert!(ox >= 0 && oy >= 32, "the overview must open on the screen");
    wait_tile_accent(&conn, overview, ow, oh, 0, "the active workspace tile");
    assert!(
        !accent_in_region(&conn, overview, ow, oh, 1),
        "the inactive tile must stay plain"
    );

    let (tx, ty) = tile_center(&conn, overview, 1);
    click(&conn, tx, ty);
    wait_active(&room, 2);
    wait_tile_accent(&conn, overview, ow, oh, 1, "the switched active tile");

    focus_window(&conn, overview);
    assert!(press_key(&conn, 0xff54), "Xvfb keymap lacks Down");
    assert!(press_key(&conn, 0xff0d), "Xvfb keymap lacks Return");
    wait_active(&room, 4);

    assert!(press_key(&conn, 0xff1b), "Xvfb keymap lacks Escape");
    assert!(
        wait_gone(&conn, OVERVIEW_TITLE),
        "escape must close the overview"
    );
    shutdown_shell(&mut harness);
}

#[test]
fn the_overview_flag_opens_the_overview_at_boot() {
    let (mut harness, conn) = start_args(&["--overview"], "C");
    wait_for_window(&conn, PANEL_TITLE).expect("panel window");
    wait_for_window(&conn, OVERVIEW_TITLE).expect("--overview must open the overview window");
    shutdown_shell(&mut harness);
}
