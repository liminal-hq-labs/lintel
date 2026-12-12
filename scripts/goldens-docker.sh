#!/usr/bin/env bash
# Runs the golden tests inside the pinned Rust image, to prove the CPU goldens are the same bytes
# on another machine image than the one they were made on.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

set -euo pipefail

usage() {
	cat <<'USAGE'
Usage: scripts/goldens-docker.sh [--update]

  (no flag)  Verify: run the goldens tests in Docker against the committed goldens, byte for byte.
             Fails if a frame differs, so a golden made on the host and one made in Docker agree.
  --update   Rewrite the goldens from inside Docker (LINTEL_UPDATE_GOLDEN=1). Use this to make the
             committed goldens; then run the tests on the host to check they match there too.

Environment:
  LINTEL_DOCKER_IMAGE   the image (default rust:1.98, the toolchain in rust-toolchain.toml)
  LINTEL_DOCKER_CACHE   where the container's cargo home and target folder live (default
                        ~/.cache/lintel-goldens-docker); delete it to reclaim the disk
USAGE
}

update=0
case "${1:-}" in
"") ;;
--update) update=1 ;;
-h | --help)
	usage
	exit 0
	;;
*)
	usage >&2
	exit 2
	;;
esac

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
image="${LINTEL_DOCKER_IMAGE:-rust:1.98}"
cache="${LINTEL_DOCKER_CACHE:-$HOME/.cache/lintel-goldens-docker}"
mkdir -p "$cache/cargo" "$cache/target"

# Runs as the calling user so the goldens it writes are owned by them. The target folder and the
# cargo home are outside the checkout, so nothing large is left in it. Debug information and
# incremental builds are off: neither changes a frame, and together they made the target folder
# grow past 35 GB.
timeout 1800 docker run --rm \
	--memory=8g --cpus=4 \
	--user "$(id -u):$(id -g)" \
	-e HOME=/tmp \
	-e CARGO_HOME=/cache/cargo \
	-e CARGO_TARGET_DIR=/cache/target \
	-e RUSTUP_AUTO_INSTALL=0 \
	-e CARGO_PROFILE_DEV_DEBUG=0 \
	-e CARGO_PROFILE_TEST_DEBUG=0 \
	-e CARGO_INCREMENTAL=0 \
	-e LINTEL_UPDATE_GOLDEN="$update" \
	-e LINTEL_GOLDEN_FAILURES=/cache/golden-failures \
	-v "$root":/work \
	-v "$cache":/cache \
	-w /work \
	"$image" \
	bash -euo pipefail -c '
		ulimit -v 16000000
		# Use the toolchain the image ships (it may be a patch release ahead of rust-toolchain.toml;
		# the bytes must not care), and never let rustup fetch another.
		toolchain=$(cd / && rustup toolchain list | head -n 1 | cut -d" " -f1)
		export RUSTUP_TOOLCHAIN="$toolchain"
		rustc --version
		cargo test --locked -p lintel-render -p lintel-test -p lintel-gallery 2>&1 | tail -40
	'

if [ "$update" = 1 ]; then
	echo "goldens rewritten in Docker; run the tests on the host to check they match there too"
else
	echo "goldens: byte-identical in Docker"
fi
