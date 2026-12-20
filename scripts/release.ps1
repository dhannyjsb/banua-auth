param([string]$CertificateThumbprint)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    if ((rustc -vV) -notcontains 'host: x86_64-pc-windows-msvc') {
        throw 'Use the Windows x64 MSVC toolchain.'
    }
    $arguments = @('build')
    if ($CertificateThumbprint) {
        if ($CertificateThumbprint -notmatch '^[0-9A-Fa-f]{40}$') { throw 'Invalid certificate thumbprint.' }
        $config = @{ bundle = @{ windows = @{
            certificateThumbprint = $CertificateThumbprint
            digestAlgorithm = 'sha256'
        } } }
        $path = Join-Path $PWD 'src-tauri/target/windows-signing.json'
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $path) | Out-Null
        $config | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $path -Encoding ascii
        $arguments += @('--config', $path)
    }
    # Keep local paths (and the Windows user name) out of the binaries. The last matching prefix wins.
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    $env:CARGO_ENCODED_RUSTFLAGS = @(
        "--remap-path-prefix=$($env:USERPROFILE)=user"
        "--remap-path-prefix=$($PWD.Path)=app"
        "--remap-path-prefix=$cargoHome=cargo"
        '-Clink-arg=/PDBALTPATH:%_PDB%'
    ) -join [char]0x1f
    & .\node_modules\.bin\tauri.cmd @arguments -- --locked
    if ($LASTEXITCODE -ne 0) { throw 'Tauri build failed.' }

    $base = Join-Path $PWD 'src-tauri/target/release'
    $output = Join-Path $PWD 'release/windows-x64'
    New-Item -ItemType Directory -Force -Path $output | Out-Null
    $version = (Get-Content -Raw src-tauri/tauri.conf.json | ConvertFrom-Json).version
    $files = @(
        'banua-authenticator.exe'
        "bundle/msi/Banua Authenticator_${version}_x64_en-US.msi"
        "bundle/nsis/Banua Authenticator_${version}_x64-setup.exe"
    )
    $hashes = foreach ($file in $files) {
        $source = Join-Path $base $file
        $name = Split-Path -Leaf $source
        if ($CertificateThumbprint -and (Get-AuthenticodeSignature -LiteralPath $source).Status -ne 'Valid') {
            throw "Signing validation failed for $name"
        }
        if ($name -like '*.exe' -and $name -notlike '*setup*') {
            $text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($source))
            if ($text.IndexOf($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
                throw "$name still contains the user profile path."
            }
        }
        Copy-Item -LiteralPath $source -Destination $output -Force
        $hash = Get-FileHash -LiteralPath (Join-Path $output $name) -Algorithm SHA256
        "$($hash.Hash.ToLowerInvariant())  $name"
    }
    $hashes | Set-Content -LiteralPath (Join-Path $output 'SHA256SUMS.txt') -Encoding ascii
    Get-ChildItem -LiteralPath $output | Select-Object Name, Length
} finally {
    Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue
    Pop-Location
}
