<p align="center"><img src="assets/logo/dumbj.svg" width="128" alt="DumbJ logo"></p>

# DumbJ

A native, keyboard-first editor for reading and reviewing code. It has IntelliJ IDEA's navigation, look and shortcuts, but it is not an IDE: there is no build, run or debug. It opens large projects at once and navigates without a language server, the way IntelliJ's "dumb mode" does.

- Go to Declaration, Find Usages, and type and call hierarchies for Java and Kotlin, from its own index
- Optional smart mode through jdtls and kotlin-lsp
- Search Everywhere over files, symbols and actions
- Git blame, diffs and local review; GitHub pull request review with comment threads
- IntelliJ keymaps, including ones exported from IDEA

Fedora Linux (GNOME, Wayland or X11) is the main target. macOS builds and runs, but is not packaged yet.

## Install on Fedora

Build the RPM and install it:

```bash
scripts/build-rpm.sh
```

```bash
sudo dnf install target/rpm/RPMS/x86_64/dumbj-*.rpm
```

`build-rpm.sh` needs the build dependencies below, plus `rpm-build`, `desktop-file-utils` and `libappstream-glib`. Each CI run also keeps a built RPM as an artifact.

## Build from source

Install the system dependencies:

```bash
sudo dnf install git gcc gcc-c++ clang cmake mold wayland-devel libxkbcommon-devel libxkbcommon-x11-devel libxcb-devel vulkan-loader-devel fontconfig-devel freetype-devel alsa-lib-devel openssl-devel
```

Install Rust with [rustup](https://rustup.rs). The toolchain version is pinned in `rust-toolchain.toml` and installed on first build. Then build and run:

```bash
cargo run --release -- ~/path/to/project
```

## Usage

```bash
dumbj [PATH]...
```

- With a folder, DumbJ opens it as the project.
- With files only, it opens them in tabs, and the first file's folder becomes the project.
- With no path, it reopens the last project.

Files open read-only. Ctrl+Alt+Shift+P, E turns editing on for the project.

| Action | Linux | macOS |
|---|---|---|
| Search Everywhere | Shift Shift | ⇧⇧ |
| Find Action | Ctrl+Shift+A | ⇧⌘A |
| Go to Declaration | Ctrl+B | ⌘B |
| Find Usages | Alt+F7 | ⌥F7 |
| Pull Requests | Alt+8 | ⌘8 |
| Toggle Smart Mode | Ctrl+Alt+Shift+P, M | ⌃⌥⇧P, M |

[docs/KEYMAP.md](docs/KEYMAP.md) lists every action and its shortcuts. The Linux default is IntelliJ's "macOS For All" keymap; the macOS default is IntelliJ's macOS keymap.

### Smart mode

Smart mode uses language servers for more precise navigation. A server starts when:

- its binary (`jdtls` or `kotlin-lsp`) is on `PATH`,
- a JDK is found, and
- the project has the build files the server needs: Maven or Gradle for jdtls, Gradle for kotlin-lsp.

Without smart mode, DumbJ navigates with its own index.

### GitHub review

Pull request review uses the GitHub CLI's login. Run `gh auth login` once.

### Settings

Settings live in `~/.config/dumbj/settings.toml` and reload while DumbJ runs:

```toml
theme = "system"          # or "catppuccin-mocha", "catppuccin-latte"
keymap = "macOS For All"  # or "Mac OS X 10.5+", "Default for XWin", "Default for GNOME"
```

To use your own keymap, put a file exported from IDEA in `~/.config/dumbj/keymaps/` and set `keymap` to its name. It keeps DumbJ's own actions.

Set `DUMBJ_LOG=debug` to get more logging on stderr.

## Development

The project is a Rust workspace; `dumbj-ui` is the only crate that uses the GPUI UI framework.

- [docs/BRIEF.md](docs/BRIEF.md): scope, plan and the status of each feature
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): crates, data flow and design decisions
- [CLAUDE.md](CLAUDE.md): working rules and commands, including benchmarks, fuzzing and snapshot tests

Every commit passes this check:

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo nextest run
```

## Licence

DumbJ is licensed under GPL-3.0-or-later; see [LICENSE](LICENSE). The licences of its dependencies and bundled assets are in [THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES).
