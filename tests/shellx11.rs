#![forbid(unsafe_code)]

use std::env;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{self, AtomEnum, ConnectionExt, GetPropertyReply};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

const BINARY: &str = env!("CARGO_BIN_EXE_satuk-shell");
const DISPLAY_BASE: u32 = 240;
const WAIT: Duration = Duration::from_secs(15);
const PANEL_TITLE: &str = "satuk-shell-panel";
const LAUNCHER_TITLE: &str = "satuk-shell-launcher";
const QUICK_TITLE: &str = "satuk-shell-quick";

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

fn lib_candidates() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(override_dir) = env::var("SATUK_SHELL_X11_LIB_DIR") {
        candidates.push(PathBuf::from(override_dir));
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

fn start_harness(open_launcher: bool, language: &str) -> (Harness, RustConnection) {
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
        let mut command = Command::new(BINARY);
        if open_launcher {
            command.arg("--launcher");
        }
        command
            .env("DISPLAY", &display)
            .env("LC_ALL", language)
            .env("LANG", language)
            .env("LD_LIBRARY_PATH", &lib_dir)
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        let shell = command.spawn().expect("satuk-shell binary must run");
        let harness = Harness {
            xvfb,
            shell: Some(shell),
        };
        return (harness, conn);
    }
    panic!("no free display number for Xvfb");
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

#[test]
fn panel_is_a_dock_window_with_struts() {
    let (mut harness, conn) = start_harness(false, "C");
    let panel = wait_for_window(&conn, PANEL_TITLE).expect("panel window must appear");
    assert_eq!(wm_name(&conn, panel).as_deref(), Some(PANEL_TITLE));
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
    wait_for_window(&conn, PANEL_TITLE).expect("panel window");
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
    wait_for_window(&conn, PANEL_TITLE).expect("panel window");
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
    wait_for_window(&conn, PANEL_TITLE).expect("panel window");
    let panel = wait_for_window(&conn, PANEL_TITLE).expect("panel window");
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
    let panel = wait_for_window(&conn, PANEL_TITLE).expect("panel window");
    let image = conn
        .get_image(
            xproto::ImageFormat::Z_PIXMAP,
            panel,
            0,
            0,
            1024,
            32,
            0xffffffff,
        )
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .expect("panel pixels must be readable");
    let mut colors = std::collections::HashSet::new();
    for chunk in image.data.chunks(4) {
        if chunk.len() == 4 {
            colors.insert([chunk[0], chunk[1], chunk[2]]);
        }
    }
    assert!(
        colors.len() > 4,
        "panel must render modules, found {} colors",
        colors.len()
    );
    shutdown_shell(&mut harness);
}
