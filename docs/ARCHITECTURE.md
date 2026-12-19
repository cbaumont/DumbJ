# DumbJ architecture

## Crate map

All crates live in `crates/`. Only `dumbj-ui` depends on GPUI; everything else is headless and unit-tested.

| Crate | Role | Depends on |
|---|---|---|
| `dumbj-text` | Rope buffer, typed positions, edits, nestable undo groups with every caret, atomic writes, text encodings | none |
| `dumbj-syntax` | tree-sitter parsing and highlighting; Java and Kotlin declarations, references and local scopes; statement moves, comment and bracket pairs | text |
| `dumbj-index` | Dumb navigation: index snapshot and SQLite cache, project model, Go to Declaration, usages, fuzzy search, hierarchy; `accuracy` example | syntax, text |
| `dumbj-jars` | Library sources from source jars and the JDK's `src.zip`, read in place | syntax, text |
| `dumbj-search` | Find in Files | none |
| `dumbj-vcs` | Git: `gix` for HEAD, the git CLI for the rest; line and word diffs | none |
| `dumbj-review` | GitHub GraphQL client with stoppable reads, tested against a mock server; `pulls` and `threads` examples | none |
| `dumbj-lsp` | Blocking LSP client, jdtls and kotlin-lsp presets, supervised sessions | text |
| `dumbj-actions` | Action registry, keymap XML loader, built-in keymaps and the layering of a chosen or user keymap, key dispatcher, `KEYMAP.md` generator | none |
| `dumbj-settings` | Themes as data, the settings file, per-project state (with the open tabs), recent projects, review drafts | syntax |
| `dumbj-ui` | GPUI front end | all of the above |
| `dumbj-app` | The `dumbj` binary: CLI, logging, starts the UI | ui |
| `dumbj-bench` | Synthetic Java projects and the performance-budget scenarios: the `budgets` binary and divan benches | index, syntax, text |

Planned, not created yet: `dumbj-platform`.

Outside `crates/`: `fuzz/` holds the cargo fuzz targets in a workspace of their own (nightly only), and `packaging/` the RPM spec, desktop entry, AppStream metadata and cargo about's template.

Data that ships in the binary lives at the repo root: `keymaps/` (vendored XML + `action-id-map.toml`), `themes/` (Catppuccin palettes + `roles.toml`), `assets/` (JetBrains Mono, Lucide icons). Each has a NOTICE or LICENSE naming its source and revision.

Inside `dumbj-ui`, logic that needs no GPUI types sits in plain modules (`editor_model`, `line_edit`, `tree_model`, `keys`) so it is tested without a window. The GPUI views (`workspace`, `editor`, `file_tree`, `text_input`) stay thin.

## Data flow

- **Keys.** GPUI key event → `KeyDispatcher` (strokes, chords, double-tapped modifiers) → first *enabled* `Action` → `Workspace::perform`, routed by focus. Unhandled keys go to the focused field's input method. Bindings come only from the resolved keymap: vendored XML → parent inheritance → `action-id-map.toml`; the keymap is the platform's default, the one `settings.toml` names, or a user file from the config directory.
- **Settings.** `dumbj-ui`'s `config` module reads `settings.toml` and the user keymaps into a `Config` global at start, and a background task compares their stamps (mtime and length) once a second. A change replaces the global; each `Workspace` observes it and takes the new theme and bindings. Problems are shown in the status bar, and what could be read still applies.
- **Session.** A workspace writes its open tabs, carets and active tab to the project state when a tab opens, closes or is activated, when the window loses focus and when it closes, and reads them back when the project opens. The list of recent projects is one file beside the project states.
- **Indexing.** A background walk (honouring `.gitignore`) parses files in parallel, taking unchanged files' facts from the SQLite cache (path, mtime, size), and produces an immutable `Index` snapshot that is replaced whole. A save re-indexes the saved files on top of the last snapshot; regaining focus, checkout and fetch walk again. Navigation is disabled until the first snapshot.
- **Editing and saving.** Edits go through `EditorModel` and `History`; the syntax tree is shifted at once and reparsed in the background. With several carets an edit runs at each, last to first, in one undo step. A file is decoded on load into the encoding it came in, and `.editorconfig` sets its format; a save applies the trailing-whitespace and final-newline rules as one undo step, encodes back, and writes atomically and only if the file's stamp on disk is the one last read or written; otherwise the conflict bar asks.
- **Dumb, then exact.** Every navigation action computes the dumb result. With a ready server the exact request runs in the background against a 300 ms timer: an answer in time is shown alone; a later one replaces the dumb result if the caret has not moved. Semantic tokens, inlays and diagnostics carry the buffer version they describe and are shifted by edits until fresh ones arrive.
- **Reviews.** A review is a git range. Opening a pull request fetches it under `refs/dumbj/pr/<n>/` and reviews `base...head`; the head is indexed from git objects and opens through revision paths (`<workdir>!<commit>/<path>`). Threads are block rows in the editor's display map. A comment is stored as a draft before it is posted and removed when GitHub confirms.

## Threading model

