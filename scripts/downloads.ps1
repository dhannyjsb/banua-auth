# Writes the installer download count (all releases) into the README badge. Needs the GitHub CLI.
# Shields.io cannot sum one asset across releases, so run this when publishing a release.
$ErrorActionPreference = 'Stop'
$readme = Join-Path (Split-Path -Parent $PSScriptRoot) 'README.md'
$assets = gh api --paginate repos/dhannyjsb/banua-auth/releases --jq '.[].assets[] | [.name, .download_count] | @tsv'
if ($LASTEXITCODE -ne 0) { throw 'Could not read the releases.' }
$total = ($assets | Where-Object { $_ -like '*-setup.exe*' -and $_ -notlike '*.sig*' } |
    ForEach-Object { [int]($_ -split "`t")[1] } | Measure-Object -Sum).Sum
$text = [IO.File]::ReadAllText($readme)
$updated = [regex]::Replace($text, 'img\.shields\.io/[^)]*?label=downloads[^)]*', "img.shields.io/badge/installer%20downloads-$total-5b4bd5")
$updated = [regex]::Replace($updated, 'badge/installer%20downloads-\d+-', "badge/installer%20downloads-$total-")
[IO.File]::WriteAllText($readme, $updated, (New-Object Text.UTF8Encoding $false))
"Installer downloads: $total"
