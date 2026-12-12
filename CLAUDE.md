# CLAUDE.md

A summary of [AGENTS.md](AGENTS.md), which is canonical. Keep the two in sync.

## What this is

Lintel is a Liminal HQ Labs experiment: A Rust UI toolkit for Liminal HQ apps. Experimental, so anything may change. Behaviour lives in `SPEC.md`, decisions in `docs/decisions.md`.

## Rules to remember

- **Canadian English.** Real em dashes. Sentence case. No hard-wrapped markdown prose. Ship the result, not the journey: no "this PR" or reviewer names in code or docs.
- **Conventional Commits.** Body in markdown with bold labels and no headings, hard-wrapped, written to a file and committed with `git commit -F`. End with a `Co-Authored-By` trailer.
- **Git.** Topic branches, merge commits only, branches deleted on merge. Never push, tag, publish or dispatch workflows unless asked. Never `git add -A` or `git commit -a`. `PLAN.md` stays out of git.
- **Formatting.** Tabs everywhere except YAML. Rust uses rustfmt with hard tabs (`rustfmt.toml`).
- **Toolchain.** Rust 1.98.0 (`rust-toolchain.toml`), `cargo nextest`. `make validate` is the single local gate. Markdown, shell and workflow checks run in Docker. Cap memory and time on new tests (`ulimit -v`, `timeout`).
- **Remote.** `origin` is `liminal-hq-labs/lintel` (public). Push topic branches and open pull requests only as the plan says; never push `main`, tag or publish unless asked. Worktrees live under `~/source/worktrees/lintel/<topic>`.
- **Architecture.** `lintel-tokens`, `-i18n`, `-scene`, `-text` and `-core` have no platform dependency; only `lintel-shell` touches the OS window. One display list, two backends (CPU for goldens and fallback, GPU behind the default `gpu` feature). Widgets read theme roles, never hex values, and take `UiText`, never `&str` (`cargo xtask check-i18n`). One module per widget. `lintel-shell`'s `Platform` trait is the seam between `src/linux/**` and `src/windows/**`. `SPEC.md` first.
- **Headers.** SPDX header on every source, script, YAML, TOML and SVG file: summary line, blank, "(c) Copyright 2026 Liminal HQ, Scott Morris", `SPDX-License-Identifier: Apache-2.0 OR MIT`.
- **CI.** One job per check. Shared images come from `liminal-hq/.github`. Dependabot is off unless the project opts in.
- **Docs.** Update `SPEC.md` and `docs/decisions.md` in the same change as the behaviour.

## Commands

```sh
make validate                    # fmt, clippy, nextest, headers, check-i18n, check-tokens, size, cargo deny, markdownlint, banner
cargo nextest run --workspace --locked --profile ci   # as CI runs it
cargo xtask check-i18n           # also check-tokens and size
bash scripts/check-headers.sh
bash scripts/check-banner.sh     # add --shots /tmp/shots for review frames
docker run --rm -v "$PWD:/workdir" davidanson/markdownlint-cli2:v0.17.2 "**/*.md"
```
