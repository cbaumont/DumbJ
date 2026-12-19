# DumbJ

A native, keyboard-first code reading and review editor with IntelliJ IDEA's navigation, look and shortcuts. Not an IDE.

- `docs/BRIEF.md`: scope, plan and a status per feature (§4). Edit in place; the reason for a change goes in the commit message.
- `docs/ARCHITECTURE.md`: crate map, data flow, threading, and dated Decisions for design choices still in force. They win over BRIEF.
- Generated, never edit by hand: `docs/KEYMAP.md` (with the §6.2 action status), `THIRD_PARTY_LICENSES`, and the icons in `assets/logo/` other than the two SVGs.

## Milestone
M5c (BRIEF §9). At each milestone end: update BRIEF §4 and ARCHITECTURE, write the review package (summary, run instructions, test status, known gaps, screenshots), push, and continue with the next milestone without waiting for approval. Ask only for decisions that are expensive to reverse.

## Working rules
- Commit small, one logical change each, never mixing refactoring with features; gate each commit on `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo nextest run`. Docs-only commits skip the gate.
- Push at milestone ends and good checkpoints.
- No comments, doc comments included, except a non-obvious why or a contract the types and names don't show.
- A wrong navigation result is worse than none.
- Never block the UI thread; background work is cancellable.
- Never write inside the user's repo; git writes are checkout and fetch only.
- Never hard-code shortcuts; they come from `keymaps/`.
- Only `dumbj-ui` uses GPUI; core crates stay headless and tested.
- Library crates: no `unwrap`/`expect`/`panic`, `thiserror` errors, `tracing` not `println!`.

## Live checks
- Language servers: put `~/.cache/dumbj-dev/lsp/bin` first on `PATH` for the run. kotlin-lsp needs about 50 s for its first import.
- GitHub: test only against `cbaumont/set-the-play-core` (PR 1 has threads); touch no other repository.
- Accuracy: `scripts/fetch-corpus.sh`, then `cargo run --release -p dumbj-index --example accuracy`.
- Screenshots: `scripts/screenshot.sh out.png <path>`; its header lists the `wtype` quirks.

## Commands
Toolchain from rustup (`~/.cargo/bin` on `PATH`); linking needs `clang` and `mold`. Debug logs: `DUMBJ_LOG=debug`.
- Regenerate KEYMAP.md: `DUMBJ_REGENERATE_KEYMAP=1 cargo nextest run -p dumbj-actions keymap_md_is_up_to_date`
- App icons from `assets/logo/dumbj.svg` and `dumbj-macos.svg`: `scripts/build-icons.sh`
- Highlight snapshots: `cargo insta test --accept -p dumbj-syntax`
- GitHub checks: `cargo run -p dumbj-review --example pulls|threads -- <remote-url> [<number>]`
- Budgets: `cargo run --release -p dumbj-bench --bin budgets`. In the app: `scripts/benchmark-app.sh startup|typing|scroll|memory`.
- `THIRD_PARTY_LICENSES` (after dependency changes; `cargo install --locked cargo-about --features cli`): `scripts/third-party-licenses.sh`
- RPM, in `target/rpm/` (needs rpm-build, desktop-file-utils, libappstream-glib; a `fedora` podman container has them): `scripts/build-rpm.sh`
- Fuzzing (nightly, `cargo install cargo-fuzz`): `cd fuzz && cargo +nightly fuzz run -O <target>`; `cargo +nightly fuzz list` names the targets.
