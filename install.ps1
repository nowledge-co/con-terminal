# con - Windows terminal emulator installer
# Usage:  irm https://con-releases.nowledge.co/install.ps1 | iex

#Requires -Version 5.1
$ErrorActionPreference = 'Stop'

$Repo        = 'nowledge-co/con-terminal'
# Install under Programs\con-terminal, not Programs\con. CON is a
# reserved DOS device name: New-Item reports success on such a path,
# but the Win32 namespace redirects CON to the console device so
# Test-Path and Expand-Archive can never see the directory. Using
# con-terminal as the folder segment sidesteps the entire trap.
$InstallRoot = Join-Path $env:LOCALAPPDATA 'Programs\con-terminal'

# --- Terminal setup ---------------------------------------------------------
# UTF-8 output is required for the block-drawing glyphs in the banner
# (U+2580/2584/2588). Modern Windows Terminal defaults to UTF-8, but
# conhost under powershell.exe often still falls back to a legacy
# codepage and renders "?" in place of the banner glyphs.
#
# VT processing (ENABLE_VIRTUAL_TERMINAL_PROCESSING) is the other half:
# Win10 1809+ conhost supports it, but the flag isn't always set when
# PowerShell is launched non-interactively (e.g. via `irm | iex` piped
# from an elevated prompt). Force it on so our ANSI colors render.
#
# NOTE: this file is intentionally ASCII-only. GitHub Pages serves .ps1
# without a charset header, so `irm | iex` on PS 5.1 decodes the body
# as the system ANSI codepage (CP1252) - a UTF-8 BOM or any multi-byte
# character would parse as garbage (`i>>?#` instead of `#`, etc.). All
# runtime Unicode goes through `[char]0xXXXX` casts, which are unambiguous.

try { [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new() } catch {}
try { $OutputEncoding             = [System.Text.UTF8Encoding]::new() } catch {}

if (-not ('Native.ConsoleMode' -as [type])) {
    try {
        Add-Type -Namespace Native -Name ConsoleMode -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("kernel32.dll", SetLastError=true)]
public static extern System.IntPtr GetStdHandle(int nStdHandle);
[System.Runtime.InteropServices.DllImport("kernel32.dll", SetLastError=true)]
public static extern bool GetConsoleMode(System.IntPtr hConsoleHandle, out uint lpMode);
[System.Runtime.InteropServices.DllImport("kernel32.dll", SetLastError=true)]
public static extern bool SetConsoleMode(System.IntPtr hConsoleHandle, uint dwMode);
'@ -ErrorAction SilentlyContinue
    } catch {}
}
try {
    $hOut = [Native.ConsoleMode]::GetStdHandle(-11)
    $mode = 0
    if ([Native.ConsoleMode]::GetConsoleMode($hOut, [ref]$mode)) {
        [Native.ConsoleMode]::SetConsoleMode($hOut, $mode -bor 0x0004) | Out-Null
    }
} catch {}

# --- Colors -----------------------------------------------------------------
# Palette mirrors install.sh on macOS: success green, dim gray, error
# red, and an 8-stop truecolor gradient blue -> purple -> pink for the
# banner. Truecolor is preferred over 256-color fallback because every
# terminal that can render the half-block glyphs also handles it.

$ESC   = [char]27
$RESET = "$ESC[0m"
$BOLD  = "$ESC[1m"
$OK    = "$ESC[38;2;0;210;160m"
$DIM   = "$ESC[38;2;140;150;175m"
$ERR   = "$ESC[38;2;230;57;70m"

# Gradient stops: #4ea8ff -> #a855f7 -> #ec4899, interpolated linearly.
$G0 = "$ESC[38;2;78;168;255m"
$G1 = "$ESC[38;2;104;144;253m"
$G2 = "$ESC[38;2;129;121;250m"
$G3 = "$ESC[38;2;155;97;248m"
$G4 = "$ESC[38;2;178;83;234m"
$G5 = "$ESC[38;2;197;79;207m"
$G6 = "$ESC[38;2;217;76;180m"
$G7 = "$ESC[38;2;236;72;153m"

# `u{XXXX}` escape syntax is PS 6+ only - stock Windows 11 ships PS 5.1
# where those show up as literal text. Cast via [char] instead.
$CHK   = [char]0x2713  # U+2713 CHECK MARK
$CROSS = [char]0x2717  # U+2717 BALLOT X
$MID   = [char]0x00B7  # U+00B7 MIDDLE DOT

function Pass($msg) { Write-Host "   $OK$CHK$RESET  $msg" }
function Fail($msg) { Write-Host "   $ERR$CROSS$RESET  $msg" -ForegroundColor Red; exit 1 }

# --- Banner -----------------------------------------------------------------
# Exact output from: npx oh-my-logo "con" --palette-colors
# "#4ea8ff,#a855f7,#ec4899" --filled --block-font tiny --color
# Re-rendered through 8 truecolor stops for a smooth gradient.

