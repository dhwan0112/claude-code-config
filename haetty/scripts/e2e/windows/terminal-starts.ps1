param([Parameter(Mandatory)][datetime]$Since, [datetime]$Until = (Get-Date))
$ErrorActionPreference = "Stop"
$log = "Microsoft-Windows-AppModel-Runtime/Admin"
try {
    if (-not (Get-WinEvent -ListLog $log).IsEnabled) { throw "the log is off" }
    $oldest = (Get-WinEvent -LogName $log -Oldest -MaxEvents 1).TimeCreated
} catch { Write-Host "UNKNOWN $log cannot be read: $($_.Exception.Message)"; exit 2 }
$found = @(Get-WinEvent -FilterHashtable @{ LogName = $log; Id = 210; StartTime = $Since; EndTime = $Until } -ErrorAction SilentlyContinue |
    Where-Object { $_.Message -match "Microsoft\.WindowsTerminal" } | Sort-Object TimeCreated)
foreach ($e in $found) { Write-Host "START $($e.TimeCreated.ToString('yyyy-MM-dd HH:mm:ss.fff')) Windows Terminal" }
if ($found.Count) { Write-Host "FOUND $($found.Count) start(s) of Windows Terminal, the person's own among them if there were any"; exit 1 }
if ($oldest -gt $Since) { Write-Host "UNKNOWN the log begins at $($oldest.ToString('yyyy-MM-dd HH:mm:ss')), after the time asked for"; exit 2 }
Write-Host "NONE Windows Terminal did not start between $($Since.ToString('HH:mm:ss')) and $($Until.ToString('HH:mm:ss'))"
exit 0
