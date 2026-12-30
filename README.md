# Satuk Desktop Shell

Lightweight panels, launcher, notifications, quick settings and workspace overview for Satuk Desktop.

**Stage** · A working X11 panel prototype runs today. The `satuk-shell` binary shows one top dock panel per configured `top` panel from the shared Satuk configuration, 32 pixels high at the top edge of the screen, with a launcher window and a quick settings window driven by panel buttons, the `--launcher` flag and the `Super` key, plus an opt-in taskbar and a workspace overview window (see the taskbar and overview section below). The shell is an IPC client of the session: it subscribes to the session socket, follows the live workspace and focus state, forwards workspace clicks and activates windows from the taskbar. A `satuk-shell-layer` prototype draws a solid 32 pixel top bar through `zwlr_layer_shell_v1` but has not met a compositor yet. There is no Wayland session verification and no GPU renderer yet.

## What works now

- Panels are built from `satuk::config::Config`. The shell parses the user file, falls back to `Config::default()` on any diagnostic and renders the configured panel: launcher button and workspace indicators on the left, the focused window title in the center, network, volume, battery, the clock and a quick settings button on the right. The active workspace is drawn as a filled chip so it stays readable against the default button style.
- The panel is a real X11 dock window, and the dock properties are set before it ever maps. Iced opens the panel window hidden; the shell then finds its own window by `_NET_WM_NAME` plus `_NET_WM_PID` through `x11rb`, writes `_NET_WM_WINDOW_TYPE_DOCK`, `_NET_WM_STATE_STICKY` and `_NET_WM_STATE_ABOVE`, reserves `_NET_WM_STRUT_PARTIAL` and `_NET_WM_STRUT` for the panel height at the top, places the window at 0,0 with the full screen width, sets `WM_CLASS` to `satuk-shell`, and only then switches the window to `Mode::Windowed`, which maps it. A manager that honors EWMH therefore reads the dock type at map request time and adopts the panel as an unmanaged dock with reserved struts; the Satuk manager additionally re-adopts docks whose type arrives after a map. Override-redirect cannot be set on a window after creation, so dock typing plus struts stays the supported integration path.
- The launcher opens from the panel button, from `--launcher` at startup and from a `Super` key press while a shell window has input focus. It searches desktop entries from `~/.local/share/applications`, `$XDG_DATA_DIRS/*/applications` and `/usr/share/applications`, ranks prefix matches above generic-name matches above substring matches with Turkish-aware case folding, supports keyboard navigation with the arrow keys, launches the selected entry with `gtk-launch <desktop-id>` after validating the identifier and closes on `Escape`. Entries without a usable `Name`, entries marked `NoDisplay` or `Hidden`, entries that declare an empty `Icon`, and entries whose `Exec` or `TryExec` command does not resolve to an existing binary are never listed, so leftover test fixture files such as the entries named `ignored` stay out of the launcher even when their command happens to exist. OnlyShowIn and NotShowIn filtering follows the current desktop. No shell is ever spawned.
- The quick settings window opens from its panel button and shows a fixed set of toggles as plain data. Toggling flips local state only; no service is contacted.
- The taskbar lists one entry per open window of the session: title, workspace number, focused and minimized flags arrive through the existing resynchronization path (queries plus notices), entries whose app id repeats are grouped into one entry with a `2/4`-style badge that counts the group windows on the active workspace against the group total, the focused group is drawn with the accent fill and a fully minimized group is dimmed. One click on an entry activates that window through `Command::Window { window, op: Focus }`; the keyboard path from the panel works too: Left and Right move the selection, Enter activates and Escape clears it. When the session link is offline the module renders its unavailable placeholder and offers no clicks.
- The workspace overview is a grid of workspace tiles, one per workspace of the session data, with the active workspace highlighted and every tile listing the titles of its windows. It opens from the overview panel button (visible once the `taskbar` module is configured), from `--overview` at startup, and behaves like the launcher window class: a normal decoration-free window that closes to the background. Clicking a tile switches to that workspace through the same `Command::Execute { action: workspace.N }` path as the panel chips, the arrow keys move between tiles, Return switches and Escape closes.

## Enabling the taskbar and the overview

Both features stay out of the default configuration, so the default panel renders exactly as before. Add the `taskbar` module to any panel group of `~/.config/satuk/shell.toml` to turn them on:

```toml
version = 1

[[panels]]
left = ["launcher", "workspaces", "taskbar"]
```

