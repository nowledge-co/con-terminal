# Check the actual PE imports, including delay-load dependencies. A dev
# machine with Visual Studio installed can launch a broken portable build.
param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$dumpbin = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find 'VC\Tools\MSVC\*\bin\Hostx64\x64\dumpbin.exe' |
    Select-Object -First 1
if (-not $dumpbin) { throw 'Cannot audit Windows runtime dependencies without dumpbin' }
$failures = @()
foreach ($name in 'con-app.exe','con-cli.exe') {
    $exe = Join-Path $Directory $name
    $report = & $dumpbin /nologo /dependents $exe
    if ($LASTEXITCODE) { throw "Cannot inspect $exe" }
    $imports = @($report | ForEach-Object { $_.Trim() } | Where-Object { $_ -match '^[\w.-]+\.dll$' })
    if (-not $imports.Count) { throw "No PE imports found for $exe" }
    $runtime = @($imports | Where-Object { $_ -match '^(vcruntime|msvcp|msvcr|concrt|vcomp)\d+.*\.dll$' })
    if ($runtime.Count) {
        $failures += "$name requires $($runtime -join ', ')"
    } else {
        Write-Host "$name passed ($($imports.Count) imports)"
    }
}
if ($failures.Count) { throw ($failures -join '; ') }
