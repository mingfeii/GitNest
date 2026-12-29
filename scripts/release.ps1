param(
    [string]$Tag = "v0.3.0",
    [switch]$Publish,
    [string]$HttpProxy
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
function Invoke-Git {
    & git @args
    if ($LASTEXITCODE -ne 0) { throw "Git command failed (exit $LASTEXITCODE): $($args -join ' ')" }
}
try {
    if (!$Publish) {
        Write-Host "This script stages project sources, commits, creates a tag and pushes main + tag."
        Write-Host "Review git status first. To proceed: .\scripts\release.ps1 -Publish -Tag $Tag"
        return
    }
    $version = (Get-Content package.json -Raw | ConvertFrom-Json).version
    $tauri = (Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
    $cargo = [regex]::Match((Get-Content src-tauri/Cargo.toml -Raw), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
    if ($Tag -ne "v$version" -or $version -ne $tauri -or $version -ne $cargo) { throw "Tag and project versions do not match." }
    if (!(Test-Path "docs/Release-$Tag.md")) { throw "Release notes missing." }
    $branch = (Invoke-Git symbolic-ref --short HEAD).Trim()
    if ($branch -ne "main") { throw "Release must be run on main." }
    $remote = (Invoke-Git remote get-url --push origin).Trim()
    if ($remote -notin @("git@github.com:mingfeii/GitNest.git","https://github.com/mingfeii/GitNest.git","https://github.com/mingfeii/GitNest")) { throw "Unexpected origin: $remote" }
    # An explicit HTTP proxy uses the equivalent HTTPS URL without editing origin.
    $transport = "origin"
    $gitOptions = @()
    if ($HttpProxy) {
        $transport = "https://github.com/mingfeii/GitNest.git"
        $gitOptions = @("-c", "http.proxy=$HttpProxy")
    }
    # Check authentication and existing remote tag before local mutation.
    $remoteTag = Invoke-Git @gitOptions ls-remote --tags $transport "refs/tags/$Tag"
    if ($remoteTag) { throw "Remote tag already exists; refusing to overwrite." }
    $localTag = Invoke-Git tag --list $Tag
    if ($localTag) { throw "Local tag already exists; inspect it before retrying." }
    $paths = @(".gitignore",".github","GitNest-Plan.md","README.md","docs","index.html","package.json","package-lock.json","scripts","src","src-tauri","tests","tsconfig.json","vite.config.ts")
    Invoke-Git add -- @paths
    & git diff --cached --quiet --exit-code
    if ($LASTEXITCODE -eq 1) { Invoke-Git commit -m "Release ${Tag}: RTL Git workstation" }
    elseif ($LASTEXITCODE -ne 0) { throw "Unable to inspect staged changes" }
    $remaining = Invoke-Git status --porcelain
    if ($remaining) { throw "Working tree still has changes; inspect before tagging." }
    Invoke-Git tag -a $Tag -m "GitNest $Tag"
    # Atomic, non-force push: if main or tag is rejected, neither ref is updated.
    Invoke-Git @gitOptions push --atomic $transport "HEAD:refs/heads/main" "refs/tags/$Tag"
    Write-Host "Pushed main + $Tag. GitHub Actions will test, build and publish the installer."
    Write-Host "https://github.com/mingfeii/GitNest/actions"
} finally { Pop-Location }
