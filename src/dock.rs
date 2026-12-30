#![forbid(unsafe_code)]

use x11rb::connection::Connection;
use x11rb::errors::ConnectError;
use x11rb::protocol::xproto::{AtomEnum, ConfigureWindowAux, ConnectionExt, PropMode, StackMode};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

pub const PANEL_TITLE: &str = "satuk-shell-panel";
pub const LAUNCHER_TITLE: &str = "satuk-shell-launcher";
pub const QUICK_TITLE: &str = "satuk-shell-quick";
pub const OVERVIEW_TITLE: &str = "satuk-shell-overview";
pub const WM_CLASS: &[u8] = b"satuk-shell\0satuk-shell\0";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DockReport {
    pub window: u32,
    pub width: u32,
    pub height: u32,
    pub applied: Vec<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Atoms {
    pub window_type: u32,
    pub window_type_dock: u32,
    pub state: u32,
    pub state_sticky: u32,
    pub state_above: u32,
    pub strut: u32,
    pub strut_partial: u32,
    pub net_wm_pid: u32,
    pub net_wm_name: u32,
    pub utf8_string: u32,
}

pub fn intern_atoms(conn: &RustConnection) -> Result<Atoms, x11rb::errors::ReplyError> {
    let intern = |name: &str| -> Result<u32, x11rb::errors::ReplyError> {
        let reply = conn.intern_atom(false, name.as_bytes())?.reply()?;
        Ok(reply.atom)
    };
    Ok(Atoms {
        window_type: intern("_NET_WM_WINDOW_TYPE")?,
        window_type_dock: intern("_NET_WM_WINDOW_TYPE_DOCK")?,
        state: intern("_NET_WM_STATE")?,
        state_sticky: intern("_NET_WM_STATE_STICKY")?,
        state_above: intern("_NET_WM_STATE_ABOVE")?,
        strut: intern("_NET_WM_STRUT")?,
        strut_partial: intern("_NET_WM_STRUT_PARTIAL")?,
        net_wm_pid: intern("_NET_WM_PID")?,
        net_wm_name: intern("_NET_WM_NAME")?,
        utf8_string: intern("UTF8_STRING")?,
    })
}

pub fn connect() -> Result<(RustConnection, usize, u32, u32), ConnectError> {
    let (conn, screen) = x11rb::connect(None)?;
    let screen_info = &conn.setup().roots[screen];
    let width = screen_info.width_in_pixels as u32;
    let height = screen_info.height_in_pixels as u32;
    Ok((conn, screen, width, height))
}

pub fn root_window(conn: &RustConnection) -> u32 {
    conn.setup().roots[0].root
}

fn property_text(
    conn: &RustConnection,
    window: u32,
    property: impl Into<x11rb::protocol::xproto::Atom>,
    type_: impl Into<x11rb::protocol::xproto::Atom>,
) -> Option<String> {
    let reply = conn
        .get_property(false, window, property.into(), type_.into(), 0, u32::MAX)
        .ok()?
        .reply()
        .ok()?;
    if reply.value_len == 0 {
        return None;
    }
    String::from_utf8(reply.value).ok()
}

pub fn window_title(conn: &RustConnection, atoms: &Atoms, window: u32) -> Option<String> {
    if let Some(text) = property_text(conn, window, atoms.net_wm_name, atoms.utf8_string) {
        return Some(text);
    }
    property_text(conn, window, AtomEnum::WM_NAME, AtomEnum::STRING)
}

pub fn window_pid(
    conn: &RustConnection,
    atoms: &Atoms,
    window: u32,
) -> Result<Option<u32>, x11rb::errors::ReplyError> {
    let reply = conn
        .get_property(false, window, atoms.net_wm_pid, AtomEnum::CARDINAL, 0, 1)?
        .reply()?;
    let bytes = reply.value;
    if bytes.len() < 4 {
        return Ok(None);
    }
    Ok(Some(u32::from_ne_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3],
    ])))
}

