#![forbid(unsafe_code)]

use std::fs::File;
use std::os::fd::AsFd;
use std::path::PathBuf;

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_registry, wl_shm::WlShm,
    wl_shm_pool::WlShmPool, wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{
    Layer, ZwlrLayerShellV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, ZwlrLayerSurfaceV1,
};

use satuk::config::Edge;
use satukshell::layer::{BAR_THICKNESS, plan};

struct ShellLayer {
    configured: bool,
    committed: bool,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for ShellLayer {
    fn event(
        _state: &mut Self,
        _registry: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlCompositor, ()> for ShellLayer {
    fn event(
        _state: &mut Self,
        _proxy: &WlCompositor,
        _event: <WlCompositor as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlShm, ()> for ShellLayer {
    fn event(
        _state: &mut Self,
        _proxy: &WlShm,
        _event: <WlShm as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlShmPool, ()> for ShellLayer {
    fn event(
        _state: &mut Self,
        _proxy: &WlShmPool,
        _event: <WlShmPool as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlBuffer, ()> for ShellLayer {
    fn event(
        _state: &mut Self,
        _proxy: &WlBuffer,
        _event: <WlBuffer as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSurface, ()> for ShellLayer {
    fn event(
        _state: &mut Self,
        _proxy: &WlSurface,
        _event: <WlSurface as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrLayerShellV1, ()> for ShellLayer {
    fn event(
        _state: &mut Self,
        _proxy: &ZwlrLayerShellV1,
        _event: <ZwlrLayerShellV1 as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for ShellLayer {
    fn event(
        state: &mut Self,
        surface: &ZwlrLayerSurfaceV1,
        event: <ZwlrLayerSurfaceV1 as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::Event::Configure {
            serial,
            ..
        } = event
        {
            surface.ack_configure(serial);
            state.configured = true;
        }
    }
}

fn shm_file(size: usize) -> File {
    let dir = std::env::var("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    let path = dir.join(format!("satuk-shell-layer-{}-{nanos}", std::process::id()));
    let file = File::create_new(&path).expect("shm backing file must be creatable");
    file.set_len(size as u64)
        .expect("shm file must be resizable");
    let _ = std::fs::remove_file(&path);
    file
}

fn run(width: u32) -> i32 {
    let Ok(connection) = Connection::connect_to_env() else {
        eprintln!("satuk-shell-layer: no Wayland compositor is available");
        return 1;
    };
    let Ok((globals, queue)) = registry_queue_init::<ShellLayer>(&connection) else {
        eprintln!("satuk-shell-layer: the Wayland registry handshake failed");
        return 1;
    };
    let qh = queue.handle();
    let mut queue = queue;
    let mut state = ShellLayer {
        configured: false,
        committed: false,
    };
    let Ok(compositor) = globals.bind::<WlCompositor, ShellLayer, _>(&qh, 1..=5, ()) else {
        eprintln!("satuk-shell-layer: the compositor lacks wl_compositor");
        return 1;
    };
    let Ok(shm) = globals.bind::<WlShm, ShellLayer, _>(&qh, 1..=1, ()) else {
        eprintln!("satuk-shell-layer: the compositor lacks wl_shm");
        return 1;
    };
    let Ok(layer_shell) = globals.bind::<ZwlrLayerShellV1, ShellLayer, _>(&qh, 1..=4, ()) else {
        eprintln!("satuk-shell-layer: the compositor lacks zwlr_layer_shell_v1");
        return 1;
    };
    let plan = plan(Edge::Top, width);
    let surface = compositor.create_surface(&qh, ());
    let layer_surface = layer_shell.get_layer_surface(
        &surface,
        None,
        Layer::Top,
        "satuk-shell".to_string(),
        &qh,
        (),
    );
    layer_surface.set_anchor(Anchor::from_bits_truncate(plan.anchor_bits));
    layer_surface.set_exclusive_zone(plan.exclusive_zone);
    layer_surface.set_size(plan.width, plan.height);
    let stride = width * 4;
    let size = stride * BAR_THICKNESS;
    let mut bytes = vec![0u8; size as usize];
    let pixels: &mut [[u8; 4]] = bytes.as_mut_slice().as_chunks_mut::<4>().0;
    for pixel in pixels {
        *pixel = [64, 30, 30, 255];
    }
    let file = shm_file(size as usize);
    let pool = shm.create_pool(file.as_fd(), size as i32, &qh, ());
    let buffer = pool.create_buffer(
        0,
        width as i32,
        BAR_THICKNESS as i32,
        stride as i32,
        wayland_client::protocol::wl_shm::Format::Argb8888,
        &qh,
        (),
    );
    surface.attach(Some(&buffer), 0, 0);
    surface.damage_buffer(0, 0, width as i32, BAR_THICKNESS as i32);
    surface.commit();
    loop {
        queue
            .blocking_dispatch(&mut state)
            .expect("wayland dispatch must keep running");
        if state.configured && !state.committed {
            surface.attach(Some(&buffer), 0, 0);
            surface.damage_buffer(0, 0, width as i32, BAR_THICKNESS as i32);
            surface.commit();
            state.committed = true;
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let width: u32 = args
        .iter()
        .position(|arg| arg == "--width")
        .and_then(|index| args.get(index + 1))
        .and_then(|value| value.parse().ok())
        .unwrap_or(1024);
    std::process::exit(run(width));
}