- **UI thread:** GPUI's main thread. It only handles events, layout and paint. Per-frame work is bounded by the viewport (about 0.2 ms of layout for a 100k-line file in a release build).
- **Background executor:** GPUI's thread pool, reached with `cx.background_spawn`. File reads, parsing, directory listing and search run there and report back with `entity.update`.
- **Cancellation:** background work polls an `AtomicBool` (set when the view is dropped or the query changes); `parse` and `find_all` take a `cancelled` callback. Results from a superseded search are discarded. A GitHub read is a blocking call, so it runs on its own thread and the caller stops waiting when the flag is raised (Decisions, 2026-12-07).
- **Index work** runs on the background executor. The indexer walks and parses with the `ignore` crate's parallel walker inside one background task; Find Usages and the search popups each run one background task per query. Each task has an `AtomicBool` that is set when its handle is dropped (indexing) or when a newer query supersedes it (usages, search); the indexer and `find_usages` poll it and return `None` when cancelled. Go to Declaration, Go to Implementation and Go to Super Method resolve one symbol against the immutable `Index` directly on the UI thread, because each is a single lookup. Find in Files spreads its file reads over scoped threads inside its one background task.
- No second async runtime. The job system with priorities (BRIEF §8) does not exist; each operation uses one task with its own cancel flag, as above.

## Decisions

Each entry gives the decision and why. Where a decision changes the spec, the details live in `docs/BRIEF.md` and the entry points to the section.

### 2026-11-14: Licence is GPL-3.0-or-later
DumbJ is GPL-3.0-or-later (BRIEF §7). Why: it allows adapting small pieces of Zed's GPL code, and permissive dependencies remain usable. Cost: no Mac App Store.

### 2026-11-14: Zed code may be adapted in small pieces
Small attributed pieces only, never whole crates (BRIEF §3). Why: it saves effort on proven algorithms without DumbJ turning into a Zed fork.

### 2026-11-14: Own widgets and own editor on GPUI
The component library (tool windows, tabs, tree, splitter, popups, diff view, gutter) and the editor (text layout, carets, IME, folding, inlays, inline threads) are written in-house on GPUI primitives. Longbridge's `gpui-component` (Apache-2.0) is a reading reference, not a dependency, so that only one fast-moving GPUI-coupled dependency has to stay in step with our pin.

### 2026-11-14: CI is GitHub Actions in a Fedora container
Remote: `github.com/cbaumont/DumbJ`. Jobs run in a `fedora:latest` container with GPUI's system deps: fmt, clippy (`-D warnings`), nextest, cargo-deny and a build, cached with `Swatinem/rust-cache`. Every push also runs the performance budgets, a minute of each fuzz target, the RPM build, and a macOS job on GitHub's runner. The real-repo accuracy benchmark runs nightly and on demand, not on every push.

### 2026-11-14: Toolchain via rustup
The toolchain is installed with user-local rustup so that `rust-toolchain.toml` pinning applies. GPUI's system deps and `mold` come from dnf.

### 2026-11-14: Screenshots via headless sway + grim
Milestone screenshots come from DumbJ running under a headless sway (wlroots) compositor, captured with `grim`. This also covers 1.25× and 1.5× output scales and works in CI. GNOME-specific checks (IBus, Mutter fractional scaling) stay manual.

### 2026-11-14: Tags index stored in SQLite
The on-disk cache of per-file facts uses SQLite via `rusqlite` (bundled), keyed by path, mtime and size, and is rebuilt when corrupt or written by another schema version. Navigation and search run on the in-memory `Index` built from it.

### 2026-11-14: Other revisions are read from git objects
Diff sides, PR heads and bases are served by a read-only "revision filesystem" backed by `gix`, which reads git objects directly. The working tree is never checked out for review. Navigation from such a revision stays in it and opens read-only tabs with a revision badge. "Open working-tree version" is an explicit action.

### 2026-11-14: PR refs go in a private namespace
PR refs go under `refs/dumbj/pr/<n>/` (BRIEF §4.5). Why: the objects must survive gc without cluttering the user's branches the way local branches would, and FETCH_HEAD loses them on restart.

### 2026-11-14: IDEA-style autosave, undo only
Autosave like IDEA, with undo and git as the only safety net (BRIEF §2.5). Why: IDEA muscle memory, and a local-history feature is out of scope for a reading tool.

### 2026-11-14: Library sources via a global source-jar class index
Every `*-sources.jar` under `~/.gradle/caches/modules-2/` and `~/.m2/repository/` is indexed by class name and read in place through `lib.jar!/pkg/File.kt` paths, never extracted. The version the build files pin (`libs.versions.toml`, `build.gradle(.kts)`, `pom.xml`) opens directly; otherwise a chooser lists the versions. Amended 2026-11-15: the index lives in memory, not on disk, because listing 209 jars' entries takes 0.2 s in the background at start-up. Multiplatform jars without package directories are named from each file's `package` line. Amended 2026-11-15: the JDK's `src.zip` is indexed the same way.
Amended 2026-12-06: Kotlin files are also listed by package, so unqualified calls reach top-level functions and properties. `JarIndex::top_level` reads a package's files when asked and parses only the signatures of column-one declarations naming the symbol; whole files took 5 s for `kotlin.collections` across three stdlib versions, signatures take about 25 ms and find the same declarations. The index supplies Kotlin's scopes and the argument shapes (`library_function`), `LibraryFunction::select` narrows overloads with the project's rules, and an `expect` declaration gives way to its `actual`. Amended again the same day: a qualified Kotlin call whose library class does not declare the member (`x?.let`, `s.uppercase()`) looks for extensions of that name in the same scopes. An extension on the receiver's own type beats a generic one (`T.let`), a scalar receiver rules out extensions on other scalars, and an unknown receiver offers every extension in a chooser. Only when no extension fits does it fall back to the class, as before, since a Java member may be inherited. Why: the class fallback sent `x?.let` to `String`, a wrong jump. Telling `Iterable.map` from `Sequence.map` still needs supertypes of library classes, which the jar index does not hold, so those end in a chooser.

