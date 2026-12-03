# Local gate: the same checks CI runs, one target per CI job.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

.PHONY: validate fmt clippy test budget log-budget lists-budget headers i18n tokens size markdown banner deny goldens parity gpu-parity gpu-budget parity-docker

validate: fmt clippy test budget log-budget lists-budget headers i18n tokens size deny markdown banner

fmt:
	cargo fmt --all -- --check

clippy:
	cargo clippy --workspace --all-targets --locked -- -D warnings

test:
	cargo nextest run --workspace --locked

headers:
	bash scripts/check-headers.sh

# The core speed budget (2 ms to rebuild and lay out 500 widgets) only means something in a release
# build, so it is its own gate. The test binary is built first without a cap; the run is capped at 6 GB
# of address space and 5 minutes, so a runaway test cannot take the machine with it.
budget:
	cargo test --release --locked -p lintel-core --test budget --no-run
	ulimit -v 6291456 && timeout 300 cargo test --release --locked -p lintel-core --test budget -- --nocapture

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

i18n:
	cargo xtask check-i18n

tokens:
	cargo xtask check-tokens

# A stub until the gallery has a renderer in it.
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

# A stub: the goldens are checked inside the tests.
goldens:
	@echo "goldens: stub, no goldens exist yet"

# The GPU backend against the CPU goldens: every golden page is drawn again on the GPU and held to
# the parity tolerance (crates/lintel-test/src/parity.rs), and the GPU backend's own tests run. It
# uses the adapter wgpu picks (`WGPU_ADAPTER_NAME` or `WGPU_BACKEND` choose another; lavapipe
# counts) and fails if there is none. Every comparison is written to target/parity/report.txt, with
# its heat map beside it; a failing one also goes to target/golden-failures/. The runs are capped
# at 16 GB of address space (Vulkan drivers map a lot) and 15 minutes.
parity:
	rm -rf target/parity
	mkdir -p target/parity
	ulimit -v 16000000 && LINTEL_GPU_PARITY=1 LINTEL_GPU_REQUIRED=1 LINTEL_PARITY_REPORT=$(CURDIR)/target/parity/report.txt LINTEL_PARITY_HEAT=$(CURDIR)/target/parity timeout 900 cargo nextest run -p lintel-render -p lintel-test --locked --profile ci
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
