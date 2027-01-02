#Requires -Version 7.3
param([string]$ReleaseTag, [switch]$CheckOnly)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if ($CheckOnly -and $ReleaseTag) { throw 'A release tag requires packaging' }
$previousDebug = $env:CARGO_PROFILE_DEV_DEBUG
Push-Location "$PSScriptRoot/.."
try {
    $env:CARGO_PROFILE_DEV_DEBUG ??= '0'
    cargo fmt --all -- --check
    cargo clippy --locked --workspace --all-targets -- -D warnings
    cargo test --locked --workspace
    if ($CheckOnly) { return }

    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    $version = ($metadata.packages | Where-Object name -eq 'chesnov-desktop').version
    if ($ReleaseTag -and $ReleaseTag -cne "v$version") {
        throw "Expected tag v$version, got $ReleaseTag"
    }
    $target = 'x86_64-pc-windows-msvc'
    cargo build --locked --release --target $target --bin chesnov-desktop
    $exe = Join-Path $metadata.target_directory "$target/release/chesnov-desktop.exe"
    $commit = git rev-parse --short=12 HEAD
    $name = "chesnov-desktop-$version-windows-x64-$commit.zip"
    $out = New-Item -ItemType Directory -Force -Path 'dist'
    $zip = Join-Path $out.FullName $name
    Compress-Archive -LiteralPath $exe -DestinationPath $zip -Force

    $temp = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid()))
    try {
        Expand-Archive -LiteralPath $zip -DestinationPath $temp.FullName
        $unpacked = Join-Path $temp.FullName 'chesnov-desktop.exe'
        if ((Get-FileHash $unpacked).Hash -ne (Get-FileHash $exe).Hash) {
            throw 'Packaged executable differs from the build'
        }
        # A Windows GUI executable may outlive a direct PowerShell invocation.
        $report = Join-Path $temp.FullName 'version.txt'
        $check = Start-Process -FilePath $unpacked -ArgumentList '--version' -Wait -PassThru -WindowStyle Hidden -RedirectStandardOutput $report
        if ($check.ExitCode -ne 0 -or (Get-Content -LiteralPath $report -Raw).Trim() -cne "chesnov-desktop $version") {
            throw 'Unexpected version from packaged executable'
        }
    } finally {
        Remove-Item -LiteralPath $temp.FullName -Recurse -Force
    }
    $hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $name" | Set-Content -LiteralPath "$zip.sha256" -Encoding ascii
    Write-Host "Verified $zip ($hash)"
} finally {
    $env:CARGO_PROFILE_DEV_DEBUG = $previousDebug
    Pop-Location
}