$FULL = [char]0x2588  # U+2588 FULL BLOCK
$UP   = [char]0x2580  # U+2580 UPPER HALF BLOCK
$DN   = [char]0x2584  # U+2584 LOWER HALF BLOCK
$HL   = [char]0x2501  # U+2501 BOX DRAWINGS HEAVY HORIZONTAL

Write-Host ''
Write-Host "   $G0$FULL$UP$G1$UP$G2 $FULL$UP$G3$FULL$G4 $FULL$G5$DN$G6 $G7$FULL$RESET"
Write-Host "   $G0$FULL$DN$G1$DN$G2 $FULL$DN$G3$FULL$G4 $FULL$G5 $G6$UP$G7$FULL$RESET"
Write-Host ''

# --- Preflight --------------------------------------------------------------

if ($env:OS -ne 'Windows_NT') { Fail 'con requires Windows' }

$arch = switch ($env:PROCESSOR_ARCHITECTURE) {
    'AMD64' { 'x86_64' }
    'ARM64' { Fail 'Windows on ARM64 is not yet supported (tracker: #34)' }
    default { Fail "unsupported architecture: $env:PROCESSOR_ARCHITECTURE" }
}

# --- Resolve ----------------------------------------------------------------

$pin = $env:CON_INSTALL_VERSION -creplace '^v', ''
$versionPattern = '\A[0-9]+\.[0-9]+\.[0-9]+(?:-(?:beta|dev)\.[0-9]+)?\z'
if ($env:CON_INSTALL_VERSION -and $pin -cnotmatch $versionPattern) {
    Fail 'invalid CON_INSTALL_VERSION'
}
$endpoint = if ($pin) { "tags/v$pin" } else { 'latest' }
try {
    $release = Invoke-RestMethod `
        -Uri "https://api.github.com/repos/$Repo/releases/$endpoint" `
        -Headers @{ 'User-Agent' = 'con-installer' } `
        -UseBasicParsing
} catch {
    Fail 'could not reach GitHub'
}
$tag = $release.tag_name
$version = $tag -creplace '^v', ''
if ($version -cnotmatch $versionPattern -or $tag -cne "v$version" -or ($pin -and $version -cne $pin)) {
    Fail 'unexpected release tag'
}
$channel = switch -Regex ($version) {
    '-beta\.' { 'Beta' }
    '-dev\.'  { 'Dev' }
    default   { '' }
}
$zipName = "con-$version-windows-$arch.zip"
$baseUrl = "https://github.com/$Repo/releases/download/$tag"

if ($channel) {
    Pass "$BOLD`con $channel$RESET  $DIM$version $MID $arch$RESET"
} else {
    Pass "$BOLD`con$RESET  $DIM$version $MID $arch$RESET"
}

function Confirm-Archive($zipPath, $sumsPath, $zipName) {
    $lines = @(Get-Content -LiteralPath $sumsPath | Where-Object {
        ($_ -split '\s+')[1] -ceq $zipName
    })
    if ($lines.Count -ne 1 -or $lines[0] -cnotmatch '^([a-fA-F0-9]{64})\s+\S+$') {
        throw "Missing or invalid checksum for $zipName"
    }
    $expected = $Matches[1]
    if ((Get-FileHash -Algorithm SHA256 -LiteralPath $zipPath).Hash -ne $expected) {
        throw "Checksum mismatch for $zipName"
    }
}

