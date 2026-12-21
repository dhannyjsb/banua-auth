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

    # Authenticode, when BANUA_SIGN_CERT holds the SHA1 thumbprint of a code signing
    # certificate in the Windows certificate store (Certum SimplySign, a USB token, ...).
    $signArgs = $null
    if ($env:BANUA_SIGN_CERT) {
        $signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" |
            Sort-Object FullName | Select-Object -Last 1
        if (-not $signtool) { throw 'signtool.exe not found; install the Windows SDK.' }
        $signArgs = "sign /sha1 $($env:BANUA_SIGN_CERT) /fd sha256 /tr http://timestamp.digicert.com /td sha256"
        & $signtool.FullName ($signArgs -split ' ') $target
        if ($LASTEXITCODE -ne 0) { throw 'Code signing failed.' }
    } else {
        Write-Warning 'BANUA_SIGN_CERT not set; the exe and installer are not code signed.'
    }

    # The installer, when Inno Setup 6 is available (winget install JRSoftware.InnoSetup).
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    Get-ChildItem -LiteralPath $output -Filter '*-setup.exe*' | Remove-Item
    $iscc = @(
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe')
    ) | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($iscc) {
        $isccArgs = @('/Q', "/DVersion=$version")
        if ($signArgs) {
            # Inno Setup signs the installer and its uninstaller; $f is the quoted file name.
            $isccArgs += "/Ssigntool=`$q$($signtool.FullName)`$q $signArgs `$f", '/DSign'
        }
        & $iscc @isccArgs scripts/installer.iss
        if ($LASTEXITCODE -ne 0) { throw 'Installer build failed.' }
        # Signed for the auto updater after Authenticode, which changes the file when the release key is on this PC.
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
