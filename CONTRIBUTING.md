# Contributing

Start from the current `main` branch and open pull requests against `main`.
Rust 0.1.0 is in development.
The CLI, terminal dashboard, browser, Cursive Portal and Mac app share one Rust backend.
The earlier Python/Swift release, version 1.10.3, lives in `src/`, `apps/macos/` and `tests/`.

## Rust program and graphical interfaces

The Rust crates live in `crates/`. The shared graphical interface lives in
`crates/librarian-cli/src/gui/web/` and the native Mac window in `apps/librarian-desk/`.
Use the toolchain pinned in `rust-toolchain.toml` and run these checks before pushing.

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p librarian-core -p librarian-native --lib --test persistence
```

The Python scripts under `tools/` package and measure the program. Lint them with
`ruff check tools`. Their lint settings are in `tools/ruff.toml`.

For interface changes, record the platforms and entry points you exercised. See
[browser and Portal pairing](docs/RUST_FOUNDATION.md#23-graphical-interface) and
[local Mac packaging](docs/RUST_FOUNDATION.md#121-build-the-mac-app) with `tools/package_desk.py`.
The Rust CI jobs on both Mac architectures compile the app without the optional
bundled engines and use ad hoc signing. A local candidate can include the engines
and use a Developer ID.

**Reserve `v*` tags for the legacy application.** Pushing such a tag starts the
Release and Mac App workflows. Neither publishes the Rust program.

The collaboration rules, including the testing policy and the rules for measuring changes to the
PDF parser, are in `AGENTS.md`. The measurement scripts are in `tools/bench/`. Benchmark fixtures
and third-party outputs are kept outside the repository.

## Legacy Python/Swift application

The legacy application is a stable production release. Keep changes small, tested, and aligned
with the hexagonal boundaries in `docs/ARCHITECTURE.md`.

### Setup

```bash
python -m venv .venv
source .venv/bin/activate
pip install -c .github/scripts/legacy-constraints.txt -e ".[dev,all]"
```

The optional Python image tools use the [upstream Pillow fix](https://github.com/python-pillow/Pillow/commit/f1d7ae17507a9131ee5f7599dd045a6ef4d40e08)
for [CVE-2026-137940](https://github.com/advisories/GHSA-rr9w-vmjp-9cg9).
Until a patched wheel is available, this checkout and CI use a hash-pinned
source archive. Install a compiler and the JPEG and zlib development headers.
CI audits the installed packages and checks the development version of
Pillow separately against OSV because PyPI has no record for that version.
Remove the temporary constraint when a fixed release passes both checks.

The Release workflow installs its development dependencies without the CI
constraint file and runs `ruff check .` across the repository. It requires a tag
matching the Python package version, a matching changelog section and no pending
`-` or `*` list entries under `## Unreleased`. Its separate `pip-audit` check must also pass.
The Rust program and its Mac app do not use this Python dependency.

The full extras match CI and exercise optional extraction integrations. Install Tesseract and
Poppler separately if you want to test scanned PDFs with an unbundled backend. On macOS, the
native app also requires Xcode; see [its development guide](apps/macos/README.md#develop-for-contributors).

### Checks

Run these before opening a PR:

```bash
ruff check .
pyright
pytest
python -m build
```

### Development Rules

- Keep domain and application code independent of FastAPI, Typer, SQLite, and model SDKs.
- Put infrastructure behind ports.
- Add migrations instead of editing applied migration files.
- Do not commit private documents, transcripts, API keys, provider logs, or eval outputs containing
  sensitive text.
- Add or update eval cases when prompt behavior changes.
- Preserve prompt wording unless an eval-backed change justifies it.

### Useful Commands

```bash
librarian migrate
librarian ingest examples/benchmark_text.txt
librarian maintainer eval examples/eval_cases.json
librarian maintainer benchmark --input-path examples/benchmark_text.txt --repeats 3
docker compose up --build
```

## Pull request checks

These workflows each report a final check on every pull request. The `changes` job in each
workflow selects the applicable builds. A skipped build leaves its final check in place.

Check the pull request run for the proposed commit. A push to a working branch can
report `Rust required` after a native build on Linux alone. For Rust changes, the pull
request run checks Apple Silicon, Intel Mac, Linux and Windows. If the only changes
are under `tools/bench/`, the pull request runs the tools linter and skips the
native builds. That directory is outside the workflow’s push paths.

| Workflow | File | Scope | Final check |
| --- | --- | --- | --- |
| Librarian terminal builds | `.github/workflows/rust-foundation.yml` | Rust builds, Mac window, packaging, WebAssembly and tools lint | `Rust required` |
| CI | `.github/workflows/ci.yml` | Legacy Python application. Changes to `CHANGELOG.md`, `README.md`, `pyproject.toml`, `apps/`, `.gitignore`, `.github/workflows/` and Python files outside `tools/` are among the triggers | `Legacy required` |
| Mac App | `.github/workflows/macapp.yml` | Legacy app in `apps/macos/` and its Python backend | `Mac app required` |

The build jobs that run the Office and package scripts select Python 3.12. The scripts use the standard library TOML reader introduced in Python 3.11.

When a pull request triggers the legacy Mac build, it signs locally with an ad hoc identity, checks the signed app, runs its launch probe and builds the DMG. Only tag and manual builds can import the Developer ID certificate and submit to Apple for notarization. A green pull request cannot establish Apple acceptance.
