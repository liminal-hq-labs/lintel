# AGENTS.md

## Table of contents

- [Project status](#project-status)
- [Spelling and writing](#spelling-and-writing)
- [Markdown formatting](#markdown-formatting)
- [Authoring voice](#authoring-voice)
- [Commit messages](#commit-messages)
- [Pull requests](#pull-requests)
- [Git workflow](#git-workflow)
- [Local tooling](#local-tooling)
- [Licence headers](#licence-headers)
- [Architecture rules](#architecture-rules)
- [Testing](#testing)
- [Documentation](#documentation)
- [Repository layout](#repository-layout)

## Project status

Lintel is a [Liminal HQ Labs](https://github.com/liminal-hq-labs) experiment: A Rust UI toolkit for Liminal HQ apps. It is **experimental**, so interfaces, file formats and behaviour may change between any two commits. `SPEC.md` is the source of truth for behaviour, and `docs/decisions.md` records why. The [Labs charter](https://github.com/liminal-hq-labs/.github/blob/main/docs/labs-charter.md) covers what that status means and how a project graduates.

## Spelling and writing

**REQUIREMENT:** Use **Canadian English** in UI strings, comments, commit messages, pull request text and documentation: `colour`, `centre`, `behaviour`, `cancelled`, `licence` (noun) and `license` (verb), and `-ize` endings such as `customize`. Keep American spellings where an API, crate, CSS property or protocol requires them (`color`, `background-color`).

- Use a real em dash (`—`) in prose, never `--`. A command-line flag such as `--check` is not prose.
- Sentence case in the UI and in headings. Title Case for window titles.
- Write tight. No padding, no restating the heading.

## Markdown formatting

**REQUIREMENT:** Do not hard-wrap markdown prose. Write each paragraph or bullet as one line and let the renderer reflow it. This applies to `README.md`, `SPEC.md`, `docs/` and pull request descriptions. Commit message bodies are the one exception: hard-wrap them at roughly 72 characters. Code comments wrap normally.

## Authoring voice

**REQUIREMENT:** Ship the result, not how it was arrived at. Write comments, identifiers, docs and pull request text as the author of the artifact, for the person who meets it later.

- No "this PR", reviewer names or commit hashes in comments or docs. State the fact or the reasoning directly.
- When a comment has been edited more than once, rewrite it as one clean explanation.
- Commit messages and a pull request's `## Test plan` are the exceptions: they are the right place to record why a change happened and how it was checked.

## Commit messages

**Format:** Conventional Commits (`feat`, `fix`, `docs`, `test`, `ci`, `build`, `chore`, `refactor`, `perf`, `style`), with an optional scope.

- The body explains what and why, not how. Use markdown with **bold labels** and no headings. Hard-wrap.
- Backtick every code-level reference (identifiers, paths, config keys, flags, crate names). User-facing strings use quotes.
- End with a `Co-Authored-By:` trailer for the model that wrote the change.
- Write the message to a file with a single-quoted heredoc and commit with `git commit -F <file>`, so backticks and `$()` are not expanded. Check the result with `git log -1 --pretty=fuller`.

## Pull requests

- **Title:** capitalized, imperative, about 70 characters, no Conventional Commit prefix, outcome-focused.
- **Body:** `## Summary` with flat bullets that open with a **bold lead-in**, then `## Test plan` with `- [x]` or `- [ ]` items naming the commands run. Finish with what was not verified.
- **Labels:** one of `enhancement`, `bug`, `documentation`, `testing`, `ci`, `build`, `chore`, plus scope labels where useful.
- Fix a bug with a test that fails before the fix, and state exactly what was and was not run.

## Git workflow

- `main` is the default branch. Work on topic branches (`feat/`, `fix/issue-<n>-…`, `docs/`, `chore/`, `ci/`, `build/`). Never commit to `main`.
- **Merge commits only.** No squash and no rebase merges. Branches are deleted on merge.
- **Never** push, tag, publish or dispatch workflows unless asked.
- **Never** run `git add -A` or `git commit -a`, because checkouts may be shared. Stage explicit paths.
- Prefer the `gh` CLI for GitHub work.
- Planning files such as `PLAN.md` stay out of git.

## Local tooling

- **Editor settings:** `.editorconfig` is authoritative: tabs everywhere except YAML, which uses spaces.
- **Rust** is formatted with rustfmt using hard tabs (`rustfmt.toml`). Strictness comes from CI: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` and the test suite.
- **Shared CI images** come from [`liminal-hq/.github`](https://github.com/liminal-hq/.github) (`ci-rust`, `ci-web`, `tauri-ci-desktop` and others). Pick the leanest tier that fits and pin it by digest. A project image belongs here only when no shared tier covers it.
- **Dependabot** is off. Add `.github/dependabot.yml` only when the project opts in (see `docs/new-project.md`).

- **Toolchain:** Rust 1.98.0, pinned in `rust-toolchain.toml` (with the `x86_64-pc-windows-msvc` target for cross builds). Tests run under `cargo nextest`. `make validate` is the single local gate and runs every check CI runs. Markdown, shell and workflow checks run in Docker.
- **Running tests:** cap memory and time on a new test, for example `(ulimit -v 4000000; timeout 300 cargo nextest run --workspace --locked)`.
- **Worktrees** live under `~/source/worktrees/lintel/<topic>`, not beside the repo.
- **Remote:** `origin` is `liminal-hq-labs/lintel` on GitHub (public, created 2026-12-12). Open a pull request for each change as `docs/platen-gaps.md` describes, and never push `main` or tag or publish unless asked. Local `main` may run ahead of `origin/main`: work lands locally first (UIK-262, UIK-273).

## Licence headers

Every source, script, YAML, TOML and SVG file starts with a one-line summary, a blank comment line and the copyright block:

```rust
// One-line summary of the file.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT
```

Use `#` comments for shell, YAML, TOML and Dockerfiles, and an XML comment for SVG and `.ui` files. Markdown, JSON and lockfiles don't need one. `scripts/check-headers.sh` enforces it. The project is licensed `Apache-2.0 OR MIT`.

## Architecture rules

- **No platform in the middle.** `lintel-tokens`, `lintel-i18n`, `lintel-scene`, `lintel-text` and `lintel-core` have no platform dependency: no winit, wgpu, softbuffer or OS crate. Only `lintel-shell` touches the OS window, and it hands `lintel-render` a raw window handle. `lintel-test` depends on everything except `lintel-shell`, so widget tests run headless.
- **One display list, two backends.** Widgets paint into `lintel-scene`; `lintel-render` draws it on the CPU (vello_cpu through softbuffer, the goldens and the fallback) or the GPU (vello on wgpu, the `gpu` feature, on by default). Widgets never care which backend draws them. GPU output is never committed as a golden.
- **Roles, not hex values.** Widgets read theme roles from `lintel-tokens`. `themes/tokens.json` is a vendored, hash-checked copy of the Liminal HQ Design System export; refresh it only through `themes/PROVENANCE.md`.
- **Text is `UiText`.** Every visible string comes from `lintel-i18n` through `t()` or `tn()`. Widgets accept `UiText`, never `&str`. `cargo xtask check-i18n` fails on a literal passed to `UiText::data`.
- **One file per widget.** Each widget lives in its own module in `crates/lintel-widgets/src/`, registered once in `lib.rs`. Packages do not edit another package's modules.
- **Two shell halves.** `lintel-shell`'s `Platform` trait is the seam between `src/linux/**` and `src/windows/**`. A change to it is agreed through the orchestrator, because both halves build against it.
- **Dialogs are child windows; menus are popup surfaces where the shell has them, and draw inside the window where it does not** (tests, goldens, the web, macOS for now). Widgets take both paths through `lintel_widgets::popup_seam`; a golden is always the drawn path. Tooltips and dropdowns draw inside the window until they take the seam.
- **Fonts are bundled** (Inter, Space Grotesk, JetBrains Mono, OFL 1.1, with licence texts alongside), at a 13 px base, so goldens match everywhere.
- **Hero art** is an SVG master; rasters are rendered down by script. Window art uses GNOME or Adwaita chrome, never macOS traffic lights.
- **SPEC first.** A change to behaviour, interfaces, settings or defaults updates `SPEC.md` in the same change.

## Testing

- `make validate` — fmt, clippy, tests, headers, `check-i18n`, `check-tokens`, `size`, `cargo deny`, markdownlint and the banner check
- `cargo nextest run --workspace --locked --profile ci` — the tests as CI runs them
- `cargo xtask check-i18n`, `cargo xtask check-tokens`, `cargo xtask size` — the repository's own checks
- `cargo deny --locked check licenses bans sources` — the licence allowlist in `deny.toml`
- `LINTEL_UPDATE_GOLDEN=1` rewrites goldens once the harness lands
- `bash scripts/check-headers.sh` — SPDX headers
- `bash scripts/check-banner.sh` — hero banner rules and text fit (needs `xmllint`, `rsvg-convert`, `python3` and Chromium; `--shots DIR` writes frames to look at)
- `docker run --rm -v "$PWD:/workdir" davidanson/markdownlint-cli2:v0.17.2 "**/*.md"` — markdown
- `docker run --rm -v "$PWD:/mnt" -w /mnt koalaman/shellcheck:stable scripts/*.sh` — shell scripts
- `docker run --rm -v "$PWD:/repo" -w /repo rhysd/actionlint` — workflows

State exactly what was and was not run when reporting results.

## Documentation

- **Where things are.** `docs/decisions.md` (numbered `UIK-n`, one line each, with why and status), `docs/progress.md` (phase log, newest first), `docs/work-packages.md` (the packages and who owns which files), and one document per topic: `architecture.md`, `window-chrome.md`, `theming.md`, `i18n.md`, `accessibility.md`, `testing.md`. A fresh agent can resume from these alone.
- Update `SPEC.md` when behaviour changes, and add or amend a `docs/decisions.md` entry when a decision is made. A change that alters behaviour without touching the doc that describes it is incomplete.
- `README.md` is for people who want to use or understand the project: short, scannable, no padding. Keep architecture and history out of it, and keep the `> **Status:**` line honest.
- `CLAUDE.md` is a summary of this file. Keep them in sync.

## Repository layout

```text
README.md SPEC.md AGENTS.md CLAUDE.md LICENSE-APACHE LICENSE-MIT Makefile
.editorconfig .markdownlint.jsonc .gitignore rustfmt.toml rust-toolchain.toml deny.toml
crates/        lintel-tokens, lintel-i18n, lintel-scene, lintel-text, lintel-core, lintel-render,
               lintel-widgets, lintel-shell, lintel-test, lintel-drive, lintel-mcp
apps/gallery/  the demo gallery and the source of evidence shots
themes/        tokens.json (vendored, with PROVENANCE.md), afterglow-classic.json and afterglow-charcoal.json
messages/      en-CA.toml and the other source catalogues
xtask/         check-i18n, check-tokens, size
assets/        hero banner
docs/          decisions, progress, work packages and one document per topic
scripts/       header check, banner check and its Chromium text-fit harness
.github/       CI workflows, issue and pull request templates, release notes configuration
.config/       nextest profiles
```