### 2026-11-14: HTTP is blocking ureq, no tokio
The review crate makes GitHub calls with blocking `ureq` (rustls) on background threads driven by GPUI's executor. No async runtime is added.

### 2026-11-14: Per-project state in XDG dirs
Index caches go in `$XDG_CACHE_HOME/dumbj/` and are safe to delete. Layout, bookmarks, viewed flags, review notes and pending comments go in `$XDG_STATE_HOME/dumbj/projects/<id>/`, where `<id>` is a hash of the canonical repo path plus its root commit. Nothing is written inside the repo.

### 2026-11-14: One process, one window per project
A single process hosts every open project, one window each, sharing the jar index, the LSP pool and settings.

### 2026-11-14: Accuracy corpus as pinned SHAs
A manifest lists about 4 OSS JVM repos at fixed commits, shallow-cloned and cached in CI. Expected Go to Declaration targets live as TOML in this repo. Unit and snapshot tests use small hand-written fixture projects.

### 2026-11-14: GPUI spike result: pass
Measured on Fedora 45 with the M0 window, not a throwaway prototype.
- **Scrolling a 100k-line Java file:** on the GNOME Wayland session, debug build: median frame 10.0 ms, p95 10.3 ms, which is the display's refresh interval. DumbJ's own layout cost per frame is 0.2 ms median, 0.9 ms p99 in a release build. Pass. Re-measure with `scripts/benchmark-app.sh scroll`.
- **Fractional scaling:** crisp at 1.25× and 1.5× under headless sway (`wp_fractional_scale_v1`). Mutter's fractional scaling is a manual check. Pass.
- **X11:** renders and takes input through Xwayland. Pass.
- **Keymap capture:** GPUI delivers modifier-only changes (double Shift is detected by our dispatcher), plain key-downs for chords, and every modifier combination tried (Ctrl+Shift+], Alt+1, Ctrl+Shift+F12, Alt+Shift+G, Alt+Up, Ctrl+Alt+Shift+8). Pass, with the layout caveat below.
- **Popup and docked panel in IDEA's look:** Go to Line popup and Project tool window built from GPUI primitives. Pass.
- **IME:** text fields implement GPUI's input handler (`zwp_text_input_v3` on Wayland, XIM on X11) and handle committed text and pre-edit. Checked by hand with IBus on GNOME Wayland. Pass.

### 2026-11-14: GPUI pinned to the Zed v1.28.1 commit
`gpui` and `gpui_platform` come from `github.com/zed-industries/zed` at `e8bc16ac…` (tag v1.28.1). The crates.io release (0.2.2) no longer builds: its `xattr 0.2.3` dependency needs a constant that current `libc` removed. A release tag is the most-tested revision available.

### 2026-11-14: Our own key dispatcher, not GPUI's keymap
Key matching lives in `dumbj-actions::KeyDispatcher`, fed from one `capture_key_down` listener on the window root. Why: IntelliJ lets several actions share a shortcut and picks by context, double-tapped modifiers are not expressible in GPUI's keymap, and the logic is testable headless and survives GPUI API churn.

### 2026-11-14: Shifted symbols assume a US layout for now
GPUI reports Ctrl+Shift+] as `ctrl-}` with Shift cleared, while keymaps name the physical key. `keys.rs` maps shifted US symbols back (`}` → Shift+`]`). On other layouts those few bindings (brackets, digits with Shift) may not match. Plan: use the key's unshifted keysym once GPUI exposes it, or upstream that.

### 2026-11-14: The vendored XML decides: Find Next is Ctrl+G
BRIEF §6.1 and the plugin README give Ctrl+Alt+G, but the plugin's XML lists `FindNext` twice (F3, then Ctrl+G) and IntelliJ keeps the later entry, so Ctrl+G it is. It shares Ctrl+G with Select Next Occurrence; the dispatcher's "first enabled action" rule resolves that. The loader also reproduces IntelliJ's `MacOSDefaultKeymap`: keymaps named `Mac OS X…` swap Control and Meta in what they inherit.

### 2026-11-14: Caret and text-editing keys are actions too
Arrow keys, Home/End, selection, clipboard, Enter and Escape are registered actions (`Scope::Text`) bound from `EditorLeft`, `$Copy` and so on, rather than hard-coded in widgets. The focused component (editor, text field, tree) interprets them.

### 2026-11-14: Kotlin grammar is tree-sitter-kotlin-sg
Evaluated in M1a on 1,531 Kotlin files (5.9 MB) from kotlinx.coroutines, Now in Android and Moshi with a since-removed evaluation example:

