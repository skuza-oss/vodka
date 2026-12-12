@echo off
setlocal DisableDelayedExpansion
if "%~3"=="" goto usage
if not "%~4"=="" goto usage
if exist "%~2\" goto usage
if exist "%~3\" goto usage
if not exist "%~2" goto usage
if not exist "%~3" goto usage
if /i not "%~1"=="baseline" if /i not "%~1"=="tuned" goto usage

set "LARP_FRAME_RATE=90"
set "LARP_RT=hardware"
set "LARP_FRAME_GENERATION=0"
set "LARP_XESS_FG=0"
set "LARP_DLSS_INT8_FG=0"
set "LARP_MFG_UNLOCKER="
set "LARP_ONE_QUEUE="
set "LARP_COALESCE_SENDS="
set "LARP_KEPT_MIPS_MB="
set "LARP_VSYNC=0"
set "LARP_REFLEX=on"
set "LARP_GPU_TIMING="
set "LARP_FRAME_BENCH=1"
set "LARP_LOG=info"
set "LARP_DEFER_LISTS=1"
set "LARP_SEND_AS_PREPARED=1"
for %%K in (THIN_THREADS SMOOTH_FRAME_PACING REFLEX_PACING PRESENT_LIMIT KEEP_GRAPHICS_PIPELINES DSTORAGE_PREFETCH KEPT_MIPS_AUTO_GB EARLY_SENDS_SIGNAL SUBMIT_AHEAD SUBMIT_AHEAD_SEND_AS_PREPARED) do set "LARP_%%K="
if /i "%~1"=="tuned" (
    set "LARP_THIN_THREADS=auto"
    set "LARP_SMOOTH_FRAME_PACING=1"
    set "LARP_REFLEX_PACING=1"
    set "LARP_PRESENT_LIMIT=auto"
    set "LARP_KEEP_GRAPHICS_PIPELINES=hot"
    set "LARP_DSTORAGE_PREFETCH=1"
    set "LARP_KEPT_MIPS_AUTO_GB=2"
    set "LARP_EARLY_SENDS_SIGNAL=1"
    set "LARP_SUBMIT_AHEAD=1"
    set "LARP_SUBMIT_AHEAD_SEND_AS_PREPARED=1"
)
echo Experimental 90 FPS %~1. Check game speed and the requested frame interval in the log.
set "log=%TEMP%\vodka-90fps-%~1-%RANDOM%-%RANDOM%.log"
echo Press F11 during gameplay. Allow 15 seconds to warm up, then play for 120 seconds.
echo Log: "%log%"
"%~f2" run "%~f3" --execute 2>"%log%"
set "result=%errorlevel%"
findstr /c:"frame budget" /c:"asked_us" "%log%"
exit /b %result%

:usage
echo Usage: run-90fps.cmd baseline^|tuned "path\vodka.exe" "path\game.exe"
exit /b 2
