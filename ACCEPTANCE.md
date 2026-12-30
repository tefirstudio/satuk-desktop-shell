## Purpose

Build one small event-driven desktop shell with interchangeable layouts. Separate its lifetime from both window managers. It owns presentation and desktop controls. Keep system administration and standalone application features in their existing projects.

## Implementation

1. Use Iced as the initial candidate with a GPU renderer and tiny-skia alternative. Prototype real layer-shell surfaces and native X11 dock windows first. Verify input regions, exclusive zones and click-through on each backend before standardizing the toolkit. Isolate surface integration from widget state.
2. Provide panels on any edge and output. Configure left, center and right groups, spacing, scale, opacity, margins, hide behavior and reserved space. Support an optional dock through the same module system. Inactive modules must not poll.
3. Implement launcher search from standard desktop entries, localized labels, keyboard navigation, favorites, running windows and workspace switching. Respect visibility flags and launch specifications. Support task grouping, a system tray, notifications with quiet mode, a calendar, media controls and quick settings.
4. Use existing D-Bus services for sound, network, Bluetooth, power and media. Provide unavailable states. Avoid duplicate notification daemons and settings agents. Open standalone Satuk applications by desktop ID when available. Fall back to installed system defaults.
5. Give users a previewable customization mode with apply, revert and restore defaults. Provide mouse and keyboard access to panel placement and basic bindings. No permanently running editor or web engine. Provide high contrast, reduced motion, full focus indicators and scale-aware type.

## Acceptance

- Demonstrate one-keystroke launch, drag or keyboard window placement, task switching and quick settings on both sessions. Test 1024×768, 1366×768 and 1920×1080 at multiple scales.
- Restart the shell without closing clients, resetting the keyboard or stealing focus. Check recovery when both panels and launcher are hidden.
- Verify Turkish, English, fallback language, long text, unplugged audio and offline network states. Capture real light and dark screenshots and measure idle wakeups with and without optional widgets.

## Status

Verified on Xvfb at 1024×768 on this branch: the top dock panel with dock window type, sticky and above states, top struts, exact geometry and rendered modules; launcher discovery, ranking, keyboard navigation, `gtk-launch` identifier validation; the quick settings toggles window; the `Super` and `--launcher` paths; Turkish and English catalogs; minute-boundary clock updates driven by injected times. The remaining acceptance cases above stay open, including both real sessions, other resolutions and scales, idle wakeup measurement and light and dark screenshots.
