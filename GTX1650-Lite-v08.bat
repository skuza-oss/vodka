@echo off
setlocal EnableExtensions DisableDelayedExpansion
cd /d "%~dp0" || exit /b 1
title HAM VODKA Lite 0.8 - GTX 1650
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


if /i "%~1"=="--check-path" goto readgame
if /i "%~1"=="--check" (
    set "MODE=sky"
    goto validate
)
echo HAM VODKA Lite 0.8 - Series S - 1280x720 - limite 30 FPS
echo 1. Luz do ceu filtrada - FSR Balanced
echo 2. Comparacao - mesma cena sem filtro de cor
echo 3. Desempenho - mesmo filtro do modo 1 com FSR Performance
echo 4. Isolar iluminacao - sem luz difusa do ceu no FinalGather
echo 5. Diagnostico - igual ao modo 1 com tempos detalhados da GPU
echo 6. Distancia - igual ao modo 1 com alcance de 50%% em vez de 40%%
echo 7. Contraste - igual ao modo 1 com ajuste SDR da versao 0.7
choice /c 1234567 /n /m "Modo [1/2/3/4/5/6/7]? "
if errorlevel 8 exit /b 1
if errorlevel 7 (
    set "HAM_SDR_CURVE=0"
    set "MODE=legacy"
) else if errorlevel 6 (
    set "LARP_DRAW_SCALE=0.50"
    set "MODE=distance"
) else if errorlevel 5 (
    set "LARP_CARD_TIMES=1"
    set "MODE=diagnostic"
) else if errorlevel 4 (
    set "PROFILE=nosky"
    set "MODE=nosky"
) else if errorlevel 3 (
    set "LARP_UPSCALER_SCALE=0.5"
    set "MODE=performance"
) else if errorlevel 2 (
    set "PROFILE=control"
    set "MODE=control"
) else if errorlevel 1 (
    set "MODE=sky"
) else (
    exit /b 1
)
:validate
set "LARP_SHADER_REPLACE=%~dp0target\ham8\%PROFILE%\ham-no-dxr"
for %%F in (vodka.exe D3D12\D3D12Core.dll fsr\amd_fidelityfx_loader_dx12.dll fsr\amd_fidelityfx_upscaler_dx12.dll) do (
    if not exist "target\ham8\%%F" (
        echo Falta target\ham8\%%F. Verifique a instalacao da v0.8.
        exit /b 1
    )
)
if not exist "target\ham6\ham-no-dxr\*.dxil" goto missing
if not exist "target\ham6\ham-no-dxr\*.interface" goto missing
for %%P in (sky control nosky) do (
    for %%F in (target\ham6\ham-no-dxr\*.dxil target\ham6\ham-no-dxr\*.interface) do (
        if not exist "target\ham8\%%P\ham-no-dxr\%%~nxF" goto missing
    )
    for %%F in (2dc364df5d3278b8 940c2635dc1312f4) do (
        if not exist "target\ham8\%%P\ham-no-dxr\%%F.compute.dxil" goto missing
    )
)
if /i "%~1"=="--check" (
    target\ham8\vodka.exe run --help
    exit /b
)
if /i "%~1"=="--preview" (
    echo %MODE% %PROFILE% %LARP_UPSCALER_SCALE% %LARP_CARD_TIMES% %LARP_DRAW_SCALE% %LARP_DROP_UNBUILT_RT% %HAM_SDR_CURVE% %LARP_SHADER_REPLACE%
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
set "LOG=logs\ham-08-!MODE!-!RANDOM!-!RANDOM!.log"
if exist "!LOG!" goto picklog
echo HAM 0.8 NoDXR - !MODE! - escala !LARP_UPSCALER_SCALE! - draw !LARP_DRAW_SCALE! - curva SDR !HAM_SDR_CURVE! - GPU times !LARP_CARD_TIMES! - 3072/2048 MiB > "!LOG!" || goto logerror
echo Iniciando. Registro desta sessao em !LOG!
target\ham8\vodka.exe run --execute --console series-s --card-budget 3072 --stream-budget 2048 "!GAME!" >> "!LOG!" 2>&1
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
echo Shaders incompletos. Execute python -B scripts/ham_probes.py --v08
exit /b 1
