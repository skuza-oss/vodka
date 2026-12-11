#!/usr/bin/env bash
# Exercise both layouts and the Proton invocation without installing a runtime.
set -euo pipefail
scripts=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
package="$scratch/Vodka & Games"
game="$scratch/Title %1/game/game_scarlett_master.exe"
mkdir -p "$package"/{linux,shader-replace,dlss} "$(dirname -- "$game")" "$scratch/bin" "$scratch/Proton"
cp "$scripts"/{setup.sh,run.sh,common.sh} "$package/linux/"
touch "$package/vodka.exe" "$package/dlss/nvngx_dlss.dll" "$game" "$scratch/Proton/proton"
cat > "$scratch/bin/umu-run" <<'STUB'
#!/usr/bin/env bash
set -eu
printf '%s\0' "$@" > "$RECORD"
echo "test stdout"; echo "test stderr" >&2
exit "${FAKE_STATUS:-0}"
STUB
chmod +x "$scratch/bin/umu-run"
export PATH="$scratch/bin:$PATH" PROTONPATH="$scratch/Proton" RECORD="$scratch/args"
export LARP_LINUX_CONFIG="$scratch/linux.env" LARP_HOME="$scratch/state"
cat > "$LARP_LINUX_CONFIG" <<'CFG'
LARP_HOME="/ignored"
LARP_FRAME_RATE=30
CFG
export LARP_FRAME_RATE=60
run="$package/linux/run.sh"
bash "$package/linux/setup.sh" --check > "$scratch/check"
grep -Fq "$scratch/state/pfx" "$scratch/check"
bash "$run" --print-env "$game" > "$scratch/env"
grep -Fq 'shader-replace' "$scratch/env"
grep -Fq 'LARP_DLSS_PATH=Z:' "$scratch/env"
[[ ! -e $LARP_HOME && ! -e $RECORD ]]

if bash "$run" --dry-run "$game" -- --console series-s --execute >"$scratch/rejected" 2>&1; then
  echo 'Dry run accepted a forwarded --execute' >&2
  exit 1
fi
grep -Fq -- '--dry-run cannot be combined with --execute' "$scratch/rejected"
[[ ! -e $LARP_HOME && ! -e $RECORD ]]
bash "$run" --dry-run --no-tail "$game" -- -- --execute
mapfile -d '' -t args < "$RECORD"
[[ ${args[3]} == -- && ${args[4]} == --execute ]]

bash "$run" --dry-run --no-tail "$scratch/Title %1" -- --console series-s
mapfile -d '' -t args < "$RECORD"
[[ ${#args[@]} == 5 && ${args[0]} == "Z:${package//\//\\}\\vodka.exe" && ${args[1]} == run ]]
[[ ${args[2]} == "Z:${game//\//\\}" && ${args[3]} == --console && ${args[4]} == series-s ]]
grep -q 'test stdout' "$LARP_HOME/play.log"
grep -q 'test stderr' "$LARP_HOME/play.log"
rc=0
FAKE_STATUS=17 bash "$run" "$game" > /dev/null || rc=$?
[[ $rc == 17 ]]
mapfile -d '' -t args < "$RECORD"
[[ ${args[3]} == --execute ]]

touch "$package/.larp-root"
export CARGO_TARGET_DIR="$scratch/custom target"
diag="$CARGO_TARGET_DIR/x86_64-pc-windows-msvc/diag/vodka.exe"
mkdir -p "$(dirname -- "$diag")" "$package/target/shader-replace"
touch "$diag"
bash "$run" --dry-run --no-tail --profile diag "$game"
mapfile -d '' -t args < "$RECORD"
[[ ${args[0]} == "Z:${diag//\//\\}" ]]
if LARP_HOME="$package/cache" bash "$run" --print-env "$game" 2>/dev/null; then exit 1; fi
if PROTONPATH="$scratch/missing" bash "$run" --print-env "$game" 2>/dev/null; then exit 1; fi
echo 'Linux launcher checks passed.'
