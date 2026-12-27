# Themes of your own

(ADR 0117; the desktop build only: a browser has no themes folder.)

A theme is a small text file that gives colours to the interface's **roles**: the panels, the
text, the accent, the timeline's blocks and so on. You don't need to rebuild anything: put the
file in the themes folder and pick it.

1. Open **Preferences › Appearance › Theme** and click **Export Current Theme**. trents ads writes
   the look you are using, every colour of it, to `my-theme.json` in the themes folder and lists
   it under the built-in themes.
2. Click **Open Themes Folder** and open the file in any text editor. Change some colours, and
   give it a name.
3. Click **Reload**. The list is read again, and if your theme is the one in use, the whole
   interface redraws with the new colours at once.

A theme only needs the colours it changes. This one is complete:

```json
{
  "anicraft_theme": 1,
  "name": "Ember",
  "author": "Your name",
  "base": "dark",
  "colors": {
    "chrome": "#1a1418",
    "panel": "#221a20",
    "panel_alt": "#2a2028",
    "header": "#352833",
    "hover": "#453441",
    "active": "#5a4354",
    "field": "#150f13",
    "border": "#44333f",
    "text": "#f2e9ee",
    "text_dim": "#c2b1bb",
    "text_faint": "#a8959f",
    "icon": "#c9b6c0",
    "icon_accent": "#d6336c59",
    "accent": "#d6336c",
    "accent_end": "#f08c2e",
    "accent_dim": "#5a1f38",
    "accent_text": "#ff8fb3"
  }
}
```

* `anicraft_theme` is always `1`.
* `base` is `dark`, `light` or `high-contrast`: the built-in theme yours starts from. Every
  colour you leave out keeps that theme's value. Use `light` when your text is darker than your
  panels.
* `colors` gives each role a colour as `#rrggbb`. An exported theme lists every role there is;
  the names say what they colour (`panel`, `text`, `accent`, `span` for a timeline span holding
  artwork, `tween`, `playhead`, `onion_past`…).
* **`icon_accent`** fills the closed shapes of the icons with a second colour, under their
  outlines. Add two more digits for how solid it is (`59` is about a third), so the outline stays
  clear. Leave it out for plain outline icons.
* **`accent_end`** turns the thin accent bars (beside panel titles, under the active tab) into a
  gradient from `accent` to this colour. Leave it out for a flat bar.

**A theme that would be hard to read is not used.** trents ads measures the contrast of each pair
of colours it draws together. Text needs 4.5:1 against what it sits on, and icons and the focus
ring need 3:1 (WCAG AA). A theme that falls short stays in the list, greyed out, with a line that
says which colours to change, for example *"text_dim on panel has a contrast of 2.47:1; it needs
4.5:1"*. The same happens for a mistyped role name or a colour that isn't written as `#rrggbb`: the
theme is refused whole, never applied in part. If the theme you are using stops passing after an
edit, trents ads shows the built-in theme it is based on until you mend the file and click
**Reload**.

The themes folder is `themes` in the settings folder shown at the bottom of Preferences (in a
portable copy, `data/themes` beside the app). The browser version has the built-in themes only.
