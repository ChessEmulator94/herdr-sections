#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
tools=${HERDRC_BUILD_DIR:-"$HOME/.local/herdrc-build"}
sdk=${HERDRC_WINDOWS_SDK:-"$HOME/.local/share/herdr/windows-cross"}
export CARGO_HOME=${CARGO_HOME:-"$tools/cargo"}
export RUSTUP_HOME=${RUSTUP_HOME:-"$tools/rustup"}
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$tools/target"}
export PATH="$CARGO_HOME/bin:$PATH"
export ZIG=${ZIG:-"$tools/zig-x86_64-linux-0.16.0/zig"}
export ZIG_LOCAL_CACHE_DIR=${ZIG_LOCAL_CACHE_DIR:-"$tools/zig-windows-cache"}
export LIBGHOSTTY_VT_WINDOWS_LIBC=${LIBGHOSTTY_VT_WINDOWS_LIBC:-"$sdk/libc.txt"}
export LIBGHOSTTY_VT_SIMD=false
if [ -d "$tools/zig-system" ]; then
    export LIBGHOSTTY_VT_ZIG_SYSTEM_DIR=${LIBGHOSTTY_VT_ZIG_SYSTEM_DIR:-"$tools/zig-system"}
fi

sysroot=$(rustc --print sysroot)
host=$(rustc -vV | sed -n 's/^host: //p')
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER="$sysroot/lib/rustlib/$host/bin/rust-lld"
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-Lnative=$sdk/sdk/lib/um/x86_64 -Lnative=$sdk/sdk/lib/ucrt/x86_64 -Lnative=$sdk/crt/lib/x86_64"

exec cargo build --locked --release --target x86_64-pc-windows-msvc --bin herdr "$@"
