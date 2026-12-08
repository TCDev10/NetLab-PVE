@echo off
setlocal EnableExtensions
cd /d "%~dp0"

title NetLab PVE
echo.
echo  NetLab PVE — avvio...
echo.

if defined NETLAB_DEBUG (
  echo  [DEBUG] cwd=%CD%
  echo  [DEBUG] NETLAB_DEBUG=%NETLAB_DEBUG%
)

REM Preferisci il binario già compilato (release)
if exist "target\release\netlab-pve.exe" (
  echo  Avvio binario release: target\release\netlab-pve.exe
  if defined NETLAB_DEBUG (
    "target\release\netlab-pve.exe"
  ) else (
    start "" "target\release\netlab-pve.exe"
  )
  exit /b 0
)

if exist "src-tauri\target\release\netlab-pve.exe" (
  echo  Avvio binario release: src-tauri\target\release\netlab-pve.exe
  if defined NETLAB_DEBUG (
    "src-tauri\target\release\netlab-pve.exe"
  ) else (
    start "" "src-tauri\target\release\netlab-pve.exe"
  )
  exit /b 0
)

echo  Binario release NON trovato.
echo  Compila con:  npm run tauri build
echo  oppure avvio sviluppo sotto...
echo.

REM Fallback: sviluppo Tauri (Vite + hot reload)
where npm >nul 2>&1
if errorlevel 1 (
  echo  ERRORE: npm non trovato nel PATH.
  echo  Installa Node.js 20+ oppure compila prima con: npm run tauri build
  pause
  exit /b 1
)

if not exist "node_modules\" (
  echo  Installazione dipendenze npm...
  call npm install
  if errorlevel 1 (
    echo  ERRORE: npm install fallito.
    pause
    exit /b 1
  )
)

echo  Avvio in modalita sviluppo (npm run tauri dev)
echo  Chiudi questa finestra per terminare il server di sviluppo.
echo.
call npm run tauri dev
set ERR=%ERRORLEVEL%
if not "%ERR%"=="0" (
  echo.
  echo  ERRORE: avvio fallito ^(codice %ERR%^).
  pause
)
exit /b %ERR%
