param(
    [string]$DownloadUrl = ""
)

$ErrorActionPreference = "Stop"

$RootDir = (Resolve-Path "$PSScriptRoot\..").Path
$DistDir = "$RootDir\dist"
$ReleaseLauncherDir = "$RootDir\src-tauri\target\release"
$ReleaseIniciadorDir = "$RootDir\iniciador\target\release"

Write-Host "=========================================" -ForegroundColor Cyan
Write-Host "  Empacotador PokeAFK Multi-Launcher     " -ForegroundColor Cyan
Write-Host "=========================================" -ForegroundColor Cyan

# 1. Garante diretório de distribuição
if (-not (Test-Path $DistDir)) {
    New-Item -ItemType Directory -Path $DistDir -Force | Out-Null
}

# 2. Verifica executável do Iniciador
$IniciadorSource = "$ReleaseIniciadorDir\pokeafk-iniciador.exe"
if (-not (Test-Path $IniciadorSource)) {
    Write-Host "Compilando iniciador em modo release..." -ForegroundColor Yellow
    & "$env:USERPROFILE\.cargo\bin\cargo.exe" build --release --manifest-path "$RootDir\iniciador\Cargo.toml"
}

# 3. Verifica binários do Launcher
$LauncherExe = "$ReleaseLauncherDir\pokeafk-multi-launcher.exe"
$LoaderDll = "$ReleaseLauncherDir\WebView2Loader.dll"

if (-not (Test-Path $LauncherExe) -or -not (Test-Path $LoaderDll)) {
    Write-Error "Arquivos de release do launcher não encontrados em: $ReleaseLauncherDir"
}

# 4. Copia o Iniciador para a pasta dist
$IniciadorDest = "$DistDir\PokeAFK_Iniciador.exe"
if (Test-Path $IniciadorDest) {
    Remove-Item -Force $IniciadorDest
}
Write-Host "SRC: $IniciadorSource (exists: $(Test-Path $IniciadorSource))"
Write-Host "DEST: $IniciadorDest"
Copy-Item -LiteralPath $IniciadorSource -Destination $IniciadorDest -Force
Write-Host "[OK] Iniciador gerado: $IniciadorDest ($([math]::Round((Get-Item $IniciadorDest).Length / 1KB, 1)) KB)" -ForegroundColor Green

# 5. Gera o launcher-files.zip (para hospedar no GitHub Releases / Servidor)
$ZipBundle = "$DistDir\launcher-files.zip"
Write-Host "Criando pacote remoto para download: $ZipBundle..." -ForegroundColor Yellow
Compress-Archive -Path $LauncherExe, $LoaderDll -DestinationPath $ZipBundle -Force
Write-Host "[OK] Pacote remoto gerado: $ZipBundle ($([math]::Round((Get-Item $ZipBundle).Length / 1MB, 2)) MB)" -ForegroundColor Green

# 6. Gera o iniciador_config.json de exemplo
$ConfigUrl = if ($DownloadUrl) { $DownloadUrl } else { "https://github.com/SEU_USUARIO/pokeafk-multi-launcher/releases/latest/download/launcher-files.zip" }
$ConfigContent = @{
    download_url = $ConfigUrl
} | ConvertTo-Json -Depth 2
Set-Content -Path "$DistDir\iniciador_config.json" -Value $ConfigContent -Encoding UTF8
Write-Host "[OK] Configuração de exemplo gerada: $DistDir\iniciador_config.json" -ForegroundColor Green

# 7. Gera o pacote portátil completo (caso queira distribuir sem precisar de internet)
$PortatilDir = "$DistDir\PokeAFK_Portatil"
New-Item -ItemType Directory -Path $PortatilDir -Force | Out-Null
[System.IO.File]::Copy($IniciadorDest, "$PortatilDir\PokeAFK_Iniciador.exe", $true)
[System.IO.File]::Copy($LauncherExe, "$PortatilDir\pokeafk-multi-launcher.exe", $true)
[System.IO.File]::Copy($LoaderDll, "$PortatilDir\WebView2Loader.dll", $true)

$ReadmeText = @"
PokeAFK Multi-Launcher - Guia Rápido
====================================

Como rodar:
- Basta dar duplo clique no arquivo 'PokeAFK_Iniciador.exe' ou 'pokeafk-multi-launcher.exe'.
- Não requer instalação adicional.

Recursos:
- 4 Contas Simultâneas e Isoladas (cada conta salva seu próprio login).
- Atalhos de teclado:
  Ctrl+1 a Ctrl+4 : Alterna para Conta 1 a 4
  Ctrl+G          : Alterna Modo Grid 2x2 (todas as 4 contas na mesma tela)
  Ctrl+R          : Recarrega a conta ativa
- Farm Idle Anti-Throttling contínuo ativo.
- URL do Jogo: https://pokeafk.io
"@
Set-Content -Path "$PortatilDir\LEIA-ME.txt" -Value $ReadmeText -Encoding UTF8

$PortatilZip = "$DistDir\PokeAFK_Portatil.zip"
Write-Host "Criando pacote portátil offline: $PortatilZip..." -ForegroundColor Yellow
Compress-Archive -Path "$PortatilDir\*" -DestinationPath $PortatilZip -Force
Remove-Item -Recurse -Force $PortatilDir
Write-Host "[OK] Pacote portátil gerado: $PortatilZip ($([math]::Round((Get-Item $PortatilZip).Length / 1MB, 2)) MB)" -ForegroundColor Green

Write-Host "=========================================" -ForegroundColor Cyan
Write-Host "  Empacotamento concluído com sucesso!   " -ForegroundColor Green
Write-Host "=========================================" -ForegroundColor Cyan
Write-Host "Arquivos gerados em: $DistDir" -ForegroundColor White
Write-Host "1. PokeAFK_Iniciador.exe  -> Envie para os jogadores (apenas 595 KB!)" -ForegroundColor White
Write-Host "2. launcher-files.zip     -> Suba no GitHub Releases ou servidor web (2.78 MB)" -ForegroundColor White
Write-Host "3. PokeAFK_Portatil.zip   -> Pacote completo offline caso não use servidor (2.78 MB)" -ForegroundColor White
