#![expect(
    clippy::unwrap_used,
    reason = "integration test: a panic is the failure report"
)]

use std::path::PathBuf;

use dumbj_actions::builtin::{self, Platform};
use dumbj_actions::{
    Action, Bindings, Dispatch, KeyDispatcher, Modifier, Modifiers, Shortcut, ShortcutStyle,
    render_keymap_markdown,
};

const MACOS_FOR_ALL: &str = "macOS For All";
const IDEA_MACOS: &str = "Mac OS X 10.5+";
const IDEA_DEFAULT: &str = "$default";

fn shown(keymap: &str, intellij_id: &str, style: ShortcutStyle) -> Vec<String> {
    let resolved = builtin::library().unwrap().resolve(keymap).unwrap();
    resolved
        .shortcuts(intellij_id)
        .iter()
        .filter_map(|s| s.display(style))
        .collect()
}

fn linux(intellij_id: &str) -> Vec<String> {
    shown(MACOS_FOR_ALL, intellij_id, ShortcutStyle::Linux)
}

fn macos(intellij_id: &str) -> Vec<String> {
    shown(IDEA_MACOS, intellij_id, ShortcutStyle::MacOs)
}

/// The canary bindings from BRIEF §6.1. If the vendored XML changes one of these, the XML
/// is right: update the test and tell the project owner.
#[test]
fn macos_for_all_known_bindings() {
    assert_eq!(linux("SearchEverywhere"), ["Shift Shift"]);
    assert_eq!(linux("GotoDeclaration"), ["Ctrl+B", "Ctrl+Click"]);
    assert_eq!(linux("FindUsages"), ["Alt+F7"]);
    assert_eq!(linux("FileStructurePopup"), ["Ctrl+F12"]);
    assert_eq!(linux("ActivateProjectToolWindow"), ["Alt+1"]);
    // BRIEF §6.1 and the plugin README say Ctrl+Alt+G / Alt+Shift+G. The vendored XML
    // lists FindNext twice (F3, then Ctrl+G) and IntelliJ keeps the later entry.
    assert_eq!(linux("FindNext"), ["Ctrl+G"]);
    assert_eq!(linux("FindPrevious"), ["Alt+Shift+G"]);
    assert_eq!(linux("CloseContent"), ["Ctrl+W"]);
    assert_eq!(linux("NextTab"), ["Ctrl+Shift+]"]);
    assert_eq!(linux("PreviousTab"), ["Ctrl+Shift+["]);
    assert_eq!(linux("HideAllWindows"), ["Ctrl+Shift+F12"]);
    assert_eq!(linux("GotoLine"), ["Ctrl+L"]);
    assert_eq!(linux("Find"), ["Ctrl+F"]);
    assert_eq!(linux("EditorSelectWord"), ["Alt+Up"]);
}

#[test]
fn intellij_macos_known_bindings() {
    assert_eq!(macos("SearchEverywhere"), ["Shift Shift"]);
    assert_eq!(macos("GotoDeclaration"), ["⌘B", "⌘Click", "Middle Click"]);
    assert_eq!(macos("CloseContent"), ["⌘W"]);
    assert_eq!(macos("ActivateProjectToolWindow"), ["⌘1"]);
    assert_eq!(macos("FindNext"), ["⌘G"]);
    // Inherited from $default with Control and Meta swapped, as IntelliJ does on macOS.
    assert_eq!(macos("HideAllWindows"), ["⇧⌘F12"]);
    assert_eq!(macos("FileStructurePopup"), ["⌘F12"]);
    assert_eq!(macos("FindUsages"), ["⌥F7"]);
}

#[test]
fn every_vendored_keymap_parses_cleanly() {
    let library = builtin::library().unwrap();
    for name in [
        IDEA_DEFAULT,
        IDEA_MACOS,
        MACOS_FOR_ALL,
        "Default for XWin",
        "Default for GNOME",
        builtin::DUMBJ_LINUX,
        builtin::DUMBJ_MACOS,
        builtin::DUMBJ_DEFAULT,
    ] {
        let file = library.get(name).unwrap();
        assert_eq!(file.warnings(), [] as [String; 0], "warnings in `{name}`");
        library.resolve(name).unwrap();
    }
}

#[test]
fn every_action_is_mapped_from_an_intellij_id() {
    let map = builtin::action_id_map().unwrap();
    for action in Action::all() {
        assert!(
            map.intellij_ids(action).next().is_some(),
            "{action} has no IntelliJ ID"
        );
    }
}

