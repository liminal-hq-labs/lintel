# accesskit_windows 0.35.2, patched

This is `accesskit_windows` 0.35.2 from crates.io (`MIT OR Apache-2.0`, with parts derived from Chromium; see `LICENSE-MIT`, `LICENSE-APACHE` and `LICENSE.chromium`, taken from the AccessKit repository) with `src/` and the manifest only, plus `lintel-uia-properties.patch`, which is already applied to `src/`. The workspace uses it through `[patch.crates-io]` in the root `Cargo.toml`. An app that depends on Lintel by git patches it from the same commit, as it does winit.

## What the patch adds (UIK-455)

UI Automation properties that 0.35.2 (and 0.35.3) does not report:

- `AccessKey` from the node's `access_key` (a button's or a choice's mnemonic, "Alt+N").
- `HeadingLevel` for a node of the heading role, from its level, so a screen reader can list and jump between headings. UI Automation gets the same `Level` value as before.

## To refresh

Copy the new version's `src/` and manifest here, apply the patch (`patch -p1` in the folder that holds `src/`), fix what moved and write the new diff back. To drop it, once upstream reports both properties: remove `third_party/accesskit_windows` and its `[patch.crates-io]` entry.
