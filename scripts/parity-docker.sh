#!/usr/bin/env bash
# Runs the GPU parity checks on lavapipe (Mesa's software Vulkan driver) in a Docker image based on
# rust:1.98, so the GPU half of the evidence does not depend on this machine's graphics driver.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

set -euo pipefail

usage() {
	cat <<'USAGE'
Usage: scripts/parity-docker.sh

Builds (once) a small image on top of the pinned Rust image with lavapipe and the Vulkan loader,
then runs every golden page and the GPU backend's own tests on it, in the checkout. The report and
the heat maps are written to the output folder.

Environment:
  LINTEL_DOCKER_IMAGE   the Rust image (default rust:1.98, the toolchain in rust-toolchain.toml)
  LINTEL_DOCKER_CACHE   where the container's cargo home and target folder live (default
                        ~/.cache/lintel-parity-docker); delete it to reclaim the disk
  LINTEL_PARITY_OUT     where the report and heat maps go (default target/parity-docker)
USAGE
}

case "${1:-}" in
"") ;;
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
base="${LINTEL_DOCKER_IMAGE:-rust:1.98}"
cache="${LINTEL_DOCKER_CACHE:-$HOME/.cache/lintel-parity-docker}"
out="${LINTEL_PARITY_OUT:-$root/target/parity-docker}"
image="lintel-parity-lavapipe:local"
mkdir -p "$cache/cargo" "$cache/target"
rm -rf "$out"
mkdir -p "$out"

# The Vulkan layer: lavapipe is the ICD in mesa-vulkan-drivers; libvulkan1 is the loader wgpu opens.
docker build --quiet -t "$image" - <<DOCKERFILE
FROM $base
RUN apt-get update \\
	&& apt-get install -y --no-install-recommends mesa-vulkan-drivers libvulkan1 vulkan-tools \\
	&& rm -rf /var/lib/apt/lists/*
DOCKERFILE

# Runs as the calling user so what it writes is theirs. The cargo home and target folder are outside
# the checkout, so nothing large is left in it.
# shellcheck disable=SC2016 # the script for the container is meant to expand there, not here
timeout 3000 docker run --rm \
	--memory=8g --cpus=4 \
	--user "$(id -u):$(id -g)" \
	-e HOME=/tmp \
	-e CARGO_HOME=/cache/cargo \
	-e CARGO_TARGET_DIR=/cache/target \
	-e RUSTUP_AUTO_INSTALL=0 \
	-e LINTEL_GPU_PARITY=1 \
	-e LINTEL_GPU_REQUIRED=1 \
	-e LINTEL_PARITY_REPORT=/out/report.txt \
	-e LINTEL_PARITY_HEAT=/out \
	-e LINTEL_GOLDEN_FAILURES=/out/failures \
	-v "$root":/work \
	-v "$cache":/cache \
	-v "$out":/out \
	-w /work \
	"$image" \
	bash -euo pipefail -c '
		ulimit -v 16000000
		# Use the toolchain the image ships (it may be a patch release ahead of rust-toolchain.toml;
		# the bytes must not care), and never let rustup fetch another.
		toolchain=$(cd / && rustup toolchain list | head -n 1 | cut -d" " -f1)
		export RUSTUP_TOOLCHAIN="$toolchain"
		rustc --version
		vulkaninfo --summary 2>/dev/null | grep -E "deviceName|deviceType|driverName" || true
		cargo test --locked -p lintel-render -p lintel-test -p lintel-gallery -- --nocapture 2>&1 | tail -60
	'

echo "parity report and heat maps: $out"
