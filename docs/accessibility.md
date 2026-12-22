# Accessibility

## v0 goals

- Every interactive widget exposes an AccessKit role, a name (always from `t()`), its state (checked, selected, expanded, disabled) and its actions.
- Everything works without a mouse. Tab order is the visual order. Focus is a visible 2 px accent ring on the focused control after a key moved it, and never around a region (UIK-237). Arrows move within composites (lists, menus, radio groups, tabs).
- Text fields expose their value, caret and selection as a text run with per-character lengths.
- Toasts and log errors are polite live regions: `Command::Announce` (or `Runtime::announce`) writes one of two live-region nodes in the window (UIK-99).
- A screen reader that connects after another one left is sent the whole tree again (UIK-100).
- Reduced motion is honoured, and a text-scale factor applies.

## Focus, the default button and mnemonics

- A view marks the part its focus starts in with `Element::initial_focus(view)`, where `view` names the page (UIK-446). A new name moves the focus there; a rebuild of the same page does not.
- The window buttons come last in the Tab order (UIK-447).
- `Button::default_button` is pressed by Enter unless what has the focus keeps Enter (a button, dropdown, text field, list or tile grid, or an open menu), and by Ctrl+Enter from anywhere (UIK-448).
- `mnemonic(letter)` on a button, checkbox, switch or radio option is pressed with Alt. The letter is underlined while Alt is held, and the node carries the access key "Alt+letter" (UIK-449).
- `Element::automation_id` names a node for tests and tools (UIK-452).

`cargo run -p lintel-shell --features atspi --example setup_window` opens a page that has all of these, for a check with Accessibility Insights, Accerciser or a script.

## Landmarks and F6

An app marks the big parts of its window with `Element::region(Region::new(name, label).landmark(Landmark::Navigation))`: a sidebar, the content, a status bar. Each region is a landmark in the tree (`Navigation`, `Main`, `ContentInfo`, `Banner`, `Complementary`, `Search` or a plain `Region`) named by its label, so a screen reader can list the window's parts and jump between them. The widget's own node keeps its role and takes the region's label only when it has no name; a widget with no node of its own (a column) gets one that holds its children (UIK-236).

F6 moves the focus to the next region in tree order and Shift+F6 to the previous, wrapping, as Windows and GNOME apps do (UIK-235).

- The focus lands on the widget that last had it in that region, else on the region's first focusable widget. A region with nothing focusable, or that is disabled, is skipped.
- With the focus outside every region, F6 goes to the first region after the focused widget (Shift+F6 to the last one before it).
- A region never draws a frame of its own (UIK-237). The ring is drawn around the focused control only, after a key moved the focus. A scroll view is a fallback stop: Tab and F6 reach it only when nothing focusable is inside, and it draws no ring; a list or sidebar rings its highlighted row, not the whole widget. A click focuses without any ring.
- A modal overlay keeps F6 to its own regions, as Tab; a widget that consumes F6 itself keeps it.
- `Command::focus_region("content")` from `update` does the same by name, for a shortcut of the app's own (Ctrl+L to the log). An unknown name does nothing. It runs once the view for that update is built, so a region the same update shows can be named.
- Tests: `crates/lintel-test/tests/regions.rs` walks the keys forward and back, the memory, the skipped region, a modal dialog, the command and the tree (`tests/golden/app/regions.a11y.txt`).

## Pictures

A `Picture` with a label is an `Image` node named by the label; one without is decoration and has no node. Give every picture that carries meaning a label.

## The image viewer

