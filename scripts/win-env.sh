# Source this from Git Bash / MSYS2 to build Rnote with the MSYS2 UCRT64 GTK stack on Windows.
#   source scripts/win-env.sh && cargo build -p rnote-engine
export MSYS2_ROOT="${MSYS2_ROOT:-/c/msys64}"
export PATH="$MSYS2_ROOT/ucrt64/bin:$HOME/.cargo/bin:$PATH"
export PKG_CONFIG="$MSYS2_ROOT/ucrt64/bin/pkg-config.exe"
export PKG_CONFIG_PATH="$MSYS2_ROOT/ucrt64/lib/pkgconfig:$MSYS2_ROOT/ucrt64/share/pkgconfig"
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable-x86_64-pc-windows-gnu}"
