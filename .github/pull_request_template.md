## Summary

- 

## Verification

### Rust program and interfaces (`crates/`, `tools/`, `apps/librarian-desk/`)

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets --locked -- -D warnings`
- [ ] `cargo test --locked -p librarian-core -p librarian-native --lib --test persistence`
- [ ] `ruff check tools` if a script under `tools/` changed
- [ ] For interface changes, list the platforms and entry points exercised in Notes. Include the `tools/package_desk.py` build result for Mac app changes.

### Legacy Python/Swift application (`src/`, `apps/macos/`, `tests/`)

- [ ] `ruff check .`
- [ ] `pyright`
- [ ] `pytest`
- [ ] `python -m build`
- [ ] Docker build if deployment/runtime dependencies changed

## Data Safety

- [ ] No private documents, transcripts, secrets, provider logs, or sensitive eval outputs added.
- [ ] New fixtures are synthetic, public-domain, or explicitly approved for open-source use.

## Notes

-
