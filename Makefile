# Local gate: the same checks CI runs, one target per CI job.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

.PHONY: validate fmt clippy test budget log-budget lists-budget image-view-budget live-image-budget number-field-budget section-split-budget slider-budget scroll-axis-budget tile-grid-budget headers i18n tokens size markdown banner deny goldens goldens-host goldens-docker parity gpu-parity gpu-budget parity-docker gallery-linux

validate: fmt clippy test budget log-budget lists-budget image-view-budget live-image-budget number-field-budget section-split-budget slider-budget scroll-axis-budget tile-grid-budget goldens parity headers i18n tokens size deny markdown banner

fmt:
	cargo fmt --all -- --check

clippy:
	cargo clippy --workspace --all-targets --locked -- -D warnings

# The second run is the build that leaves out the mono and heading faces (UIK-453).
test:
	cargo nextest run --workspace --locked
	cargo nextest run -p lintel-text --no-default-features --locked

headers:
	bash scripts/check-headers.sh

# The core speed budget (2 ms to rebuild and lay out 500 widgets) only means something in a release
# build, so it is its own gate. The task latency budget (a blocking job's result, or a future woken from
# another thread, reaches `update` within 1 ms at the 95th percentile) runs with it. The test binary is built first without a cap; the run is capped at 6 GB
# of address space and 5 minutes, so a runaway test cannot take the machine with it.
budget:
	cargo test --release --locked -p lintel-core --test budget --test exec_budget --no-run
	ulimit -v 6291456 && timeout 300 cargo test --release --locked -p lintel-core --test budget -- --nocapture
	ulimit -v 6291456 && timeout 300 cargo test --release --locked -p lintel-core --test exec_budget -- --nocapture --test-threads=1

# The log view budget (UIK-12): appending to and scrolling a 100,000-line log, and a log streamed at
# 1,000 lines a second. Release only, like the core budget, and capped the same way.
log-budget:
	cargo test --release --locked -p lintel-test --test log_budget --no-run
	ulimit -v 6291456 && timeout 300 cargo test --release --locked -p lintel-test --test log_budget -- --nocapture

# The list's speed budget (8 ms a frame while scrolling or selecting 10,000 rows, at 1x), release only,
# capped the same way: built without a cap, run at 6 GB of address space and 5 minutes.
lists-budget:
	cargo test --release --locked -p lintel-test --test lists_budget --no-run
	ulimit -v 6291456 && timeout 300 cargo test --release --locked -p lintel-test --test lists_budget -- --nocapture

# The image viewer's speed budgets (8 ms a frame dragging a handle with 50 marquees over a 1 megapixel
# picture, 16 ms with a new picture each frame, 8 ms for Platen's live overlay case), release only,
# capped the same way: built without a cap, run at 6 GB of address space and 5 minutes.
image-view-budget:
	cargo test --release --locked -p lintel-test --test image_view_budget --no-run
	ulimit -v 6291456 && timeout 300 cargo test --release --locked -p lintel-test --test image_view_budget -- --nocapture --test-threads=1

# The live image budgets (a prepare step of 4 ms for 64 new rows of a 1 megapixel picture drawn smaller
# than itself; 2 ms to write and prepare a 512 by 512 picture rewritten whole, with no allocation in
# either after the first two writes), release only, capped the same way.
live-image-budget:
	cargo test --release --locked -p lintel-test --test live_image --no-run
	ulimit -v 6291456 && timeout 300 cargo test --release --locked -p lintel-test --test live_image -- --nocapture --test-threads=1

# The number field's speed budget (a step from key to frame description in under 1 ms, p95), release
# only, capped the same way: built without a cap, run at 6 GB of address space and 5 minutes.
number-field-budget:
	cargo test --release --locked -p lintel-test --test number_field --no-run
	ulimit -v 6291456 && timeout 300 cargo test --release --locked -p lintel-test --test number_field a_step_from_key -- --nocapture --test-threads=1

# The divider's speed budget (a drag frame in under 8 ms, p95, at 1280 by 800 at 1x on the CPU
# backend), release only, capped the same way.
section-split-budget:
	cargo test --release --locked -p lintel-test --test section_split --no-run
	ulimit -v 6291456 && timeout 300 cargo test --release --locked -p lintel-test --test section_split a_divider_drag_frame -- --nocapture --test-threads=1

# The slider's speed budget (a drag frame in under 8 ms, p95, at 1280 by 800 at 1x on the CPU
# backend), release only, capped the same way.
slider-budget:
	cargo test --release --locked -p lintel-test --test slider --no-run
	ulimit -v 6291456 && timeout 300 cargo test --release --locked -p lintel-test --test slider a_slider_drag_frame -- --nocapture --test-threads=1

