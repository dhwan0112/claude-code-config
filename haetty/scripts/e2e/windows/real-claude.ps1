# Dot-sourced after lib.ps1 by a script that runs a real Claude Code in a haetty window on Windows (the Linux
# real-claude.sh; stage PL's lessons L5 and L6, the group "real-runs"). It starts nothing itself.
#   Get-RealClaudePath PATH
#       PATH itself when its file name is one haetty takes for Claude Code (claude, claude.exe, npm's claude.cmd,
#       claude.bat). Anything else (the native install keeps its binaries as ...\claude\versions\X.Y.Z; haetty takes
#       that path for Claude Code too, any other folder's file not) is given the name claude.exe in
#       $env:HAETTY_RUN\real-claude-bin: a hard link, or a copy
#       where no link can be made ($script:RealClaudeLinkKind says which). Returns the path to start.
#   Confirm-RealClaudeTrust EXE SESSION [SECONDS]
#       Reads the observable tab SESSION with `EXE screen SESSION` until Claude Code's folder-trust question or its
#       prompt shows (SECONDS, default 30). The question selects "No, exit" first: it presses Down, and Enter only
#       after the screen shows the selection on "Yes, I trust this folder" (the pointer U+276F before it, as in
#       2.1.334 on Linux; ">" is taken too, in case Claude Code draws an ASCII pointer in a Windows console: not
#       seen on a real one, which no test here starts). SendKeys' {DOWN} reaches the window as the keypad's Down
#       (no extended-key flag): a haetty before stage PW4 sent nothing for it. Returns $true when it answered Yes or the
#       tab is past the question already (then it presses nothing), $false when the selection did not move (nothing
#       is confirmed) or neither showed in time; one line on the host says which.
# The keys go through lib.ps1's Keys: only into the haetty window while it is in the foreground, and never after
# input from somebody else. Needs Initialize-HaettyGuard (scripts\test-guard.ps1) for the link's folder.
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
