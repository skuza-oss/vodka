# Shared by setup.sh and run.sh. Adapted from LarpCity's linux/ scripts.

die() { echo "error: $*" >&2; exit 1; }

wine_path() {
  local path
  path=$(realpath -m -- "$1") || return
  printf 'Z:%s\n' "${path//\//\\}"
}

load_config() {
  local config=${LARP_LINUX_CONFIG:-${XDG_CONFIG_HOME:-$HOME/.config}/vodka/linux.env}
  if [[ -f $config ]]; then
    # Environment overrides win over assignments in the user's config.
    local -A overrides=()
    local var
    while read -r var; do overrides[$var]=${!var}; done < <(
      compgen -e | grep -E '^(LARP_|PROTON|VKD3D_|DXVK_|__GL_|WINEDLLOVERRIDES$|WINEPREFIX$|GAMEID$|CARGO_TARGET_DIR$)'
    )
    set -a
    # shellcheck disable=SC1090
    source "$config"
    set +a
    for var in "${!overrides[@]}"; do export "$var=${overrides[$var]}"; done
  fi
  LARP_LINUX_DATA=${LARP_LINUX_DATA:-${LARP_HOME:-${XDG_DATA_HOME:-$HOME/.local/share}/vodka}}
  LARP_LINUX_CACHE=${LARP_LINUX_CACHE:-${LARP_HOME:+$LARP_HOME/cache}}
  LARP_LINUX_CACHE=${LARP_LINUX_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/vodka}
  LARP_LINUX_LOG=${LARP_LINUX_LOG:-$LARP_LINUX_DATA/play.log}
  LARP_LINUX_DLSS_DIR=${LARP_LINUX_DLSS_DIR:-$LARP_LINUX_DATA/dlss}
  export WINEPREFIX=${WINEPREFIX:-$LARP_LINUX_DATA/pfx} GAMEID=${GAMEID:-umu-default}
  local dir
  for dir in "$LARP_LINUX_DATA" "$LARP_LINUX_CACHE" "$WINEPREFIX" "$LARP_LINUX_LOG"; do
    [[ $dir == /* ]] || die "Use an absolute Linux path for $dir"
    dir=$(realpath -m -- "$dir")
    while [[ $dir != / ]]; do
      [[ ! -f "$dir/.larp-root" ]] || die "Keep runtime data outside the source checkout ($dir)"
      dir=$(dirname -- "$dir")
    done
  done
}

find_proton() {
  if [[ -n ${PROTONPATH:-} ]]; then
    [[ -f "$PROTONPATH/proton" ]] || return 1
    realpath -- "$PROTONPATH"
    return
  fi
  local -a roots=("$HOME/.local/share/Steam" "$HOME/.steam/root" "$HOME/.steam/steam"
                  "$HOME/.var/app/com.valvesoftware.Steam/.local/share/Steam")
  local dir library vdf candidate
  for dir in "${roots[@]}"; do
    for vdf in "$dir"/{steamapps,config}/libraryfolders.vdf; do
      [[ -r $vdf ]] || continue
      while IFS= read -r library; do roots+=("$library"); done < <(
        sed -n 's/^[[:space:]]*"path"[[:space:]]*"\([^"]*\)".*/\1/p' "$vdf"
      )
    done
  done
  # Recent GE-Proton includes vkd3d fixes for the title's shaders.
  local -a candidates=(/usr/share/steam/compatibilitytools.d/GE-Proton*)
  for dir in "${roots[@]}"; do candidates+=("$dir"/compatibilitytools.d/GE-Proton*); done
  while IFS=$'\t' read -r _ candidate; do
    if [[ -f "$candidate/proton" && ${candidate##*/} =~ ^GE-Proton([0-9]+)-([0-9]+) ]]; then
      if ((10#${BASH_REMATCH[1]} > 11 || (10#${BASH_REMATCH[1]} == 11 && 10#${BASH_REMATCH[2]} >= 16))); then
        printf '%s\n' "$candidate"
        return
      fi
    fi
  done < <(for candidate in "${candidates[@]}"; do printf '%s\t%s\n' "${candidate##*/}" "$candidate"; done | sort -k1,1Vr)
  for dir in "${roots[@]}"; do
    candidate="$dir/steamapps/common/Proton - Experimental"
    if [[ -f "$candidate/proton" ]]; then printf '%s\n' "$candidate"; return; fi
  done
  for dir in "${roots[@]}"; do
    while IFS= read -r candidate; do
      if [[ -f "$candidate/proton" ]]; then printf '%s\n' "$candidate"; return; fi
    done < <(printf '%s\n' "$dir"/steamapps/common/Proton\ * | sort -Vr)
  done
  return 1
}

# Expose external drives (game, shaders, resolved DLL symlinks, prefix) to Steam Runtime.
expose_paths() {
  local path
  for path in "$@"; do
    path=$(realpath -m -- "$path")
    [[ ! -f $path ]] || path=$(dirname -- "$path")
    case "$path" in /|/home/*|/usr/*|/run/*|/tmp/*|/nix/*|/etc/*|/dev/*|/sys/*|/proc/*) continue ;; esac
    [[ $path != *:* ]] || die "Steam Runtime cannot mount a path containing a colon: $path"
    case ":${PRESSURE_VESSEL_FILESYSTEMS_RW:-}:" in *":$path:"*) continue ;; esac
    export PRESSURE_VESSEL_FILESYSTEMS_RW="${PRESSURE_VESSEL_FILESYSTEMS_RW:+$PRESSURE_VESSEL_FILESYSTEMS_RW:}$path"
  done
}
