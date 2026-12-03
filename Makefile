# Local gate: the same checks CI runs, one target per CI job.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

.PHONY: validate fmt clippy test headers i18n tokens size markdown banner deny goldens gpu-parity

validate: fmt clippy test headers i18n tokens size deny markdown banner

fmt:
	cargo fmt --all -- --check

clippy:
	cargo clippy --workspace --all-targets --locked -- -D warnings

test:
	cargo nextest run --workspace --locked

headers:
	bash scripts/check-headers.sh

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

# Stubs until WP-UIK-6 (CPU goldens) and WP-UIK-17 (GPU parity) land.
goldens:
	@echo "goldens: stub, no goldens exist yet"

gpu-parity:
	@echo "gpu-parity: stub, the GPU backend does not exist yet"