pub fn find_window_by_title(
    conn: &RustConnection,
    atoms: &Atoms,
    title: &str,
) -> Result<Option<u32>, x11rb::errors::ReplyError> {
    let root = root_window(conn);
    let tree = conn.query_tree(root)?.reply()?;
    for window in tree.children {
        if let Some(name) = window_title(conn, atoms, window)
            && name == title
        {
            return Ok(Some(window));
        }
    }
    Ok(None)
}

pub fn configure_dock(
    conn: &RustConnection,
    window: u32,
    width: u32,
    height: u32,
    pid: u32,
) -> Result<DockReport, x11rb::errors::ReplyError> {
    let atoms = intern_atoms(conn)?;
    let mut applied: Vec<&'static str> = Vec::new();
    conn.change_property32(
        PropMode::REPLACE,
        window,
        atoms.window_type,
        AtomEnum::ATOM,
        &[atoms.window_type_dock],
    )?
    .check()?;
    applied.push("_NET_WM_WINDOW_TYPE_DOCK");
    conn.change_property32(
        PropMode::REPLACE,
        window,
        atoms.state,
        AtomEnum::ATOM,
        &[atoms.state_sticky, atoms.state_above],
    )?
    .check()?;
    applied.push("_NET_WM_STATE_STICKY");
    applied.push("_NET_WM_STATE_ABOVE");
    let strut_top = height;
    let top_end = width.saturating_sub(1);
    conn.change_property32(
        PropMode::REPLACE,
        window,
        atoms.strut_partial,
        AtomEnum::CARDINAL,
        &[0, 0, strut_top, 0, 0, 0, 0, 0, 0, top_end, 0, 0],
    )?
    .check()?;
    applied.push("_NET_WM_STRUT_PARTIAL");
    conn.change_property32(
        PropMode::REPLACE,
        window,
        atoms.strut,
        AtomEnum::CARDINAL,
        &[0, 0, strut_top, 0],
    )?
    .check()?;
    applied.push("_NET_WM_STRUT");
    conn.change_property32(
        PropMode::REPLACE,
        window,
        atoms.net_wm_pid,
        AtomEnum::CARDINAL,
        &[pid],
    )?
    .check()?;
    applied.push("_NET_WM_PID");
    conn.change_property8(
        PropMode::REPLACE,
        window,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        WM_CLASS,
    )?
    .check()?;
    applied.push("WM_CLASS");
    conn.configure_window(
        window,
        &ConfigureWindowAux::new()
            .x(0)
            .y(0)
            .width(width)
            .height(height),
    )?
    .check()?;
    applied.push("geometry");
    conn.configure_window(
        window,
        &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
    )?
    .check()?;
    conn.flush()?;
    Ok(DockReport {
        window,
        width,
        height,
        applied,
    })
}

pub fn configure_panel_by_title(
    title: &str,
    width: u32,
    height: u32,
    pid: u32,
) -> Result<DockReport, String> {
    let (conn, _screen, screen_width, _screen_height) =
        connect().map_err(|error| error.to_string())?;
    let atoms = intern_atoms(&conn).map_err(|error| error.to_string())?;
    let target_width = width.min(screen_width);
    let mut attempts = 0;
    loop {
        let found =
            find_window_by_title(&conn, &atoms, title).map_err(|error| error.to_string())?;
        if let Some(window) = found {
            let owner = window_pid(&conn, &atoms, window).map_err(|error| error.to_string())?;
            if owner.is_none_or(|found| found == pid) {
                return configure_dock(&conn, window, target_width, height, pid)
                    .map_err(|error| error.to_string());
            }
        }
        attempts += 1;
        if attempts >= 25 {
            return Err(format!("window with title {title} never appeared"));
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

pub fn screen_geometry() -> Result<(u32, u32), String> {
    let (_conn, _screen, width, height) = connect().map_err(|error| error.to_string())?;
    Ok((width, height))
}
