# Pelican Stats — Design (source of truth)

This file is the source of truth for the look and behaviour of Pelican Stats.
When code and this file differ, this file is correct. Change this file first, then the code.
`docs/craft-anything-design.md` is background reference only.

## 1. Design principles
1. One command language. Every action in a menu, button or node gives a command. The command shows in History and Results.
2. Reproducible work. A session must replay from its commands (do-file) alone.
3. Results first. The Results pane gets the most space. Chrome stays quiet.
4. Plain words. Use short, clear labels. Do not use jargon in the interface.
5. Do not reinvent. Use R for statistics (see `docs/PLAN.md`). Our code translates and presents.
6. Safe AI. AI uses registered high-level procedures only. The user sees each command before it runs.
7. Same tokens everywhere. Do not use ad-hoc colours, sizes or spacing.

## 2. Visual theme
Two themes: Studio Light and Studio Dark. Auto follows the system. The title bar follows the theme.

| Token | Light | Dark |
|---|---|---|
| page / results background | #FAF9F7 | #1B1C1F |
| chrome (title bar, toolbar) | #E9E8E4 | #101014 |
| card | #FAF9F7 | #1B1C1F |
| text (ink) | #101014 | #F2F1EE |
| quiet text | #5D5C5E | #8D8D8D |
| line (borders) | #CECDCB | #343436 |
| separator | #DBDAD8 | #242527 |
| hover | #E4E4E1 | #2A2B2E |
| accent | #1659C4 | #74AAFF |
| error | #B3261E | #FF6259 |
| success | #127536 | #5BBF8F |

- Corner radius: 4 px for controls and logo; cards may use 8 px.
- Borders: 1 px, colour `line`.
- Icons: line glyphs drawn with the painter, 1.5 px stroke.

## 3. Fonts
- Interface: Figtree (proportional). Bold for titles.
- Results, commands, code, numbers, paths: JetBrains Mono.
- Both are embedded from `assets/fonts/` with their OFL licences.

## 4. Font sizes
Use only these three sizes. Do not add other sizes.
| Use | Size (pt) |
|---|---|
| All interface text: labels, buttons, menus, panes, dialog body, card and section titles (bold) | 11 |
| Title bar labels, app name, dialog titles (bold), dialog close × | 13 |
| Results, commands, code | 12.5 |

Dialogs (Settings, Set up R) use the same chrome: dimmed window, centred card, header with title and ×, separator, body, footer. A confirmation replaces the footer row; it never shares the row with other buttons.

## 5. Layout
```
+--------------------------------------------------------------+
| Title bar: logo, name, menus ........ theme, AI, mode, gear  |
+--------------------------------------------------------------+
| Toolbar: Open Save | Graph Data Editor Describe Summarize | Clear |
+-----------+----------------------------------+---------------+
| History   | Results                          | Variables     |
|           |                                  |---------------|
|           |                                  | Properties    |
+-----------+----------------------------------+---------------+
| Command / Ask AI tabs, input box, Run                        |
+--------------------------------------------------------------+
| Status: working folder ..................... Vars  Obs      |
+--------------------------------------------------------------+
```
- Title bar: 32 px high on macOS (40 px elsewhere). Controls 20 px (22 px elsewhere), with a gap to the bar edge.
  Left inset 84 px on macOS for the window buttons (12 px elsewhere). Logo 22 x 22 px.
- Control height everywhere: same as the title bar (20 px macOS, 22 px elsewhere). Button padding: 10 x 2 px. Icons inside controls at 75% size. Menu margin: 6 px.
- Spacing steps: 4, 8, 12, 16 px. Use these only.
- Settings: a centred dialog over a dimmed window, with a navigation rail on the left and cards on the right.

## 6. UI/UX rules
- Command and Ask AI are two modes of one input. Enter runs. Shift+Enter adds a new line.
- AI output is a proposed command. The user approves it before it runs.
- Errors show in the Results pane in the error colour, with a short fix hint.
- Long work shows progress and can be cancelled. The interface never freezes.
- Menus and dialogs only build commands. They do not have their own logic.
- Keyboard: every main action has a shortcut. Focus order goes left to right, top to bottom.
- `--screenshot <file.png>` must always work (used by automatic checks).
