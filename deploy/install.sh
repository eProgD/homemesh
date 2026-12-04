#!/bin/sh
# Builds the Gateway on this computer and installs it on the Raspberry Pi.
# Usage: deploy/install.sh pi@homemesh.local
set -eu
host=${1:?"pass the address, for example pi@homemesh.local"}
cd "$(dirname "$0")/.."

target=aarch64-unknown-linux-musl
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
cargo build --release --locked --target "$target" --bin gateway

ssh "$host" mkdir -p homemesh-install
scp "target/$target/release/gateway" deploy/gateway.toml deploy/homemesh.nft \
    deploy/homemesh.service deploy/setup.sh "$host:homemesh-install/"
# A terminal lets sudo ask for the password.
ssh -t "$host" sudo sh homemesh-install/setup.sh
