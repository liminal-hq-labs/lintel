# Lists and navigation

The widgets for choosing among many things: the list, the tree, tabs, the sidebar and the scroll view. They are in `lintel-widgets`; their decisions are UIK-138 to UIK-148.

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

`scroll_view(label, child)` scrolls one child vertically from the wheel and the keyboard (arrows, Page Up, Page Down, Home, End) and draws a thumb in a gutter. Give it a height.

## Accessibility

| Widget | Roles | What rows say |
| --- | --- | --- |
| List | `List`, `ListItem` | Position in the set, the set's size, selected (or ticked), disabled, detail as the description |
| Tree | `Tree`, `TreeItem` | Level, expanded, position and size among siblings, selected |
| Tabs | `TabList`, `Tab` | Selected, position, set size, disabled |
| Sidebar | `List`, `ListItem` | Selected, position, set size, the step state as the description |
| Scroll view | `ScrollView` | Its name |

The list's active descendant is the row the keyboard is on. Only rows in view are described.

## Limits

- Row text is one line and is clipped at the edge; there is no ellipsis until core can measure text while painting.
- Shift-click and Ctrl-click need the shell to send modifier changes (UIK-140).
- The scroll view's thumb is a gutter indicator and cannot be dragged.
