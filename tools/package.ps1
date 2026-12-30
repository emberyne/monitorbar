# 打包发布 ZIP：release exe + packaging/ 目录下的安装脚本与文档
param([string]$Version)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $Version) {
  $cfg = Get-Content (Join-Path $root 'src-tauri\tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
  $Version = $cfg.version
}
$exe = Join-Path $root 'src-tauri\target\release\MonitorBar.exe'
if (-not (Test-Path $exe)) { $exe = Join-Path $root 'src-tauri\target\release\monitor-bar.exe' }
if (-not (Test-Path $exe)) { throw "release exe not found (run cargo tauri build first)" }
$payload = Join-Path $root 'dist\payload'
if (Test-Path $payload) {
  Get-ChildItem -LiteralPath $payload -Force -ErrorAction SilentlyContinue |
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
}
New-Item -ItemType Directory -Path $payload -Force | Out-Null
Copy-Item $exe (Join-Path $payload 'MonitorBar.exe')
Copy-Item (Join-Path $root 'packaging\*') $payload -Force
Copy-Item (Join-Path $root 'LICENSE-MIT') $payload -Force
Copy-Item (Join-Path $root 'LICENSE-APACHE') $payload -Force
$zip = Join-Path $root ("dist\MonitorBar-v{0}-Setup.zip" -f $Version)
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $payload '*') -DestinationPath $zip -Force
Write-Output ("wrote {0}" -f $zip)
