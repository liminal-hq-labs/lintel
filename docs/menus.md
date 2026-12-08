# Menus

Menus are in `lintel-widgets`: `menu_model.rs` (the model, the open state and the keyboard rules), `menu_popup.rs` (the layer that measures, places and draws the open panels), `menu_bar.rs`, `app_menu.rs`, `context_menu.rs` and `shortcuts.rs`. The decisions are UIK-134 to UIK-137.

## Declare once

A `MenuModel` is a list of `Menu`s. Each holds `MenuEntry`s: an item (`MenuItem::new`, `::check`, `::radio`, with `.shortcut()` and `.enabled()`), a `Separator`, or a submenu (a `Menu`). An item carries the message it sends. The bar shows the menus as titles; the app menu shows every menu's entries as one list, a single line between menus, submenus kept.

A label marks its mnemonic with `&` before a letter (`&Save`; `&&` is an ampersand). For a script without the letter, translators put a Latin letter in brackets (`ملف (&F)`).

The letter is underlined only when Alt is pressed or the keyboard opened the menu, and hidden again when the menu closes or the next pointer press arrives (`Menus::mnemonics(MnemonicMode::OnAlt)`, the default). `MnemonicMode::Always` underlines it all the time (UIK-196).

## The app menu's header and headings

`Menus::app_entries` takes the app menu's list. Besides items, separators and submenus it can hold `MenuEntry::Heading(text)`, a small title over the group beneath it, and one `MenuEntry::Header(MenuHeader::new(mark, name))` at the head: the app's mark and name, as Folio's and Fizz Level Studio's app menus lead with. Neither can be chosen or reached by the arrows. `AppMark::Icon(master)` fills the paths of an SVG master (`assets/icon.svg`) in the accent colour; `AppMark::Wordmark` is the seam for a drawn wordmark (UIK-207). Menu bar titles are padded 10 px each side, 2 px apart, 8 px from the bar's end (UIK-209).

## Icons

`MenuItem::icon(RibbonIcon)` (and `Menu::icon` for a submenu entry) draws a 16 px glyph before the label, from the ribbon's set in `assets/icons/`. When any entry of a panel has an icon, every row of that panel keeps the column (after the tick or dot column), so labels line up; a panel without icons is unchanged. The glyph takes the label's colour, so it follows the theme, the highlight and the muted colour of a disabled item, and it is placed on whole logical pixels for 1x and 2x. Undo, Redo and Play flip in right-to-left layouts (`RibbonIcon::mirrors_in_rtl`). Icons are decoration: the accessible name, role and state are the label's (UIK-252). A tick and an icon can share a row; an app that wants one or the other omits the icon on check items.

## Wire it into an app

```rust
// In the model: the state of the open menu.
menus: MenuState,

// In update:
Msg::Menu(event) => self.menus.apply(event),

// In view:
let menus = Menus::new(self.model(), &self.menus, Msg::Menu)
	.bar_visible(self.show_bar)
	.with_context_menu(self.context_menu());
menus.host(page)  // the window root; page holds menus.bar() and menus.app_button(label)
```

`host` is the root of the view: it runs the shortcuts table, handles F10, a lone Alt and Alt with a letter, and draws the open menu over everything. `menus.context(id, content)` wraps content that opens context menu `id` on a secondary click, or on Shift+F10 when something inside has the focus. The app's items send their own messages, so a tick item's message should toggle the state its tick shows.

## Behaviour

- The layer has the keyboard focus while a menu is open. Arrows, Home and End move over selectable entries (separators and disabled entries are skipped) and wrap; Right opens a submenu and Left or Escape closes it (swapped in right-to-left locales); Enter or Space chooses; a letter is a mnemonic first and a type-ahead prefix otherwise; Tab, a click outside and a second lone Alt close.
- On the bar, Left and Right change menu, hovering another title switches to it, and hovering a submenu opens it.
- Shortcuts run when the focused widget and its ancestors leave a key alone. A disabled item's shortcut does nothing; `Shortcuts::duplicates` finds a key bound twice.
- Panels are pulled back inside the window, when they are drawn there. Where the shell has popup surfaces, each panel is a popup of its own and the compositor keeps it on the screen instead ([popups.md](popups.md)). A menu taller than the window is not scrolled.

## Tests

`crates/lintel-test/tests/menus.rs`: goldens in `tests/golden/menus/` (PNG at 1x and 2x, accessibility text) and keyboard and pointer tests over every menu. The keyboard rules also have unit tests in `menu_model.rs` and `shortcuts.rs`.

## The app menu button with the app's mark and name

`menus.app_button(label)` is three lines in a square. `menus.app_button_branded(label, AppButtonMark::Picture(image), name)` (or `AppButtonMark::Icon(svg)`) draws the app's mark and name instead, as GNOME and Windows apps do, and opens the same list; `label` stays its accessible name (UIK-238).
