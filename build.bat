@echo off
cd /d "%~dp0"
cargo build --release
if errorlevel 1 (pause & exit /b 1)
start "" target\release\matrix_player.exe