| Grammar | Files with errors | Bytes inside ERROR nodes | Speed |
|---|---|---|---|
| `tree-sitter-kotlin-sg` 0.4 (fwcd grammar, ast-grep fork) | 26 (1.7%) | 0.29% | 4.6 MB/s |
| `tree-sitter-kotlin-ng` 1.1 (tree-sitter-grammars) | 21 (1.4%) | 1.70% | 3.6 MB/s |

`-sg` wins: its errors stay local, while `-ng` loses whole class bodies (`Channel.kt`, `JsonReader.kt`). `-sg` also ships highlight and tags queries. Its known gap is an annotated function type as a parameter type (`content: @Composable () -> Unit`), common in Compose code; a test pins it so we notice when upstream fixes it, and symbol extraction must tolerate ERROR nodes. The two grammars export the same C symbol, so only one can be linked: `-ng` sits behind the `kotlin-ng-eval` feature for re-running the comparison. Highlight queries are vendored into `crates/dumbj-syntax/queries/` and tuned.

### 2026-11-14: Only LF ends a line
`ropey` is built without its Unicode line-break set, and `dumbj-text` treats a CR before LF as part of the break. Why: line numbers must agree with git, tree-sitter and LSP.

### 2026-11-14: cargo-deny tolerates unmaintained crates that GPUI pulls in
`unmaintained = "workspace"`: an unmaintained-crate advisory fails CI only for our direct dependencies. Vulnerability advisories and yanked crates always fail. Git sources are allowed only from `zed-industries` and `gfx-rs`.

### 2026-11-15: Dumb jump rule
Go to Declaration ranks candidates into tiers (local, scope, same file, explicit import, same package, wildcard import, same module, repo) and jumps only when exactly one candidate is in the best tier, its kind fits the reference, and nothing in the lookup was a guess; otherwise it opens a chooser sorted by rank. The accuracy benchmark measures this.
- A receiver that is a call result has the callee's return type; a local without a written type has the type of its initialiser; a type parameter is not a type.
- A Kotlin extension jumps directly when the receiver's type is known and the file can see the extension (imported or same package), and stays a guess otherwise. Its extension receiver acts as an implicit `this`. A member beats an extension of the same name.
- An interface gives way to a same-named factory function.
- Receivers of unknown type stay guesses. That includes `Any` and `Object` (smart casts) and lambda parameters without a written type.
Why: a wrong jump is worse than a chooser, but choosers where a human sees one obvious target make navigation slow; the benchmark shows these cases are decided safely.

### 2026-11-15: Overloads are picked conservatively
Overloads and Kotlin constructors are narrowed by the call's arguments: count, named arguments, defaults, `vararg` and a trailing lambda. Types remove a candidate only where a mismatch is certain, because library types are invisible to the index and a guess about them would produce wrong jumps. Among the survivors, a single overload whose parameter types equal the argument types wins; anything else stays a chooser. Why: a wrong jump is worse than a chooser (CLAUDE.md), and dropping the true overload because a library type looked different is the likeliest way to get one.

### 2026-11-15: Kotlin expect and actual are one target, paired by path
An `expect` declaration and its `actual`s count as one target; the `actual` in the source set the reference is written in wins, otherwise the `expect`. Declarations are paired by qualified name, extension receiver and parameter types, and the source set is found by the path the `actual` shares with the `expect` (`select_platform` in `resolve.rs`), not by evaluating the build's source-set configuration. Why: the project model never runs Gradle (BRIEF §5.1), and the directory names (`commonMain`, `jvmMain`) carry the information needed.

### 2026-11-15: The nightly benchmark fails on any wrong jump
`.github/workflows/accuracy.yml` runs the benchmark nightly and on demand, caches the corpus by the hash of `corpus/manifest.toml`, and fails on a malformed case or on any wrong jump. It does not fail on a lower percentage. Why: the jump rule says a wrong jump is worse than none, so one is a regression, while the correct and chooser counts are expected to move as the engine improves.

