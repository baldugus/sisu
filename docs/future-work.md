# Future Work

Open items and questions for the Rust version. None are blocking.

## 1. Moving data from the Go version

The app refuses databases created by the Go version (different schema) and uses a new file name, so both can coexist. If a cycle is ever in progress when switching, a one-off importer from the old schema (selections, registrations, calls, enrolled/absent, `declined_promotion`) would be needed. Today the path is to re-import the CSVs.

## 2. (Open question) Single-intake years

Both semesters always exist and an approved import splits every course 50/50 by ranking (odd seat counts are rejected on purpose). If a year ever has a single intake, semester creation would need to become explicit.

## 3. Packaging

`cargo build --release` produces a single binary per platform. There is no installer, app icon wiring or code signing yet (`crates/sisu-app/assets/appicon.png` is the old icon, unused). Builds were only exercised on Linux.

## 4. GUI tests

The domain is covered by integration tests; the GPUI screens are only checked by hand. GPUI has a test harness (`gpui::TestAppContext`) that could drive `SisuApp` for a few smoke tests.
