# CLAUDE.md - AI Coding Agent Guidelines

This document provides guidelines for AI coding agents working on the SISU codebase.

## Project Overview

SISU is a desktop application for managing student admissions from Brazil's SiSU (Sistema de Seleção Unificada). It is a Rust workspace with two crates:

- **`crates/sisu-core`** — domain, allocation rule, SQLite storage, CSV import, PDF and CSV reports. No GUI dependency; everything here is testable without a window.
- **`crates/sisu-app`** — the GPUI desktop app (binary `sisu`), built on `gpui-kit` (re-exports Zed's `gpui` and `gpui-component`).

Messages and UI are in Portuguese (pt-BR). Code comments are in Portuguese too.

## Build/Development Commands

```bash
cargo fmt --all                                   # format (run first)
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                            # all tests
cargo test -p sisu-core --test admission_cycle    # integration tests only
cargo test -p sisu-core promotion                 # tests whose name matches
cargo run -p sisu-app                             # run the app
cargo run -p sisu-app -- -d /tmp/x.db -l debug    # other database, debug log
cargo run -p sisu-core --example demo -- /tmp/demo.db [importado|chamada|espera|previa]
```

CI (`.github/workflows/ci.yml`) runs fmt `--check`, clippy with `-D warnings` and tests on Linux, and tests plus a release build and the NSIS installer (`build/windows/installer/sisu.nsi`) on Windows. On Linux the GUI crate needs the system packages listed in `README.md` even to compile. The toolchain is pinned in `rust-toolchain.toml` (1.100; gpui-macros needs it).

App flags: `-d/--db-file`, `-o/--log-file`, `-l/--log-level`. Defaults: `<config>/sisu/sisu2.db` and `<config>/sisu/sisu.log`.

## Project Structure

```
crates/sisu-core/
  src/model.rs       domain types (Selection, Course, Candidate, Registration, Call, CallEntry, enums, Score)
  src/error.rs       Error enum; Display strings are the pt-BR messages shown to the user
  src/csv_import.rs  SiSU CSV parser (one file per list, `;` separated, UTF-8 with optional BOM, like the Go parser)
  src/allocation.rs  pure rule: who a new call calls from the waitlist
  src/db.rs          schema (PRAGMA user_version), open/migrate, legacy-database check
  src/service.rs     `Sisu`: every operation, each in one transaction
  src/reports.rs     call lists (site / enrollment / e-mail), attendance list, enrolled CSV
  src/pdf.rs         small PDF table writer over pdf-writer
  src/export.rs      CSV export
  assets/            Liberation Sans fonts embedded in the PDFs (OFL, license alongside)
  tests/             integration tests + CSV fixtures
  examples/demo.rs   builds a demo database at a chosen stage
crates/sisu-app/
  src/main.rs        window setup
  src/cli.rs         flags, default paths, logging
  src/app.rs         `SisuApp`: navigation, snapshot reload, run/confirm/notify, file dialogs
  src/ui.rs          shared widgets (cards, tags, table rows, chips)
  src/pages/         dashboard, candidates, calls (list + preview), call (roster), registration, reports, data
```

## Code Style Guidelines

- `rustfmt` defaults; keep clippy clean.
- Errors: `sisu_core::Error` with `thiserror`; user-facing text lives in the `#[error]` strings. Add a variant rather than a stringly error.
- Every `Sisu` method that writes opens one transaction and commits at the end; a failure leaves the database untouched. Keep it that way, and add an integration test for new rules.
- The app never keeps state that the database already holds: after an action it calls `SisuApp::reload`, which rebuilds the `Snapshot`.
- In `sisu-app` test modules import items explicitly (`use super::{fold};`), not `use super::*`: the glob brings `gpui`'s `test` macro into scope and `#[test]` stops compiling.
- GPUI: tables use `ui::cell(width)` (relative widths, the row is `w_full`), long lists use `uniform_list`, dialogs use `window.open_dialog` / `open_alert_dialog` (needs the window opened through `gpui_kit::open_window`).

## Architecture

### Data model

- **Selection**: one per list (`approved`, `waitlist`), imported from one SiSU CSV each. Importing the approved list creates the 1st call; registrations with `ranking <= seats/2` go to the 1st semester, the rest to the 2nd. Odd seat counts are rejected (`OddSeatsCount`), so are approved rows without a ranking (`LineMapping` on `NU_CLASSIFICACAO`) and a course with more approved than seats in a semester (`TooManyApproved`).
- **List order** (`model::list_order`): approved before waitlist, because the two lists' rankings are separate scales; inside each list, call order. Used for who can move up, call entries, attendance lists and call-list PDFs.
- **Call lists** (`reports::call_list_groups`): per quota, the call's convocations first, then 2nd-semester students invited to move up in a separate block with its own title and numbering, so the public list never puts invitees inside the waitlist order. Declined invitations are left out.
- **Candidate**: a person, reused by CPF (the same person can appear in both lists).
- **Course**: time slot × quota, with seats for the year (half per semester).
- **Call**: numbered; at most one open (`calling`) at a time (partial unique index).
- **CallEntry** `(call, registration, kind)`: everything that happens is an entry tied to the call that produced it, so deleting a call undoes its effects. `kind` is `initial` (approved list), `waitlist` or `promotion` (invitation to move from the 2nd to the 1st semester). `outcome` is `pending`, `enrolled`, `absent` (initial/waitlist) or `declined` (promotion).
- **Semester**: rows 1 and 2; `closed_after_call` records the last call number when it was closed.
- A registration's current semester and status are derived from its entries (latest call wins; an accepted promotion moves it to the 1st semester).

### Call flow

1. Importing the approved list opens the 1st call with every approved registration, each in its semester.
2. In an open call the operator records *Matriculou* / *Faltou* per row or in bulk.
3. When a course has a free 1st-semester seat (an absence, a withdrawn invitation), the operator can invite an enrolled 2nd-semester student of the same course to move up (`offer_promotion`), suggested in ranking order. *Aceitou* moves the student to the 1st semester and frees the 2nd-semester seat; *Recusou* is final for that student. An invitation can be withdrawn.
4. A call closes only when nothing is pending.
5. A new call (`preview_call` / `create_call`) first offers each course's free 1st-semester seats to its enrolled 2nd-semester students, as `promotion` invitations in list order (approved before waitlist, then ranking); the waitlist gets the 1st-semester seats left over and then the free 2nd-semester seats, in call order (rule in `allocation.rs`; Gus's decision of Dec 17, 2026). A pending invitation holds the 1st-semester seat. An accepted one frees the student's 2nd-semester seat for the next call; a declined one is final, so its seat goes to the waitlist in the next call. Closing the 1st semester means nobody moves up and the waitlist only fills the 2nd (`offer_promotion` refuses). Closing the 2nd semester also stops invitations, because the seat a student would leave there could never be filled; the waitlist then gets every free 1st-semester seat (`offer_promotion` refuses with `SecondSemesterClosed`; Gus's decision of Dec 18, 2026).
6. Semesters close and reopen independently while no call is open.

### Legacy databases

`db::open` refuses a database created by the Go version (it has golang-migrate's `schema_migrations` table) with `Error::LegacyDatabase`, without modifying it. The new default file name (`sisu2.db`) lets both versions coexist.

## Testing

See `docs/testing.md`. Backlog and open questions: `docs/future-work.md`.
