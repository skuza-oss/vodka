#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."

profile=release
features=()
check=0
install=0
for arg in "$@"; do
  case "$arg" in
    --diag|--tracy)
      profile=${arg#--}
      feature=$profile
      [[ $profile != diag ]] || feature=diagnostics
      features=(--features "$feature")
      ;;
    --install-toolchain) install=1 ;;
    --check-deps) check=1 ;;
    -h|--help) echo 'Usage: linux/build.sh [--install-toolchain] [--check-deps] [--diag|--tracy]'; exit 0 ;;
    *) echo "Unknown build option: $arg" >&2; exit 2 ;;
  esac
done

target=x86_64-pc-windows-msvc
for tool in rustup cargo cargo-xwin clang-cl lld-link llvm-lib "${DXC:-dxc}"; do
  if ! command -v "$tool" >/dev/null; then
    echo "Missing $tool. See the Linux build requirements in README.md." >&2
    exit 1
  fi
done
# Resolve a relative DXC path before Cargo runs the shader build in apps/larp.
export DXC
DXC=$(realpath -- "$(command -v "${DXC:-dxc}")")
channel=${RUSTUP_TOOLCHAIN:-$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)}
export RUSTUP_TOOLCHAIN="$channel"
if ((install)); then
  rustup toolchain install "$channel" --profile minimal --target "$target"
fi
if ! rustup target list --installed --toolchain "$channel" | grep -Fx "$target" >/dev/null; then
  echo "Run bash linux/build.sh --install-toolchain to install Rust $channel with $target." >&2
  exit 1
fi
if ((check)); then
  echo "Build tools ready for Rust $channel ($target)."
  exit 0
fi

export RUSTFLAGS="${RUSTFLAGS:--C target-cpu=x86-64-v3}"
cargo xwin build --locked --profile "$profile" -p larp --target "$target" "${features[@]}"
echo "Built ${CARGO_TARGET_DIR:-target}/$target/$profile/vodka.exe and target/shader-replace/"
