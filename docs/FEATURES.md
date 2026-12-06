# DumbJ features

`[x]` done · `[~]` partial · `[ ]` not started. Sections follow `docs/BRIEF.md`.

## 4.1 Workspace and window layout
- [~] Open a folder as a project — CLI path, Open Folder; per-project state (recent files, bookmarks, review, drafts) is kept; no recent-projects list, layout not saved
- [~] Editor tabs — open, close, next/previous; no splits or drag
- [~] Tool windows with stripe — Project, Review, Pull Requests (left stripe, with tooltips; drag the edge to resize, width kept per project); Git, Find and Hierarchy below; no docking choice
- [ ] Navigation bar
- [~] Status bar — breadcrumb, branch, line:col, language
- [~] Project tool window — tree with git status colours on files; folders are not coloured
- [ ] Structure tool window
- [x] Find tool window — Find Usages and Find in Files results, grouped by file
- [~] Git tool window — log only; no branches pane
- [x] Menu bar — File, Edit, View, Navigate, Git, Review: every window action with its shortcut; Main Menu (Alt+Backslash) and Context Menu (Menu key) open them from the keyboard
- [x] Review tool window — the changed files of a local review as a folder tree (Alt+0); Pull Requests has its own (Alt+8)
- [ ] Bookmarks tool window
- [ ] Problems tool window
- [~] Hierarchy tool window — below the editor; no docking choice
- [~] Hide all tool windows; no distraction-free mode
- [x] Catppuccin Mocha theme, as data files
- [~] Catppuccin Latte — loads and is tested; not selectable, no system dark/light
- [~] JetBrains Mono bundled, ligatures off; no font settings
- [x] Openly licensed icons (Lucide)

## 4.2 Editor surface
- [x] Large files scroll smoothly (100k lines)
- [~] Degraded mode — no highlighting over 20 MB, long lines cut; no notice shown
- [~] Tree-sitter highlighting — Java, Kotlin, Groovy, YAML, XML, JSON, TOML, .properties, Markdown (block level only), shell, Dockerfile, SQL
- [~] Scope-aware highlighting (locals) — parameters and their uses; locals keep the default colour
- [~] Semantic tokens (LSP) — laid over tree-sitter colours for known token types
- [~] Gutter — line numbers, fold markers, implements/overrides icons, bookmarks, change markers against HEAD
- [~] Inlay hints — from the server, whole file, faint text; no toggle; tab stops after an inlay count its width
- [~] Diagnostics (LSP) — underlines, message at the caret in the status bar, F2 / Shift+F2; hints left out; no gutter or scrollbar marks
- [~] Inline blame / Annotate — gutter column with date and author at HEAD, edited lines blank; no age colouring, no popup with the commit, no inline (end-of-line) blame
- [x] Sticky lines
- [ ] Indent guides, bracket matching, whitespace, right margin, soft wrap
- [~] Code folding — no "fold all comments" action
- [x] Highlight usages at caret
- [~] Scrollbar — draggable thumb; no marks
- [ ] Hover popups — no mouse hover; Quick Documentation is Ctrl+J
- [~] Editing — typing (IME), undo/redo with typing groups, Enter with auto-indent, Tab/Shift+Tab, cut/paste, duplicate/delete/move line, line comments; no multi-caret, column selection, move statement, block comments, bracket auto-close, EditorConfig or encodings other than UTF-8; navigation in an edited file uses its index entry from the last save
- [x] Autosave — atomic; on tab switch, focus loss, close, quit and 15 s idle
- [x] Editing switch — off by default, per project: a Read-only / Editing button at the right of the status bar, Edit ▸ Toggle Editing, Ctrl+Alt+Shift+P, E; a refused keystroke says how to turn it on; turning it off saves unsaved edits
- [~] Files changed on disk — reload when unmodified, reload/keep prompt when modified (mouse-only); no merge
- [x] Caret movement, selection, copy, mouse selection
- [x] Find in file with match count
- [ ] Replace in file

