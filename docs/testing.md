# Testing

`make validate` runs every gate locally; CI runs one job per gate. Run new tests under a cap: `(ulimit -v 4000000; timeout 300 cargo nextest run --workspace --locked)`.

## Gates

| Gate | Command | State |
| --- | --- | --- |
| Format | `cargo fmt --all -- --check` | Live |
| Lints | `cargo clippy --workspace --all-targets --locked -- -D warnings` | Live |
| Tests | `cargo nextest run --workspace --locked --profile ci` (JUnit at `target/nextest/ci/junit.xml`) | Live |
| Speed budget | `make budget`: the core budget test in a release build, under `ulimit -v` and `timeout` (500 widgets rebuilt and laid out in 2 ms; measured 0.49 ms) | Live |
| Goldens | CPU PNGs at 1x and 2x for every gallery page, in three themes and three locales (a selected matrix), plus accessibility-tree text goldens | Stub until WP-UIK-6 |
| GPU parity | `make parity`: every golden page drawn again on the GPU backend (`LINTEL_GPU_PARITY=1`) and held to the CPU golden by the parity metric (UIK-120), on lavapipe in CI and in Docker (`make parity-docker`); `make gpu-budget` times a busy frame on a hardware adapter (UIK-124) | Live; the CI jobs have not run on GitHub |
| Windows | Build, clippy and nextest on a Windows runner; CPU goldens byte for byte with Linux's; GPU parity on WARP where offered | Build, clippy and tests live; the WARP parity job is written and unconfirmed (UIK-123) |
| Headers | `bash scripts/check-headers.sh` | Live |
| i18n | `cargo xtask check-i18n` | Live |
| Tokens | `cargo xtask check-tokens` | Live |
| Size | `cargo xtask size` | Stub until WP-UIK-14 |
| Markdown and banner | markdownlint in Docker, `bash scripts/check-banner.sh` | Live |
| Licences | `cargo deny --locked check licenses bans sources` against `deny.toml` | Live |

## Goldens

- Committed goldens are CPU f32 PNGs, byte-identical everywhere. `LINTEL_UPDATE_GOLDEN=1` rewrites them. The golden and parity jobs run in a pinned Docker image with Mesa's Vulkan drivers, so pixels match host runs.
- If the Windows CPU goldens differ from Linux's, that is a finding to resolve, not a reason to keep two sets.
- GPU output is never committed, because drivers differ.

## GPU parity

The per-pixel largest channel difference `d` between the GPU frame and the CPU golden must satisfy: 0.5% or fewer pixels with `d > 2`, 0.05% or fewer with `d > 16`, and a mean of 0.25 or less (`UIK-25`, measured in `UIK-34`). A failure writes a heat-map PNG as a CI artefact: blue for `d` 1 to 2, cyan for 3 to 16, yellow for 17 to 64.

## Evidence

Every phase leaves screenshots in `~/Documents/Liminal HQ/Rust UI toolkit/<package>/`, with a README that says what each shows and what it does not verify.
