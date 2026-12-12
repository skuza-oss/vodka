#!/usr/bin/env bash
set -euo pipefail
# shellcheck source=common.sh
source "$(dirname -- "${BASH_SOURCE[0]}")/common.sh"

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
profile=release
game=
execute=1
print_env=0
stream=1
while (($#)); do
  case "$1" in
    --dry-run) execute=0 ;;
    --print-env) print_env=1 ;;
    --no-tail) stream=0 ;;
    --profile) profile=${2:?--profile requires release, diag or tracy}; shift ;;
    -h|--help)
      echo 'Usage: linux/run.sh [--dry-run] [--print-env] [--no-tail] [--profile PROFILE] [GAME_EXE_OR_DIR] [-- vodka run options...]'
      exit 0 ;;
    --) shift; break ;;
    -*) die "Unknown option $1 (use -- before vodka options)" ;;
    *) [[ -z $game ]] || die 'Specify one game path'; game=$1 ;;
  esac
  shift
done
if ((!execute)); then
  for arg in "$@"; do
    [[ $arg != -- ]] || break
    [[ $arg != --execute ]] || die '--dry-run cannot be combined with --execute'
  done
fi
load_config
game=${game:-${LARP_GAME_EXE:-}}
[[ -n $game ]] || die 'Pass the game executable or directory, or set LARP_GAME_EXE.'
if [[ -d $game ]]; then
  if [[ -f "$game/game_scarlett_master.exe" ]]; then game="$game/game_scarlett_master.exe"
  else game="$game/game/game_scarlett_master.exe"; fi
fi
[[ -f $game ]] || die "Game executable missing: $game"
case "$profile" in release|diag|tracy) ;; *) die "Unknown profile: $profile" ;; esac
target=${CARGO_TARGET_DIR:-target}
[[ $target == /* ]] || target="$root/$target"
exe="$target/x86_64-pc-windows-msvc/$profile/vodka.exe"
shaders="$root/target/shader-replace"
if [[ $profile == release && -f "$root/vodka.exe" ]]; then
  exe="$root/vodka.exe"
  shaders="$root/shader-replace"
fi
[[ -f $exe ]] || die "Missing $exe. Run bash linux/build.sh or use the release ZIP."
if [[ -z ${LARP_SHADER_REPLACE:-} ]]; then
  [[ -d $shaders ]] || die "Compiled shaders missing: $shaders"
  export LARP_SHADER_REPLACE
  LARP_SHADER_REPLACE=$(wine_path "$shaders")
fi
proton=$(find_proton) || die 'Install Proton via Steam, or set PROTONPATH to its directory.'
export PROTONPATH="$proton"
export LARP_DATA_DIR=${LARP_DATA_DIR:-$(wine_path "$LARP_LINUX_DATA/data")}
export LARP_CACHE_DIR=${LARP_CACHE_DIR:-$(wine_path "$LARP_LINUX_CACHE")}
export PROTON_FORCE_NVAPI=${PROTON_FORCE_NVAPI:-1}
export VKD3D_FILTER_DEVICE_NAME=${VKD3D_FILTER_DEVICE_NAME:-NVIDIA}
export DXVK_FILTER_DEVICE_NAME=${DXVK_FILTER_DEVICE_NAME:-NVIDIA}
export VKD3D_CONFIG=${VKD3D_CONFIG-pipeline_library_app_cache}
export __GL_SHADER_DISK_CACHE=${__GL_SHADER_DISK_CACHE:-1}
export __GL_SHADER_DISK_CACHE_SKIP_CLEANUP=${__GL_SHADER_DISK_CACHE_SKIP_CLEANUP:-1}
export __GL_SHADER_DISK_CACHE_PATH=${__GL_SHADER_DISK_CACHE_PATH:-$LARP_LINUX_CACHE/gl-shader-cache}

dlss="$LARP_LINUX_DLSS_DIR"
if [[ ! -f "$dlss/nvngx_dlss.dll" && -f "$(dirname -- "$exe")/dlss/nvngx_dlss.dll" ]]; then
  dlss="$(dirname -- "$exe")/dlss"
fi
if [[ -f "$dlss/nvngx_dlss.dll" || -n ${LARP_DLSS_PATH:-} ]]; then
  export LARP_DLSS_PATH=${LARP_DLSS_PATH:-$(wine_path "$dlss")}
  export LARP_UPSCALER=${LARP_UPSCALER:-dlss}
fi
case ";${WINEDLLOVERRIDES:-};" in
  *d3dcompiler_47=*) ;;
  *) export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:+$WINEDLLOVERRIDES;}d3dcompiler_47=n,b" ;;
esac
expose_paths "$exe" "$game" "$shaders" "$WINEPREFIX" "$LARP_LINUX_DATA" "$LARP_LINUX_CACHE" "$dlss"
for dll in "$dlss"/*.dll; do [[ ! -f $dll ]] || expose_paths "$dll"; done
# A Unix executable path goes through GE-Proton's umu.exe GUI shim, which
# loses the CLI's output and exit code. Give Wine the Z: path directly.
export STEAM_COMPAT_INSTALL_PATH=${STEAM_COMPAT_INSTALL_PATH:-$(dirname -- "$exe")}
exe=$(wine_path "$exe")
args=(run "$(wine_path "$game")")
if ((execute)); then args+=(--execute); fi
args+=("$@")
if ((print_env)); then
  printf 'PROTONPATH=%s\nWINEPREFIX=%s\nLARP_DATA_DIR=%s\nLARP_CACHE_DIR=%s\nLARP_SHADER_REPLACE=%s\nLARP_DLSS_PATH=%s\n' \
    "$PROTONPATH" "$WINEPREFIX" "$LARP_DATA_DIR" "$LARP_CACHE_DIR" "$LARP_SHADER_REPLACE" "${LARP_DLSS_PATH:-}"
  printf '%q ' umu-run "$exe" "${args[@]}"
  printf '\n'
  exit 0
fi
command -v umu-run >/dev/null || die 'Install umu-launcher to provide umu-run.'
mkdir -p -- "$(dirname -- "$LARP_LINUX_LOG")" "$LARP_LINUX_DATA/data" "$LARP_LINUX_CACHE" "$__GL_SHADER_DISK_CACHE_PATH"
cd -- "$LARP_LINUX_DATA"
if ((stream)); then
  umu-run "$exe" "${args[@]}" 2>&1 | tee -- "$LARP_LINUX_LOG"
else
  exec umu-run "$exe" "${args[@]}" >"$LARP_LINUX_LOG" 2>&1
fi
