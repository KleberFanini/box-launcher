@echo off
title Enviando PokeAFK Multi-Launcher para o GitHub
cd /d "c:\Códigos\AFK4"
echo ====================================================
echo   Enviando o projeto para:
echo   https://github.com/KleberFanini/pokeafk-multi-launcher.git
echo ====================================================
echo.
"C:\Users\kleber.fanini\AppData\Local\Programs\Git\cmd\git.exe" push -u origin main > "c:\Códigos\AFK4\push.log" 2>&1
type "c:\Códigos\AFK4\push.log"
echo.
echo ====================================================
echo   Finalizado! Pressione qualquer tecla para fechar.
echo ====================================================
pause >nul
