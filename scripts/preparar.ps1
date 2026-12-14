<#
.SYNOPSIS
  Prepara el proyecto para compilar: rutas locales y, si se quiere, luces Corsair.
.DESCRIPTION
  1. Comprueba que estén Rust (versión GNU) y w64devkit.
  2. Crea .cargo/config.toml con las rutas de este equipo.
  3. Descarga el SDK de iCUE del repositorio oficial de Corsair. Se omite con -SinCorsair.
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\preparar.ps1
#>
param([switch]$SinCorsair, [string]$W64DevKit = $(if ($env:W64DEVKIT) { $env:W64DEVKIT } else { "$env:LOCALAPPDATA\Programs\w64devkit" }))
$ErrorActionPreference = 'Stop'
$raiz = Split-Path $PSScriptRoot -Parent

$cargo = Get-Command cargo -ErrorAction SilentlyContinue
if (-not $cargo -and (Test-Path "$env:USERPROFILE\.cargo\bin\cargo.exe")) { $cargo = "$env:USERPROFILE\.cargo\bin\cargo.exe" }
if (-not $cargo) { throw 'Falta Rust. Instálalo desde https://rustup.rs (ver docs/compilar.md).' }
if (-not (Test-Path "$W64DevKit\bin\dlltool.exe")) { throw "Falta w64devkit en $W64DevKit (ver docs/compilar.md)." }

$texto = [IO.File]::ReadAllText("$raiz\.cargo\config.ejemplo.toml")
$texto = $texto.Replace('{USUARIO}', $env:USERPROFILE.Replace('\', '/')).Replace('{W64DEVKIT}', $W64DevKit.Replace('\', '/'))
[IO.File]::WriteAllText("$raiz\.cargo\config.toml", $texto)
Write-Host 'Listo: .cargo\config.toml'

$dll = "$raiz\vendor\corsair\iCUESDK.x64_2019.dll"
if ($SinCorsair) { Write-Host 'Sin luces Corsair.'; return }
if (Test-Path $dll) { Write-Host 'Listo: el SDK de iCUE ya estaba.'; return }

# El uso del SDK está sujeto a la licencia de Corsair, incluida en su documentación.
$zip = Join-Path ([IO.Path]::GetTempPath()) 'iCUESDK_4.0.84.zip'
$tmp = Join-Path ([IO.Path]::GetTempPath()) "brisa-icue-$PID"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$ProgressPreference = 'SilentlyContinue'
try {
    Invoke-WebRequest -UseBasicParsing 'https://github.com/CorsairOfficial/cue-sdk/releases/download/v4.0.84/iCUESDK_4.0.84.zip' -OutFile $zip
    if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne 'EB4414CF505145F3E507DC839AD587BF7CA684D64BE3D9A834F416A136736D5D') { throw 'La descarga del SDK de iCUE no coincide con la esperada.' }
    Expand-Archive $zip $tmp
    $origen = "$tmp\iCUESDK\redist\x64\iCUESDK.x64_2019.dll"
    $firma = Get-AuthenticodeSignature $origen
    if ($firma.Status -ne 'Valid' -or $firma.SignerCertificate.Subject -notmatch 'Corsair Memory') { throw 'La firma del SDK de iCUE no es válida.' }
    New-Item -ItemType Directory -Force (Split-Path $dll) | Out-Null
    Copy-Item $origen $dll
    Write-Host 'Listo: SDK de iCUE descargado y verificado.'
} finally {
    Remove-Item $zip, $tmp -Recurse -Force -ErrorAction SilentlyContinue
}
