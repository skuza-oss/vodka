@echo off
setlocal EnableExtensions DisableDelayedExpansion
cd /d "%~dp0" || exit /b 1
title HAM VODKA Lite 1.0 - GTX 1650
set "PROFILE=sky"
set "LARP_DRAW_SCALE=0.40"
:: RESOLUCAO E DESEMPENHO
set "LARP_RESOLUTION=1280x720"
set "LARP_FRAME_RATE=30"
set "LARP_DISPLAY_MODE=borderless"
set "LARP_HDR=off"

:: AMD FSR
set "LARP_FSR_PATH=%~dp0target\ham8\fsr"
set "LARP_UPSCALER=fsr"
set "LARP_UPSCALER_SCALE=0.58"
set "LARP_SHARPENING=0"
set "HAM_SHADOW_LIFT=0.025"
set "HAM_SDR_CURVE=1"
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


set "LARP_SUBRENDER_WORKERS=6"
set "LARP_GPU_DETILE=1"
set "HAM_CARD_MB=3072"
set "MODE=lite"
if /i "%~1"=="--check-path" goto readgame
if /i "%~1"=="--check" goto lite
echo HAM VODKA Lite 1.0 - GTX 1650 - 720p
echo 1. Lite - FSR Performance, distancia 30%%, texturas reduzidas, filtro GI
echo 2. Referencia - igual a 0.9 opcao 2
echo 3. Resolucao - referencia com FSR Performance
echo 4. Distancia - igual a 3 com alcance de 30%%
echo 5. Texturas - igual a 4 com dois niveis a menos, sem filtro GI novo
echo 6. Diagnostico - igual a 1 com tempos detalhados da GPU
choice /c 123456 /n /m "Modo [1/2/3/4/5/6]? "
if errorlevel 7 exit /b 1
if errorlevel 6 (
    set "LARP_CARD_TIMES=1"
    set "MODE=diagnostic"
    goto lite
)
if errorlevel 5 (
    set "MODE=textures"
    goto textures
)
if errorlevel 4 (
    set "MODE=distance"
    goto distance
)
if errorlevel 3 (
    set "MODE=resolution"
    goto resolution
)
if errorlevel 2 (
    set "MODE=reference"
    goto validate
)
if not errorlevel 1 exit /b 1
:lite
set "PROFILE=temporal"
:textures
set "LARP_TEXTURE_DETAIL=2 levels down"
:distance
set "LARP_DRAW_SCALE=0.30"
:resolution
set "LARP_UPSCALER_SCALE=0.50"
:validate
set "LARP_SHADER_REPLACE=%~dp0target\ham8\sky\ham-no-dxr"
if "%PROFILE%"=="temporal" set "LARP_SHADER_REPLACE=%~dp0target\ham10\temporal\ham-no-dxr"
for %%F in (vodka.exe D3D12\D3D12Core.dll fsr\amd_fidelityfx_loader_dx12.dll fsr\amd_fidelityfx_upscaler_dx12.dll) do (
    if not exist "target\ham8\%%F" (
        echo Falta target\ham8\%%F. Verifique a instalacao da v0.8.
        exit /b 1
    )
)
if not exist "target\ham6\ham-no-dxr\*.dxil" goto missing
if not exist "target\ham6\ham-no-dxr\*.interface" goto missing
for %%F in (target\ham6\ham-no-dxr\*.dxil target\ham6\ham-no-dxr\*.interface) do (
    if not exist "%LARP_SHADER_REPLACE%\%%~nxF" goto missing
)
for %%F in (2dc364df5d3278b8 940c2635dc1312f4 34fb51b8a0312e82) do (
    if not exist "%LARP_SHADER_REPLACE%\%%F.compute.dxil" goto missing
)
if not exist "scripts\ham_cpu.py" exit /b 1
if /i "%~1"=="--check" (
    python -I -B scripts\ham_cpu.py --self-test || exit /b 1
    target\ham8\vodka.exe run --help
    exit /b
)
if /i "%~1"=="--preview" (
    echo %MODE% %LARP_GPU_DETILE% %LARP_SUBRENDER_WORKERS% %HAM_CARD_MB% %LARP_LITE_PLACEMENT_PERCENT% %PROFILE% %LARP_UPSCALER_SCALE% %LARP_CARD_TIMES% %LARP_DRAW_SCALE% %LARP_DROP_UNBUILT_RT% %HAM_SDR_CURVE% %LARP_TEXTURE_DETAIL% %LARP_SHADER_REPLACE%
    exit /b 0
)
:readgame
set "GAME="
if exist ".ham-game.local.txt" set /p "GAME="<".ham-game.local.txt"
if not defined GAME if /i not "%~1"=="--check-path" set /p "GAME=Caminho do executavel autorizado (.exe): "
setlocal EnableDelayedExpansion
set "GAME=!GAME:"=!"
if /i not "!GAME:~-4!"==".exe" goto invalid
if not exist "!GAME!" goto invalid
if exist "!GAME!\*" goto invalid
if /i "%~1"=="--check-path" (
    echo Caminho encontrado: !GAME!
    exit /b 0
)
if not exist logs mkdir logs
if not exist logs goto logerror
:picklog
set "LOG=logs\ham-10-!MODE!-!RANDOM!-!RANDOM!.log"
if exist "!LOG!" goto picklog
if exist "!LOG:~0,-4!.cpu.csv" goto picklog
echo HAM 1.0 Lite - !MODE! - !PROFILE! - textura !LARP_TEXTURE_DETAIL! - escala !LARP_UPSCALER_SCALE! - draw !LARP_DRAW_SCALE! - curva SDR !HAM_SDR_CURVE! - GPU times !LARP_CARD_TIMES! - !HAM_CARD_MB!/2048 MiB - detile_gpu !LARP_GPU_DETILE! - workers !LARP_SUBRENDER_WORKERS! - placement !LARP_LITE_PLACEMENT_PERCENT! > "!LOG!" || goto logerror
echo Iniciando. Registro desta sessao em !LOG!
python -I -B scripts\ham_cpu.py --run
set "RC=!ERRORLEVEL!"
echo Encerrado com codigo !RC!. Registro em !LOG!
pause
exit /b !RC!

:invalid
if /i "%~1"=="--check-path" exit /b 1
echo Informe um arquivo .exe existente.
pause
exit /b 1

:logerror
echo Nao foi possivel criar o registro em logs.
pause
exit /b 1

:missing
echo Shaders incompletos. Verifique a pasta %PROFILE% da instalacao.
exit /b 1