## 4.3 Navigation
- [x] Search Everywhere
- [x] Go to File / Class / Symbol
- [x] Go to Line:Column
- [ ] Find Action
- [~] Go to Declaration / Type Declaration / Implementation / Super Method / Test — Type Declaration in smart mode only; an exact target in a file with unsaved edits is placed by its text on disk; no Test
- [~] Go to Implementation — project sources only, from supertypes in the index (best guess); no implementations inside libraries
- [~] Library sources — Go to Declaration opens classes from Gradle/Maven source jars and the JDK `src.zip`, read in place, plus Kotlin top-level functions and properties (`println`, `listOf`) and Java static imports; extension functions called on a value (`x?.let`, `s.uppercase()`); overloads, and extensions whose receiver type is unknown or only a supertype fits (`list.map`), end in a chooser; no navigation inside library files, no decompiler
- [x] Find Usages / Show Usages — exact usages in smart mode have no read/write split
- [~] Quick Definition / Quick Documentation — hover in smart mode, else the comment above the best-guess target; plain text (Markdown emphasis stripped, long lines cut), not selectable; cannot open targets in jars or revisions
- [x] File Structure popup
- [~] Call Hierarchy / Type Hierarchy — exact from the server with callers and callees, class hierarchy and supertypes; dumb mode has callers and the class hierarchy only; call sites are not listed per caller; Call Hierarchy cannot be cancelled
- [x] Navigate Back / Forward
- [~] Recent Files, Recent Locations — per project, kept in the state dir; no Last Edit Location or Switcher
- [~] Find in Files — regex, case, whole word, file mask, directory scope, gitignore; toggles are mouse-only; no Replace in Files
- [~] Bookmarks — anonymous and mnemonic, gutter markers, list popup, kept per project in the state dir; no tool window
- [~] Copy Reference / Path / permalink — Copy Permalink in a review only
- [ ] Navigation bar jump

## 4.3.1 Dumb and smart navigation
- [x] Scope-aware resolution
- [x] Import following (Java, Kotlin)
- [x] Candidate ranking and chooser
- [~] Member access heuristics — indexing (`a[i].b`), smart casts, named-lambda parameters of other calls and Java `Class` arguments against Kotlin `Type` parameters still end in a chooser
- [x] Java ↔ Kotlin interop — property accessors, file facade classes, `@JvmName`, `INSTANCE`, companion members
- [x] Gradle version catalog — `libs.x.y` accessors jump to `libs.versions.toml`
- [x] Dumb Find Usages
- [~] Dumb implementations / hierarchy — Java primitive parameter types are not recorded, so `send(String)` counts as overriding `send(int)`
- [~] Exact / best-guess labelling — chooser headed "best guess", usages marked "maybe"; direct jumps say exact / best guess in the status bar while a server is used; status bar shows dumb / smart (indexing…) / smart
- [x] Language-server lifecycle — start on first file of the language, restart with backoff, per-project off switch, files changed on disk reported; checked with jdtls and kotlin-lsp
- [x] Accuracy benchmark — 287 cases, nightly in CI

## 4.4 Version control and local review
- [~] Change markers — added/modified/deleted against HEAD, Next/Previous Change, Rollback Lines; no marker popup with the old text
- [~] Git log tool window — graph (lanes, no compaction), ref labels, filter field (`text`, `author:`, `path:`, `branch:`, `since:`, `until:`, `lines:`), commit message and changed files, Enter opens a file's diff against the first parent; first 2000 commits; dates in UTC
- [~] Branch popup — local and remote-tracking branches with a filter, checkout, fetch; no compare with current branch or merge base (use Start Review with `branch...`)
- [~] Diff viewer — side by side against HEAD from the Project tree, word-level highlighting, next/previous difference, ignore whitespace (mouse-only), synchronised scrolling, editable right side, any two revisions through a review, next/previous file within a review; no unified view or collapse unchanged; the base side navigates in the working-tree index
- [~] Local review mode — opening Review with none in progress reviews uncommitted changes against HEAD; Start Review takes `base`, `base..head` or `base...head` (merge base) with branch suggestions; changed-file list on the left, diff on the right; F7/Shift+F7 continue into the next/previous file; viewed tracking that resets when a file's head content changes; single-line notes on a line or selection of either side, marked in the gutter, shown in the status bar and copied as Markdown; one review is remembered per project and not reopened on start
- [x] File history — Show History and Show History for Selection, in the Git tool window
- [x] Checkout / fetch — checkout saves every file first and refuses when git would overwrite local changes; fetch prunes and never prompts for credentials

## 4.5 Remote code review
- [~] Sign in — the `gh` CLI's token; no own sign-in; one GitHub remote per project (`origin` preferred); GitHub calls cannot be cancelled (30 s timeout)
- [~] PR list — Pull Requests tool window (review requested, assigned, mine, all; search), open PRs only, first 50
- [x] Open PR into private refs — navigation across the whole head from git objects; Prune Review Refs
- [~] Inline threads — folded/expanded blocks in the diff wrapped to the pane, resolved/outdated/pending state, next/previous, code fences and suggested changes set apart; inline Markdown not rendered, text not selectable; outdated threads sit on their original line
- [x] Mouse: `+` in the gutter of a review diff to comment on the hovered line, editor context menu
- [x] Comments, pending review, suggestions — line or range, reply, resolve/unresolve, suggestion block from the selected lines; a line outside the diff's hunks is refused before writing
- [x] Submit review — comment, approve, request changes, with a summary (approve and request changes checked with mocks only)
- [x] Viewed sync
- [~] Description, timeline, checks, commits — overview page (state, checks, commits, description as Markdown source); checks have no links; no timeline, no commit-by-commit review (Start Review takes `sha^..sha`)
- [x] Pending comments survive restart — drafts in the project state until GitHub confirms; then GitHub's pending review holds them

