# DumbJ

A fast, native, keyboard-first **code reading and code review editor** with IntelliJ IDEA's navigation, look and shortcuts. **Not an IDE**: no build, run, debug, refactor or plugins. Linux (Fedora, Wayland) first; macOS later.

Full spec: `docs/BRIEF.md`. Where it conflicts with the Decisions in `docs/ARCHITECTURE.md`, the Decisions win. Read the sections relevant to your current task, not the whole file every time.

## Current milestone
M5a (BRIEF §9). At each milestone end bring `docs/FEATURES.md` and `docs/ARCHITECTURE.md` up to date (feature commits leave them alone, so the docs are current only between milestones), write the review package (summary, run instructions, test status, known gaps, screenshots) and push; the owner asked on 2026-11-15 not to be asked for approval between milestones unless strictly necessary, so then continue with the next one.

Where things stand: scope and the plan are in `docs/BRIEF.md`; what works and every known gap in `docs/FEATURES.md`; designs and their reasons in the dated Decisions in `docs/ARCHITECTURE.md`; history in `git log`.

## Live checks
- Language servers: `~/.cache/dumbj-dev/lsp/bin` holds `jdtls` and `kotlin-lsp` (links into the unpacked downloads next to it); put it first on `PATH` for the run only (the owner authorised running them on 2026-11-17). kotlin-lsp needs about 50 s for its first Gradle import of `set-the-play-core`.
- GitHub: the only test repository is `https://github.com/cbaumont/set-the-play-core` (branches, PRs, comments and reviews allowed there; touch no other repository); PR 1 is the demo pull request with threads. Review actions are chords under Ctrl+Alt+Shift+P (see `docs/KEYMAP.md`).
- Accuracy benchmark: `scripts/fetch-corpus.sh`, then `cargo run --release -p dumbj-index --example accuracy` (287 cases, 0 wrong; nightly in `.github/workflows/accuracy.yml`, failing on any wrong jump).
- Screenshots: `wtype` mangles some keys (F7 arrives as `q`, Shift is dropped on Ctrl+Shift+digit; F3 and Ctrl+Shift+letter work): drive Find Usages through Ctrl+B on a declaration, move the caret with Ctrl+L `line:column`, switch tabs with Ctrl+E then Enter, and set `XDG_STATE_HOME` to a scratch directory so the run does not touch real project state. `wtype` joins separate text arguments with spaces, so type a query as one argument. The window loses focus when a `wtype` run ends, which autosaves: to test unsaved states, keep everything in one `KEYS` string and change files from a background `sleep`. The setup has no pointer, so mouse actions (right click, bar clicks, the gutter `+`, Ctrl+Shift+Click) and F7 are untested in the app.

Working notes: the owner hates comments, doc comments included: keep only a non-obvious why or a contract the types and names don't show. Gate every commit on `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo nextest run`, chained with `&&`. Push at milestone ends and good checkpoints.

## Core rules
- **Java and Kotlin first** (BRIEF §5). They get IntelliJ-grade navigation, including Java↔Kotlin interop, Gradle/Maven project structure and library source jars. Other languages get highlighting and structure only until M6.
- **Dumb first, smart when possible.** Tree-sitter navigation must work everywhere with nothing installed. LSP is an optional precision layer. Label results as exact or best guess.
- **Never block the UI thread.** All indexing, parsing, git and LSP work runs in the background and can be cancelled.
- **Read-only by default.** Change the user's files or git state only through edits, explicit checkout and fetch, and never write inside the repo (BRIEF §2.5, §4.5).
- **Keymap:** "macOS For All" on Linux, IntelliJ macOS on macOS, loaded from the vendored IntelliJ XML in `keymaps/`. Never hard-code shortcuts.
- **Theme:** Catppuccin Mocha (default) and Latte, using exact palette values.
- **Stack: Rust + GPUI, a native desktop app** (no web view). GPUI is pinned to a specific revision and used only in the `ui` crate. Widgets and the editor are our own (gpui-component is reference only, not a dependency).
- **Licence: GPL-3.0-or-later.** Zed code may be adapted only in small, attributed pieces (BRIEF §3, §7).
- **`ui` depends on core crates, never the reverse.** Core crates must be testable headless.
- **Rust standards (BRIEF §8.1):** workspace lints, no `unwrap`/`expect`/`panic` in library crates, `thiserror` in libraries and `anyhow` in the app, `tracing` not `println!`, no `unsafe` without a `// SAFETY:` comment, newtypes for offsets, and `cargo deny` + `nextest` in CI.
- **Commit in small, incremental chunks.** Commit as you go, not at the end of a milestone. Each commit is one logical change that builds and passes fmt, clippy and tests, is small enough to review in one sitting, and never mixes refactoring with feature work. Commit messages say what changed and why, and justify any new dependency.
- Fewer, finished features beat many half-working ones. A wrong navigation result is worse than none.

## Commands
Rust comes from rustup (`~/.cargo/bin` must be on `PATH`); the toolchain is pinned in `rust-toolchain.toml`. Linking needs `clang` and `mold`.
- Build: `cargo build` (release: `cargo build --release`)
- Run: `cargo run -- <folder-or-file>`; more logs with `DUMBJ_LOG=debug`
- Test: `cargo nextest run`
- Lint/format: `cargo fmt --all` · `cargo clippy --all-targets -- -D warnings` · `cargo deny check`
- Regenerate KEYMAP.md: `DUMBJ_REGENERATE_KEYMAP=1 cargo nextest run -p dumbj-actions keymap_md_is_up_to_date`
- Update highlight snapshots: `cargo insta test --accept -p dumbj-syntax`
- Screenshot: `scripts/screenshot.sh out.png <path>` (headless sway; `SCALE`, `KEYS`, `X11=1`)
- GitHub API check: `cargo run -p dumbj-review --example pulls -- <remote-url>` (uses the `gh` token)
- GitHub threads check: `cargo run -p dumbj-review --example threads -- <remote-url> <number>`
- Scroll benchmark: `DUMBJ_SCROLL_BENCHMARK=1 cargo run --release -- <file>`

## Docs (only these are maintained by hand, each fact in one of them)
- `docs/BRIEF.md`: scope and the milestone plan, edited in place; the reason for a change goes in the commit message.
- `docs/ARCHITECTURE.md`: crate map, threading, and a dated **Decisions** section for design choices still in force.
- `docs/FEATURES.md`: a terse `[x]` / `[~]` / `[ ]` checklist mapped to BRIEF §4; the §6.2 action status is generated into `docs/KEYMAP.md`.
- This file: how to work; keep the milestone name and "Commands" up to date.

Generated, never edit by hand: `docs/KEYMAP.md`, `THIRD_PARTY_LICENSES`. No CHANGELOG before the first release.
