param(
    [Parameter(Mandatory)] [string] $PatchedBinary,
    [string] $StockBinary = (Get-Command herdr.exe -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1).Source
)

$ErrorActionPreference = 'Stop'
if (-not $StockBinary) {
    throw 'herdr.exe was not found on PATH. Install stock Herdr 0.9.5 first, or pass -StockBinary.'
}
$PatchedBinary = (Resolve-Path -LiteralPath $PatchedBinary).Path
$StockBinary = (Resolve-Path -LiteralPath $StockBinary).Path
if ($PatchedBinary -eq $StockBinary) {
    throw 'The patched binary must be built separately from the stock install.'
}
$runtime = Join-Path (Split-Path -Parent $StockBinary) 'conpty'
if (-not (Test-Path -LiteralPath $runtime -PathType Container)) {
    throw 'The stock Herdr 0.9.5 ConPTY runtime was not found.'
}

$bin = Join-Path $env:LOCALAPPDATA 'herdrc\bin'
$build = (Get-FileHash -LiteralPath $PatchedBinary -Algorithm SHA256).Hash.ToLowerInvariant()
$install = Join-Path $bin $build
$launcher = Join-Path $HOME '.local\bin\herdrc.cmd'
$config = Join-Path $env:APPDATA 'herdrc\config.toml'
$stockConfig = Join-Path $env:APPDATA 'herdr\config.toml'
New-Item -ItemType Directory -Force $install, (Split-Path -Parent $config), (Split-Path -Parent $launcher) | Out-Null
$installedBinary = Join-Path $install 'herdr.exe'
if (-not (Test-Path -LiteralPath $installedBinary -PathType Leaf)) {
    Copy-Item -LiteralPath $runtime -Destination $install -Recurse -Force
    Copy-Item -LiteralPath $PatchedBinary -Destination $installedBinary
}

if (-not (Test-Path -LiteralPath $config)) {
    if (Test-Path -LiteralPath $stockConfig) {
        $text = [IO.File]::ReadAllText($stockConfig)
    } else {
        $text = "onboarding = false`r`n"
    }
    if ($text -notmatch '(?m)^\s*\[update\]\s*$') {
        $text += "`r`n[update]`r`nversion_check = false`r`n"
    }
    [IO.File]::WriteAllText($config, $text)
}

[IO.File]::WriteAllText((Join-Path $bin 'current.txt'), "$build`r`n")
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'herdrc.cmd') -Destination $launcher
Write-Output "Installed $launcher"
if (($env:PATH -split ';').TrimEnd('\') -notcontains (Split-Path -Parent $launcher)) {
    Write-Warning "$(Split-Path -Parent $launcher) is not on PATH. Add it to run herdrc by name."
}
