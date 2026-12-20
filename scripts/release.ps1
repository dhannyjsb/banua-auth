# Builds the exe into release/ without local paths (or the Windows user name) inside.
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
    $hash = (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  banua-authenticator.exe" | Set-Content -LiteralPath (Join-Path $output 'SHA256SUMS.txt') -Encoding ascii
    Get-ChildItem -LiteralPath $output | Select-Object Name, Length
} finally {
    Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue
    Pop-Location
}
