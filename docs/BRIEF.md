# Project brief: DumbJ — a code-reading and code-review editor inspired by IntelliJ IDEA

> Name: **DumbJ**, a joke on IntelliJ. It also fits IntelliJ's "dumb mode" (navigation that works before indexing finishes), which is how this editor works without a language server.

## 1. What you are building

A fast, native desktop **text editor built for reading, navigating and reviewing code**. Its UX, visuals and keyboard model are modelled on JetBrains IntelliJ IDEA.

It is **not an IDE**. Leave these out entirely: build systems, run/debug configurations, a debugger, project SDK setup, refactorings that rewrite code across files, code generation, and a plugin marketplace. Editing is supported and should feel good, but it comes second. The product exists to make it fast and pleasant to understand an unfamiliar codebase and to review changes to it.

**Target platforms:** Fedora Linux (Workstation, GNOME, Wayland first, X11 second) is the only required target for v1. The architecture must not block **macOS** and **other Linux distributions** (Ubuntu/Debian, Arch; AppImage packaging) later. Windows is not planned, but don't make choices that rule it out without a good reason.

## 2. Guiding principles

1. **Navigation is the product.** Every symbol should be one keystroke from its definition, usages, implementations and history.
2. **Keyboard first, IntelliJ muscle memory.** A long-time IDEA user should feel at home straight away. On Linux the default keymap is **"macOS For All"** (IntelliJ's macOS keymap with ⌘ rebound to non-⌘ keys). On macOS it is IntelliJ's standard macOS keymap. Muscle memory carries over between the two platforms (Section 6).
3. **Fast on big repos.** Opening a 1M-line monorepo must not freeze the UI. All indexing, parsing, git and LSP work happens off the UI thread and can be cancelled.
4. **Dumb first, smart when possible.** DumbJ must be useful on any checkout instantly, with nothing installed and no build: tree-sitter powers highlighting, structure and heuristic navigation for every language. Language servers are an **optional precision layer**, started only when one is installed and the project looks ready for it (e.g. `settings.gradle(.kts)`/`pom.xml` for jdtls and kotlin-lsp). The UI always shows which mode a result came from (Section 4.3.1).
5. **Read-mostly, never lose data.** Opening, navigating and reviewing never modify files on disk. Edits autosave like IDEA (on focus loss, tab switch and idle), can be undone, and are written atomically (temp file, fsync, rename). There is no local-history snapshot; undo and git are the safety net. A file changed on disk while it has unsaved edits gets a reload/merge prompt. Library jars, past revisions and diff base sides are always read-only.
6. **Portable core, thin platform layer.** All OS-specific code sits behind small interfaces (file watching, clipboard, keychain, fonts, menus, packaging).

## 3. Technology

The stack is **Rust + GPUI, native desktop**, with these components:

- **Language:** Rust (stable).
- **Text model:** rope (`ropey` or equivalent) with incremental edits.
- **Parsing / highlighting / structure:** `tree-sitter` with per-language grammars and query files (highlights, locals, tags, folds, indents).
- **Semantic navigation:** a built-in **LSP client** (`lsp-types` + your own JSON-RPC transport). Language servers are discovered on `PATH` and configured per language (v1: **jdtls** for Java and JetBrains' **kotlin-lsp** for Kotlin; others later: rust-analyzer, gopls, typescript-language-server, basedpyright, clangd…). Never bundle them.
- **Fallback symbol index:** a tree-sitter "tags" index stored on disk (SQLite or a similar embedded store) so Go-to-Symbol and Find Usages still work without a language server.
- **Text search:** ripgrep's libraries (`grep-searcher`, `ignore`) so `.gitignore` is respected.
- **Git:** `gitoxide` (`gix`) where it supports the operation, falling back to the `git` CLI for anything it doesn't.
- **UI: native, GPU-rendered, using GPUI** (Zed's UI framework, Apache-2.0, Linux + macOS). No web view, no Electron, no Tauri.
  - **Pinning:** GPUI's API changes and it is published from the Zed repo, so pin it to a specific git revision (or crates.io version if one is available) and upgrade deliberately, never on the fly. Wrap GPUI in the `ui` crate only; no other crate may depend on it.
  - **Widgets:** build DumbJ's own small component library on top of GPUI (tree view, tabs, splitter, tool window, popup/list chooser, diff view, gutter). Zed's code and `gpui-component` can be used for reference. DumbJ is GPL-3.0-or-later, so small adapted pieces of Zed code (an algorithm, a function) are allowed, each with a header comment naming the source file and revision. Never vendor Zed crates (`editor`, `multi_buffer`, `language`, …) wholesale.
- **Code-host integration:** GitHub REST/GraphQL first, then GitLab, behind a `ReviewProvider` trait. Store tokens in the OS keychain (libsecret on Linux, Keychain on macOS); never write them in plain text.
- **Config:** human-editable TOML in `$XDG_CONFIG_HOME/dumbj/` (`~/Library/Application Support/dumbj/` on macOS), reloaded live.

## 4. Features

`[x]` done · `[~]` partial · `[ ]` not started. Each line is the requirement, then after the dash what exists and what is missing. Status is brought up to date at each milestone end.

### 4.1 Workspace and window layout (IDEA look and feel)

- [~] Open a folder or a git repository as a project; remember recent projects, open tabs, tool-window layout and caret positions per project — CLI path, Open Folder, Open Recent (30 projects); starting without a path reopens the last project; open tabs with their carets, the active tab and the hidden left tool window come back, with recent files, bookmarks, review and drafts; scroll positions and tool-window choice are not saved
- [~] Editor tabs and splits (vertical/horizontal, drag tabs between splits) — open, close, next/previous; splits come later (§9)
- [~] Tool windows with stripe buttons — Project, Review, Pull Requests (left stripe, with tooltips; drag the edge to resize, width kept per project); Git, Find and Hierarchy below; no docking choice
- [x] Status bar: breadcrumb (path → symbol), branch, line:col, encoding, line endings, indent, LSP/indexing status — also the language, and Column in column selection mode
- [~] Project tool window, with git status colours — on files; folders are not coloured
- [x] Find tool window — Find Usages and Find in Files results, grouped by file; Alt+3 once it has results
- [x] Git tool window — log
- [x] Review tool window — the changed files of a local review as a folder tree (Alt+0); Pull Requests has its own (Alt+8)
- [~] Hierarchy tool window — below the editor; no docking choice
- [x] Menu bar — File, Edit, View, Navigate, Git, Review: every window action with its shortcut; Main Menu (Alt+Backslash) and Context Menu (Menu key) open them from the keyboard
- [x] Hide all tool windows, and the active one (Shift+Escape, from anywhere)
- [x] Catppuccin Mocha as the default theme, with the official `catppuccin/palette` values exactly, syntax colours following Catppuccin's style guide and editor ports, and the palette mapped onto every UI surface (diff: added green, removed red, modified blue/yellow; blame age gradient; read vs write usages), checking contrast in diffs and popups. Themes are data files (a palette plus a role mapping), credited in `THIRD_PARTY_LICENSES`
- [x] Catppuccin Latte as the light theme, following the system dark/light setting by default — `theme = "system"` (the default) follows the desktop's dark/light setting live; `catppuccin-mocha` and `catppuccin-latte` pin one
- [~] JetBrains Mono bundled (OFL), with ligatures on/off, line height and size settings — bundled, ligatures off; no font settings
- [x] Openly licensed icons, never JetBrains assets — Lucide

### 4.2 Editor surface

- [x] Large files (≥ 100k lines) scroll smoothly at 60 fps or better
- [~] Huge or minified files (> ~20 MB, very long lines) open in a degraded mode — no highlighting over 20 MB, long lines cut; no notice shown
- [~] Tree-sitter highlighting, complete without a language server — Java, Kotlin, Groovy, YAML, XML, JSON, TOML, .properties, Markdown (block level only), shell, Dockerfile, SQL
- [~] Scope-aware highlighting from `locals` queries (parameters, locals and their usages) — parameters and their uses; locals keep the default colour
- [~] LSP semantic tokens layered on top without flicker (fields vs locals vs statics, mutable, deprecated, unresolved) — for known token types
- [~] Gutter: line numbers, folds, change markers, bookmarks, review-comment markers, implements/overrides icons — all but review-comment markers; change markers against HEAD
- [~] Inlay hints from the server, toggleable — whole file, faint text; no toggle; tab stops after an inlay count its width
- [~] Diagnostics from the server, read-only — underlines, message at the caret in the status bar, F2 / Shift+F2; hints left out; scrollbar marks; no gutter marks
- [~] Inline blame for the caret line; Annotate gutter with age colouring and "annotate previous revision" — gutter column with date and author at HEAD, edited lines blank; Show Commit of the annotated line in a popup; no age colouring, no inline (end-of-line) blame
- [x] Sticky lines
- [~] Indent guides, matching-bracket highlighting, soft wrap per file type — the bracket at the caret and its partner are highlighted, from the syntax tree; indent guides and soft wrap come later (§9)
- [~] Code folding, including "fold all comments / imports" — no "fold all comments" action
- [x] Highlight usages of the symbol at the caret, read and write in different colours
- [x] Scrollbar marks for errors, search hits, usages, changes and review comments — changes in a strip at the left of the track, the rest as ticks; an error wins a shared spot over a warning, a comment, a search hit and a usage
- [x] Quick Documentation and Quick Definition from the keyboard (no mouse hover) — see 4.3
- [x] Editing basics: multi-caret, column selection, Extend/Shrink Selection, comment toggle, move line/statement, duplicate/delete line, undo/redo with grouping, auto-indent, EditorConfig, encodings and line endings; no autocomplete in v1 — also block comments and closing brackets and quotes; occurrences (Ctrl+G, Ctrl+Shift+G, Ctrl+Alt+Shift+G), Clone Caret, Alt+Shift+Click; Move Line and Move Statement need a single caret; column selection has no virtual space and no mouse drag; `.editorconfig` sets indent, tab width, line endings, charset, trailing whitespace (the caret line is spared) and the final newline; UTF-8 (with or without BOM), UTF-16 with a BOM, ISO-8859-1 and windows-1252 are read and written back as they were, and a save that cannot encode a character is refused; navigation in an edited file uses its index entry from the last save
- [x] Editing switch — off by default, per project: a Read-only / Editing button at the right of the status bar, Edit ▸ Toggle Editing, Ctrl+Alt+Shift+P, E; a refused keystroke says how to turn it on; turning it off saves unsaved edits
- [x] Autosave (§2.5) — atomic; on tab switch, focus loss, close, quit and 15 s idle
- [~] Files changed on disk — reload when unmodified; reload/keep prompt when modified, with Reload from Disk and Keep My Edits as actions; no merge
- [x] Caret movement, selection, copy, mouse selection
- [x] Find in file with match count
- [x] Replace in file — Ctrl+R, Enter replaces the current match, Replace All (Alt+A, ⌘⌥A on macOS) in one undo step

### 4.3 Navigation (the heart of the product)

All of these are popups in the IDEA style: fuzzy matching with CamelHump / initials matching, preview and navigating straight from the keyboard.

- [x] Search Everywhere (double Shift), with tabs
- [x] Go to File, Go to Class, Go to Symbol, Go to Line:Column
- [x] Find Action — the Actions tab of Search Everywhere; lists every action with its shortcut, disabled ones greyed
- [~] Go to Declaration, Type Declaration, Implementation, Super Method — Type Declaration in smart mode only; an exact target in a file with unsaved edits is placed by its text on disk; dumb implementations come from project sources only (supertypes in the index, best guess), none inside libraries
- [~] Library sources (§5.1) — Go to Declaration opens classes from Gradle/Maven source jars and the JDK `src.zip`, read in place, plus Kotlin top-level functions and properties (`println`, `listOf`) and Java static imports; extension functions called on a value (`x?.let`, `s.uppercase()`); overloads, and extensions whose receiver type is unknown or only a supertype fits (`list.map`), end in a chooser; no navigation inside library files, no decompiler
- [x] Find Usages (tool window grouped by file) and Show Usages (popup) — exact usages in smart mode have no read/write split
- [~] Quick Definition and Quick Documentation — hover in smart mode, else the comment above the best-guess target; plain text (Markdown emphasis stripped, long lines cut), not selectable; cannot open targets in jars or revisions
- [x] File Structure popup
- [~] Call Hierarchy and Type Hierarchy in the Hierarchy tool window — exact from the server with callers and callees, class hierarchy and supertypes; dumb mode has callers and the class hierarchy only; call sites are not listed per caller; Escape stops rows still loading
- [x] Navigate Back / Forward across files
- [x] Recent Files, Recent Locations — per project, kept in the state dir
- [~] Find in Files: regex, case, whole word, file mask, scope, keyboard navigation through hits — directory scope, gitignore; Replace in Files comes later (§9)
- [~] Bookmarks, anonymous and mnemonic, per project — gutter markers, list popup, kept in the state dir
- [x] Copy Reference / Copy Path / Copy Permalink (URL to the line or range at the current commit) — Copy Reference gives `pkg.Class#member` (`path:line` from the project root when no symbol is certain at the caret); Copy Path the absolute path; Copy Permalink in a review only

### 4.3.1 Dumb navigation (tree-sitter) and smart navigation (LSP)

The dumb engine is the main engine, not a fallback. Make it as good as it can be.

- [x] Scope-aware resolution: a local or parameter always jumps to its own definition
- [x] Import following for Java and Kotlin (wildcard, static, aliased, same package; §5); other languages in M6
- [x] Ranking (same file > imported > same package > same module > repo, kind-aware); jump when one candidate is clearly best, else IDEA's chooser sorted by rank
- [~] Member access heuristics — indexing (`a[i].b`), smart casts, named-lambda parameters of other calls and Java `Class` arguments against Kotlin `Type` parameters still end in a chooser
- [x] Java ↔ Kotlin interop — property accessors, file facade classes, `@JvmName`, `INSTANCE`, companion members
- [x] Gradle version catalog — `libs.x.y` accessors jump to `libs.versions.toml`
- [x] Dumb Find Usages: index plus tree-sitter, excluding comments and strings
- [~] Dumb implementations and hierarchy from `implements`/`extends` — Java primitive parameter types are not recorded, so `send(String)` counts as overriding `send(int)`
- [~] Every result labelled exact or best guess; status bar shows dumb / smart (indexing…) / smart; after ~300 ms the dumb result shows and the exact one replaces it — chooser headed "best guess", usages marked "maybe", direct jumps labelled in the status bar while a server is used
- [x] Language-server lifecycle: start only when the binary and project markers are present, off switch per project, dumb mode keeps working while a server re-indexes — restart with backoff, files changed on disk reported; checked with jdtls and kotlin-lsp
- [x] Accuracy benchmark on a corpus of real JVM repos, in CI — 287 cases, nightly, failing on any wrong jump

### 4.4 Version control and local review

- [x] Change markers in the gutter, with a popup showing the old text and revert — added/modified/deleted against HEAD, Next/Previous Change, Rollback Lines; Show Change at Caret shows the HEAD text, and those three keep working inside it
- [~] Git log tool window: graph, filters (branch, author, path, date, text), commit details and changed files — lanes without compaction, ref labels, filter field (`text`, `author:`, `path:`, `branch:`, `since:`, `until:`, `lines:`), Enter opens a file's diff against the first parent; first 2000 commits; dates in UTC
- [~] Branch popup: view and switch branches; compare branches through a local review — local and remote-tracking branches with a filter, checkout, fetch
- [~] Diff viewer, side by side with word-level highlighting, full navigation from either side, ignore whitespace, synchronised scrolling, next/previous difference and file; of working tree vs HEAD, any two commits, branches, merge base, staged vs unstaged, file vs clipboard — against HEAD from the Project tree, any two revisions through a review; right side editable; the base side navigates in the working-tree index; no staged vs unstaged or clipboard
- [~] Local review mode: base and head, changes tree and diff, viewed tracking that resets when a file changes, local notes on lines or ranges exported as Markdown — opening Review with none in progress reviews uncommitted changes against HEAD; Start Review takes `base`, `base..head` or `base...head` with branch suggestions; F7/Shift+F7 continue into the next/previous file; notes are single-line, marked in the gutter, shown in the status bar and copied as Markdown; one review per project, not reopened on start
- [x] File history — Show History and Show History for Selection, in the Git tool window
- [x] Read-only by default: checkout and fetch are the only git writes — checkout saves every file first and refuses when git would overwrite local changes; fetch prunes and never prompts for credentials

### 4.5 Remote code review (GitHub first, GitLab later)

- [~] Sign in with a token or the device flow; several accounts and hosts — the `gh` CLI's token; one GitHub remote per project (`origin` preferred); reads can be stopped (Escape in the Pull Requests list); writes run to the 30 s timeout
- [~] PR list (assigned, review requested, authored, all) with filters and search — Pull Requests tool window; open PRs only, first 50
- [x] Opening a PR fetches into `refs/dumbj/pr/<n>/{head,base}` and reads revisions from git objects (no checkout), with Prune Review Refs; navigation works across the whole head revision
- [~] Review threads inline in the diff, folded and expandable, resolved/outdated state — wrapped to the pane, pending state, next/previous, code fences and suggested changes set apart; inline Markdown not rendered, text not selectable; outdated threads sit on their original line
- [x] Single comments and pending reviews on a line or range, reply, resolve/unresolve, suggested changes — suggestion block from the selected lines; a line outside the diff's hunks is refused before writing; `+` in the gutter and the context menu with the mouse
- [x] Submit as Comment / Approve / Request changes, with a summary — approve and request changes checked with mocks only
- [x] Viewed state synced with GitHub
- [~] Description and timeline (Markdown rendered), checks, commits, review commit by commit — overview page (state, checks, commits, description as Markdown source); checks have no links; no timeline, no commit-by-commit review (Start Review takes `sha^..sha`)
- [x] Pending comments survive a restart and a lost connection — drafts in the project state until GitHub confirms; then GitHub's pending review holds them

### 4.6 Settings and keymap

- [~] Settings are TOML files, reloaded live; common toggles are actions. No settings UI — `$XDG_CONFIG_HOME/dumbj/settings.toml` with `theme` and `keymap`, polled once a second; a bad value is reported in the status bar and the rest applies; no font settings; toggles (smart mode, editing) are per-project actions, not settings
- [x] Remapping is a user keymap file in the IntelliJ XML format; users can import a keymap exported from IDEA. No keymap editor — `$XDG_CONFIG_HOME/dumbj/keymaps/*.xml`, chosen by name with `keymap`; one whose parent is an IntelliJ keymap, as an export from IDEA is, keeps DumbJ's own actions
- [x] Built-in keymaps: macOS For All (Linux default), IntelliJ macOS (macOS default), IntelliJ Default (GNOME/XWin) as a Linux option — `keymap = "macOS For All"`, `"Mac OS X 10.5+"`, `"Default for XWin"` or `"Default for GNOME"`
- [x] Keymaps are IntelliJ-compatible XML data files (`<keymap name parent>`, `<action id>`, keyboard and mouse shortcuts), `parent` resolved on load
- [x] One action registry (id, name, default shortcuts, context) that menus, Find Action and the keymap read; `docs/KEYMAP.md` is generated from it, checked by a test

## 5. Language support: Java and Kotlin first

v1 is **built for Java and Kotlin codebases**. These two get IntelliJ-grade attention. Everything else gets good-enough highlighting and structure until a later milestone.

### 5.1 Tier 1: Java and Kotlin (full dumb navigation + smart mode)

- **Grammars:** `tree-sitter-java` (mature). For Kotlin, evaluate the available tree-sitter-kotlin grammars early in M1 against a corpus of real Kotlin (coroutines, DSLs and builders, annotations, string templates, `when`, contracts, context receivers) and record the choice in ARCHITECTURE.md. Fix or work around grammar gaps with golden tests; don't silently accept broken parses.
- **Project model without running a build tool:** parse `settings.gradle(.kts)`, `build.gradle(.kts)` and `pom.xml` (including multi-module/aggregator POMs) to find modules and source roots (`src/main/java`, `src/main/kotlin`, `src/test/…`, custom `sourceSets`, Android `src/<variant>/`). Never invoke Gradle or Maven. Fall back to detecting source roots from `package` declarations when the build files are too dynamic to read.
- **Resolution rules:**
  - Packages, imports (explicit, wildcard, static, Kotlin `import … as …`), same-package visibility and implicit imports (`java.lang.*`, `kotlin.*`, `kotlin.collections.*` and so on).
  - Nested and inner classes, and qualified names.
  - Inheritance: resolve members through `extends`/`implements`/`:` chains found in the index.
- **Java ↔ Kotlin interop in dumb mode:**
  - Kotlin properties ↔ Java `getFoo()`/`isFoo()`/`setFoo()`.
  - Top-level Kotlin functions ↔ Java `FileNameKt.fn()`, and `@file:JvmName`.
  - `companion object` members ↔ `Foo.Companion.x()`, plus `@JvmStatic`/`@JvmField`/`@JvmName`/`@JvmOverloads`.
  - Kotlin `object` singletons ↔ `INSTANCE`.
  - Find Usages crosses the language boundary in both directions.
- **Kotlin's harder cases:** extension functions and properties (match on the receiver type where it can be inferred cheaply, otherwise rank candidates), implicit receivers (`this`, scope functions `let`/`apply`/`with`/`run`/`also`, `it`), type aliases, delegated properties, data class generated members (`copy`, `componentN`), sealed hierarchies and `expect`/`actual`. When dumb mode can't be sure, show a ranked chooser labelled **best guess**. Never jump confidently to the wrong target.
- **Hierarchy is core, not extra:** Go to Implementation(s), Go to Super Method, overriding/implementing gutter icons, Type Hierarchy and a basic dumb Call Hierarchy for Java and Kotlin are all in M1.
- **Library sources:** when a symbol resolves to a dependency, find its source jar in `~/.gradle/caches/modules-2/` or `~/.m2/repository/` and open the source **read-only** inside the jar (no extraction to the project). If no source jar exists, show a stub outline built from the class signature if cheap, otherwise a clear "no sources available" message. Never run a decompiler.
- **Smart mode (M4):** **jdtls** for Java and JetBrains' **kotlin-lsp** for Kotlin. Note that kotlin-lsp is currently pre-alpha and focused on JVM-only Gradle projects. Both need a JDK and a project import, so they are always optional. Detect a missing JDK or an unsupported project type and stay in dumb mode with a clear status message.
- **Java/Kotlin-flavoured UI details:** IDEA-style structure icons (class, interface, enum, record, object, data class, sealed, annotation, function, property, field), visibility markers, a test/main source distinction in the Project view, and Go to Test using the `FooTest`/`FooTests`/`FooSpec`/`FooIT` conventions across `src/test`.

### 5.2 Tier 1 support files (good highlighting and structure, light navigation)

Gradle Kotlin DSL (`.gradle.kts`, via the Kotlin grammar), Groovy (`.gradle`), Maven `pom.xml` and XML, `.properties`, YAML (Spring `application.yml`), JSON, TOML (`libs.versions.toml` version catalogs, with navigation from `libs.foo.bar` in build files to the catalog entry), SQL, Markdown, Shell and Dockerfile.

### 5.3 Tier 2: everything else (later)

Rust, Go, TypeScript/JavaScript, Python, C/C++, C#, Ruby, PHP, Swift, HTML and CSS. Until their milestone they get only highlighting, folding, File Structure and symbol-index navigation. Adding a language must still mean adding a grammar plus query files plus an optional LSP preset, with no core code changes. Keep the language-specific resolution code behind a `LanguageResolver` trait so Tier 2 languages slot in later.

## 6. Default keymap: "macOS For All" on Linux, IntelliJ macOS on macOS

### 6.1 Source of truth

The Linux default keymap is the **"macOS For All"** JetBrains keymap plugin:

- Marketplace: https://plugins.jetbrains.com/plugin/13968-macos-for-all
- Source (Apache-2.0): https://github.com/samvtran/jetbrains-macos-keybindings-for-all

It takes IntelliJ's macOS keymap and rebinds it so it never uses the ⌘ key. Mostly ⌘ → Ctrl and ⌘+Alt → Ctrl+Alt. Tool windows are ⌘1…⌘0 → Alt+1…Alt+0. A few bindings move to avoid clashes. The macOS Emacs-style Control bindings (Ctrl+N/P/A/E…) are dropped in favour of the arrow keys and Home/End.

Shortcuts are never transcribed by hand. The plugin's XML and its IntelliJ parent keymaps are vendored in `keymaps/` with their licences; a loader resolves `parent` inheritance and maps IntelliJ action IDs to DumbJ's through `keymaps/action-id-map.toml` (unmapped ones are ignored); the same loader reads IntelliJ's macOS keymap and imported keymaps; `docs/KEYMAP.md` is generated from the result and checked by a test. Where the vendored XML disagrees with this brief, the XML is right.

### 6.2 Actions that must exist and be bound (IntelliJ action IDs in brackets)

Every action below must be implemented and must take its shortcut from the resolved keymap:

- **Search & go to:** Search Everywhere [`SearchEverywhere`], Find Action [`GotoAction`], Go to Class [`GotoClass`], Go to File [`GotoFile`], Go to Symbol [`GotoSymbol`], Go to Line [`GotoLine`], Recent Files [`RecentFiles`], Recent Locations [`RecentLocations`].
- **Code navigation:** Go to Declaration [`GotoDeclaration`], Go to Type Declaration [`GotoTypeDeclaration`], Go to Implementation [`GotoImplementation`], Go to Super Method [`GotoSuperMethod`], Find Usages [`FindUsages`], Show Usages [`ShowUsages`], Quick Definition [`QuickImplementations`], Quick Documentation [`QuickJavaDoc`], File Structure [`FileStructurePopup`], Type Hierarchy [`TypeHierarchy`], Call Hierarchy [`CallHierarchy`], Back / Forward [`Back`, `Forward`], Select In [`SelectIn`], Next / Previous Error [`GotoNextError`, `GotoPreviousError`].
- **Find:** Find / Replace [`Find`, `Replace`], Find Next / Previous [`FindNext`, `FindPrevious`], Find in Files [`FindInPath`].
- **Bookmarks:** [`ToggleBookmark`, `ToggleBookmarkWithMnemonic`, `ShowBookmarks`, `GotoBookmark0`…`GotoBookmark9`].
- **Selection & editing:** Extend / Shrink Selection [`EditorSelectWord`, `EditorUnSelectWord`], Add / Remove Next Occurrence [`SelectNextOccurrence`, `UnselectPreviousOccurrence`], Select All Occurrences [`SelectAllOccurrences`], Clone Caret Above / Below [`EditorCloneCaretAbove`, `EditorCloneCaretBelow`], Column Mode [`EditorToggleColumnMode`], Line / Block Comment [`CommentByLineComment`, `CommentByBlockComment`], Duplicate / Delete Line [`EditorDuplicate`, `EditorDeleteLine`], Move Statement / Line [`MoveStatementUp`, `MoveStatementDown`, `MoveLineUp`, `MoveLineDown`], Folding [`ExpandRegion`, `CollapseRegion`, `ExpandAllRegions`, `CollapseAllRegions`].
- **Windows & tabs:** Close Tab [`CloseContent`], Previous / Next Tab [`PreviousTab`, `NextTab`], tool windows [`ActivateProjectToolWindow`, `ActivateFindToolWindow`, `ActivateVersionControlToolWindow`], Hide All Tool Windows [`HideAllWindows`], Jump to Last Tool Window [`JumpToLastWindow`].
- **VCS & diff:** Next / Previous Change Marker [`VcsShowNextChangeMarker`, `VcsShowPrevChangeMarker`], Rollback Lines [`Vcs.RollbackChangedLines`], Show Diff [`Compare.SameVersion` / `ShowDiff`, whichever the keymap uses], Next / Previous Difference [`NextDiff`, `PreviousDiff`], VCS Quick List [`Vcs.QuickListPopupAction`], Recent Changes [`RecentChanges`], Annotate [`Annotate`], Copy Reference [`CopyReference`].

Some action IDs above may be slightly off or may have been renamed in newer IntelliJ versions. Use the IDs that actually appear in the vendored XML and record any differences in `action-id-map.toml`.

Status: `docs/KEYMAP.md` lists every implemented action and, at its end, the actions above that are not implemented yet.

**Review-specific actions** (DumbJ-only, not in the IntelliJ keymap): Add Review Comment, Start/Submit Review, Next/Previous Comment Thread, Resolve Thread, Toggle File Viewed, Next Unviewed File, Open PR in Browser, Copy Permalink. Pick defaults in the spirit of macOS For All (Ctrl-based, no Super). They must not clash with any binding in the resolved keymap (add a test for this), can be remapped, and must appear in Find Action.

### 6.3 Fedora/GNOME conflicts

A stock Fedora GNOME takes some shortcuts before the app sees them (Ctrl+Alt+F1…F12, Ctrl+Alt+Shift+Up/Down, Alt+Space and others). The Linux keymap gives every action that loses its shortcut this way a second one, and a test checks the keymap against a vendored list of stock Fedora GNOME shortcuts. No conflict dialog, and never change system settings.

## 7. Non-functional requirements

- **Performance budgets** (measure them in CI with benchmarks):
  - Cold start to a usable window: < 500 ms.
  - Opening a 10k-line file: < 50 ms. Typing latency: < 16 ms at p99.
  - Search Everywhere on a 200k-file repo: first results in < 100 ms after the initial index.
  - Initial tags index of a 1M-LOC repo in the background without blocking the UI; incremental re-index on change in < 1 s.
- **Memory:** < 500 MB for a 1M-LOC repo, not counting language servers.
- **Robustness:** a language server crashing or hanging never takes down the app (restart it with backoff and show its status). Corrupt index → rebuild it on its own.
- **Accessibility:** full keyboard operation, screen-reader labels where the UI toolkit allows, respect for system font scaling and HiDPI/fractional scaling.
- **Privacy:** no telemetry. Network access only to the code hosts the user configures.
- **Licensing:** DumbJ is GPL-3.0-or-later. All dependencies must have GPL-3-compatible licences: permissive ones (MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0, Unicode) plus GPL-3/LGPL, never GPL-2.0-only. The Mac App Store is therefore not a target; macOS ships as a notarised DMG or via Homebrew. Generate a `THIRD_PARTY_LICENSES` file (see Section 8.1).

## 8. Architecture expectations

- Crates/modules with clear boundaries, for example: `core-text` (rope, edits, undo), `syntax` (tree-sitter), `index` (tags/symbol/file index), `lsp`, `search`, `vcs`, `review` (provider trait + github + gitlab), `actions` (registry + keymap), `settings`, `platform` (OS abstractions), and `ui`.
- `ui` depends on the others; nothing depends on `ui`. Core crates must be testable headless.
- One job system for background work, with cancellation and priorities (the visible file comes first).

### 8.1 Rust engineering standards

**Workspace layout**
- One Cargo workspace: crates live in `crates/dumbj-<name>` (e.g. `dumbj-text`, `dumbj-syntax`, `dumbj-index`), with the binary in `crates/dumbj-app`.
- Use `[workspace.package]` and `[workspace.dependencies]` so versions are declared once, and `[workspace.lints]` so every crate shares the same lint settings.
- Commit `Cargo.lock`, since this is an application.
- Pin the toolchain in `rust-toolchain.toml` (stable, with `rustfmt` and `clippy`), and set `rust-version` (the minimum supported Rust version) in the workspace.

**Lints and style**
- Run `cargo fmt` and `cargo clippy --all-targets -- -D warnings` in CI, with `clippy::pedantic` warnings enabled at workspace level (allow the noisiest ones explicitly, with a comment).
- Deny `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic` and `clippy::dbg_macro` in library crates. Allow them in tests and in clearly impossible cases with `#[expect(..., reason = "...")]`.
- Use `#![forbid(unsafe_code)]` in every crate except the few that truly need unsafe code (e.g. platform or FFI). In those, every `unsafe` block has a `// SAFETY:` comment.

**Errors and logging**
- Library crates define their own error types with `thiserror`. The app crate uses `anyhow` (or `eyre`) at the edges and adds context when it propagates errors.
- Errors shown to the user are clear messages, never `Debug` dumps.
- Use `tracing` for logging and spans (no `println!`/`eprintln!`), with a log file in the XDG state directory and a debug log panel in the app.

**Concurrency**
- Use the UI framework's executor for UI-related async work. Don't add a second general-purpose async runtime. If a dependency requires `tokio` (e.g. HTTP for code review), confine it to the crate that needs it, behind a narrow interface.
- Make CPU-heavy work (parsing, indexing, diffing) cancellable on a worker pool (`rayon` or the job system), checking cancellation regularly.
- Prefer passing messages over shared mutable state. Never hold a lock across an `.await` or a long computation.

**API design**
- Keep public APIs small; use `pub(crate)` by default.
- Use newtypes for IDs and offsets (`ByteOffset`, `LineCol`, `BufferId`) so byte, character and UTF-16 positions can't be mixed up. LSP uses UTF-16 positions; convert at the boundary only.
- Avoid deep generic hierarchies and heavy macros that slow down compiling. Keep the dependency tree lean and justify each new dependency in its PR or commit message.

**Testing**
- Run tests with `cargo nextest`.
- Use `insta` snapshot tests for tree-sitter queries, highlighting, navigation results and diff output.
- Use `proptest` for the rope, edits, undo and diff algorithms.
- Fuzz the parsers of external input with `cargo fuzz`: git output, LSP messages and the keymap XML.
- Benchmark with `criterion` or `divan` against the performance budgets in Section 7. CI flags regressions.

**Supply chain and licences**
- Run `cargo deny` in CI (licence allow-list, security advisories, banned or duplicate crates).
- Generate `THIRD_PARTY_LICENSES` with `cargo about`, adding the vendored non-Rust assets: Catppuccin, the keymaps and the fonts.

**Builds**
- Release profile: `lto = "thin"`, `codegen-units = 1`, `strip = "debuginfo"`, with split debug info kept for crash reports.
- Make development builds fast: optimise dependencies at `opt-level = 1`, and document using the `mold` linker on Fedora.
- CI caches with `Swatinem/rust-cache`.

## 9. Delivery plan

One milestone at a time, each ending with a review package (see `CLAUDE.md`).

1. **M0–M4 — done:** skeleton, dumb navigation for Java and Kotlin, git and local review, GitHub review, smart mode. What works is in §4.
2. **M5 — Polish and packaging**, in three parts, each with its own review package:
   - **M5a, polish — done, awaiting review:** Find Action, keyboard-only and cancellation gaps, settings file reloaded live, Catppuccin Latte with system dark/light, user keymap file and keymap choice, GNOME clash fixes in the keymap, session restore and recent projects, bracket matching, Annotate commit popup, Select In, scrollbar marks, Copy Reference, change marker popup.
   - **M5b, editing — done, awaiting review:** move statement, block comments, bracket auto-close, EditorConfig, Replace in file, non-UTF-8 files, then multi-caret, occurrence selection, Clone Caret and column selection.
   - **M5c, performance and packaging — done, awaiting review:** app logo and icons; the §7 budgets as a check that fails CI (all met: opening a 10k-line file 47 ms, keystroke 5.6 ms p99, Search Everywhere on 200k files 30 ms p95, 93 MB index for 1M lines, re-index 48 ms), with start-up, key-to-paint and whole-app memory measured in the app by script; fuzzing of git output, LSP messages and positions, and keymap XML, a minute per target in CI; `THIRD_PARTY_LICENSES`; an RPM with desktop entry, AppStream metadata and icons, built, linted and installed in CI; and a macOS job that builds, tests and starts the app.
   - **Dropped:** settings UI, keymap editor, Flatpak, Catppuccin Frappé and Macchiato, GNOME conflict dialog, Structure, Bookmarks and Problems tool windows, navigation bar, whitespace rendering, right margin, rainbow brackets, distraction-free mode, mouse hover popups, Highlight Usages in File, Last Edit Location, Parameter Info, Jump to Source, Git branches pane, unified diff, collapsing unchanged diff regions.
3. **M6 — Tier 2 languages:** resolvers and LSP presets for the Tier 2 languages (Section 5.3), in an order to be agreed.
4. **Later:** GitLab, more keymaps, AppImage/.deb, macOS polish and signing, editor splits, Go to Test, indent guides, soft wrap, Switcher, Replace in Files.

## 10. How to work

- If something in this brief is ambiguous or seems wrong, list your assumptions at the start of the milestone and continue. Stop and ask only for decisions that would be expensive to reverse (stack, storage format, public config format).
- Write tests alongside features: unit tests for the core crates, golden tests for tree-sitter queries, integration tests against fixture git repos, and a mock GitHub server for the review flow.
