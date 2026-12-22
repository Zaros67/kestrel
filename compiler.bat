@echo off
chcp 65001 >nul
title Kestrel - compilation
cd /d "%~dp0"
tasklist /fi "imagename eq kestrel.exe" | find /i "kestrel.exe" >nul && goto :running
"%USERPROFILE%\.cargo\bin\cargo.exe" build --release
if errorlevel 1 goto :fail
if not exist "Kestrel" mkdir "Kestrel"
copy /y "target\release\kestrel.exe" "Kestrel\kestrel.exe" >nul
echo.
echo [OK] Appli prete : %~dp0Kestrel\kestrel.exe
goto :fin
:running
echo [ERREUR] Kestrel est ouvert : Reglages, Quitter Kestrel, puis relance ce script.
goto :fin
:fail
echo [ERREUR] La compilation a echoue : envoie la capture de cette fenetre.
:fin
pause
