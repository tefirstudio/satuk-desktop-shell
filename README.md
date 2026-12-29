# Satuk Desktop Shell

[![Checks](https://github.com/tefirstudio/satuk-desktop-shell/actions/workflows/check.yml/badge.svg)](https://github.com/tefirstudio/satuk-desktop-shell/actions/workflows/check.yml)

Lightweight panels, launcher, notifications, quick settings and workspace overview for Satuk Desktop.

**Stage** · Design and acceptance criteria. This repository has no runnable desktop component or published release yet.

Build one small event-driven desktop shell with interchangeable layouts. Separate its lifetime from both window managers. It owns presentation and desktop controls. Keep system administration and standalone application features in their existing projects.

## Start here

Read the [implementation scope and acceptance cases](ACCEPTANCE.md) and [desktop architecture](https://github.com/tefirstudio/satuk-desktop). Run `bash scripts/check.sh` at the repository root. It checks project structure today. It enforces formatting, lint, tests and release builds once a Rust manifest exists.

Changes belong in this repository. The [integrated source tree](https://github.com/tefirstudio/satuk-desktop/tree/main/components/shell) tracks the verified main revision.

## Community

[Contributing](CONTRIBUTING.md) · [Conduct](CODE_OF_CONDUCT.md) · [Security](SECURITY.md) · [Issues](https://github.com/tefirstudio/satuk-desktop-shell/issues)

License pending. No open source license has been granted.
