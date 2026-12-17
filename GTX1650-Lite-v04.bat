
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
set "LARP_UPSCALER_SCALE=quality"
set "LARP_SHARPENING=0.3"
set "LARP_FRAME_GENERATION=off"
set "LARP_RR=off"
set "LARP_REFLEX=off"

:: TEXTURAS E VRAM
set "LARP_TEXTURE_DETAIL=2 levels down"
set "LARP_MIP_BIAS=0.5"
set "LARP_KEPT_MIPS_MB=64"
set "LARP_COMPACT_TEXTURES=1"

:: EFEITOS GRAFICOS
set "LARP_DEPTH_OF_FIELD=off"

:: MEMORIA RAM
set "LARP_HOST_RAM_FLOOR_MB=2048"

:: PROCESSADOR E SHADERS
set "LARP_PIPELINE_WORKERS="
set "LARP_IN_WORLD_PIPELINE_WORKERS=1"
set "LARP_LAZY_PIPELINES=0"
set "LARP_KEEP_GRAPHICS_PIPELINES="

:: MONITORAMENTO
set "LARP_MEM_LOG=1"

cls
echo ========================================
echo        HAM VODKA LITE v0.3
echo ========================================
echo.
echo GPU: NVIDIA GTX 1650 4GB
echo CPU: Intel Core i5 10 GEN
echo RAM: 16GB DDR4
echo.
echo Perfil: SERIES S LITE
echo Resolucao: 1280x720
echo FPS alvo: 30
echo Upscaler: AMD FSR Quality
echo Frame Generation: OFF
echo Texture Detail: LOW
echo VRAM Budget: 3072 MiB
echo Streaming Budget: 2048 MiB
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

target\release\vodka.exe run --execute --console series-s --card-budget 3072 --stream-budget 2048 "%GAME%"

pause
endlocal