The taskbar entries then render inside that group next to the other modules, and an overview button appears at the far right of the panel next to the quick settings button. The overview window also opens at startup with `satuk-shell --overview`. Both need the session link for live data: with the link offline the taskbar shows its placeholder, and the overview falls back to the locally known workspace count.
- The clock renders the session time in the negotiated language, updates exactly at minute boundaries through a timer subscription that sleeps until the next minute, and shows the localized date on its tooltip.
- Everything user facing comes from the `locales/en.toml` and `locales/tr.toml` catalogs embedded in this repository with English fallback, selected through `satuk::locale::Catalog` environment negotiation (`LC_ALL`, `LC_MESSAGES`, `LANG`, then `LANGUAGE` order). Turkish strings use correct dotted and dotless I forms; dates and month and weekday names are formatted by the shell without a C library.

## Session link

The shell talks to the window manager session over the `satuk::ipc` protocol as a plain client; it never spawns or owns a session. The socket is resolved once at startup in this order: the `--socket <path>` command line option, then the `SATUK_SOCKET` environment variable as exported by the session manager, then the `satuk::ipc::socket_path` derivation from `XDG_RUNTIME_DIR` combined with `SATUK_NAMESPACE`, `WAYLAND_DISPLAY` or `DISPLAY`. If none of these yield a path the shell runs without a link and everything below stays local.

The link keeps two connections to the socket. One connection sends `Command::Subscribe` and then blocks on notices: every `Notice::Effects` schedules a resynchronization and `Notice::Closed` ends the session round. The other connection serves work: clicking a workspace indicator or an overview tile sends `Command::Execute { action: workspace.N }` to the server, clicking a taskbar entry sends `Command::Window { window, op: Focus }` for that window, and resynchronizations send `Command::Windows`, `Command::Workspaces` and `Command::Focus` in one pass. Replies drive the panel state: the visible workspace moves the filled chip and highlights the overview tile, the focused window drives the title module and the taskbar accent. A resynchronization happens once after subscribing, after every effects notice, and whenever a shell window gains input focus.

When the socket is missing, refuses the connection or closes, the shell keeps rendering with what it has: the title module and the taskbar fall back to the "Session is not connected" placeholder, the taskbar offers no clicks, and workspace clicks update the local chip only. The link retries the connection every 2 seconds up to 6 tries and then idles without spending CPU; focusing any shell window starts a fresh round of tries, and while the link is online the same event asks for a resynchronization.

## Toolkit and versions

Pinned by `Cargo.lock`. Iced remains a candidate toolkit until the layer-shell integration is verified end to end.

- `iced 0.14.0` (`iced_winit 0.14.1`, `iced_widget 0.14.2`, `iced_renderer 0.14.0`, `iced_tiny_skia 0.14.1`) with `default-features = false` and features `tiny-skia`, `x11`, `thread-pool`.
- Renderer: `tiny-skia 0.11.4` drawing into `softbuffer 0.4.8` buffers. No wgpu, no GPU renderer in this prototype.
- Windowing: `winit 0.30.13` through Iced. Text shaping uses `cosmic-text 0.15.0` over system fonts.
- X11 integration: `x11rb 0.14.0` (`x11rb-protocol 0.14.0`) with features `libc`, `extra-traits`, `xtest`. The pure Rust connection is used, `allow-unsafe-code` is not enabled and the crate builds with `unsafe_code = "forbid"`.
- Wayland prototype: `wayland-client 0.31.15` (`wayland-backend 0.3.17`, pure Rust backend, no libwayland link) and `wayland-protocols-wlr 0.3.12` (`wayland-protocols 0.32.13`) with the `client` feature.

## Native dependencies and runtime cost

The binary links no C library of its own. At runtime, winit dynamically loads the X11 client libraries through `x11-dl` and `xkbcommon-dl`: `libX11.so.6`, `libXcursor`, `libXrandr`, `libXi` and `libxkbcommon.so.0` plus `libxkbcommon-x11.so.0`, which pulls `libxcb-xkb.so.1`. softbuffer presents through its own x11rb connection. The process spends no CPU while idle beyond one sleeping timer thread that wakes once per minute for the clock, the session link threads that block on the socket until a notice, reply or retry timer fires, and the compositor event pumps of open windows. Fonts are read from the system font directories on demand.

