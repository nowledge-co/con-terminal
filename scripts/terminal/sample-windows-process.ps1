# Run in a separate PowerShell before starting the visible-frame fixture.
param(
    [Parameter(Mandatory)][int]$ProcessId,
    [Parameter(Mandatory)][string]$OutputPath,
    [ValidateRange(1, 600)][int]$Seconds = 60
)
$ErrorActionPreference = 'Stop'
$process = Get-Process -Id $ProcessId
$timer = [Diagnostics.Stopwatch]::StartNew()
$file = [IO.File]::Open($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputPath),
    [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::Read)
try {
    $writer = [IO.StreamWriter]::new($file)
    $writer.WriteLine('pid,qpc,cpu_seconds,working_set_bytes')
    while ($timer.Elapsed.TotalSeconds -lt $Seconds) {
        $process.Refresh()
        if ($process.HasExited) { break }
        $ticks = [Diagnostics.Stopwatch]::GetTimestamp()
        $cpu = $process.TotalProcessorTime.TotalSeconds.ToString([Globalization.CultureInfo]::InvariantCulture)
        $writer.WriteLine("$ProcessId,$ticks,$cpu,$($process.WorkingSet64)")
        $writer.Flush()
        Start-Sleep -Milliseconds 250
    }
} finally {
    if ($writer) { $writer.Dispose() }
    $file.Dispose()
    $process.Dispose()
}
