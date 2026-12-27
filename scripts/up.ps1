# PenguinFX one-click launcher for Windows.
# Starts QQ, injects the official payload, writes QQ_PID and starts the bridge.
param(
    [switch]$Restart,
    [string]$QqBin = ""
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

if (-not (Test-Path "configs\bridge.env")) {
    Copy-Item "configs\bridge.env.example" "configs\bridge.env"
}

# Load .env into the process environment.
Get-Content "configs\bridge.env" | ForEach-Object {
    if ($_ -match '^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*)$') {
        Set-Item -Path ("env:" + $matches[1]) -Value $matches[2]
    }
}

$node = if ($env:PFX_NODE_BIN) { $env:PFX_NODE_BIN } else { "node" }
$addon = Join-Path $env:PFX_PAYLOAD_DIR "win32-x64\snowluma-win32-x64.node"
$payload = Join-Path $env:PFX_PAYLOAD_DIR "win32-x64\snowluma-win32-x64.dll"

if (-not (Test-Path $addon) -or -not (Test-Path $payload)) {
    throw "payload missing: $addon / $payload"
}

$qq = Get-Process QQ -ErrorAction SilentlyContinue | Select-Object -First 1
if ($Restart -and $qq) {
    Write-Host "[up] restarting QQ"
    $qq.CloseMainWindow() | Out-Null
    Start-Sleep -Seconds 3
    if (-not $qq.HasExited) { $qq.Kill() }
    $qq = $null
}

if (-not $qq) {
    if (-not $QqBin) {
        $candidates = @(
            "C:\Program Files\Tencent\QQNT\QQ.exe",
            "C:\Program Files (x86)\Tencent\QQNT\QQ.exe",
            "$env:LOCALAPPDATA\Programs\QQNT\QQ.exe"
        )
        $QqBin = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    }
    if (-not $QqBin) { throw "QQ.exe not found; pass -QqBin <path>" }
    Write-Host "[up] starting QQ: $QqBin"
    Start-Process $QqBin | Out-Null
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep -Milliseconds 500
        $qq = Get-Process QQ -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($qq) { break }
    }
    if (-not $qq) { throw "QQ did not start" }
}

$qqPid = $qq.Id
Write-Host "[up] QQ pid: $qqPid"

$out = & $node "scripts\node-injector\injector.mjs" inject "$qqPid" "$payload" "$addon"
Write-Host "[inject] $out"
if ($out -notmatch '"ok":true') { throw "injection failed" }

$env:QQ_PID = "$qqPid"
$env:PFX_INJECT_ON_START = "0"   # already injected here

Write-Host "[up] starting bridge on $env:BRIDGE_ADDR"
Start-Process -FilePath "dist\penguinfx-bridge.exe" -NoNewWindow
