# rust
when: rust, cargo, .rs, crate

- There is no network: only the standard library and the crates already in Cargo.lock. `cargo check --offline`, then `cargo test --offline`.
- Fix one compiler error at a time, from the first: the others often follow from it. Read the `help:` hint.
- Borrowing: if the compiler complains, compute the value into a variable first, then modify. `clone()` is fine outside hot loops.
- Text: lengths in characters with `.chars().count()`, never `.len()` (those are bytes). Do not slice `&s[a..b]` with character indexes.
- Errors: `Result` with `?`; no `unwrap()` on data that comes from outside. Subtractions between `usize`: `saturating_sub`.
- Tests in `#[cfg(test)] mod t` with the cases of the request and the edge cases.