### 2026-11-16: Editing design
- **Edits extend to several carets.** The model's operations take and return edits in a form that extends to multi-caret and column selection.
- **The tree is shifted, then reparsed.** An edit shifts the existing tree at once and a background incremental parse replaces it. Why: parsing on the UI thread would break "never block the UI thread" on large files, and dropping the tree until the parse finishes makes highlighting flicker on every key.
- **The input method sees one line.** Offsets given to the platform are UTF-16 units within the caret's line. Why: whole-document UTF-16 offsets cost a scan of the file per keystroke.
- **Autosave triggers:** tab switch, window deactivation, tab close, quit, and 15 s idle (IDEA's default). There is no Save action; the tab shows a dot while a file is modified.
- **Disk conflicts are never resolved silently.** A save never overwrites a file whose stamp changed; the user picks "Reload from disk" (undoable) or "Keep my edits". No three-way merge.
- **Files that cannot round-trip are read-only:** library sources inside jars, and files that are not valid UTF-8 (other encodings are not supported yet).
- **Formatting follows the file:** the line ending and the indent unit are detected from the file's first 2000 lines.

### 2026-11-16: Git status comes from the git CLI, objects from gix
`dumbj-vcs` reads refs and blobs with `gix` (default features off, `sha1` only) and runs `git --no-optional-locks status --porcelain=v2` for the changed-file list. Why: the CLI applies ignore rules, the index and rename detection exactly as the user's git does, and `--no-optional-locks` keeps it from writing to the repository; BRIEF §3 allows the CLI where gix is weaker. `gix` adds about 60 crates; a clean debug build of the workspace took 1 min 47 s with it on the development machine (not measured without).

### 2026-11-16: Revisions other than HEAD are read with the git CLI
`Repository::text_at`, `resolve`, `merge_base`, `changed_files` and `log` run `git --no-optional-locks` (`rev-parse`, `cat-file`, `diff`, `log`); only HEAD's blobs go through `gix`. Why: revision syntax (`HEAD~2`, tags, prefixes), rename detection and log filters behave exactly as the user's git does, and the gix equivalents would need features that are switched off to keep the dependency small.

### 2026-11-16: The diff viewer is two real editors
A diff tab shows two `EditorView`s side by side, the revision on the left (read-only) and the working file on the right, without filler lines, as IDEA does. The workspace computes the hunks in the background from both buffers, gives each editor its `DiffMarks` (line bands, changed words, gap lines) and keeps the scroll positions level by mapping the top line through the hunks. Why: navigation, search, folding and selection work on both sides for free, and the right side stays editable. The right editor is the same entity as the file's own tab, so unsaved text and undo history are shared; the cost is that the two tabs also share a scroll position. Ctrl+D (`Compare.SameVersion`) opens the diff from the Project tree only, because the same shortcut is Duplicate Line in the editor.

### 2026-11-16: DumbJ's own actions live in keymaps that extend the vendored ones
`keymaps/dumbj-linux.xml` ("DumbJ", parent "macOS For All") and `keymaps/dumbj-macos.xml` ("DumbJ macOS", parent IntelliJ's macOS keymap) are the default keymaps. They bind actions IntelliJ does not have, under `DumbJ.*` ids, in the same XML format, so one loader, one id map and one remapping mechanism serve both kinds. A test fails if one of their shortcuts is taken by any action of the parent keymap, mapped or not.

### 2026-11-16: Local review state
A review is a range in git's syntax (`base`, `base..head`, `base...head`); the working tree is the head when none is given. Viewed marks and notes are kept in the project state (`dumbj_settings::Review`), outside the repository, one review per project: starting a review of another range replaces it. A viewed mark stores the blob id of the file's head side (`Repository::content_ids`, which hashes working files without writing objects), so the file is unviewed again once that content changes. Notes are exported by copying Markdown to the clipboard. Why: DumbJ never writes inside the repository (BRIEF §2.5).

### 2026-11-16: Checkout and fetch are the only git writes, done through the CLI
`Repository::checkout` runs `git switch` (with `--track` for a remote-tracking branch that has no local branch yet) and `fetch` runs `git fetch --all --prune` with `GIT_TERMINAL_PROMPT=0`, so it fails rather than waits for a password. Every open file is saved, on the UI thread, before checkout starts, so git sees the user's last edit and refuses rather than overwrites; DumbJ never passes `--force` or stashes. After either, the workspace refreshes the repository, the Project tree, the open editors (from disk), the log and the index.

### 2026-11-16: Annotate is read at HEAD and mapped through the change markers
Blame runs on HEAD's version of the file (`git blame --porcelain HEAD`), not on the buffer, and each buffer line takes the annotation of the HEAD line the change hunks map it to; added and modified lines stay blank. Why: blaming the working file would need the buffer written to disk or fed through `--contents`, and the hunks are already computed for the gutter markers.

### 2026-11-16: GitHub sign-in reuses the gh CLI
M3 takes the GitHub token from `gh auth token` instead of implementing the device flow or storing tokens. Why: `gh` handles hosts, scopes and keyring storage, and it keeps credentials out of DumbJ. BRIEF §4.5's own sign-in (tokens, device flow, several accounts) is deferred.

### 2026-11-16: M3 design (GitHub review)
- **API: GitHub GraphQL over blocking `ureq`**, in a new headless crate `dumbj-review`, with `serde_json` for the payloads. This confirms the 2026-11-14 HTTP decision. Why not `gh api`: review threads, pending reviews and viewed state need many calls, a child process per call is slow and hard to cancel, and BRIEF §10's mock GitHub server needs a client whose endpoint can be pointed at `127.0.0.1`. `gh` stays the source of the token only.
- **PR refs are a fetch.** Opening a PR runs `git fetch <remote> +refs/pull/<n>/head:refs/dumbj/pr/<n>/head` and fetches the base commit into `refs/dumbj/pr/<n>/base`. This writes refs and objects under `.git`, which the read-only rule allows as a fetch (BRIEF §2.5, §4.5); nothing in the working tree, the index or the user's branches changes. "Prune review refs" deletes `refs/dumbj/pr/`.
- **A PR is a local review** of `refs/dumbj/pr/<n>/base...refs/dumbj/pr/<n>/head`, plus the PR's number and host in the review state. The M2 review window, diff viewer and viewed marks are reused.
- **The PR head is indexed from git objects, not checked out.** `dumbj-index` builds a second `Index` for the head commit: files that are identical in the working tree reuse the facts of the working-tree snapshot, the rest are read with `git cat-file --batch` and parsed. Its files carry virtual paths (`<workdir>!<commit>/<path>`, in the manner of the jar paths), which open as read-only revision tabs. Why: the 2026-11-14 decision that reviews never touch the working tree stands, and BRIEF §4.5 wants navigation across the whole head. PR checkout as a branch switch is not offered in M3.
- **Inline threads are block rows in the editor's display map.** The fold map that turns buffer lines into display rows also carries blocks: a block sits below a buffer line and takes a whole number of rows, which the editor paints itself (author, wrapped body, state). Why whole rows: scrolling, the scrollbar and diff scroll sync all count rows already.
- **Pending comments live in the project state** next to the local review (`dumbj_settings::Review`), are written before any network call and are removed only when GitHub confirms the submitted review.

### 2026-11-16: Review and Pull Requests are separate tool windows
The left stripe has a Review button (Alt+0) and a Pull Requests button (Alt+8); Commit and Services, which IntelliJ binds there, do not exist in DumbJ, so `keymaps/dumbj-*.xml` unbinds them. Review shows the changed files of a local review, or a Start Review button. Pull Requests shows the list (filters, search) until a pull request is opened, then its changed files; `‹` or Backspace goes back to the list and Escape in the list returns to the files. There is still one review at a time: opening a pull request replaces a local review and the reverse. The pull request actions are two-stroke chords under Ctrl+Alt+Shift+P (`P` list, `O` open in browser), because nearly every single Ctrl+Alt+Shift letter is bound in one of the vendored keymaps and that prefix is free in all of them.

### 2026-11-16: Menus are lists of actions
The menu bar and the editor's context menu (`workspace/menu.rs`) hold nothing but `Action`s: titles and shortcuts come from the registry and the bindings, what can run is `is_enabled` at the moment the menu opens. The bar lists every window action (a test fails when one is missing) and greys out what cannot run; the context menu shows only what can. While a menu is open it takes the keys (arrows, Enter, Escape, through the keymap). In a diff opened from a review the gutter offers a `+` on the hovered line, which runs Add Comment or Add Note. Mouse input cannot be simulated in the headless screenshot setup (no virtual pointer), so the right click, the bar clicks and the `+` are checked by hand only; the menus themselves are checked through their keyboard actions.

### 2026-11-16: Comments are written in a scratch editor and sent through drafts
The comment field is an `EditorView` over a buffer that belongs to no file (`EditorView::scratch`): multi-line editing, undo and Markdown highlighting come for free. Sending stores a `DraftComment` in the project state first, then posts it (`Client::post_comments`: the pending review is started when needed; "send now" publishes the comment in a review of its own, unless a pending review exists, which GitHub would attach it to anyway). A draft is removed only when GitHub confirms; a refused one stays in the diff as "not sent yet" and reopens on click. Enter must insert a line break and every Enter combination with one or two modifiers is bound in the vendored keymaps, so Send is Ctrl+Alt+Shift+Enter.

### 2026-11-16: M4 design (smart mode)
- **`dumbj-lsp` is blocking and thread-based.** One reader thread per server parses `Content-Length` frames and routes responses to waiting requests over channels; writes go through a mutex on the child's stdin. Callers block on a background-executor thread, as the GitHub client does. Why: no second async runtime (BRIEF §8.1). Dropping a request handle sends `$/cancelRequest`.
- **Protocol types come from `lsp-types`** (MIT) instead of hand-written structs: M4 uses some twenty requests and their capabilities, and hand-copies of the specification are where field-name bugs come from.
- **Positions are converted at the boundary only.** `dumbj-lsp` turns `ByteOffset`/`Point` into UTF-16 `Position`s against a line's text and back; nothing else sees UTF-16 (BRIEF §8.1).
- **A server starts only when its binary is on `PATH`, a JDK is found and the project has its markers** (`jdtls`: Maven or Gradle build files; `kotlin-lsp`: Gradle build files), and can be switched off per project in the project state. Its workspace data goes under `$XDG_CACHE_HOME/dumbj/lsp/<project-id>/`; jdtls is told not to generate metadata files at the project root, so nothing is written inside the repository.
- **Dumb stays the engine of record.** Every navigation action computes the dumb result as before; with a ready server it also asks for the exact one off the UI thread. An answer within 300 ms is used alone; after 300 ms the dumb result is shown and replaced when the exact one arrives (BRIEF §4.3.1). Revision paths, library files and scratch buffers never go to a server. A crashed or hung server is restarted with backoff (1 s doubling to 60 s, five tries) and the project is `dumb` meanwhile.
- **Documents are synchronised in full.** `didOpen` for each open working-tree editor, `didChange` with the whole text 300 ms after typing stops, `didClose` with the tab. Why: both servers accept full sync, the files are source files of ordinary size, and incremental sync buys nothing a reader notices.

### 2026-11-17: What the live servers taught (M4)
- **jdtls gets the newest JDK found** in `JAVA_HOME`, `PATH`, sdkman's candidates and `/usr/lib/jvm`. Why: a snapshot required JDK 25 while documenting 21 as its minimum; the newest JDK satisfies both. kotlin-lsp keeps the user's `JAVA_HOME`, since it bundles its own runtime and the JDK is for the project.
- **jdtls's metadata redirection is a JVM argument.** `-Djava.import.generatesMetadataFilesAtProjectRoot=false` goes through `--jvm-arg`; as an initialization option alone, jdtls still wrote `.project`, `.classpath` and `.settings` into the project.
- **Build-tool imports still write their own caches into the project:** `target/classes` (m2e, for Maven projects) and `.gradle/` (Gradle's project cache, when kotlin-lsp imports). These are what the user's own builds create and are normally ignored by git, but they break BRIEF §2.5's "never write inside the repo" for smart mode. Smart mode can be switched off per project (Ctrl+Alt+Shift+P, M). Accepted: they are folders the user's own builds create anyway.
- **Servers are told about files changed on disk** (`workspace/didChangeWatchedFiles`): whenever the index is rebuilt or a server process connects, the stamps (modification time, length) of source and build files are compared with the list last sent to that server, kept in `<lsp data>/<server>.files`. Why: without it jdtls never saw files created by a branch switch, even after a restart. A missing list means the server has just imported everything, so nothing is sent.
- **Types the protocol crate gets wrong are our own.** lsp-types 0.97 declares `TypeHierarchyItem.tags` as one tag; `dumbj_lsp::TypeItem` and its three requests replace it. Other servers' answers are decoded with lsp-types until a live check shows otherwise.
- **Non-LSP output on stdout is skipped** between messages, since jdtls prints start-up errors there.

### 2026-11-17: Single dumb lookups stay on the UI thread
Go to Declaration, Implementation and Super Method, Quick Definition's target and the dumb type tree resolve on the UI thread. Why: measured in a release build on the four corpus projects (kotlinx-coroutines, moshi, nowinandroid, petclinic-microservices), resolving the reference with its library targets takes at most 1.1 ms and listing implementations at most 1.7 ms, well under a frame; moving them would mean copying the tree and buffer and ordering late answers for no visible gain. Everything that can take longer stays in the background: Find Usages and callers (up to 1.25 s there), gutter marks, building the subtype map, and reading files for the popups. Revisit if a lookup is ever seen over a few milliseconds.

### 2026-12-05: Saves re-index only the saved files
A save re-indexes the saved files into a new snapshot instead of rerunning the walk, and a walk reuses the previous snapshot's facts instead of reloading the cache. Why: every save and every return to the window loaded the whole cache and stat-ed every file, about 110 ms of background work on a 5,000-file project; a save now costs about 35 ms and a walk about 50 ms. The indexer owns its last snapshot, so a result the workspace drops (a newer refresh replaced it) cannot leave the stamps and facts out of step. A saved file the index does not yet list waits for the next walk, which knows what is ignored.

### 2026-12-06: Editing is off until the user turns it on
Files open read-only; a per-project switch (`editing` in the project state) lets edits through, and every editor of a working-tree file follows it, including the right side of a diff. Library files, revisions and deleted files stay read-only either way. Why: DumbJ is for reading and reviewing, so a stray keystroke should not change a file that autosave would then write. The switch shares IntelliJ's `ToggleReadOnlyAttribute` id, which has no default shortcut; Ctrl+Alt+Shift+E clashes with Find Text in IntelliJ's keymaps, so it sits under the Ctrl+Alt+Shift+P chord beside the smart-mode switch.

### 2026-12-06: GNOME's shortcuts are avoided in the keymap, not in a dialog
Actions whose shortcut a stock Fedora GNOME takes (Find Usages, Show Usages, Next / Previous Method, Next / Previous Change, Quick Definition's Alt+Space) get a second shortcut in `keymaps/dumbj-linux.xml`, and a test checks that keymap against a vendored list of stock Fedora GNOME shortcuts (BRIEF §6.3). Why: those keys never reach the app, and a first-launch dialog only helps users who do not know their own setup.

### 2026-12-07: Settings are one TOML file, polled
`$XDG_CONFIG_HOME/dumbj/settings.toml` holds `theme` (`system`, `catppuccin-mocha`, `catppuccin-latte`) and `keymap` (a keymap's name); user keymaps are `keymaps/*.xml` beside it. The files are polled once a second off the UI thread and compared by mtime and length. Why polling: two small files do not justify a file-watcher dependency, and editors that save by renaming defeat a watch on the file itself. An unknown key or a bad value is reported and the rest of the file applies, so a typo never throws the whole configuration away. Per-project switches (smart mode, editing) stay in the project state: they are answers about one checkout, not preferences.

### 2026-12-07: A chosen or imported keymap keeps DumbJ's own actions
DumbJ's actions (review, smart mode, the Ctrl+Alt+Shift+P chord) live in three layers, one per family of IntelliJ base keymaps: `dumbj-linux` on macOS For All, `dumbj-macos` on Mac OS X 10.5+, `dumbj-default` on the Default family. Choosing a base by name selects its layer, and a user keymap whose parent is a base is re-parented onto that base's layer. Why: a keymap exported from IDEA inherits from an IntelliJ keymap and knows nothing of DumbJ's actions; without the layer, importing one would unbind every review action. Tests check each layer for clashes with its base.

### 2026-12-07: A session is the open tabs, restored without their unsaved state
The project state lists the open tabs with their carets, the active tab and whether the left tool window is hidden. Files that no longer exist are dropped on restore; diffs, revisions and library files are not restored. Starting with no path reopens the most recent project. Why this is enough: autosave means there is no unsaved text to keep, and a review is restored from its own state.

### 2026-12-07: GitHub reads are abandoned, not aborted
`Client::stopped_by` runs the blocking request on its own thread and returns `Cancelled` to the caller within 25 ms of the flag; the thread ends by itself, at the latest at the 30 s timeout. Only reads use it. Why not abort: blocking `ureq` has no handle to interrupt a request (2026-11-14, no async runtime), and a write that is "cancelled" after it left may still have happened, which is worse than waiting for it.

### 2026-12-13: Several carets live in the model, and each edit runs once per caret
`EditorModel` keeps the primary caret as before and the others in a list; an edit or motion runs the single-caret code at each caret from last to first, shifting the carets already done, inside one undo group whose step remembers every caret before and after. Line actions run once per line. Carets that meet merge. Move Line and Move Statement are disabled with several carets. Why: every single-caret editing rule (auto-indent, pairs, comments) works with several carets without a second implementation, and undo puts all the carets back.

### 2026-12-13: Column selection is several carets, one per line
Column mode makes Shift+motions grow a rectangle in character columns and turns it into one cursor per line, clamped to the line end; the carets then edit like any others. No virtual space past line ends, and tabs count as one column. Why: no second selection kind in the model or the painter, and it is how IDEA behaves with virtual space off, its default.

### 2026-12-13: Move Statement trusts the syntax tree only when it is current
Statement moves use tree-sitter units (declarations, statements, members, with the comments above them) inside a known container, and do nothing while the tree was parsed from an older version of the buffer, or when the statement is the first or last of its block. Files without a tree move lines. Why: the tree lags the text by one background parse, and moving the wrong span is worse than not moving.

### 2026-12-13: A file is saved in the encoding it was read in, or not at all
Decoding takes a BOM first, then `.editorconfig`'s `charset`, then UTF-8, then windows-1252, which accepts any byte. The save encodes back into the same encoding; a character it cannot hold refuses the save with a status message instead of writing a lossy file. Why: a reading tool must never corrupt a file it did not mean to change, and windows-1252 is the most common non-UTF-8 encoding in old Java sources.

### 2026-12-13: EditorConfig applies on load and at save, sparing the caret line
Indent style and size, tab width, line endings and charset are read when the file opens; trimming trailing whitespace and adding the final newline happen at save, as one undo step, and skip the caret line as IDEA does. Why: trimming the caret line on autosave would eat the space the user just typed.

### 2026-12-19: Budgets are checked headless on every push; the app is measured locally
`dumbj-bench`'s `budgets` binary runs each §7 budget on generated Java (a 10k-line file, a 200k-file index, a 1M-line project) through the same crates the UI calls, prints a table to the job summary, and fails CI when a row is over budget. Memory is the peak RSS of a child process that only indexes. Start-up, key-to-paint latency, scrolling and the whole app's memory need a window, so `scripts/benchmark-app.sh` measures them in the app (`DUMBJ_*_BENCHMARK`), locally or under a headless sway. Why: CI runners have no GPU or display to time frames on, and the headless scenarios are the UI-thread work that decides those numbers.

### 2026-12-19: Tree walks keep their own parent stack
Fold regions match node kinds by id and take lines from tree positions, and parameter highlighting resolves each scope once per screen, with both walks keeping the parents they passed. Why: tree-sitter's `Node::parent` searches down from the root, which made opening a long class cost 58 ms in folds and 19 ms in highlighting; now about 5 ms each, with output identical on the corpus.

### 2026-12-19: Search Everywhere searches in parallel parts with one matcher per part
Files are split into parts of at least 4096 over up to 8 scoped threads; each part reuses one `FuzzyMatcher`'s buffers and keeps only its best hits, and the parts merge under a total order (score, name, target). Why: 445 ms to 31 ms at p95 on 200k files, and the total order keeps results identical to the single-threaded search.

### 2026-12-19: Fuzz targets reach the parsers through a `fuzzing` feature
`fuzz/` has four targets: git output (every parser of the CLI's output), LSP framing, LSP positions (checking offsets stay in bounds, on character boundaries, and convert back), and keymap XML with key strokes. `dumbj-vcs` and `dumbj-lsp` expose their crate-private parsers only under the `fuzzing` feature. Why: the parsers stay private to the crates, and the fuzz crate builds on nightly without putting nightly in the main workspace.

### 2026-12-19: The RPM packages a release build; it is not built inside rpmbuild
`scripts/build-rpm.sh` builds the app with cargo and packages it with `packaging/dumbj.spec`: the binary (which carries its fonts, icons, themes and keymaps), the desktop entry, AppStream metadata, hicolor icons, `LICENSE` and `THIRD_PARTY_LICENSES`. The spec requires by soname the libraries GPUI loads at run time (Vulkan, EGL, Wayland), which rpm's generator cannot see. Why: GPUI is a git dependency, so building in rpmbuild would need a vendored source tarball, and a package for Fedora's own repositories is not a goal yet.

### 2026-12-19: macOS is built, tested and started in CI, nothing more
The `macos` job runs clippy and the tests on `macos-latest` and starts the app with `DUMBJ_STARTUP_BENCHMARK`, which quits after the first paint. There is no bundle, signing or DMG yet; `assets/logo/dumbj.icns` is ready for the bundle. Why: it keeps the code from drifting Linux-only while macOS packaging waits.
