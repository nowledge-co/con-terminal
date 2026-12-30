# Run just the shipping resolver, verifier and pair installer in disposable storage.
$ErrorActionPreference = 'Stop'
$installer = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '../install.ps1')
$tokens = $errors = $null
$null = [Management.Automation.Language.Parser]::ParseInput($installer, [ref]$tokens, [ref]$errors)
if ($errors) { throw ($errors | Out-String) }
$start = $installer.IndexOf('# --- Resolve')
$end = $installer.IndexOf('# --- Download and install')
$resolve = [scriptblock]::Create($installer.Substring($start, $end-$start))
function Fail($msg) { throw $msg }
function Pass($msg) {}
function Invoke-RestMethod($Uri, $Headers, [switch]$UseBasicParsing) {
    if ($Uri -cne "https://api.github.com/repos/nowledge-co/con-terminal/releases/$expectedEndpoint") {
        throw "Unexpected URI $Uri"
    }
    return @{ tag_name = 'v0.1.0-beta.254' }
}
function Reject([scriptblock]$action, $pattern) {
    try { & $action } catch {
        if ($_.Exception.Message -notmatch $pattern) { throw }
        return
    }
    throw "Did not reject $pattern"
}
$Repo = 'nowledge-co/con-terminal'
$arch = 'x86_64'
$oldPin = $env:CON_INSTALL_VERSION
$root = Join-Path ([IO.Path]::GetTempPath()) ("con fixture " + [guid]::NewGuid())
$src = Join-Path $root 'src'
$dest = Join-Path $root 'installed'
try {
    $env:CON_INSTALL_VERSION = $null
    $expectedEndpoint = 'latest'
    . $resolve
    if ($zipName -cne 'con-0.1.0-beta.254-windows-x86_64.zip') { throw 'Wrong package' }
    $env:CON_INSTALL_VERSION = 'v0.1.0-beta.254'
    $expectedEndpoint = 'tags/v0.1.0-beta.254'
    . $resolve
    $env:CON_INSTALL_VERSION = '1.0.0'
    $expectedEndpoint = 'tags/v1.0.0'
    Reject { . $resolve } 'unexpected release'
    $env:CON_INSTALL_VERSION = 'v1.0.0-rc.1'
    Reject { . $resolve } 'invalid CON_INSTALL_VERSION'
    $env:CON_INSTALL_VERSION = 'v'
    Reject { . $resolve } 'invalid CON_INSTALL_VERSION'
    # Exercise the same launch function used by the piped installer.
    function Start-Process($FilePath, [switch]$PassThru, $ErrorAction) {
        if (-not $PassThru -or $FilePath -ne 'fixture.exe') { throw 'wrong launch' }
        $fake = [pscustomobject]@{ ExitCode = $exitStatus }
        $fake | Add-Member ScriptMethod WaitForExit {
            param($ms)
            if ($ms -ne 3000) { throw 'unexpected startup timeout' }
            return $null -ne $this.ExitCode
        }
        $fake | Add-Member ScriptMethod Dispose {}
        return $fake
    }
    $exitStatus = -1073741515
    Reject { Start-ConInstalledApp 'fixture.exe' } '0xC0000135.*VCRUNTIME140.*vc_redist.x64.exe'
    $exitStatus = 42
    Reject { Start-ConInstalledApp 'fixture.exe' } '0x0000002A'
    $exitStatus = 0
    Start-ConInstalledApp 'fixture.exe'
    $exitStatus = $null
    Start-ConInstalledApp 'fixture.exe'
    $null = [IO.Directory]::CreateDirectory($src)
    $zip = Join-Path $root $zipName
    $sums = Join-Path $root 'sums'
    [IO.File]::WriteAllText($zip, 'fixture')
    $line = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash + "  $zipName"
    foreach ($bad in @('', "$line.bak", "$line`r`n$line", "abc  $zipName", (('0'*64) + "  $zipName"))) {
        [IO.File]::WriteAllText($sums, $bad)
        Reject { Confirm-Archive $zip $sums $zipName } 'checksum'
    }
    [IO.File]::WriteAllText($sums, "$line`r`n")
    Confirm-Archive $zip $sums $zipName
    $app = Join-Path $src 'con-app.exe'
    $cli = Join-Path $src 'con-cli.exe'
    [IO.File]::WriteAllText($app, 'old app')
    [IO.File]::WriteAllText($cli, 'old cli')
    Install-ConPair $src $dest
    $custom = Join-Path $dest 'keep'
    [IO.File]::WriteAllText($custom, 'user file')
    [IO.File]::WriteAllText($app, 'new app')
    [IO.File]::WriteAllText($cli, 'new cli')
    $lock = [IO.File]::Open((Join-Path $dest '.con-update.lock'),'Open','ReadWrite','None')
    try { Reject { Install-ConPair $src $dest } 'Close con' } finally { $lock.Dispose() }
    if ($env:OS -eq 'Windows_NT') {
        $busy = [IO.File]::Open((Join-Path $dest 'con-cli.exe'),'Open','Read','Read')
        try { Reject { Install-ConPair $src $dest } 'Replace' } finally { $busy.Dispose() }
    }
    foreach ($name in @('app','cli')) {
        if ([IO.File]::ReadAllText((Join-Path $dest "con-$name.exe")) -ne "old $name") { throw 'lost original' }
    }
    Install-ConPair $src $dest
    [IO.File]::WriteAllText($cli, '')
    Reject { Install-ConPair $src $dest } 'invalid con-cli'
    foreach ($name in @('app','cli')) {
        if ([IO.File]::ReadAllText((Join-Path $dest "con-$name.exe")) -ne "new $name") { throw 'wrong replacement' }
    }
    if ([IO.File]::ReadAllText($custom) -ne 'user file') { throw 'lost unrelated file' }
    Write-Output "PASS $($PSVersionTable.PSVersion) $($env:OS) installer checks"
} finally {
    $env:CON_INSTALL_VERSION = $oldPin
    if (Test-Path -LiteralPath $root) { Remove-Item -LiteralPath $root -Recurse -Force }
}