#[test]
fn every_action_with_an_intellij_shortcut_is_bound_on_both_platforms() {
    for platform in [Platform::Linux, Platform::MacOs] {
        let bindings = builtin::default_bindings(platform).unwrap();
        for action in Action::all() {
            let bound = bindings
                .shortcuts(action)
                .iter()
                .any(|shortcut| !matches!(shortcut, Shortcut::Unsupported(_)));
            let unbound_in_intellij = [
                Action::OpenFolder,
                Action::OpenRecent,
                Action::CloseAllTabs,
                Action::CloseOtherTabs,
                Action::ActivateHierarchyToolWindow,
                Action::ExportReviewNotes,
            ];
            assert_eq!(
                bound,
                !unbound_in_intellij.contains(&action),
                "{action} on {platform:?}"
            );
        }
        assert_ne!(bindings.unmapped_intellij_actions(), [] as [String; 0]);
    }
}

fn bindings(platform: Platform, base: &str) -> Bindings {
    builtin::bindings_for(platform, Some(base), &[]).unwrap()
}

#[test]
fn dumbj_shortcuts_do_not_clash_with_the_intellij_keymaps() {
    let map = builtin::action_id_map().unwrap();
    let own = |action: Action| map.intellij_ids(action).any(|id| id.starts_with("DumbJ."));
    let mut clashes = Vec::new();
    for (base, _) in builtin::BASE_KEYMAPS {
        let bindings = bindings(Platform::Linux, base);
        assert_ne!(
            bindings.iter().filter(|(action, _)| own(*action)).count(),
            0
        );
        for (action, shortcuts) in bindings.iter().filter(|(action, _)| own(*action)) {
            for (other, taken) in bindings.iter().filter(|(other, _)| *other != action) {
                for shortcut in shortcuts.iter().filter(|shortcut| taken.contains(shortcut)) {
                    let keys = shortcut.display(ShortcutStyle::Linux).unwrap_or_default();
                    clashes.push(format!("{base}: {action} and {other} share {keys}"));
                }
            }
        }
    }
    assert_eq!(clashes, [] as [String; 0]);
}

#[test]
fn every_base_keymap_binds_what_the_default_binds() {
    let default = builtin::default_bindings(Platform::Linux).unwrap();
    let mut unbound = Vec::new();
    for (base, _) in builtin::BASE_KEYMAPS {
        let bindings = bindings(Platform::Linux, base);
        for action in Action::all() {
            if bindings.shortcuts(action).is_empty() && !default.shortcuts(action).is_empty() {
                unbound.push(format!("{base}: {action}"));
            }
        }
    }
    // IntelliJ's GNOME keymap unbinds these two itself.
    assert_eq!(
        unbound,
        [
            "Default for GNOME: edit.move-line-up",
            "Default for GNOME: edit.move-line-down"
        ]
    );
}

#[test]
fn the_default_is_the_platform_base_under_either_name() {
    for (platform, base, own) in [
        (Platform::Linux, MACOS_FOR_ALL, builtin::DUMBJ_LINUX),
        (Platform::MacOs, IDEA_MACOS, builtin::DUMBJ_MACOS),
    ] {
        let default = builtin::default_bindings(platform).unwrap();
        assert_eq!(default.keymap_name(), own);
        assert_eq!(bindings(platform, base), default);
        assert_eq!(bindings(platform, own), default);
    }
}

#[test]
fn a_user_keymap_keeps_dumbj_actions_of_its_base() {
    let user = dumbj_actions::KeymapFile::parse(
        r#"<keymap version="1" name="Mine" parent="Default for GNOME">
             <action id="GotoFile"><keyboard-shortcut first-keystroke="control P"/></action>
           </keymap>"#,
    )
    .unwrap();
    let mine =
        builtin::bindings_for(Platform::Linux, Some("Mine"), std::slice::from_ref(&user)).unwrap();
    let gnome = bindings(Platform::Linux, "Default for GNOME");
    let shown = |bindings: &Bindings, action| -> Vec<String> {
        bindings
            .shortcuts(action)
            .iter()
            .filter_map(|shortcut| shortcut.display(ShortcutStyle::Linux))
            .collect()
    };
    assert_eq!(mine.keymap_name(), "Mine");
    assert_eq!(shown(&mine, Action::GotoFile), ["Ctrl+P"]);
    for action in [Action::StartReview, Action::Back, Action::GotoClass] {
        assert_eq!(shown(&mine, action), shown(&gnome, action), "{action}");
    }
    assert_ne!(shown(&mine, Action::StartReview), [] as [String; 0]);

    let unknown = builtin::bindings_for(Platform::Linux, Some("Nope"), &[user]).unwrap_err();
    assert_eq!(
        unknown.to_string(),
        "keymap \"Nope\" is not one of macOS For All, Mac OS X 10.5+, Default for XWin, \
         Default for GNOME, $default, Mine"
    );
    let taken = dumbj_actions::KeymapFile::parse(r#"<keymap name="DumbJ"/>"#).unwrap();
    assert!(builtin::bindings_for(Platform::Linux, None, &[taken]).is_err());
}

const GNOME_SHORTCUTS: &str = include_str!("../../../keymaps/gnome-shortcuts.txt");

/// The strokes of GTK accelerators such as `<Control><Alt>Down`. Keys the keymaps cannot
/// name (media keys, Print) are left out.
fn gnome_strokes() -> Vec<dumbj_actions::KeyStroke> {
    GNOME_SHORTCUTS
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split(' ').next())
        .filter_map(|accelerator| {
            let (modifiers, key) = accelerator.rsplit_once('>').unwrap_or(("", accelerator));
            let awt: Vec<String> = modifiers
                .split('>')
                .filter(|modifier| !modifier.is_empty())
                .map(|modifier| match modifier {
                    "<Control" | "<Ctrl" | "<Primary" => "control".to_owned(),
                    "<Super" => "meta".to_owned(),
                    other => other.trim_start_matches('<').to_lowercase(),
                })
                .chain([key.to_uppercase()])
                .collect();
            awt.join(" ").parse().ok()
        })
        .collect()
}

