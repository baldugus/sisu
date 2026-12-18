# Testing

```bash
cargo test --workspace                              # everything
cargo test -p sisu-core --test admission_cycle      # integration tests
cargo test -p sisu-core allocation                  # unit tests whose name matches
```

## Where tests live

- **Unit tests** sit next to the code (`#[cfg(test)] mod tests`) in `sisu-core` (allocation rule, CSV parsing, schema, PDF writer) and in `sisu-app` (flag parsing, search folding, date and CPF formatting).
- **Integration tests** are in `crates/sisu-core/tests/admission_cycle.rs`. Each test opens a fresh in-memory database (`Sisu::open_in_memory`), imports CSV fixtures from `crates/sisu-core/tests/data/` and drives the admission cycle through the public `Sisu` API, the same API the app uses.

## Writing an integration test

```rust
#[test]
fn my_rule() {
    let mut s = sisu_with("approved_promotion.csv", Some("waitlist_promotion.csv"));
    let call = first_call(&s);
    set(&mut s, call, "Some Name", EntryKind::Initial, Outcome::Absent).unwrap();
    // ...assert on s.registrations(), s.call_entries(call), s.preview_call(), etc.
}
```

Helpers at the top of the file: `sisu_with` (database with the given fixtures loaded), `reg` / `reg_id` (find a registration by candidate name), `set` (record an outcome), `first_call`.

Rules worth a test when you change them: a failing operation must leave the database unchanged (`import_errors_leave_database_untouched`, `bulk_outcomes_are_all_or_nothing`), and every new guard should have its error asserted with `matches!`.

## Fixtures

| File | Content |
| --- | --- |
| `approved_small.csv`, `waitlist_small.csv` | two courses (morning and evening), a few candidates |
| `approved_split.csv` | rankings on both sides of the semester split |
| `approved_promotion.csv`, `waitlist_promotion.csv` | one course with both semesters filled, for moving up and the waitlist |
| `approved_odd_seats.csv` | odd seat count (rejected) |
| `invalid_missing_fields.csv` | malformed lines |
| `go_mock_data_mini.csv` | the Go version's sample file (comma header, `\r` line endings) |

## Looking at the app

`cargo run -p sisu-core --example demo -- /tmp/demo.db <stage>` builds a database at a given stage (`importado`, `chamada`, `espera`); open it with `cargo run -p sisu-app -- -d /tmp/demo.db`. The GUI has no automated tests; check screens by hand with a demo database.
