@echo off
setlocal DisableDelayedExpansion
if "%~3"=="" goto usage
if not "%~7"=="" goto usage
if not "%~5"=="" if /i not "%~5"=="on" if /i not "%~5"=="boost" goto usage
if not "%~6"=="" if /i not "%~6"=="drs" goto usage
set "fg=default"
if not "%~4"=="" (
    set "fg="
    for %%M in (off 2x 3x 4x dynamic) do if /i "%~4"=="%%M" set "fg=%%M"
    if not defined fg goto usage
)
if exist "%~2\" goto usage
if exist "%~3\" goto usage
if not exist "%~2" goto usage
if not exist "%~3" goto usage
if /i not "%~1"=="baseline" if /i not "%~1"=="tuned" goto usage

set "LARP_FRAME_RATE=90"
set "LARP_DLSS_CAMERA_CUTS=0"
set "LARP_RT=hardware"
set "LARP_FRAME_GENERATION=0"
if not "%~4"=="" (
    set "LARP_FRAME_GENERATOR=dlss"
    set "LARP_UPSCALER=dlss"
    set "LARP_UPSCALER_SCALE=0.666666667"
    set "LARP_FRAME_WARP=off"
    set "LARP_FRAME_WARP_WITH_FG=0"
)
for %%K in (OPTIMIZE UI DYNAMIC TARGET_FPS DRS_FPS) do set "LARP_DLSSG_%%K="
if not "%fg%"=="off" if not "%fg%"=="default" set "LARP_FRAME_GENERATION=%fg%"
if /i "%~6"=="drs" (
    if "%fg%"=="off" goto usage
    if "%fg%"=="default" goto usage
    set "LARP_DLSSG_DRS_FPS=90"
)
if "%fg%"=="dynamic" (
    set "LARP_FRAME_GENERATION=2x"
    set "LARP_DLSSG_DYNAMIC=1"
)
set "LARP_XESS_FG=0"
set "LARP_DLSS_INT8_FG=0"
set "LARP_MFG_UNLOCKER="
set "LARP_ONE_QUEUE="
set "LARP_COALESCE_SENDS="
set "LARP_KEPT_MIPS_MB="
set "LARP_VSYNC=0"
set "LARP_REFLEX=on"
if /i "%~5"=="boost" set "LARP_REFLEX=boost"
set "LARP_GPU_TIMING="
set "LARP_FRAME_BENCH=1"
set "LARP_LOG=info"
set "LARP_DEFER_LISTS=1"
set "LARP_SEND_AS_PREPARED=1"
for %%K in (THIN_THREADS SMOOTH_FRAME_PACING REFLEX_PACING PRESENT_LIMIT KEEP_GRAPHICS_PIPELINES DSTORAGE_PREFETCH KEPT_MIPS_AUTO_GB EARLY_SENDS_SIGNAL SUBMIT_AHEAD SUBMIT_AHEAD_SEND_AS_PREPARED) do set "LARP_%%K="
if /i "%~1"=="tuned" (
    set "LARP_DLSS_CAMERA_CUTS=1"
    if not "%fg%"=="off" if not "%fg%"=="default" (
        set "LARP_DLSSG_OPTIMIZE=1"
        set "LARP_DLSSG_UI=1"
    )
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
echo Experimental 90 rendered FPS %~1, DLSS-G %fg%. Check the active mode and frame interval in the log.
if "%fg%"=="dynamic" echo Streamline selects the output target automatically.
if /i "%~1"=="baseline" echo Legacy comparison with DLSS camera cut detection disabled.
set "log=%TEMP%\vodka-90fps-%~1-%fg%-%LARP_REFLEX%-%LARP_DLSSG_DRS_FPS%-%RANDOM%-%RANDOM%.log"
echo Press F11 during gameplay. Allow 15 seconds to warm up, then play for 120 seconds.
echo For display timing, capture the same 120 seconds with PresentMon and run measure-display.ps1 on the CSV.
echo Log: "%log%"
"%~f2" run "%~f3" --execute 2>"%log%"
set "result=%errorlevel%"
findstr /c:"frame budget" /c:"asked_us" /c:"DLSS-G configuration" /c:"DLSS-G recovery" /c:"DLSS frame generation paused" /c:"DLSS-G render scale" /c:"DLSS-G VRAM" /c:"DLSS-G status" "%log%"
exit /b %result%

:usage
echo Usage: run-90fps.cmd baseline^|tuned "path\vodka.exe" "path\game.exe" [off^|2x^|3x^|4x^|dynamic] [on^|boost] [drs]
echo Specify off for a matched DLSS Quality control. Omit the mode to keep your usual upscaler with generation off.
exit /b 2
