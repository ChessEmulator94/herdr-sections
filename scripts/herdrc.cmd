@echo off
setlocal
set "HERDRC_BUILD="
if exist "%LOCALAPPDATA%\herdrc\bin\current.txt" set /p HERDRC_BUILD=<"%LOCALAPPDATA%\herdrc\bin\current.txt"
set "HERDRC_EXE=%LOCALAPPDATA%\herdrc\bin\%HERDRC_BUILD%\herdr.exe"
if not exist "%HERDRC_EXE%" (
    >&2 echo herdrc: patched binary not found at "%HERDRC_EXE%".
    exit /b 1
)
if /i "%~1"=="update" (
    >&2 echo herdrc: rebuild the patched checkout instead of running the stock updater.
    exit /b 1
)
rem When run from inside stock Herdr, don't reuse that pane's socket or IDs.
set "HERDR_ENV="
set "HERDR_BIN_PATH="
set "HERDR_SOCKET_PATH="
set "HERDR_CLIENT_SOCKET_PATH="
set "HERDR_CONFIG_PATH="
set "HERDR_WORKSPACE_ID="
set "HERDR_TAB_ID="
set "HERDR_PANE_ID="
set "HERDR_SESSION=herdrc"
"%HERDRC_EXE%" %*
exit /b %errorlevel%
