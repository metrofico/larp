@echo off
setlocal
rem Prueba de la fase 6 (docs/fork.md): el larp.exe de ESTA carpeta (el fork)
rem con todo lo demas como lo lanza la instalacion oficial: una copia de sus
rem datos (ajustes de la capa, ajustes del juego y partida), sus variables y
rem sus argumentos. Si la imagen sale bien, los bloques vienen de los ajustes
rem o del lanzador; si salen los bloques, vienen del codigo.
rem No toca la carpeta oficial: solo la lee. No toca data\ de esta carpeta.
title GTA VI - Larp fork, PRUEBA como el oficial
set "LARP_ROOT=%~dp0"
if "%LARP_ROOT:~-1%"=="\" set "LARP_ROOT=%LARP_ROOT:~0,-1%"

rem La instalacion oficial: la carpeta Larp junto a esta, o la que diga
rem oficial-dir.txt (una linea con la ruta).
set "OFICIAL=%LARP_ROOT%\..\Larp"
if exist "%LARP_ROOT%\oficial-dir.txt" set /p "OFICIAL="<"%LARP_ROOT%\oficial-dir.txt"
set "OFICIAL=%OFICIAL:"=%"
if not exist "%OFICIAL%\data" (
    echo ERROR: no encuentro la instalacion oficial en:
    echo   %OFICIAL%
    echo Escribe su ruta en oficial-dir.txt, junto a este archivo.
    pause
    exit /b 1
)
if not exist "%LARP_ROOT%\game-dir.txt" (
    echo ERROR: game-dir.txt not found. Run 1-Select-Game-Folder.bat first.
    pause
    exit /b 1
)
set /p "LARP_GAME_DIR="<"%LARP_ROOT%\game-dir.txt"
set "LARP_GAME_DIR=%LARP_GAME_DIR:"=%"
if "%LARP_GAME_DIR:~-1%"=="\" set "LARP_GAME_DIR=%LARP_GAME_DIR:~0,-1%"
set "LARP_GAME_EXE=%LARP_GAME_DIR%\game_scarlett_master.exe"
if not exist "%LARP_GAME_EXE%" (
    echo ERROR: game_scarlett_master.exe not found at:
    echo   %LARP_GAME_EXE%
    pause
    exit /b 1
)

rem Los datos del oficial, copiados de nuevo en cada prueba.
set "PRUEBA=%LARP_ROOT%\prueba-oficial"
robocopy "%OFICIAL%\data" "%PRUEBA%\data" /MIR /NFL /NDL /NJH /NJS /NP >nul
if errorlevel 8 (
    echo ERROR: no se pudieron copiar los datos de %OFICIAL%\data
    pause
    exit /b 1
)
if not exist "%LARP_ROOT%\cache" mkdir "%LARP_ROOT%\cache"
if not exist "%LARP_ROOT%\logs" mkdir "%LARP_ROOT%\logs"

rem Solo las variables del oficial (bin\launch.ps1 del v1.1.6 borra las demas).
for /f "tokens=1 delims==" %%v in ('set LARP_ 2^>nul') do (
    if /i not "%%v"=="LARP_ROOT" if /i not "%%v"=="LARP_GAME_EXE" if /i not "%%v"=="LARP_GAME_DIR" set "%%v="
)
set "LARP_CACHE_DIR=%LARP_ROOT%\cache"
set "LARP_DATA_DIR=%PRUEBA%\data"
set "LARP_DLSS_PATH=%LARP_ROOT%\bin\dlss"
set "LARP_FSR_PATH=%LARP_ROOT%\bin\fsr"
set "LARP_FRAME_RATE=60"
set "LARP_DS_TRIGGERS=1"
set "LARP_PROMPTS=auto"
set "LARP_TRAINER=1"

echo Fork exe:  %LARP_ROOT%\bin\larp.exe
echo Datos:     %LARP_DATA_DIR%  (copia de %OFICIAL%\data)
echo Cache:     %LARP_CACHE_DIR%
echo.

pushd "%LARP_ROOT%"
powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "$log = Join-Path (Join-Path $env:LARP_ROOT 'logs') ('larp-PRUEBA-oficial-{0:yyyyMMdd-HHmmss}.log' -f (Get-Date)); Write-Host ('Log: ' + $log); & (Join-Path $env:LARP_ROOT 'bin\larp.exe') run $env:LARP_GAME_EXE --execute --console series-s -- -skipToIIS 2>&1 | Tee-Object -FilePath $log; exit $LASTEXITCODE"
set "RC=%ERRORLEVEL%"
popd
if not "%RC%"=="0" pause
exit /b %RC%
