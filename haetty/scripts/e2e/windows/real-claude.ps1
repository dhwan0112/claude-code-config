function Get-RealClaudePath([string]$Path) {
    if ((Split-Path -Leaf $Path) -in "claude", "claude.exe", "claude.cmd", "claude.bat") { return $Path }
    $dir = Join-Path $env:HAETTY_RUN "real-claude-bin"; Assert-HaettyPath $dir
    New-Item -ItemType Directory -Force $dir | Out-Null
    $link = Join-Path $dir "claude.exe"
    if (Test-Path -LiteralPath $link) { Remove-Item -LiteralPath $link -ErrorAction Stop }
    try {
        New-Item -ItemType HardLink -Path $link -Target $Path -ErrorAction Stop | Out-Null
        $script:RealClaudeLinkKind = "hard link"
    } catch {
        Copy-Item -LiteralPath $Path -Destination $link -ErrorAction Stop
        $script:RealClaudeLinkKind = "copy"
    }
    $link
}

function Get-RealClaudeScreen([string]$Exe, [string]$Session) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe; [void]$psi.ArgumentList.Add("screen"); [void]$psi.ArgumentList.Add($Session)
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [Text.Encoding]::UTF8; $psi.StandardErrorEncoding = [Text.Encoding]::UTF8
    $psi.Environment["HAETTY_LOG"] = "warn"
    $p = [System.Diagnostics.Process]::Start($psi)
    $out = $p.StandardOutput.ReadToEndAsync(); $err = $p.StandardError.ReadToEndAsync()
    if (-not $p.WaitForExit(10000)) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue; return "" }
    if ($out.Wait(5000) -and $err.Wait(5000)) { "$($out.Result)" } else { "" }
}

function Confirm-RealClaudeTrust([string]$Exe, [string]$Session, [int]$Seconds = 30) {
    $yes = "Yes, I trust this folder"
    $onYes = "[❯>] $([regex]::Escape($yes))"
    $end = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $end) {
        $text = Get-RealClaudeScreen $Exe $Session
        if ($text.Contains($yes)) {
            $null = Keys "{DOWN}" 500
            if ((Get-RealClaudeScreen $Exe $Session) -cmatch $onYes) {
                $null = Keys "{ENTER}"
                Write-Host "real-claude: folder-trust question answered: Down, then Enter on Yes"
                return $true
            }
            Write-Host "real-claude: the selection did not move to Yes; nothing confirmed"
            return $false
        }
        if ($text.Contains("for shortcuts") -or $text.Contains("esc to interrupt")) { return $true }
        Start-Sleep -Milliseconds 500
    }
    Write-Host "real-claude: neither the trust question nor Claude Code's prompt within $Seconds s (haetty screen reads only an observable tab: observe-new-tabs = true)"
    $false
}
