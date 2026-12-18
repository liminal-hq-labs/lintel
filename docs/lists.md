# Lists and navigation

The widgets for choosing among many things: the list, the tree, tabs, the sidebar and the scroll view. They are in `lintel-widgets`; their decisions are UIK-149 to UIK-159.

## The list

`List` is one widget that draws, scrolls and describes all its rows. Rows are a fixed height, so the rows in view are arithmetic and only those are built, painted and described. A list of 10,000 rows costs a wheel step 0.08 ms (p95) in a release build.

- **Rows.** `List::new(label, mode, items)` takes the rows; `List::virtual_rows(label, mode, count, row)` takes a function that builds row `index` when it is needed. A `ListItem` has an id (stable across filtering and sorting), a label, an optional detail, and may be disabled.
- **Modes.** `SelectMode::Single` keeps one row; `Multi` allows any number; `Check` ticks rows.
- **Selection.** The app owns a `Selection` and receives the next one in `on_change`. Enter sends the active row to `on_activate`.

| Gesture | Single | Multi | Check |
| --- | --- | --- | --- |
| Click | Selects the row | Selects only the row | Toggles the tick |
| Ctrl+click | As click | Toggles the row | As click |
| Shift+click | As click | Selects the range from the anchor | Ticks the range |
| Ctrl+Shift+click | As click | Adds the range | Ticks the range |
| Up, Down, Home, End, Page Up, Page Down | Move and select | Move and select | Move only |
| Shift+arrow | As arrow | Extends the range | Ticks the range |
| Ctrl+arrow | As arrow | Moves only | Moves only |
| Space | Selects | Toggles the row | Toggles the tick |
| Ctrl+A | Nothing | Selects every enabled row | Ticks every enabled row |
| A typed letter | Finds a row by prefix and selects it | The same | Finds the row and moves to it |

Disabled rows are skipped by the keyboard, the ranges and Select all. A typed prefix is forgotten after a pause of a second or when the list loses focus; typing the same letter again walks through the rows that start with it.

## The tree

`List::tree(label, items)` takes the rows that are visible now, each with a `level` and, when it can open, `expandable(open)`. The app owns what is open and handles `on_toggle(id, open)`. Right opens a closed row and steps into an open one; Left closes an open row and steps up to the parent (swapped in a right-to-left locale). A click on the chevron opens or closes the row.

## The filter

`filter_field(value, on_change)` is a text field above the list: Escape clears it and Down moves to the list. `filter::matches(query, text)` is the rule (case-insensitive, every word of the query must appear). The app keeps the rows that match and gives them to the list.

## Tabs

`tabs(label, items, selected, on_select)` is a tab strip. It is one Tab stop; Left, Right, Home and End choose a tab, and the tab chosen is the tab shown. Disabled tabs are skipped.

## The sidebar

`sidebar(label, items, selected, on_select)` is a 220 px column. A row can carry a step state (`Done`, `Current`, `Blocked`) or an icon. Blocked rows cannot be chosen and are skipped by the keyboard.

## The scroll view

`scroll_view(label, child)` scrolls one child vertically from the wheel and the keyboard (arrows, Page Up, Page Down, Home, End) and draws a thumb in a gutter that can be dragged. Give it a height.

`scroll_view_axis(label, axis, child)` adds the other directions (UIK-360 to UIK-368). `ScrollAxis::Vertical` is `scroll_view`; `Horizontal` scrolls along the reading direction and `Both` scrolls either way. Give a sideways view a width (or let it fill a column's) and a height for the child and its bar.

- **Content.** A sideways child is as wide as its content wants and is not squeezed to the view. The view keeps 16 px along the end edge for the vertical bar and along the bottom edge for the sideways one.
- **Start side.** The sideways offset counts from the start side, so a right to left view starts at the right edge and scrolls toward the left.
- **Wheel.** Shift with the wheel, and a sideways delta, scroll sideways (Shift adds the two deltas, as the image viewer does); the vertical part scrolls up and down. A plain wheel over a view that only scrolls sideways, and a turn that cannot move the view, go on to the page around it.
- **Keys.** Left and Right scroll a line and mean what the screen shows (Right reveals what is to the right in either reading direction). In a sideways-only view Page Up, Page Down, Home and End go along it; in a two-way view they stay vertical and Shift sends them sideways. Up and Down leave a sideways-only view to the page.
- **Bars.** Each shows only when its axis overflows; where both show, each stops 16 px short of the corner. Press on the thumb to drag it, on the track to put the thumb's middle there.
- **Focus.** A focused child is brought into view on both axes, an oversized one at its top and start.
- **Speed.** A wheel step along a strip of 200 tiles is held under 8 ms at the 95th percentile by `make scroll-axis-budget`.

## The tile grid and strip

`tile_grid::TileGrid` (WP-UIK-28, UIK-380 to UIK-387) shows pictures with a caption, an optional tick and badge and optional action buttons, in a wrapping grid (`TileLayout::Wrap`) or one scrolling row (`TileLayout::Strip`). It is built like the list: one widget draws, scrolls and describes every tile, it is one Tab stop, and it keeps its own offsets. The app owns the tiles, their order and the `Selection`.

- **Selection.** Single or multi, by click, Shift and Ctrl as in a list, and by the keyboard: an arrow moves the highlight and selects the tile. Tab highlights the first or the selected tile and selects nothing. A tile with a tick (`Tile::checked`) is ticked by Space or a click on the box (`on_toggle`), which is separate from the selection; Space on a tile without one toggles its selection.
- **Keys.** Arrows in two dimensions (Down above a short last row goes to the last tile), Left and Right only in the strip and swapped in right to left, Home, End, Page Up and Page Down by a screen less a row or a column, Enter (`on_activate`), Delete (`Remove`, when offered), Ctrl and an arrow to move a tile when `reorderable`, Escape to put a drag back.
- **Pointer.** A click selects, a double-click activates, a press that travels 3 px in a reorderable grid drags the tile (a ghost under the pointer, an accent bar at the slot, scrolling near an end of the view). The drop is sent by the click that follows the release, so `Event::InputInterrupted`, a window losing the focus, Escape and a release outside the grid move nothing.
- **Scrolling.** The strip scrolls sideways along the reading direction (a right to left strip starts at the right) with Shift and the wheel, the keys and a draggable thumb along the bottom; a plain wheel is left to what is around it. A wrapped grid is as tall as its rows, so a surrounding scroll view scrolls it; given less height it scrolls itself and recounts its columns for the bar's 16 px.
- **Speed.** A key step over 200 tiles with pictures is held under 8 ms at the 95th percentile by `make tile-grid-budget`.

## Accessibility

| Widget | Roles | What rows say |
| --- | --- | --- |
| List | `List`, `ListItem` | Position in the set, the set's size, selected (or ticked), disabled, detail as the description |
| Tree | `Tree`, `TreeItem` | Level, expanded, position and size among siblings, selected |
| Tabs | `TabList`, `Tab` | Selected, position, set size, disabled |
| Sidebar | `List`, `ListItem` | Selected, position, set size, the step state as the description |
| Scroll view | `ScrollView` | Its name; on a sideways or two-way view also `scroll_x` (and `scroll_y`), from 0 to the farthest offset in logical pixels from the start side |

The list's active descendant is the row the keyboard is on. Only rows in view are described.

## Limits

- Row text is one line and is clipped at the edge; there is no ellipsis until core can measure text while painting.
- Shift-click and Ctrl-click need the shell to send modifier changes (UIK-151).
- Assistive technology reads a sideways view's position but has no action to scroll it; core has none to route (UIK-367).
