@echo off
title HAM VODKA Lite v0.4 - GTX 1650
color 0A
cd /d "%~dp0"
setlocal

:: RESOLUCAO E DESEMPENHO
set "LARP_RESOLUTION=1280x720"
set "LARP_FRAME_RATE=30"
set "LARP_DISPLAY_MODE=borderless"
set "LARP_HDR=off"

:: AMD FSR
set "LARP_FSR_PATH=%~dp0target\release\fsr"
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

cls
echo ========================================
echo        HAM VODKA LITE v0.4
echo ========================================
echo.
echo GPU: NVIDIA GTX 1650 4GB
echo CPU: Intel Core i5 10 GEN
echo RAM: 16GB DDR4
echo.
echo Perfil: SERIES S LITE
echo Resolucao: 1280x720
echo FPS alvo: 30
echo Upscaler: AMD FSR Balanced
echo Sharpening: OFF
echo Frame Generation: OFF
echo Ray Reconstruction: OFF
echo Texture Detail: 1 Level Down
echo Dark Edges: OFF
echo VRAM Budget: 3072 MiB
echo Streaming Budget: 2048 MiB
echo Placement Limit: 80%%
echo.
echo ========================================
echo.

set /p "GAME=Caminho do executavel autorizado: "
set "GAME=%GAME:"=%"

if /i not "%GAME:~-4%"==".exe" (
    echo Informe o caminho completo do executavel.
    pause
    exit /b 1
)

if not exist "%GAME%" (
    echo Executavel nao encontrado.
    pause
    exit /b 1
)

echo.
echo Iniciando HAM VODKA Lite...
echo Gerando diagnostico_gpu.txt...
echo.

target\release\vodka.exe run --execute --console series-s --card-budget 3072 --stream-budget 2048 "%GAME%" > "%~dp0diagnostico_gpu.txt" 2>&1

pause
endlocal