#[test]
fn every_action_keeps_a_shortcut_that_stock_gnome_does_not_take() {
    let taken = gnome_strokes();
    for canary in ["alt SPACE", "control alt F7", "control alt shift DOWN"] {
        assert!(taken.contains(&canary.parse().unwrap()), "{canary}");
    }
    let bindings = builtin::default_bindings(Platform::Linux).unwrap();
    let reaches_the_app = |shortcut: &Shortcut| match shortcut {
        Shortcut::Keyboard { first, .. } => !taken.contains(first),
        Shortcut::DoubleModifier(_) | Shortcut::DoubleModifierKey(_) => true,
        Shortcut::Mouse(_) | Shortcut::Unsupported(_) => false,
    };
    let lost: Vec<String> = bindings
        .iter()
        .filter(|(_, shortcuts)| {
            shortcuts
                .iter()
                .any(|shortcut| matches!(shortcut, Shortcut::Keyboard { .. }))
        })
        .filter(|(_, shortcuts)| !shortcuts.iter().any(reaches_the_app))
        .map(|(action, _)| action.to_string())
        .collect();
    assert_eq!(lost, [] as [String; 0]);
}

#[test]
fn default_linux_bindings_dispatch() {
    let bindings: Bindings = builtin::default_bindings(Platform::Linux).unwrap();
    let mut dispatcher = KeyDispatcher::new(&bindings);
    let stroke = |text: &str| text.parse().unwrap();
    assert_eq!(
        dispatcher.key_down(stroke("control W"), |_| true),
        Dispatch::Action(Action::CloseTab)
    );
    assert_eq!(dispatcher.key_down(stroke("alt 1"), |_| true), {
        Dispatch::Action(Action::ActivateProjectToolWindow)
    });
    assert_eq!(
        dispatcher.key_down(stroke("W"), |_| true),
        Dispatch::Unhandled
    );
    let click = |text: &str| text.parse::<dumbj_actions::MouseStroke>().unwrap();
    let all = |_| true;
    assert_eq!(
        dispatcher.mouse_down(click("ctrl button1"), all),
        Some(Action::GotoDeclaration)
    );
    assert_eq!(
        dispatcher.mouse_down(click("button4"), all),
        Some(Action::Back)
    );
    assert_eq!(
        dispatcher.mouse_down(click("button5"), all),
        Some(Action::Forward)
    );
    assert_eq!(
        dispatcher.mouse_down(click("button1"), all),
        None,
        "a plain click is unbound"
    );
    assert_eq!(
        dispatcher.mouse_down(click("ctrl button1"), |_| false),
        None
    );
    let now = std::time::Instant::now();
    let shift = Modifiers::only(Modifier::Shift);
    let fired: Vec<_> = [shift, Modifiers::NONE, shift, Modifiers::NONE]
        .into_iter()
        .map(|modifiers| dispatcher.modifiers_changed(modifiers, now, |_| true))
        .collect();
    assert_eq!(fired, [None, None, None, Some(Action::SearchEverywhere)]);
}

#[test]
fn keymap_md_is_up_to_date() {
    let linux = builtin::default_bindings(Platform::Linux).unwrap();
    let macos = builtin::default_bindings(Platform::MacOs).unwrap();
    let expected = render_keymap_markdown(&linux, &macos, &builtin::action_id_map().unwrap());
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/KEYMAP.md");
    if std::env::var_os("DUMBJ_REGENERATE_KEYMAP").is_some() {
        std::fs::write(&path, &expected).unwrap();
    }
    let actual = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        actual == expected,
        "docs/KEYMAP.md is out of date. Regenerate it with \
         `DUMBJ_REGENERATE_KEYMAP=1 cargo nextest run -p dumbj-actions keymap_md_is_up_to_date`."
    );
}