This server carries no system `libxkbcommon-x11`; the verification runs point `LD_LIBRARY_PATH` at user-owned copies of `libxkbcommon-x11.so.0` and `libxcb-xkb.so.1`. A real session must ship these libraries as part of the X11 stack.

## Integration behavior

Iced 0.14 exposes no way to set the X11 window type through its window settings, although winit 0.30 would apply `with_x11_window_type` before mapping. The shell closes that gap with the visibility toggle: the panel is created hidden (`visible: false`), which winit fulfills without sending a map request, the `x11rb` connection of the same process then writes the dock type, states, struts, geometry, `WM_CLASS` and `_NET_WM_PID`, and the window is mapped afterwards through `window::set_mode`. The window lookup matches the title and the process id, so a foreign window with the same title is never reconfigured. Because the type property provably exists before the map request, adoption as an unmanaged dock is race free on EWMH-compliant managers; managers that instead adopt every map first and inspect types later need their own late adoption pass, which the Satuk manager implements. The launcher opens at 0,32 sized 440×560 and the quick settings window opens at the top right sized 320×300, both decoration-free and kept as ordinary managed windows. The workspace overview joins the same window class: it opens centered on the screen sized 544×460, closes to the background like the launcher and reacts to Escape.

## Language handling

`satuk::locale::Catalog::from_env` performs the environment negotiation and this repository supplies its own catalogs with the negotiated language. English is the fallback for unknown languages and missing keys. The clock, launcher dates, tooltips, placeholders, errors and quick settings labels are localized. Times are shown in UTC; reading the system time zone without a C library is future work.

## Idle behavior

There is no idle redraw loop. Iced redraws only on input, window or damage events. The clock subscription spawns one thread that sleeps until the next minute boundary and emits one message per minute; the session link threads block on the socket or on a bounded retry timer instead of polling; static windows never animate and the network, volume and battery modules never poll because no service connection exists yet.

## Verification

`bash scripts/check.sh` runs rustfmt, clippy with `-D warnings` on all targets, the unit tests, twelve Xvfb integration tests, and a locked release build. Six of the integration tests verify the mapped panel with dock type, states, struts and geometry, the launcher and quick settings windows, key handling and rendering. The other six run a real `satuk::ipc::Server` over a `Desktop` inside the test process and assert through the IPC-visible state and the rendered panel: the active workspace chip follows the server state, the title module shows the focused window title, a workspace click changes the server active workspace through `Command::Execute`, a derived socket path is found without `SATUK_SOCKET`, and killing the server leaves the shell alive and rendering while offline clicks stay local until a restarted server is picked up again on window focus. Three of them cover the new modules through a test configuration that enables the `taskbar` module: opening two windows puts two taskbar entries on the panel with the focused one accented, clicking the other entry and pressing arrow keys plus Enter both focus the right window on the server through `Command::Window { op: Focus }`, closing a window removes its entry, the overview opens from its panel button with the active tile highlighted, clicking a tile and pressing arrow keys plus Return both switch the server workspace through `Command::Execute`, and Escape closes the overview, which `--overview` also opens at boot. All integration tests start their own `Xvfb` at display numbers at or above `:240` and stop the shell and the server by exact process handles on every path. They need `libxkbcommon-x11.so.0` findable by the child process; point `SATUK_SHELL_X11_LIB_DIR` at a directory containing it if the system does not provide one.

## Not implemented yet

Live window operations other than workspace selection and taskbar focus activation (closing, moving or resizing windows from the shell), live title changes for windows whose titles change without any session effect, taskbar click-through cycling inside a grouped entry, network, volume and battery services, notifications, the system tray, the calendar, media controls, the window switcher, favorites and running-window merging in the launcher, panels on bottom, left and right edges, customization mode, accessibility passes at multiple scales, the Wayland layer-shell integration verified against a real compositor, and the GPU renderer.

## Start here

Read the [implementation scope and acceptance cases](ACCEPTANCE.md) and [desktop architecture](https://github.com/tefirstudio/satuk-desktop). Run `bash scripts/check.sh` at the repository root. It enforces formatting, lint, tests and release builds.

Changes belong in this repository. The [integrated source tree](https://github.com/tefirstudio/satuk-desktop/tree/main/components/shell) tracks the verified main revision.

## Community

[Contributing](CONTRIBUTING.md) · [Conduct](CODE_OF_CONDUCT.md) · [Security](SECURITY.md) · [Issues](https://github.com/tefirstudio/satuk-desktop-shell/issues)

License pending. No open source license has been granted.