An `ImageView` is a focusable `Group` named by the app, and one Tab stop. Its picture is an `Image` node when the app gives `picture_label` (no node otherwise). Its marquees are a `ListBox` named "Selections" (or the app's `marquee_label`) beside which sit one `ListBoxOption` for each marquee, in the order given: the marquee's name and description, its place in the set and the set's size, `selected` for the selection, `toggled` for a tick, and `Focus` and `Click` actions. The group's active descendant is the active marquee. Core nests only a widget's own parts one level, so the options are siblings of the list box, and assistive `Click` and `Focus` on an option are not routed yet (UIK-302). Announcing a keyboard move is the app's. Arrow keys move content in content space in every locale; Tab and Shift+Tab walk the marquees and then leave.

## Number fields

A `TextField` with `spin` (and so every `NumberField`) is a `SpinButton` named by its label, with a numeric value, minimum, maximum and step, and the unit after the number in its value text ("300 dpi"). Its `hint` or `error` is its description, and an error marks it invalid. `SetValue` commits through the same path as Enter, so a screen reader sets a number that is clamped, snapped and rounded like a typed one. The two steppers are `Button` parts named "Increase {label}" and "Decrease {label}" with their bounds; core has no action for them, so assistive technology changes the number with `SetValue` (UIK-315).

## Sections and split panes

A `section` heading is a focusable `Button` named by the title with `expanded` set; its body is a `Group` named by the title and is in the tree only while open. A trailing element is a sibling of the heading, never inside it, so its own node stays reachable. The heading does not set `controls` (a widget cannot name a sibling's node id; UIK-322), and the accessibility goldens do not print `expanded` (UIK-324), so the section's tests read it from the node. A `split` divider is a focusable `Splitter` named by the app's label, vertical, with the first pane's width as its numeric value, the limits as minimum and maximum and the key step; it has no `SetValue` (UIK-328).

## Sliders

A `Slider` is a `Slider` node named by its label, horizontal, with the number as its numeric value, the range as minimum and maximum, the step, and the value text (the app's `value_text`, else the number) as its value. A `marker` adds a description, "{name}: {value}" from the `slider.marker` message. The node supports `SetValue`, which clamps and snaps and sends the value through `on_change` and `on_commit`; core has no increment or decrement action to route (UIK-315), so keys are the other way to change it. The accessibility goldens print the name, value and numeric value, minimum and maximum; the step and the description are read from the node in the slider's tests. The slider draws its own focus ring around the thumb.

## Scroll views

A hold or a drag that ends because the window lost the focus (or a dialog took the input) changes nothing in the tree: core delivers the same release a person would, so a held button's pressed look and a slider's value settle as they do on a normal release, and nothing is announced (UIK-370).

A `scroll_view` is a focusable `ScrollView` named by its label, clipping its children, and says nothing about its position (as it always did). A `scroll_view_axis` along `Horizontal` or `Both` also sets `scroll_x`, and `Both` sets `scroll_y`, each with a minimum of 0 and a maximum of the farthest offset, in logical pixels from the start side (the right edge in right to left, so the number grows as the person scrolls on, in either direction). The accessibility goldens do not print them (the log view already sets `scroll_y` and its goldens would change), so the tests read them from the node (UIK-367). Core has no scroll action to route, so assistive technology reads the position and scrolls with the keys. The view is a Tab stop only when nothing focusable is inside it, and a focused child is kept in view on both axes.

## Tile grids and strips

A `TileGrid` is a `ListBox` named by its label, horizontal in a strip and vertical otherwise, multiselectable in a multi grid, clipping its children, with `scroll_x` (a strip) or `scroll_y` (a wrapped grid that overflows) in logical pixels from the start side. Each visible tile is a `ListBoxOption` with the tile's name, its description (or else its detail line), its position and the size of the set, whether it is selected and, when it has a tick, whether it is toggled; the highlighted tile is the list box's active descendant. Each action a grid offers is a `Button` named "Rotate {name}" or "Remove {name}" for every visible tile, shown or not. As with list rows, core routes assistive Click and Focus only to the grid's own node (UIK-302), so the options and buttons are described and not routed. A drag has no assistive form: Ctrl and an arrow does the same.

## Toolbars and toggle buttons

A `toolbar` is a horizontal `Toolbar` node named by the app, holding its controls; it is not focusable itself, and its controls are one Tab stop (Tab lands on the one that last had the focus, the next Tab leaves). Left and Right (swapped in right to left), Home and End move among the enabled controls. A `Button` given `toggled(Some(on))` is a `Button` with `toggled` true or false, so assistive technology announces "pressed" or "not pressed"; the app flips it in `on_press`. An icon-only button is named by its label, and `segmented_icons` options are `Tab` nodes named by their text. A holdable button (`on_hold`) is an ordinary button to assistive technology: it clicks, and sends its start and end only for a pointer or Space press.

## Dropdowns with long labels

A `Dropdown`'s closed field draws the chosen label on one line and ends it in an ellipsis when it does not fit (UIK-392). The accessibility tree is not shortened: the `ComboBox` node's value is the full label and its name is the field's label, so assistive technology reads "Photos 600 (changed)" whole. There is no tooltip for the cut text.

## Bridges

AT-SPI on Linux and UI Automation on Windows, both through accesskit_winit. The Linux bridge is the `atspi` feature of `lintel-shell`, off by default for its size (UIK-456). `accesskit_windows` is patched to report `AccessKey` and `HeadingLevel` (`third_party/accesskit_windows`, UIK-455). Over AT-SPI, AccessKit reports neither heading levels nor access keys, so Orca hears a heading without its level.

## Tests

- An accessibility-tree text golden per gallery page, and an automated check that no focusable node lacks a name.
- Linux: a live AT-SPI dump of the running window (a small Python client on a private accessibility bus), and a manual Orca pass per release.
- Windows: a scripted UIA dump in the Windows 11 VM against a golden, and a manual Narrator pass.

## What the spike showed

The tree exposes the window, title bar, the three window buttons, heading, paragraph, button, checkbox and text field with name, role, state and value (`UIK-41`). The same tree through UIA lists every control with a name and a control type (`UIK-44`). eframe's text run for Arabic is scrambled because it has no bidi (`UIK-45`).

## Out of scope for v0

macOS, rich-text accessibility, high-contrast themes (the setting is read on Linux and Windows and given to the app; no theme is built from it), touch, automated screen-reader runs (manual Orca checks instead) and magnifier caret tracking.

## Cards

A card's surface is an unnamed `Group` with the card's box (UIK-248), so the tree has a node whose size and place a query can check. It has no name, so it is not a landmark and is not reachable by Tab, and screen readers skip an unnamed group.
