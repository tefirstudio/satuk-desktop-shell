# Satuk Desktop Shell

Lightweight panels, launcher, notifications, quick settings and workspace overview for Satuk Desktop.

**Stage** · A working X11 panel prototype runs today. The `satuk-shell` binary shows one top dock panel per configured `top` panel from the shared Satuk configuration, 32 pixels high at the top edge of the screen, with a launcher window and a quick settings window driven by panel buttons, the `--launcher` flag and the `Super` key. A `satuk-shell-layer` prototype draws a solid 32 pixel top bar through `zwlr_layer_shell_v1` but has not met a compositor yet. There is no IPC with a window manager, no Wayland session verification and no GPU renderer yet.

## What works now

- Panels are built from `satuk::config::Config`. Configuration parsing currently rejects every non-empty file upstream, so the shell parses the user file, falls back to `Config::default()` on any diagnostic and renders the default panel: launcher button and workspace indicators on the left, the focused window title in the center, network, volume, battery, the clock and a quick settings button on the right.
- The panel is a real X11 dock window: `_NET_WM_WINDOW_TYPE_DOCK`, `_NET_WM_STATE_STICKY` and `_NET_WM_STATE_ABOVE` are set as window properties, `_NET_WM_STRUT_PARTIAL` and `_NET_WM_STRUT` reserve the panel height at the top of the screen, the window is placed at 0,0 with the full screen width and `WM_CLASS` is `satuk-shell`. Override-redirect cannot be set on a window after creation, so the shell relies on the dock window type and struts instead; a window manager that honors EWMH reads these before mapping.
- The launcher opens from the panel button, from `--launcher` at startup and from a `Super` key press while a shell window has input focus. It searches desktop entries from `~/.local/share/applications`, `$XDG_DATA_DIRS/*/applications` and `/usr/share/applications`, ranks prefix matches above generic-name matches above substring matches with Turkish-aware case folding, supports keyboard navigation with the arrow keys, launches the selected entry with `gtk-launch <desktop-id>` after validating the identifier and closes on `Escape`. No shell is ever spawned.
- The quick settings window opens from its panel button and shows a fixed set of toggles as plain data. Toggling flips local state only; no service is contacted.
- The clock renders the session time in the negotiated language, updates exactly at minute boundaries through a timer subscription that sleeps until the next minute, and shows the localized date on its tooltip.
- Everything user facing comes from the `locales/en.toml` and `locales/tr.toml` catalogs embedded in this repository with English fallback, selected through `satuk::locale::Catalog` environment negotiation (`LC_ALL`, `LC_MESSAGES`, `LANG`, then `LANGUAGE` order). Turkish strings use correct dotted and dotless I forms; dates and month and weekday names are formatted by the shell without a C library.

## Toolkit and versions

Pinned by `Cargo.lock`. Iced remains a candidate toolkit until the layer-shell integration is verified end to end.

- `iced 0.14.0` (`iced_winit 0.14.1`, `iced_widget 0.14.2`, `iced_renderer 0.14.0`, `iced_tiny_skia 0.14.1`) with `default-features = false` and features `tiny-skia`, `x11`, `thread-pool`.
- Renderer: `tiny-skia 0.11.4` drawing into `softbuffer 0.4.8` buffers. No wgpu, no GPU renderer in this prototype.
- Windowing: `winit 0.30.13` through Iced. Text shaping uses `cosmic-text 0.15.0` over system fonts.
- X11 integration: `x11rb 0.14.0` (`x11rb-protocol 0.14.0`) with features `libc`, `extra-traits`, `xtest`. The pure Rust connection is used, `allow-unsafe-code` is not enabled and the crate builds with `unsafe_code = "forbid"`.
- Wayland prototype: `wayland-client 0.31.15` (`wayland-backend 0.3.17`, pure Rust backend, no libwayland link) and `wayland-protocols-wlr 0.3.12` (`wayland-protocols 0.32.13`) with the `client` feature.

## Native dependencies and runtime cost

The binary links no C library of its own. At runtime, winit dynamically loads the X11 client libraries through `x11-dl` and `xkbcommon-dl`: `libX11.so.6`, `libXcursor`, `libXrandr`, `libXi` and `libxkbcommon.so.0` plus `libxkbcommon-x11.so.0`, which pulls `libxcb-xkb.so.1`. softbuffer presents through its own x11rb connection. The process spends no CPU while idle beyond one sleeping timer thread that wakes once per minute for the clock and the compositor event pumps of open windows. Fonts are read from the system font directories on demand.

This server carries no system `libxkbcommon-x11`; the verification runs point `LD_LIBRARY_PATH` at user-owned copies of `libxkbcommon-x11.so.0` and `libxcb-xkb.so.1`. A real session must ship these libraries as part of the X11 stack.

## Integration behavior

The X11 panel opens as an ordinary top-level window through winit and is then reconfigured by `x11rb` in the same process: dock window type, sticky and above states, struts, geometry 0,0 width×32, `WM_CLASS` and `_NET_WM_PID`. Panel windows are not override-redirect because winit cannot create such windows; EWMH dock typing plus struts is the supported integration path. The launcher opens at 0,32 sized 440×560 and the quick settings window opens at the top right sized 320×300, both decoration-free.

## Language handling

`satuk::locale::Catalog::from_env` performs the environment negotiation and this repository supplies its own catalogs with the negotiated language. English is the fallback for unknown languages and missing keys. The clock, launcher dates, tooltips, placeholders, errors and quick settings labels are localized. Times are shown in UTC; reading the system time zone without a C library is future work.

## Idle behavior

There is no idle redraw loop. Iced redraws only on input, window or damage events. The clock subscription spawns one thread that sleeps until the next minute boundary and emits one message per minute; static windows never animate and no module polls a service because no service connection exists yet.

## Verification

`bash scripts/check.sh` runs rustfmt, clippy with `-D warnings` on all targets, the unit tests, six Xvfb integration tests that verify dock type, states, struts, geometry, launcher and quick settings windows, key handling and rendering, and a locked release build. The integration tests start their own `Xvfb` at display numbers at or above `:240` and stop the shell and the server by exact process handles on every path. They need `libxkbcommon-x11.so.0` findable by the child process; point `SATUK_SHELL_X11_LIB_DIR` at a directory containing it if the system does not provide one.

## Not implemented yet

IPC with the window manager, real focused window titles and live workspace changes, network, volume and battery services, notifications, the system tray, the calendar, media controls, the taskbar, the workspace overview, the window switcher, favorites and running-window merging in the launcher, panels on bottom, left and right edges, customization mode, accessibility passes at multiple scales, the Wayland layer-shell integration verified against a real compositor, and the GPU renderer.

## Start here

Read the [implementation scope and acceptance cases](ACCEPTANCE.md) and [desktop architecture](https://github.com/tefirstudio/satuk-desktop). Run `bash scripts/check.sh` at the repository root. It enforces formatting, lint, tests and release builds.

Changes belong in this repository. The [integrated source tree](https://github.com/tefirstudio/satuk-desktop/tree/main/components/shell) tracks the verified main revision.

## Community

[Contributing](CONTRIBUTING.md) · [Conduct](CODE_OF_CONDUCT.md) · [Security](SECURITY.md) · [Issues](https://github.com/tefirstudio/satuk-desktop-shell/issues)

License pending. No open source license has been granted.
