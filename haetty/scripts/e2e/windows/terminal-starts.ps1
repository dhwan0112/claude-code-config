param([Parameter(Mandatory)][datetime]$Since, [datetime]$Until = (Get-Date))
$ErrorActionPreference = "Stop"
$log = "Microsoft-Windows-AppModel-Runtime/Admin"
try {
    if (-not (Get-WinEvent -ListLog $log).IsEnabled) { throw "the log is off" }
} catch { Write-Host "UNKNOWN $log cannot be read: $($_.Exception.Message)"; exit 2 }
try { $all = @(Get-WinEvent -FilterHashtable @{ LogName = $log; Id = 210, 211; StartTime = $Since; EndTime = $Until }) } catch {
    if ("$($_.FullyQualifiedErrorId)" -notlike "NoMatchingEventsFound,*") { Write-Host "UNKNOWN $log cannot be read: $($_.Exception.Message)"; exit 2 }
    $all = @()
}
$found = @($all | Where-Object { $_.Message -match "Microsoft\.WindowsTerminal" } | Sort-Object TimeCreated)
foreach ($e in $found) { Write-Host "$($e.TimeCreated.ToString('yyyy-MM-dd HH:mm:ss.fff')) Windows Terminal: $(if ($e.Id -eq 210) { 'container made' } else { 'process added' })" }
if ($found.Count) { Write-Host "FOUND $(@($found | Where-Object Id -eq 211).Count) process(es) of Windows Terminal started, the person's own among them if there were any"; exit 1 }
try { $oldest = (Get-WinEvent -LogName $log -Oldest -MaxEvents 1).TimeCreated } catch { Write-Host "UNKNOWN $log cannot be read: $($_.Exception.Message)"; exit 2 }
if ($oldest -gt $Since) { Write-Host "UNKNOWN the log begins at $($oldest.ToString('yyyy-MM-dd HH:mm:ss')), after the time asked for"; exit 2 }
Write-Host "NONE Windows Terminal did not start between $($Since.ToString('HH:mm:ss')) and $($Until.ToString('HH:mm:ss'))"
exit 0