# The scroll view's speed budget (a wheel step along a strip of 200 tiles in under 8 ms, p95, at
# 1280 by 400 at 1x: the event, the frame and the accessibility tree it makes stale), release only,
# capped the same way.
scroll-axis-budget:
	cargo test --release --locked -p lintel-test --test scroll_axis --no-run
	ulimit -v 6291456 && timeout 300 cargo test --release --locked -p lintel-test --test scroll_axis a_wheel_step -- --nocapture --test-threads=1

# The tile grid's speed budget (a key step over 200 tiles with pictures in under 8 ms, p95, at 1280 by
# 800 at 1x: the key, the frame and the raster), release only, capped the same way.
tile-grid-budget:
	cargo test --release --locked -p lintel-test --test tile_grid --no-run
	ulimit -v 6291456 && timeout 300 cargo test --release --locked -p lintel-test --test tile_grid a_key_step -- --nocapture --test-threads=1

i18n:
	cargo xtask check-i18n

tokens:
	cargo xtask check-tokens

# The gallery's release binaries (GPU and CPU, and CPU only) against the size budget in
# xtask/src/size.rs. `cargo xtask size --report` prints the sizes and passes whatever they are.
size:
	cargo xtask size

# The licence allowlist in deny.toml. Advisories need the network and are not part of the gate.
deny:
	cargo deny --locked check licenses bans sources

markdown:
	docker run --rm -v "$$PWD:/workdir" davidanson/markdownlint-cli2:v0.17.2 "**/*.md"

# The hero banner rules and text fit. Needs xmllint, rsvg-convert, python3 and Chromium.
banner:
	bash scripts/check-banner.sh

# The CPU goldens (PNGs at 1x and 2x and accessibility text) for every widget and every gallery
# page, byte for byte: first on this machine through nextest, then inside the pinned Rust image,
# so a golden made here is the same bytes on another machine. CI runs inside that image already, so
# its job sets LINTEL_GOLDENS_DOCKER=0 and skips the second half.
goldens: goldens-host
	@if [ "$${LINTEL_GOLDENS_DOCKER:-1}" = 1 ]; then $(MAKE) goldens-docker; else echo "goldens: Docker run skipped (LINTEL_GOLDENS_DOCKER=0)"; fi

goldens-host:
	cargo nextest run --locked --profile ci -p lintel-test -p lintel-gallery

goldens-docker:
	bash scripts/goldens-docker.sh

# The gallery on the real shell in a private headless mutter, with real input: every page in every
# theme, locale, scale and renderer, and the toasts, dialogs, menus and switchers. Needs mutter,
# xdotool, ImageMagick, pipewire and python3 with dbus and gi. `GALLERY_SHOTS=<folder>` keeps the
# screenshots. Not part of `validate`: it needs a desktop stack CI does not have.
gallery-linux:
	cargo build --locked -p lintel-gallery
	bash scripts/shell-linux/gallery.sh target/debug/lintel-gallery $(GALLERY_SHOTS)

# The GPU backend against the CPU goldens: every golden page is drawn again on the GPU and held to
# the parity tolerance (crates/lintel-test/src/parity.rs), and the GPU backend's own tests run. It
# uses the adapter wgpu picks (`WGPU_ADAPTER_NAME` or `WGPU_BACKEND` choose another; lavapipe
# counts) and fails if there is none. Every comparison is written to target/parity/report.txt, with
# its heat map beside it; a failing one also goes to target/golden-failures/. The runs are capped
# at 16 GB of address space (Vulkan drivers map a lot) and 15 minutes.
parity:
	rm -rf target/parity
	mkdir -p target/parity
	ulimit -v 16000000 && LINTEL_GPU_PARITY=1 LINTEL_GPU_REQUIRED=1 LINTEL_PARITY_REPORT=$(CURDIR)/target/parity/report.txt LINTEL_PARITY_HEAT=$(CURDIR)/target/parity timeout 900 cargo nextest run -p lintel-render -p lintel-test -p lintel-gallery --locked --profile ci
	@echo "parity report and heat maps: target/parity/"

# The GPU frame-time budget (UIK-115): p95 of 4 ms at 1x and 8 ms at 2x for a busy 1280 by 800 window.
# It needs a release build and a hardware adapter, so it is not part of CI; run it on the machine
# whose speed matters. `WGPU_ADAPTER_NAME=<part of a name>` picks the adapter.
gpu-budget:
	ulimit -v 16000000 && LINTEL_GPU_BUDGET=1 LINTEL_GPU_REQUIRED=1 timeout 900 cargo test --release --locked -p lintel-test --test gpu_budget -- --nocapture

# The name CI's `GPU parity` job calls.
gpu-parity: parity

# The same check on lavapipe in a Docker image: the machine-independent half of the evidence.
parity-docker:
	bash scripts/parity-docker.sh
