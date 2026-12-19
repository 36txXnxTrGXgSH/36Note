@echo off
rem Installe 36Note pour cet utilisateur (double-clic) : voir installer.ps1 et LISEZ-MOI.txt.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0installer.ps1" %*
pause
