@echo off
setlocal EnableExtensions DisableDelayedExpansion
cd /d "%~dp0" || exit /b 1
title HAM VODKA Lite 0.5 - GTX 1650
set "LARP_SHADER_REPLACE=%~dp0target\ham\shader-replace"
:: RESOLUCAO E DESEMPENHO
set "LARP_RESOLUTION=1280x720"
set "LARP_FRAME_RATE=30"
set "LARP_DISPLAY_MODE=borderless"
set "LARP_HDR=off"

:: AMD FSR
set "LARP_FSR_PATH=%~dp0target\ham\fsr"
set "LARP_UPSCALER=fsr"
set "LARP_UPSCALER_SCALE=0.58"
set "LARP_SHARPENING=0"
set "HAM_SHADOW_LIFT=0.00"
set "LARP_FRAME_GENERATION=off"
set "LARP_RR=off"
set "LARP_REFLEX=off"

:: TEXTURAS E VRAM
set "LARP_OPT_VIEW_MIRROR=0"
set "LARP_VIEW_STRIPES=1"
set "LARP_TEXTURE_DETAIL=1 level down"
set "LARP_MIP_BIAS=0.5"
set "LARP_KEPT_MIPS_MB=64"
set "LARP_COMPACT_TEXTURES=1"
set "LARP_LITE_PLACEMENT_PERCENT=80"

:: EFEITOS GRAFICOS
set "LARP_DEPTH_OF_FIELD=off"
set "LARP_DROP_UNBUILT_RT=1"
set "LARP_DARK_EDGES=0"
set "LARP_HEAT_HAZE=0"

:: MEMORIA RAM
set "LARP_HOST_RAM_FLOOR_MB=2048"

:: PROCESSADOR E SHADERS
set "LARP_PIPELINE_WORKERS="
set "LARP_IN_WORLD_PIPELINE_WORKERS=1"
set "LARP_LAZY_PIPELINES=1"
set "LARP_KEEP_GRAPHICS_PIPELINES="

:: MONITORAMENTO
set "LARP_MEM_LOG=0"
set "LARP_CARD_TIMES=0"


for %%F in (vodka.exe D3D12\D3D12Core.dll fsr\amd_fidelityfx_loader_dx12.dll fsr\amd_fidelityfx_upscaler_dx12.dll shader-replace\2dc364df5d3278b8.compute.dxil shader-replace\940c2635dc1312f4.compute.dxil) do (
    if not exist "target\ham\%%F" (
        echo Falta target\ham\%%F. Verifique a compilacao HAM.
        pause
        exit /b 1
    )
)
if /i "%~1"=="--check" (
    target\ham\vodka.exe run --help
    exit /b
)
echo HAM VODKA Lite 0.5 GI1 - Series S - 1280x720 - limite 30 FPS
echo 1. FSR Balanced    - teste primeiro para comparar a iluminacao
echo 2. FSR Performance - menor resolucao interna para medir FPS
choice /c 12 /n /m "Modo [1/2]? "
if errorlevel 3 exit /b 1
if errorlevel 2 (
    set "LARP_UPSCALER_SCALE=0.5"
    set "MODE=performance"
) else (
    set "MODE=balanced"
)
set "GAME="
set /p "GAME=Caminho do executavel autorizado (.exe): "
setlocal EnableDelayedExpansion
set "GAME=!GAME:"=!"
if /i not "!GAME:~-4!"==".exe" goto invalid
if not exist "!GAME!" goto invalid
if exist "!GAME!\*" goto invalid
if not exist logs mkdir logs
if not exist logs goto logerror
:picklog
set "LOG=logs\ham-05-!MODE!-!RANDOM!-!RANDOM!.log"
if exist "!LOG!" goto picklog
echo HAM 0.5 GI1 - !MODE! - escala !LARP_UPSCALER_SCALE! - 3072/2048 MiB > "!LOG!" || goto logerror
echo Iniciando. Registro desta sessao em !LOG!
target\ham\vodka.exe run --execute --console series-s --card-budget 3072 --stream-budget 2048 "!GAME!" >> "!LOG!" 2>&1
set "RC=!ERRORLEVEL!"
echo Encerrado com codigo !RC!. Registro em !LOG!
pause
exit /b !RC!

:invalid
echo Informe um arquivo .exe existente.
pause
exit /b 1

:logerror
echo Nao foi possivel criar o registro em logs.
pause
exit /b 1
