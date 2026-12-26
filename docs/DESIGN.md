# Pelican Stats — Design (source of truth)

Pelican Stats is part of the **Pelican suite** with Pelican Down (source: `/Users/myominnoo/Documents/GitHub/pelican-down`, read-only). The two apps must look and behave the same. Pelican Down's `src/look.rs` (palette, type scale, controls) and `src/chrome.rs` (title bar, side list, layout) are the reference. When this file and Pelican Down differ, follow Pelican Down, then update this file.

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

## 4. Font sizes (same as Pelican Down `look.rs`)
Steps from Body 13. Set once (egui text styles and the `TYPE_*` constants); do not give a label its own number.

| Role | Size (pt) | Weight / colour | Used for |
|---|---|---|---|
| Body | 13 | regular, ink | labels, buttons, menus, fields, dialog text, title bar |
| Small | 12 | regular, quiet | hints, paths, status bar |
| Caption | 10 | bold | chips only |
| Card | 14 | bold | app name in the title bar, card titles |
| Section | 16 | bold | page and dialog titles |
| Code | 11.5 | JetBrains Mono | results, commands, numbers |

## 4a. Controls (same as Pelican Down)
- Main window controls 28 px high, padding 12 × 5. Title bar controls are "tight": 22 px, padding 6 × 1.
- Radii: controls 6, segment cells and side rows 7, dialogs and menus 8, cards 12.
- Primary button: one per window, brand blue #1659C4 fill, bold white text, at least 84 × 28, at the right of the footer.
- Theme toggle: three cells (Auto, Light, Dark) on a `side` tile; selected cell is a card with a line border.
- Side rows: 28 px, icon centred 17 px from the left, label at 34 px; selected = `sel` fill and ink, others quiet.
- Group cards: `card` fill, 1 px line, radius 12, padding 14 × 12, bold quiet caption first.

Dialogs: every dialog uses the dialog kit in `src/main.rs` (`dialog_dim`, `dialog_frame`, `nav_row`, `page_title`, `group`, `row`):
- Light dim behind (black 24%). Dialog radius 8, 1 px `line` border, shadow.
- Title strip 30 px, `chrome` fill, title centred, Body bold.
- Optional sidebar 160 px, `chrome` (side) fill; side rows as in 4a.
- Page title (Section, bold). Group cards as in 4a; rows 32 px with label left and controls right.
- Footer 52 px with the primary "Close" at bottom right. Esc also closes.
- A confirmation replaces its button row; it never shares the row with other buttons.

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
| Status: working folder ........ Vars  Obs ........ R status |
+--------------------------------------------------------------+
```
- Title bar: 32 px high on macOS (40 px elsewhere). Controls 22 px (tight). App name bold Card 14.
  Left inset 84 px on macOS for the window buttons (12 px elsewhere). Logo 22 x 22 px.
- Control height: 28 px in the window, 22 px in the title bar (see 4a). Icons in the theme toggle at 75% size.
- Spacing steps: 4, 8, 12, 16 px. Use these only.
- Settings: a centred dialog over a dimmed window, with a navigation rail on the left and cards on the right.
- Status bar: working folder on the left; dataset, variable and observation counts next; R version status at the far right.
- The Properties card title states its context (`Properties: Data` or `Properties: Variable`), with the dataset or variable name directly below. Data and Variables highlight only the item whose details are shown in Properties. In Data, each row-by-column count sits directly after its dataset name. The Variables title includes the current variable count in parentheses. All four sidebar cards use a compact 2 px row gap, 14 × 12 px inner padding, and an 8 px gap between stacked cards; Variables and Properties share the same key-column width. Property values wrap for up to four lines before truncation.

## 6. UI/UX rules
- Command and Ask AI are two modes of one input. Enter runs. Shift+Enter adds a new line.
- AI output is a proposed command. The user approves it before it runs. The AI steps card sits above the input box: one line for each step with its state, then Run this step, Skip, Stop. "Run all" runs the steps in order and stops at the first error. A draft (no ready-made procedure fits) can only be copied or put in the command box.
- While a command runs, a row above the input box names it and shows a Stop button.
- Graphs open in the Graph window: "Save graph as…" at the top, the picture below it, kept in proportion.
- Settings → Runtime shows R, the add-ons, and the report tool (Quarto). Each has its state and one Install button with the download size.
- Errors show in the Results pane in the error colour, with a short fix hint.
- Long work shows progress and can be cancelled. The interface never freezes.
- Menus and dialogs only build commands. They do not have their own logic.
- Keyboard: every main action has a shortcut. Focus order goes left to right, top to bottom.
- `--screenshot <file.png>` must always work (used by automatic checks).
