//! The user guide's generated pages (ADR 0069): the command reference, from the engine's
//! command registry, and the shortcut reference, from the same defaults the shortcut editor
//! shows (registry shortcuts and aliases, tool keys, view keys and the fixed keys), with the
//! macOS spelling beside the Windows and Linux one.
//!
//! They live in the shell because the keys do: tool and view keys and the macOS labels are
//! the shell's. A test compares them with `docs/guide/reference/` and fails when they are
//! stale; `ANICRAFT_BLESS_GUIDE=1 cargo test -p anicraft guide_reference` writes them.

use crate::platform::{Os, shortcut_label_for, key_arrives_on, unavailable_on};

/// The command reference page.
pub const COMMANDS_FILE: &str = "reference/commands.md";
/// The shortcut reference page.
pub const SHORTCUTS_FILE: &str = "reference/shortcuts.md";

/// Markdown-safe text: the characters that would start emphasis, links, code or a table cell.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '#') {
            out.push('\\');
        }
        out.push(if c == '\n' { ' ' } else { c });
    }
    out
}

/// A registry chord on macOS, with the symbols.
fn mac(k: &str) -> String {
    shortcut_label_for(Os::Mac, k, true)
}

/// `Ctrl+Shift+S` and, where macOS writes it differently, `⇧⌘S` beside it.
fn both(k: &str) -> String {
    let m = mac(k);
    if m == k { format!("**{}**", esc(k)) } else { format!("**{}** (macOS **{}**)", esc(k), esc(&m)) }
}

/// The groups in the order the shortcut editor shows them, then any others in name order.
fn ordered(mut groups: Vec<&str>) -> Vec<&str> {
    let rank = |g: &str| crate::dialogs::GROUP_ORDER.iter().position(|x| *x == g).unwrap_or(usize::MAX);
    groups.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.cmp(b)));
    groups.dedup();
    groups
}

/// The commands the guide lists: the studio is a web page, so the ones a browser can run.
fn listed() -> Vec<anicraft_engine::CommandSpec> {
    anicraft_engine::commands().into_iter().filter(|c| unavailable_on(Os::Web, c.id).is_none()).collect()
}