function Install-ConPair($source, $destination) {
    $files = @('con-app.exe', 'con-cli.exe')
    foreach ($name in $files) {
        $item = Get-Item -LiteralPath (Join-Path $source $name)
        if ($item.PSIsContainer -or !$item.Length -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Missing or invalid $name"
        }
    }
    [IO.Directory]::CreateDirectory($destination) | Out-Null
    if ((Get-Item -LiteralPath $destination).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Installation is managed elsewhere'
    }
    $lockPath = Join-Path $destination '.con-update.lock'
    try {
        $lock = [IO.File]::Open($lockPath, 'OpenOrCreate', 'ReadWrite', 'None')
    } catch {
        throw 'Close con before reinstalling. No binaries were replaced.'
    }
    $stage = Join-Path $destination '.con-install'
    $installed = @()
    try {
        if (Test-Path -LiteralPath $stage) { throw "Check for an unfinished installation at $stage" }
        New-Item -ItemType Directory -Path $stage | Out-Null
        $keep = $false
        try {
            foreach ($name in $files) {
                $target = Join-Path $destination $name
                if (Test-Path -LiteralPath $target) {
                    $old = Get-Item -LiteralPath $target
                    if ($old.PSIsContainer -or ($old.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                        throw "Existing $name is managed elsewhere"
                    }
                }
                [IO.File]::Copy((Join-Path $source $name), (Join-Path $stage $name))
            }
            foreach ($name in $files) {
                $target = Join-Path $destination $name
                $new = Join-Path $stage $name
                if ([IO.File]::Exists($target)) {
                    [IO.File]::Replace($new, $target, "$new.old")
                } else {
                    [IO.File]::Move($new, $target)
                }
                $installed += $name
            }
        } catch {
            $failure = $_
            try {
                [array]::Reverse($installed)
                foreach ($name in $installed) {
                    $target = Join-Path $destination $name
                    $backup = Join-Path $stage "$name.old"
                    if ([IO.File]::Exists($backup)) {
                        [IO.File]::Replace($backup, $target, "$backup.failed")
                    } else {
                        [IO.File]::Delete($target)
                    }
                }
            } catch {
                $keep = $true
                throw "Could not restore the previous binaries. Recovery files retained at $stage"
            }
            throw $failure
        } finally {
            if (!$keep) { Remove-Item -LiteralPath $stage -Recurse -Force }
        }
    } finally {
        $lock.Dispose()
    }
}

function Start-ConInstalledApp($path) {
    # Process creation can succeed before Windows resolves imported DLLs.
    $process = Start-Process -FilePath $path -PassThru -ErrorAction Stop
    try {
        if (-not $process.WaitForExit(3000)) {
            Pass 'con is starting'
            return
        }
        $code = $process.ExitCode
        if ($code -eq 0) { return } # Normal quit or handoff.
        $status = '0x{0:X8}' -f $code
        if ($status -eq '0xC0000135') {
            throw "Windows could not load a required DLL ($status). For VCRUNTIME140.dll, install Microsoft Visual C++ x64 from https://aka.ms/vc14/vc_redist.x64.exe and reopen con."
        }
        throw "con exited during startup ($status)."
    } finally {
        $process.Dispose()
    }
}

# --- Download and install ---------------------------------------------------
$tmp = New-Item -ItemType Directory -Path (Join-Path $env:TEMP "con-install-$([IO.Path]::GetRandomFileName())")
$client = New-Object System.Net.WebClient
try {
    $zipPath = Join-Path $tmp.FullName $zipName
    $sumsPath = Join-Path $tmp.FullName 'SHA256SUMS-windows.txt'
    $client.DownloadFile("$baseUrl/$zipName", $zipPath)
    $client.DownloadFile("$baseUrl/SHA256SUMS-windows.txt", $sumsPath)
    Confirm-Archive $zipPath $sumsPath $zipName
    Pass "verified  $DIM`sha256$RESET"
    $source = Join-Path $tmp.FullName 'extracted'
    Expand-Archive -LiteralPath $zipPath -DestinationPath $source
    Install-ConPair $source $InstallRoot
} catch {
    Fail "Installation stopped. $($_.Exception.Message)"
} finally {
    $client.Dispose()
    Remove-Item -LiteralPath $tmp.FullName -Recurse -Force -ErrorAction SilentlyContinue
}
$exePath = Join-Path $InstallRoot 'con-app.exe'
$cliPath = Join-Path $InstallRoot 'con-cli.exe'
Pass "installed  $DIM$InstallRoot$RESET"
if (Test-Path $cliPath) {
    Pass "installed  $DIM$cliPath$RESET"
}

# --- PATH (HKCU) ------------------------------------------------------------
# Persist in the user Environment registry hive so new shells pick it
# up. Current session gets the updated PATH too via `[Environment]::...`.

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if (-not $userPath) { $userPath = '' }
$pathSegments = $userPath -split ';' | Where-Object { $_ -and ($_ -ne $InstallRoot) }
if ($pathSegments -notcontains $InstallRoot) {
    $newPath = (@($pathSegments) + $InstallRoot) -join ';'
    [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
    $env:Path = "$env:Path;$InstallRoot"
    Pass "added to PATH  $DIM(new shells)$RESET"
}

# --- Start Menu shortcut ----------------------------------------------------

$startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
# con.lnk would trip the reserved-name rule the same way. The Start
# Menu shows the filename without the .lnk suffix, so "Con Terminal"
# is what the user sees.
$lnk       = Join-Path $startMenu 'Con Terminal.lnk'
try {
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($lnk)
    $shortcut.TargetPath = $exePath
    $shortcut.WorkingDirectory = $InstallRoot
    $shortcut.IconLocation = "$exePath,0"
    $shortcut.Save()
} catch {
    # Start Menu entry is nice-to-have, not critical - silent on failure.
}

# --- Launch -----------------------------------------------------------------

Write-Host ''
Write-Host "   $G0$HL$HL$G1$HL$HL$G2$HL$HL$G3$HL$HL$G4$HL$HL$G5$HL$HL$G6$HL$HL$G7$HL$HL$RESET"
Write-Host ''

try {
    Start-ConInstalledApp $exePath
} catch {
    throw "Installed con in $InstallRoot but could not start it. $($_.Exception.Message)"
}

Write-Host ''
