param([switch]$DirectLocalTransport, [string]$FixtureBase)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $rust = Get-Command rustc -ErrorAction SilentlyContinue
    if ($rust) { $rustPath = $rust.Source }
    else { $rustPath = Join-Path $HOME ".cargo\bin\rustc.exe" }
    if (!(Test-Path $rustPath)) { throw "Rust compiler not found. Install Rust stable (MSVC)." }
    $testExe = Join-Path $env:TEMP ("gitnest-core-" + [Guid]::NewGuid().ToString("N") + ".exe")
    $previous = $env:GITNEST_FIXTURE_EXT
    $previousBase = $env:GITNEST_FIXTURE_BASE
    try {
        if ($FixtureBase) { $env:GITNEST_FIXTURE_BASE = (Resolve-Path -LiteralPath $FixtureBase).Path }
        if ($DirectLocalTransport) { $env:GITNEST_FIXTURE_EXT = "1" } else { Remove-Item Env:GITNEST_FIXTURE_EXT -ErrorAction SilentlyContinue }
        & $rustPath --edition 2021 --test tests/git_core.rs -o $testExe
        if ($LASTEXITCODE -ne 0) { throw "Compilation failed." }
        & $testExe --nocapture
        if ($LASTEXITCODE -ne 0) { throw "Core tests failed." }
    } finally {
        if ($null -eq $previousBase) { Remove-Item Env:GITNEST_FIXTURE_BASE -ErrorAction SilentlyContinue } else { $env:GITNEST_FIXTURE_BASE = $previousBase }
        if ($null -eq $previous) { Remove-Item Env:GITNEST_FIXTURE_EXT -ErrorAction SilentlyContinue } else { $env:GITNEST_FIXTURE_EXT = $previous }
        if (Test-Path $testExe) { Remove-Item -LiteralPath $testExe }
    }
    & node --experimental-strip-types --test tests/status.test.ts
    if ($LASTEXITCODE -ne 0) { throw "Frontend classification tests failed." }
} finally { Pop-Location }
