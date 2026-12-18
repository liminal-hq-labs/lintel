# Testing

`make validate` runs every gate locally; CI runs one job per gate. Run new tests under a cap: `(ulimit -v 4000000; timeout 300 cargo nextest run --workspace --locked)`.

## Gates

| Gate | Command | State |
| --- | --- | --- |
| Format | `cargo fmt --all -- --check` | Live |
| Lints | `cargo clippy --workspace --all-targets --locked -- -D warnings` | Live |
| Tests | `cargo nextest run --workspace --locked --profile ci` (JUnit at `target/nextest/ci/junit.xml`) | Live |
| Speed budgets | `make budget` (core: 500 widgets rebuilt and laid out in 2 ms, measured 0.49 ms; and a blocking job's result or a future woken from another thread reaching `update` within 1 ms at the 95th percentile, measured 3 µs and 0.75 µs), `make log-budget` (a 100,000-line log; 1,000 lines a second) and `make lists-budget` (8 ms a frame over 10,000 rows): release builds under `ulimit -v` and `timeout`. One CI job each | Live |
| Goldens | `make goldens`: CPU PNGs at 1x and 2x and accessibility-tree text for every widget and every gallery page (`tests/golden/`), first on the host through nextest and then inside the pinned Rust image (`scripts/goldens-docker.sh`), byte for byte | Live |
| GPU parity | `make parity`: every golden page drawn again on the GPU backend (`LINTEL_GPU_PARITY=1`) and held to the CPU golden by the parity metric (UIK-120), on lavapipe in CI and in Docker (`make parity-docker`); `make gpu-budget` times a busy frame on a hardware adapter (UIK-124) | Live; the CI jobs have not run on GitHub |
| Windows | Build, clippy and nextest on a Windows runner (the goldens are in the tests, so they are compared byte for byte with Linux's), the release binary size, and GPU parity on WARP where offered | Written; none has run on GitHub, and the WARP job is unconfirmed (UIK-123) |
| Headers | `bash scripts/check-headers.sh` | Live |
| i18n | `cargo xtask check-i18n` | Live |
| Tokens | `cargo xtask check-tokens` | Live |
| Size | `cargo xtask size`: the gallery's release binary with and without the GPU backend, against a budget set from measurement (UIK-187) | Live |
| Markdown and banner | markdownlint in Docker, `bash scripts/check-banner.sh` | Live |
| Licences | `cargo deny --locked check licenses bans sources` against `deny.toml` | Live |

## Goldens

- Committed goldens are CPU f32 PNGs, byte-identical everywhere. `LINTEL_UPDATE_GOLDEN=1` rewrites them. The golden and parity jobs run in a pinned Docker image with Mesa's Vulkan drivers, so pixels match host runs.
- If the Windows CPU goldens differ from Linux's, that is a finding to resolve, not a reason to keep two sets.
- GPU output is never committed, because drivers differ.

## GPU parity

The per-pixel largest channel difference `d` between the GPU frame and the CPU golden must satisfy: 2% or fewer pixels with `d > 2`, 0.3% or fewer with `d > 16`, 0.01% or fewer with `d > 64`, and a mean of 1.0 or less (`UIK-25`, recalibrated from data in WP-UIK-17). The gallery's pages are in the set. A failure writes a heat-map PNG as a CI artefact: blue for `d` 1 to 2, cyan for 3 to 16, yellow for 17 to 64.

The gallery's pages are drawn by `apps/gallery/tests/pages.rs`, which `make parity` and `make goldens` include. Add a gallery page and its goldens in the same change (see [gallery.md](gallery.md)).

## The gallery on the real shell

`make gallery-linux` runs `scripts/shell-linux/gallery.sh`: the binary in a private headless mutter with real pointer and key input, checking every page, the switchers, the toasts, the dialogs and the menus, and keeping screenshots. It needs a desktop stack (mutter, xdotool, ImageMagick, pipewire), so it is a local check, not a CI job. The Windows 11 VM run is `scripts/windows/` with a `cargo-xwin` build.

## Evidence

Every phase leaves screenshots in `~/Documents/Liminal HQ/Rust UI toolkit/<package>/`, with a README that says what each shows and what it does not verify.

## Frame statistics

`LINTEL_FRAME_STATS=1` (or `WindowConfig::frame_stats`) prints one line a second to standard error: redraws a second and, per redraw, the view, layout, paint (display list), render and present times, the counts of rebuilds, layouts and paints, and the slowest redraw. The first line names the renderer and why (UIK-239). Run it on a private X server with `LINTEL_RENDERER=cpu` to see the CPU path; it says nothing about a GPU you are not on.

## Tasks in tests

`Harness::run_until_idle` delivers queued messages, polls ready futures and waits on a condition variable (never a sleep) for tracked blocking jobs, until nothing tracked is left; it panics after 10 s (`idle_timeout`) and lists what still runs by label. Take goldens and read the model after it. `Harness::step` is one pump, as the shell does on a wake. Blocking jobs run on real pool threads by default; `Harness::inline_blocking` (also on the builder) runs them on the test thread in queue order inside `run_until_idle`, for tests of exact message order, and deadlocks on a job that waits for something only the UI can send. The harness calls `App::started` in `build()`, so a test takes the window's path. Hold a thread with a channel (`mpsc`, or a permit per step) rather than a sleep. Time is virtual: it moves only through `Harness::advance(ms)`, which fires the timers that fall due (`sleep`, `interval`, `Task::after`) and runs to idle, so a 150 ms settle is `advance(149)`, check nothing, `advance(1)`, check the result; `Harness::next_deadline` reads the earliest timer. The timer tests are `crates/lintel-test/tests/timers.rs` and the headless runner's 50 ms test. The task tests are `crates/lintel-core/tests/exec.rs` (the runtime), `crates/lintel-test/tests/tasks.rs` (the harness and the drive interface's `settled`), `apps/gallery/tests/tasks.rs` and the headless runner's test in `crates/lintel-shell/src/headless.rs`; the latency budget is `crates/lintel-core/tests/exec_budget.rs`, run by `make budget`.

`Harness::queue(msg)` holds a message until `deliver_queued` (or any pump), then runs the queue as one batch with one view rebuild: for a burst that arrives faster than the runtime. `dispatch_burst` does both. `Harness::with_app` changes the model directly and is for tests only, when no message reaches the state. `drain_announcements` returns the queued announcements, oldest first, and leaves the tree on the newest; tree reads already show the newest. `Task::reprioritise` and `TaskHandle::set_priority` are tested with `inline_blocking` on a pool that never starts a thread.

## Driving an app from a test

`Harness::drive(json)` runs a drive-interface request in the harness, as an agent would over the socket (`docs/drive.md`): `find`, `query` with layout checks, `act`, `keys`, `screenshot` and `batch`. `crates/lintel-test/tests/cards.rs` uses it to check that every card in a row of the grid is as tall as its neighbours and the footers line up; `crates/lintel-test/tests/drive.rs` covers each method. A drive screenshot is the golden frame pixel for pixel. The live check starts the gallery headless: `cargo test -p lintel-gallery --features drive --test drive_headless` (no display needed; `cargo test` on the whole workspace does not compile it, since the feature is off).
