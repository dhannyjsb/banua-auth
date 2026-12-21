# Builds the exe and its installer into release/ without local paths (or the Windows user name) inside.
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    # The last matching prefix wins.
    $env:CARGO_ENCODED_RUSTFLAGS = @(
        "--remap-path-prefix=$($env:USERPROFILE)=user"
        "--remap-path-prefix=$($PWD.Path)=app"
        "--remap-path-prefix=$cargoHome=cargo"
        '-Clink-arg=/PDBALTPATH:%_PDB%'
    ) -join [char]0x1f
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Build failed.' }

    $source = Join-Path $PWD 'target/release/banua-authenticator.exe'
    $text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($source))
    if ($text.IndexOf($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        throw 'The exe still contains the user profile path.'
    }
    $output = Join-Path $PWD 'release'
    New-Item -ItemType Directory -Force -Path $output | Out-Null
    $target = Join-Path $output 'banua-authenticator.exe'
    Copy-Item -LiteralPath $source -Destination $target -Force

    # The installer, when Inno Setup 6 is available (winget install JRSoftware.InnoSetup).
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    Get-ChildItem -LiteralPath $output -Filter '*-setup.exe*' | Remove-Item
    $iscc = @(
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe')
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($iscc) {
        & $iscc /Q "/DVersion=$version" scripts/installer.iss
        if ($LASTEXITCODE -ne 0) { throw 'Installer build failed.' }
        # Signed for the auto updater when the release key is on this PC.
        $setup = Join-Path $output "BanuaAuthenticator-$version-setup.exe"
        if (Test-Path (Join-Path $env:APPDATA 'Banua\update-signing.key')) {
            & (Join-Path $PWD 'target/release/banua-sign.exe') sign $setup $version
            if ($LASTEXITCODE -ne 0) { throw 'Signing failed.' }
        } else {
            Write-Warning 'No update signing key; the installer will not be offered as an update.'
        }
    } else {
        Write-Warning 'Inno Setup 6 not found; skipping the installer.'
    }

    Get-ChildItem -LiteralPath $output -File -Filter '*.exe' | ForEach-Object {
        "$((Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant())  $($_.Name)"
    } | Set-Content -LiteralPath (Join-Path $output 'SHA256SUMS.txt') -Encoding ascii
    Get-ChildItem -LiteralPath $output | Select-Object Name, Length
} finally {
    Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue
    Pop-Location
}
