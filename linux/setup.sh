#!/usr/bin/env bash
set -euo pipefail
# shellcheck source=common.sh
source "$(dirname -- "${BASH_SOURCE[0]}")/common.sh"

check=0
skip_compiler=0
dlss_source=
while (($#)); do
  case "$1" in
    --check) check=1 ;;
    --skip-d3dcompiler) skip_compiler=1 ;;
    --dlss-dir) [[ -d ${2:-} ]] || die '--dlss-dir requires an existing directory'; dlss_source=$2; shift ;;
    -h|--help) echo 'Usage: linux/setup.sh [--check] [--dlss-dir DIR] [--skip-d3dcompiler]'; exit 0 ;;
    *) die "Unknown setup option: $1" ;;
  esac
  shift
done
load_config
proton=$(find_proton || true)
system32="$WINEPREFIX/pfx/drive_c/windows/system32"
compiler="$system32/d3dcompiler_47.dll"
# The SDK compiler supports shader model 5.1, which the old winetricks DLL lacks.
compiler_hash=3e56c1a0867aa04cbca948b3664fcac5d51275865cd044a45a3fd6ce636ee914
has_compiler() { printf '%s  %s\n' "$compiler_hash" "$compiler" | sha256sum --check --status 2>/dev/null; }

if ((check)); then
  printf 'Proton: %s\numu-run: %s\nPrefix: %s\nData: %s\nCache: %s\n' \
    "${proton:-MISSING}" "$(command -v umu-run || echo MISSING)" "$WINEPREFIX" "$LARP_LINUX_DATA" "$LARP_LINUX_CACHE"
  if has_compiler; then echo 'SDK d3dcompiler_47: installed'; else echo 'SDK d3dcompiler_47: not installed'; fi
  exit 0
fi
[[ -n $proton ]] || die 'Install Proton via Steam, or set PROTONPATH to its directory.'
command -v umu-run >/dev/null || die 'Install umu-launcher to provide umu-run.'
export PROTONPATH="$proton"
dlss_source=${dlss_source:-${LARP_DLSS_SOURCE_DIR:-}}
if [[ -n $dlss_source && ! -f "$dlss_source/nvngx_dlss.dll" ]]; then
  die "No nvngx_dlss.dll in $dlss_source"
fi
mkdir -p -- "$LARP_LINUX_DATA/data" "$LARP_LINUX_CACHE" "$WINEPREFIX" "$LARP_LINUX_DLSS_DIR"
expose_paths "$WINEPREFIX"
if [[ ! -f "$WINEPREFIX/pfx/system.reg" ]]; then
  umu-run cmd /c exit 0
fi
if ((!skip_compiler)) && ! has_compiler; then
  for tool in curl cabextract; do command -v "$tool" >/dev/null || die "Install $tool for shader compiler setup"; done
  # Stage beside the destination. Rename replaces a Proton symlink itself and
  # never writes through it into the shared Proton installation.
  temp=$(mktemp -d -- "$system32/.vodka-dxc.XXXXXXXX")
  trap 'rm -rf -- "$temp"' EXIT
  cab=https://download.microsoft.com/download/38ab8f6d-3676-4860-ae84-3361308b9d7f/KIT_BUNDLE_WINDOWSSDK_MEDIACREATION/Installers/61d57a7a82309cd161a854a6f4619e52.cab
  member=fil3585cb2ea5db13cc0838f8d06b5c9679
  curl -fLsS --retry 2 "$cab" -o "$temp/compiler.cab"
  cabextract -q -L -F "$member" -d "$temp" "$temp/compiler.cab"
  printf '%s  %s\n' "$compiler_hash" "$temp/$member" | sha256sum --check --status || die 'Shader compiler checksum mismatch'
  if [[ -e $compiler && ! -e $compiler.pre-vodka ]]; then cp -p -- "$compiler" "$compiler.pre-vodka"; fi
  mv -fT -- "$temp/$member" "$compiler"
fi

if [[ -n $dlss_source && ! "$dlss_source/nvngx_dlss.dll" -ef "$LARP_LINUX_DLSS_DIR/nvngx_dlss.dll" ]]; then
  ln -sfnT -- "$(realpath -- "$dlss_source/nvngx_dlss.dll")" "$LARP_LINUX_DLSS_DIR/nvngx_dlss.dll"
fi
for driver in /usr/lib{,64}/nvidia/wine /usr/lib/x86_64-linux-gnu/nvidia/wine /run/opengl-driver/lib/nvidia/wine; do
  for dll in nvngx_dlssg.dll nvngx_dlssd.dll; do
    if [[ -f "$driver/$dll" && ! -e "$LARP_LINUX_DLSS_DIR/$dll" ]]; then
      ln -sfnT -- "$driver/$dll" "$LARP_LINUX_DLSS_DIR/$dll"
    fi
  done
done
echo "Prefix ready at $WINEPREFIX"
