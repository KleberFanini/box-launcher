$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$RootDir = (Resolve-Path "$PSScriptRoot\..").Path

# Fecha instâncias anteriores para evitar locks de arquivo no linker
Stop-Process -Name 'pokeafk-multi-launcher', 'PokeAFK_Iniciador' -Force -ErrorAction SilentlyContinue

# Limpa artefatos antigos do binário principal para evitar erro de permission denied no rust-lld
Remove-Item "$RootDir\src-tauri\target\release\build\pokeafk-multi-launcher*" -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item "$RootDir\src-tauri\target\release\pokeafk-multi-launcher.*" -Force -ErrorAction SilentlyContinue
(Get-Item "$RootDir\src-tauri\build.rs").LastWriteTime = Get-Date

Write-Host "Configurando ambiente de build..." -ForegroundColor Cyan
if ((Test-Path "D:\BuildTools\bin") -and (Test-Path "D:\BuildTools\xwin-cache\xwin")) {
    Write-Host "Detectado D:\BuildTools (rust-lld + xwin-cache)..." -ForegroundColor DarkCyan
    $env:RC = "D:\BuildTools\bin\rc.cmd"
    $env:PATH = "D:\BuildTools\bin;$env:USERPROFILE\.cargo\bin;$env:PATH"
    $env:LIB = "D:\BuildTools\xwin-cache\xwin\crt\lib\x86_64;D:\BuildTools\xwin-cache\xwin\sdk\lib\ucrt\x86_64;D:\BuildTools\xwin-cache\xwin\sdk\lib\um\x86_64;$env:LIB"
    $env:RUSTFLAGS = "-C linker=rust-lld -L D:\BuildTools\xwin-cache\xwin\crt\lib\x86_64 -L D:\BuildTools\xwin-cache\xwin\sdk\lib\ucrt\x86_64 -L D:\BuildTools\xwin-cache\xwin\sdk\lib\um\x86_64"
}
$CargoCmd = Get-Command cargo -ErrorAction SilentlyContinue
if ($CargoCmd) {
    $CargoExe = $CargoCmd.Source
} elseif (Test-Path "$env:USERPROFILE\.cargo\bin\cargo.exe") {
    $CargoExe = "$env:USERPROFILE\.cargo\bin\cargo.exe"
} else {
    throw "Cargo não encontrado no PATH nem em $env:USERPROFILE\.cargo\bin\cargo.exe"
}

Write-Host "Executando testes unitários..." -ForegroundColor Cyan
& $CargoExe test --manifest-path "$RootDir\src-tauri\Cargo.toml"
if ($LASTEXITCODE -ne 0) { throw "Falha nos testes do src-tauri" }
& $CargoExe test --manifest-path "$RootDir\iniciador\Cargo.toml"
if ($LASTEXITCODE -ne 0) { throw "Falha nos testes do iniciador" }

Write-Host "Compilando PokeAFK Launcher (Release)..." -ForegroundColor Yellow
& $CargoExe build --release --manifest-path "$RootDir\src-tauri\Cargo.toml"
if ($LASTEXITCODE -ne 0) { throw "Falha na compilação release do src-tauri" }

Write-Host "Compilando PokeAFK Iniciador com Ícone (Release)..." -ForegroundColor Yellow
if (Test-Path "$RootDir\src-tauri\icons\icon.ico") {
    Copy-Item "$RootDir\src-tauri\icons\icon.ico" "$RootDir\iniciador\icon.ico" -Force
}
if ((Test-Path "D:\BuildTools\bin\rc.ps1") -and (Test-Path "$RootDir\iniciador\icon.ico")) {
    $tmpRc = "$RootDir\iniciador\_tmp_icon.rc"
    Set-Content -Path $tmpRc -Value '1 ICON "iniciador\\icon.ico"' -Encoding UTF8
    Push-Location $RootDir
    try {
        & powershell.exe -ExecutionPolicy Bypass -NoProfile -File "D:\BuildTools\bin\rc.ps1" "/fo$RootDir\iniciador\icon.res" "$tmpRc"
    } finally {
        Pop-Location
    }
    Remove-Item $tmpRc -Force -ErrorAction SilentlyContinue
}
Remove-Item "$RootDir\iniciador\target\release\pokeafk-iniciador.*" -Force -ErrorAction SilentlyContinue
& $CargoExe build --release --manifest-path "$RootDir\iniciador\Cargo.toml"
if ($LASTEXITCODE -ne 0) { throw "Falha na compilação release do iniciador" }

Write-Host "Executando package-release.ps1..." -ForegroundColor Cyan
& "$RootDir\scripts\package-release.ps1"

$DistDir = "$RootDir\dist"
$LauncherExe = "$RootDir\src-tauri\target\release\pokeafk-multi-launcher.exe"
$LoaderDll = if (Test-Path "$DistDir\WebView2Loader.dll") { "$DistDir\WebView2Loader.dll" } else { "$RootDir\src-tauri\target\release\build\WebView2Loader.dll" }

# Copia também diretamente os binários finais para o diretório local do usuário caso ele use o Iniciador localmente
try {
    $LocalBin = "$env:LOCALAPPDATA\PokeAFKLauncher\bin"
    if (Test-Path $LocalBin -ErrorAction SilentlyContinue) {
        Write-Host "Sincronizando binários locais em $LocalBin..." -ForegroundColor Cyan
        Copy-Item $LauncherExe "$LocalBin\pokeafk-multi-launcher.exe" -Force -ErrorAction SilentlyContinue
        if (Test-Path $LoaderDll) {
            Copy-Item $LoaderDll "$LocalBin\WebView2Loader.dll" -Force -ErrorAction SilentlyContinue
        }
    }
} catch {}

# Garante que dist contenha também o executável direto pokeafk-multi-launcher.exe e WebView2Loader.dll
Copy-Item $LauncherExe "$DistDir\pokeafk-multi-launcher.exe" -Force
if ((Test-Path $LoaderDll) -and ((Resolve-Path $LoaderDll).Path -ne (Resolve-Path "$DistDir\WebView2Loader.dll" -ErrorAction SilentlyContinue).Path)) {
    Copy-Item $LoaderDll "$DistDir\WebView2Loader.dll" -Force
}

Write-Host "Build e empacotamento concluídos com sucesso!" -ForegroundColor Green