/// The command reference: every command, by top menu, with its id, menu path, default key,
/// whether it changes the document, and its parameters.
pub fn commands_md() -> String {
    let cmds = listed();
    let mut out = String::from("# Command reference\n\n");
    out.push_str(
        "Every command in the menus and the command palette (**Ctrl+K**, macOS **⌘K**), listed by menu. Commands that change the \
         document are one undo step each. Your own shortcuts (**Edit › Keyboard Shortcuts**) replace the defaults shown here; see the \
         [shortcut reference](shortcuts.md).\n",
    );
    const HEADLESS: &str = "Not in a menu";
    let top = |m: &'static str| if m.is_empty() { HEADLESS } else { m.split('/').next().unwrap_or(HEADLESS) };
    let groups = ordered(cmds.iter().map(|c| top(c.menu)).filter(|g| *g != HEADLESS).collect());
    for g in groups {
        let in_group: Vec<_> = cmds.iter().filter(|c| top(c.menu) == g).collect();
        if in_group.is_empty() {
            continue;
        }
        out.push_str(&format!("\n## {}\n\n", esc(g)));
        for c in in_group {
            let mut line = format!("- **{}**", esc(c.label));
            // The submenu, when there is one (the section is the top menu).
            if c.menu.contains('/') {
                line.push_str(&format!(" · {}", esc(&c.menu.replace('/', " › "))));
            }
            if let Some(k) = c.shortcut.filter(|k| key_arrives_on(Os::Web, k)) {
                line.push_str(&format!(" · {}", both(k)));
            }
            if c.mutates {
                line.push_str(" · changes the document");
            }
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

/// The shortcut reference: every default key, by group, for Windows and Linux and for macOS.
pub fn shortcuts_md() -> String {
    let mut out = String::from("# Shortcut reference\n\n");
    out.push_str(
        "The default keyboard shortcuts. On macOS, **Ctrl** is **⌘** (Command) and **Alt** is **⌥** (Option). \
         To change a shortcut, open **Edit › Keyboard Shortcuts** (**Ctrl+Alt+Shift+K**): see \
         [Preferences, shortcuts, accessibility and languages](../preferences-shortcuts-accessibility.md). \
         The keys in the fixed rows can't be reassigned. Every command, with or without a key, is in the \
         [command reference](commands.md).\n",
    );
    // (group, action, keys): the bindable actions with default keys, then the fixed keys.
    // A command in a submenu is named with it ("Timeline › Keyframe"), as the menus show it.
    let cmds = anicraft_engine::commands();
    let name = |a: &crate::keymap::Action| match cmds.iter().find(|c| c.id == a.id).and_then(|c| c.menu.split_once('/')) {
        Some((_, sub)) => format!("{} › {}", sub.replace('/', " › "), a.label),
        None => a.label.to_string(),
    };
    let mut rows: Vec<(&str, String, Vec<&str>)> = crate::keymap::actions()
        .into_iter()
        .filter(|a| unavailable_on(Os::Web, a.id).is_none())
        .map(|a| (a.group, name(&a), a.defaults.into_iter().filter(|k| key_arrives_on(Os::Web, k)).collect()))
        .filter(|(_, _, keys): &(_, _, Vec<_>)| !keys.is_empty())
        .collect();
    for (group, label, keys) in crate::dialogs::fixed_rows() {
        // A page is closed with its tab.
        if !matches!(label, "Quit" | "Exit") {
            rows.push((group, label.to_string(), keys));
        }
    }
    for g in ordered(rows.iter().map(|r| r.0).collect()) {
        out.push_str(&format!("\n## {}\n\n| Action | Windows and Linux | macOS |\n|---|---|---|\n", esc(g)));
        for (_, label, keys) in rows.iter().filter(|r| r.0 == g) {
            let win: Vec<String> = keys.iter().map(|k| esc(k)).collect();
            let mac: Vec<String> = keys.iter().map(|k| esc(&mac(k))).collect();
            out.push_str(&format!("| {} | {} | {} |\n", esc(label), win.join(", "), mac.join(", ")));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn reference_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs").join("guide")
    }

    /// Compares a generated page with the committed one (line endings aside), or writes it
    /// when `ANICRAFT_BLESS_GUIDE` is set.
    fn fresh(file: &str, generated: &str) {
        let path = file.split('/').fold(reference_dir(), |p, part| p.join(part));
        if std::env::var_os("ANICRAFT_BLESS_GUIDE").is_some() {
            std::fs::create_dir_all(path.parent().expect("has a folder")).expect("folder");
            std::fs::write(&path, generated).expect("writes the reference");
            return;
        }
        let committed = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        assert!(
            committed == generated,
            "docs/guide/{file} is out of date with the commands and shortcuts. Regenerate it with\n  ANICRAFT_BLESS_GUIDE=1 cargo test -p anicraft guide_reference\nand commit the result."
        );
    }

    #[test]
    fn guide_reference_commands_are_current() {
        fresh(COMMANDS_FILE, &commands_md());
    }

    #[test]
    fn guide_reference_shortcuts_are_current() {
        fresh(SHORTCUTS_FILE, &shortcuts_md());
    }

    #[test]
    fn guide_reference_lists_every_command_and_key() {
        let md = commands_md();
        assert!(!md.contains("Plug-in") && !md.contains("Export Video") && !shortcuts_md().contains("Exit"), "only what the studio offers");
        for c in listed().iter().filter(|c| !c.menu.is_empty()) {
            assert!(md.contains(&format!("- **{}**", esc(c.label))), "{} missing from the command reference", c.id);
        }
        assert!(!md.contains("Parameters:") && !md.contains("ADR "), "the reference is for people using the menus");
        let keys = shortcuts_md();
        assert!(keys.contains("| Timeline › Keyframe | F6 | F6 |"), "{keys}");
        assert!(keys.contains("Ctrl+Shift+S") && keys.contains("⇧⌘S"), "macOS spellings beside the others");
        assert!(keys.contains("| Selection | V | V |"), "tool keys are listed");
    }

    #[test]
    fn reference_text_is_markdown_safe() {
        assert_eq!(esc("a|b *c* [d]"), "a\\|b \\*c\\* \\[d\\]");
    }
}