## 4.6 Settings and keymap
- [ ] Settings UI
- [ ] Keymap editor
- [~] Built-in keymaps — macOS For All (Linux), IntelliJ macOS; not selectable
- [x] IntelliJ keymap XML loader with parent inheritance
- [x] Action registry
- [x] Generated `docs/KEYMAP.md`, checked by a test
- [ ] User keymap import

## 6.2 Actions (IntelliJ ID)
Search & go to
- [x] SearchEverywhere
- [ ] GotoAction
- [x] GotoClass
- [x] GotoFile
- [x] GotoSymbol
- [x] GotoLine
- [x] RecentFiles
- [x] RecentLocations
- [ ] Switcher

Code navigation
- [x] GotoDeclaration
- [~] GotoTypeDeclaration — smart mode only
- [x] GotoImplementation
- [x] GotoSuperMethod
- [ ] GotoTest
- [x] FindUsages
- [x] ShowUsages
- [ ] HighlightUsagesInFile
- [~] QuickImplementations — Quick Definition, plain text
- [~] QuickJavaDoc — plain text
- [ ] ParameterInfo
- [x] FileStructurePopup
- [x] TypeHierarchy
- [~] CallHierarchy — callees in smart mode only
- [x] Back
- [x] Forward
- [ ] JumpToLastChange
- [ ] ShowNavBar
- [ ] SelectIn
- [x] GotoNextError — F2, through server diagnostics
- [x] GotoPreviousError — Shift+F2
- [x] MethodDown — Ctrl+Alt+Down; every declaration, including fields and properties
- [x] MethodUp — Ctrl+Alt+Up
- [ ] EditSource

Find
- [x] Find
- [ ] Replace
- [x] FindNext
- [x] FindPrevious
- [x] FindInPath
- [ ] ReplaceInPath

Bookmarks
- [x] ToggleBookmark
- [x] ToggleBookmarkWithMnemonic
- [x] ShowBookmarks
- [x] GotoBookmark0…9 — with ToggleBookmark0…9

Selection & editing
- [x] EditorSelectWord
- [x] EditorUnSelectWord
- [ ] SelectNextOccurrence
- [ ] UnselectPreviousOccurrence
- [ ] SelectAllOccurrences
- [ ] EditorCloneCaretAbove
- [ ] EditorCloneCaretBelow
- [ ] EditorToggleColumnMode
- [x] CommentByLineComment
- [ ] CommentByBlockComment
- [x] EditorDuplicate
- [x] EditorDeleteLine
- [ ] MoveStatementUp / MoveStatementDown
- [x] MoveLineUp / MoveLineDown
- [x] ExpandRegion / CollapseRegion
- [x] ExpandAllRegions / CollapseAllRegions

Windows & tabs
- [x] CloseContent
- [x] PreviousTab
- [x] NextTab
- [x] ActivateProjectToolWindow
- [~] ActivateFindToolWindow — available once Find Usages has produced results
- [ ] ActivateStructureToolWindow
- [x] ActivateVersionControlToolWindow — the Git tool window
- [ ] ActivateBookmarksToolWindow
- [ ] ActivateProblemsViewToolWindow
- [x] HideAllWindows
- [ ] JumpToLastWindow
- [ ] ShowSettings

VCS & diff
- [x] VcsShowNextChangeMarker
- [x] VcsShowPrevChangeMarker
- [x] Vcs.RollbackChangedLines
- [x] ShowDiff (`Compare.SameVersion`, Project tree only)
- [x] NextDiff
- [x] PreviousDiff
- [x] Diff.FocusOppositePane
- [ ] Vcs.QuickListPopupAction
- [ ] RecentChanges
- [x] Annotate
- [ ] CopyReference

Review (DumbJ only)
- [x] Add Review Comment — and Reply, Insert Suggested Change, Send, Send Comment Now; local notes stay (Add Review Note)
- [x] Start / Submit Review — the first comment starts it; Submit Review, Approve, Request Changes
- [x] Next / Previous Comment Thread — and Expand or Collapse Comment Thread
- [x] Resolve Thread
- [x] Toggle File Viewed
- [x] Next Unviewed File
- [x] Open PR in Browser
- [x] Copy Permalink
- [x] Pull Requests, Pull Request Overview, Prune Review Refs

Also bound (not in §6.2): OpenFile (Open Folder, no default shortcut), caret movement and selection (EditorLeft … EditorNextWordWithSelection), $SelectAll, $Copy, $Cut, $Paste, $Undo, $Redo, EditorBackSpace, EditorDelete, EditorEnter, EditorTab, EditorUnindentSelection, EditorEscape. See `docs/KEYMAP.md`.
