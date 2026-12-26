@echo off
REM Release CEF cache lives in D:\kl\target (shared, set by scripts/build.py);
REM dev builds use gui/src-tauri/target and recompile CEF there. Ninja stays
REM on PATH so cmake can reconfigure CEF if needed.
set PATH=C:\Program Files\Microsoft Visual Studio\18\Community\Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja;%PATH%
cd /d D:\kl\gui
call npm run tauri dev
