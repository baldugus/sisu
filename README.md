# README

## About

This project aims to develop an application to streamline the management of student admissions at the Faculdade de Educação Técnologica do Estado do Rio de Janeiro Fernando Motta institution. The app processes data provided by the Ministry of Education’s Sistema de Seleção Unificada system and provides the means to manage applicants, calls and reports.

The original code was somewhat messy and hastily assembled due to the tight deadline for the Minimum Viable Product (MVP), bearing a resemblance to the [eXtreme Go Horse Methodology](https://medium.com/@dekaah/22-axioms-of-the-extreme-go-horse-methodology-xgh-9fa739ab55b4).

This branch is a proposed rewrite in Rust with a native [GPUI](https://www.gpui.rs/) interface, replacing the Go + Wails + React version. It keeps every feature of that version (yearly imports split into two semesters, calls, enrollment and absences, call-list and attendance PDFs, enrolled-students CSV, backup/restore, wipe) and adds the per-semester call flow: the call screen is split by semester, each semester can be closed on its own, and a 2nd-semester student can be invited to move up when a 1st-semester seat is free.

## Tech Stack

- **Language**: Rust (edition 2024, Rust 1.100+; `rust-toolchain.toml` pins it, and older versions fail to build GPUI)
- **UI**: GPUI (Zed's UI framework) through [`gpui-kit`](https://crates.io/crates/gpui-kit) / gpui-component
- **Database**: SQLite through `rusqlite` (bundled SQLite)
- **PDF**: `pdf-writer` with embedded Liberation Sans fonts

## Build and run

```bash
cargo run -p sisu-app --release                                   # opens the app
cargo test --workspace                                            # tests (no window needed)
cargo run -p sisu-core --example demo -- /tmp/demo.db chamada     # demo database
cargo run -p sisu-app -- -d /tmp/demo.db                          # open it
```

On Linux, GPUI needs these system packages (Debian/Ubuntu names):
`libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev libx11-xcb-dev libxcb1-dev libxcb-xkb-dev libzstd-dev libasound2-dev libfontconfig-dev libglib2.0-dev libgtk-3-dev pkg-config cmake`, plus a Vulkan driver at run time. macOS needs Xcode's command line tools; Windows needs the MSVC toolchain.

The database lives in the user's config directory (`sisu/sisu2.db`). Databases created by the Go version (`sisu/sisu.db`) are not opened: their schema is different, and the app says so instead of touching them.

### Windows installer

> **Install only after the current admission cycle ends.** The installer uses the same install folder and uninstall registry key as the old Go/Wails app, so it replaces it. The new app opens a new database file (`sisu2.db`) and does not read the old one, so the current year's data would disappear from view (the old file stays on disk, but the new app doesn't show it).

The release build opens without a console window. To make the installer (needs [NSIS](https://nsis.sourceforge.io/) 3):

```powershell
cargo build --release -p sisu-app
makensis /DVERSION=0.2.0 build\windows\installer\sisu.nsi    # writes target\release\sisu-0.2.0-amd64-installer.exe
```

The icon in `build/windows` is embedded in `sisu.exe` by `crates/sisu-app/build.rs` (GPUI already embeds the DPI-aware manifest). CI builds the installer on every pull request and keeps it as a workflow artifact. Uninstalling keeps the database. Because the release build has no console, `sisu --help` prints nothing there; use a debug build to see it.

See **`CLAUDE.md`** for architecture notes and **`docs/`** for the testing guide and design backlog.
