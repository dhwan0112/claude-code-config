param([Parameter(Mandatory = $true)][string]$Exe, [ValidateSet("", "list", "stage", "branches", "sync", "hubs")][string]$Part = "")
$env:HAETTY_E2E_QUIET = "1"
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "own.ps1")
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
if (-not $Part) {
    $run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
    $out = Join-Path $run "git-parts"
    New-Item -ItemType Directory -Force $out | Out-Null
    $runs = New-Object System.Collections.Generic.List[object]
    try {
        foreach ($n in "list", "stage", "branches", "sync", "hubs") {
            $env:HAETTY_TEST_TMP = Join-Path $run $n
            New-Item -ItemType Directory -Force $env:HAETTY_TEST_TMP | Out-Null
            Remove-Item env:HAETTY_RUN -ErrorAction SilentlyContinue
            $a = @("-NoProfile", "-File", $PSCommandPath, "-Exe", $Exe, "-Part", $n)
            $child = Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList (Quiet-Line $a) -WindowStyle Hidden -PassThru -RedirectStandardOutput "$out\$n.txt" -RedirectStandardError "$out\$n.err"
            [void]$child.Handle
            $runs.Add([pscustomobject]@{ Name = $n; Process = $child })
        }
        $env:HAETTY_RUN = $run
        $until = (Get-Date).AddSeconds(420)
        foreach ($r in $runs) {
            $left = [int][math]::Max(1000, ($until - (Get-Date)).TotalMilliseconds)
            $done = $r.Process.WaitForExit($left)
            if (-not $done) { Stop-HeldTree $r.Process }
            Write-Host "== $($r.Name)"
            Get-Content -LiteralPath "$out\$($r.Name).txt", "$out\$($r.Name).err" -Encoding utf8 | ForEach-Object { Write-Host $_ }
            if ($done -and $r.Process.ExitCode -eq 0) { Ok "part $($r.Name)" } else { Bad "part $($r.Name)" $(if ($done) { "exit $($r.Process.ExitCode)" } else { "not done in time; stopped" }) }
        }
    } catch { Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)" } finally {
        foreach ($r in $runs) { if (-not $r.Process.HasExited) { Stop-HeldTree $r.Process } }
    }
    Total "git"
    exit (Get-HaettyFailed)
}
$W = New-HaettyRun "git" -NoDesktop
if (-not $W) { throw "git.ps1: no run folder (lib.ps1 failed)" }
$W = (Get-Item -LiteralPath $W).FullName
$R = "$W\repos"
$cmd = Join-Path $env:SystemRoot "System32\cmd.exe"
$ps = Join-Path $env:SystemRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
foreach ($d in "repos", "plain", "fakebin") { New-Item -ItemType Directory -Force "$W\$d" | Out-Null }
Get-ChildItem env: | Where-Object { $_.Name -match 'TOKEN' } | ForEach-Object { Remove-Item "env:$($_.Name)" }
$env:HAETTY_DUMP_FRAME = "$W\f.ppm"

function G([string]$Repo) { $o = & $script:GitExe -C $Repo -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false @args 2>$null; $script:GitRc = $LASTEXITCODE; $o }
function G1([string]$Repo) { "$(@(G $Repo @args)[0])" }
function Put([string]$Path, [string]$Text) { [IO.File]::WriteAllText($Path, $Text, (New-Object Text.UTF8Encoding $false)) }
function Text-Of([string]$Path) { if (Test-Path -LiteralPath $Path) { [IO.File]::ReadAllText($Path) } else { "" } }
function Log-Lines {
    try {
        $f = [IO.File]::Open("$W\gui.log", "Open", "Read", "ReadWrite, Delete")
        try { @((New-Object IO.StreamReader $f, ([Text.Encoding]::UTF8)).ReadToEnd() -split "`r?`n") } finally { $f.Dispose() }
    } catch [IO.IOException] { @() }
}
function Count([string]$What) { @(Log-Lines | Where-Object { $_.Contains($What) }).Count }
function Wait-Log([string]$What, [int]$N = 1) { for ($i = 0; $i -lt 80; $i++) { if ((Count $What) -ge $N) { return $true }; Start-Sleep -Milliseconds 250 }; $false }
function Wait-Until([scriptblock]$Is) { $end = (Get-Date).AddSeconds(30); while ((Get-Date) -lt $end) { if (& $Is) { return $true }; Start-Sleep -Milliseconds 250 }; [bool](& $Is) }
function Git-Lines([int]$Last = 3) { (@(Log-Lines | Where-Object { $_.Contains("git screen:") }) | Select-Object -Last $Last | ForEach-Object { $_ -replace '^\S+ \S+ ', '' }) -join " | " }
function Check([bool]$Is, [string]$Good, [string]$Name, [string]$Why = "") { if ($Is) { Ok $Good } else { Bad $Name $(if ($Why) { $Why } else { Git-Lines }) } }
function Send-Quiet([scriptblock]$Do) {
    try { & $Do } catch { Bad "keys" "$_"; Stop-Gui; Total "git $Part" -Stopped; exit 2 }
}
function K { $keys = $args; Send-Quiet { foreach ($c in $keys) { Quiet-Chord $script:Gui.Id $c } } }
function Frame-Hash { try { if (Test-Path -LiteralPath "$W\f.ppm") { [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([IO.File]::ReadAllBytes("$W\f.ppm"))) } else { $null } } catch { $null } }
function Wait-Draw([scriptblock]$Act) {
    $script:fh0 = $null
    if (Test-Path -LiteralPath "$W\f.ppm") { [void](Wait-Until { $null -ne ($script:fh0 = Frame-Hash) }) }
    $h0 = $script:fh0; & $Act
    [void](Wait-Until { $h1 = Frame-Hash; $null -ne $h1 -and $h1 -ne $h0 })
}
function Type-In([string]$Text) { Send-Quiet { Quiet-Type $script:Gui.Id $Text } }
function Open-Screen {
    $o = Count "git screen: opened"; $r = Count "git screen: 4 read"
    K "ctrl+shift+p"; Type-In "git repositories"; K "enter"
    (Wait-Log "git screen: opened" ($o + 1)) -and (Wait-Log "git screen: 4 read" ($r + 1))
}
function Close-Screen { $c = Count "git screen: closed"; K "esc" "esc"; Wait-Log "git screen: closed" ($c + 1) }
function Expect([string]$Line, [scriptblock]$Do, [string]$Good, [string]$Name) { $n = Count $Line; & $Do; Check (Wait-Log $Line ($n + 1)) $Good $Name }
function Select-Row([int]$I) { K "up" "up" "up" "up" "up" "up" "up" "up"; for ($j = 0; $j -lt $I; $j++) { K "down" } }
function Branch-Row([string]$Name) {
    $c = G1 "$R\alpha" branch --show-current
    $rest = [string[]]@(G "$R\alpha" for-each-ref "--format=%(refname:short)" refs/heads | Where-Object { $_ -ne $c })
    [Array]::Sort($rest, [StringComparer]::Ordinal)
    [Array]::IndexOf([string[]](@($c) + $rest), $Name)
}
function Worktrees { @(G "$R\alpha" worktree list --porcelain | Where-Object { $_ -like "worktree *" } | ForEach-Object { $_.Substring(9) -replace '/', '\' }) }
function Private([string]$Good, [string]$Pattern) {
    $hit = @(Log-Lines | Where-Object { $_.Contains("git screen:") -and ($_ -replace '^.*?git screen:', '') -match $Pattern })
    Check ($hit.Count -eq 0) $Good "log" "$($hit.Count) line(s) name one"
}
function Sessions-In([string]$Folder) { @((Status).sessions | Where-Object { "$($_.cwd)".TrimEnd('\') -ieq $Folder }) }

foreach ($n in "alpha", "beta", "gamma") { & $script:GitExe init -q -b main "$R\$n"; G "$R\$n" config core.autocrlf false }
foreach ($i in 1, 2) { Put "$R\alpha\a.txt" "a$i`n"; G "$R\alpha" add .; G "$R\alpha" commit -qm "alpha $i" }
G "$R\alpha" worktree add -q -b side "$R\alpha-wt"
& $script:GitExe clone -q --bare "$R\alpha" "$R\origin.git" 2>$null
G "$R\alpha" remote add origin "$R\origin.git"; G "$R\alpha" fetch -q origin; G "$R\alpha" branch -q -u origin/main
Put "$R\alpha\a.txt" "a2`na3`n"; G "$R\alpha" commit -qam "alpha 3"
Put "$R\alpha\a.txt" "a2`na3`ndirty`n"; Put "$R\alpha\new.txt" "new`n"
foreach ($i in 1..4) { Put "$R\beta\b.txt" "b$i`n"; G "$R\beta" add .; G "$R\beta" commit -qm "beta $i" }
G "$R\alpha" config user.name t; G "$R\alpha" config user.email t@example.invalid; G "$R\alpha" config commit.gpgsign false
& $script:GitExe clone -q "$R\origin.git" "$R\other" 2>$null; G "$R\other" config core.autocrlf false
$fetched = (Get-Item -LiteralPath "$R\alpha\.git\FETCH_HEAD").LastWriteTimeUtc
Put "$W\cfg\config" "git-repos = $R\beta, $R\gamma, $R\alpha-wt, $W\plain`ngit-github-hosts = ghe.example.invalid`n"

@'
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
public static class Fake {
    static string E(string n) { return Environment.GetEnvironmentVariable(n) ?? ""; }
    static int Out(string s) { Console.Out.Write(s + "\n"); return 0; }
    static int Err(string s, int c) { Console.Error.Write(s + "\n"); return c; }
    public static int Main(string[] a) {
        string self = Assembly.GetEntryAssembly().Location;
        string tool = Path.GetFileNameWithoutExtension(self).ToLowerInvariant();
        string root = Path.GetDirectoryName(Path.GetDirectoryName(self));
        if (tool == "opener") { File.AppendAllText(Path.Combine(root, "opened.log"), a[a.Length - 1] + "\n"); return 0; }
        int tokens = Environment.GetEnvironmentVariables().Keys.Cast<string>().Count(k => k.Contains("TOKEN"));
        File.AppendAllText(Path.Combine(root, "hub.log"), "CALL " + tool + " " + string.Join(" ", a) + " @ " + Directory.GetCurrentDirectory() + " @ " + E("GH_PROMPT_DISABLED") + " " + E("NO_COLOR") + " " + E("GIT_TERMINAL_PROMPT") + " @ " + tokens + " @ " + (E("GH_HOST") == "" ? 0 : 1) + "\n");
        string c = tool + " " + (a.Length > 1 ? a[0] + " " + a[1] : "");
        if (c == "gh pr list") return Out("[{\"number\":7,\"title\":\"Add the hub column\",\"author\":{\"login\":\"ann\"},\"headRefName\":\"feat-seven\",\"isDraft\":false,\"updatedAt\":\"2026-01-02T03:04:05Z\",\"url\":\"https://github.com/example-org/example-repo/pull/7\"},{\"number\":8,\"title\":\"Draft work\",\"author\":{\"login\":\"bob\"},\"headRefName\":\"feat-eight\",\"isDraft\":true,\"updatedAt\":\"2026-01-03T03:04:05Z\",\"url\":\"https://github.com/example-org/example-repo/pull/8\"}]");
        if (c == "gh issue list") return Err("To get started with GitHub CLI, please run:  gh auth login", 4);
        if (c == "gh pr create" || c == "glab mr create") return 0;
        if (c == "gh pr checkout" && a[2] == "7" && a[3] == "--branch" && a[4] == "hub-pr-7") {
            ProcessStartInfo p = new ProcessStartInfo("git.exe", "switch -q -c hub-pr-7"); p.UseShellExecute = false;
            using (Process g = Process.Start(p)) { if (!g.WaitForExit(60000)) { g.Kill(); return 124; } return g.ExitCode; }
        }
        if (c == "gh pr checkout" && a[2] == "8") return Err("fatal: a branch named 'x' already exists", 1);
        if (c == "glab mr list") return Out("[{\"iid\":3,\"title\":\"Glab merge request\",\"author\":{\"username\":\"cy\"},\"source_branch\":\"feat-glab\",\"draft\":false,\"updated_at\":\"2026-02-03T00:00:00Z\",\"web_url\":\"https://gitlab.com/grp/sub/proj/-/merge_requests/3\"}]");
        if (c == "glab issue list") return Out("[]");
        return 99;
    }
}
'@ | Set-Content -Path "$W\fake.cs" -Encoding utf8
& $ps -NoProfile -NonInteractive -Command "Add-Type -TypeDefinition ([IO.File]::ReadAllText('$W\fake.cs')) -ReferencedAssemblies System.Core -OutputAssembly '$W\fakebin\gh.exe' -OutputType ConsoleApplication" | Out-Null
if (-not (Test-Path "$W\fakebin\gh.exe")) { throw "git.ps1: the fake gh.exe was not built" }
Copy-Item "$W\fakebin\gh.exe" "$W\fakebin\glab.exe"; Copy-Item "$W\fakebin\gh.exe" "$W\fakebin\opener.exe"
$env:PATH = "$W\fakebin;$env:PATH"; $env:HAETTY_LINK_OPENER = "$W\fakebin\opener.exe"; $env:GH_HOST = "ghe.wrong.invalid"
$H = "$W\hub.log"
function Hub-Has([string]$Call, [string]$Repo) { @((Text-Of $H) -split "`n" | Where-Object { $_ -ieq "CALL $Call @ $Repo @ 1 1 0 @ 0 @ 0" }).Count -ge 1 }

try {
$script:Gui = Start-Quiet (@($Exe, "--cols", "130", "--rows", "30", "--restore-tabs", "false", "--start-folder", "launch") + (Cmd-Tab-Args) + (Engine-Args) + @($cmd, "/d", "/k", "rem")) "$R\alpha"
[void](Wait-Until { @(Sessions-In "$R\alpha").Count -ge 1 }); Start-Sleep 2
Check ((Count "git screen:") -eq 0) "closed: no git line before the screen opens" "closed"

if ($Part -eq "list") {
    K "ctrl+shift+p"; Type-In "git repositories"; K "enter"
    if (-not (Wait-Log "git screen: opened, 4 repositories, 1 listed folder(s) not in one")) {
        Bad "open" "$(Git-Lines) (no key reached the window, or the palette has no Git entry)"
        Stop-Gui; Total "git $Part" -Stopped; exit 2
    }
    Ok "the palette's Git: the tab's repository, its worktree and two git-repos folders; the plain folder named as not one"
    Check (Wait-Log "git screen: 4 read, 1 with changes, 0 not read") "the status of all four is read (one with changes)" "status"
    Check (Wait-Log "git screen: log of the selected repository, 3 commit(s)") "the first row's log: alpha's 3 commits" "log alpha"
    Expect "git screen: log of the selected repository, 2 commit(s)" { K "down" } "Down: the worktree under alpha, its 2 commits" "log worktree"
    Expect "git screen: log of the selected repository, 4 commit(s)" { K "down" } "Down: beta's 4 commits" "log beta"
    Expect "git screen: log of the selected repository, 0 commit(s)" { K "down" } "Down: gamma has no commit yet" "log gamma"
    $n = Count "git screen: log"; K "up" "up" "up"; Start-Sleep 1
    Check ((Count "git screen: log") -eq $n) "back up to alpha: the logs already read are not read again" "cache"
    Expect "git screen: diff, 1 file(s) of 1 changed" { K "enter" "enter" } "Enter on the newest commit: its diff, the one file it changed" "commit diff"
    K "esc" "esc"
    Expect "git screen: diff, 2 file(s) of 2 changed" { K "d" } "d: the working tree's diff (the changed file and the untracked one)" "tree diff"
    K "esc" "down"
    $n = @(Sessions-In "$R\alpha-wt").Count
    Expect "git screen: a new tab in the selected repository; the screen closed" { K "t" } "t: a new tab, the screen closed" "tab"
    Check (Wait-Until { @(Sessions-In "$R\alpha-wt").Count -gt $n }) "the new tab started in the worktree's folder (no \\?\ prefix)" "tab folder" "$(((Status).sessions | ForEach-Object { $_.cwd -replace [regex]::Escape($W), '<run>' }) -join ' | ')"
    Check (Open-Screen) "opened again: read again" "reopen"
    Expect "git screen: 4 read" { K "r" } "r: read again" "refresh"
    Expect "git screen: closed" { K "esc" } "Esc closes the screen" "close"
    $n = Count "git screen:"; Start-Sleep 3
    Check ((Count "git screen:") -eq $n) "closed: nothing more is read" "after close"
    Check ((Get-Item -LiteralPath "$R\alpha\.git\FETCH_HEAD").LastWriteTimeUtc -eq $fetched) "no fetch ran (FETCH_HEAD unchanged)" "fetch" "FETCH_HEAD changed"
    Check (-not (G "$R\alpha" diff --cached --name-only)) "nothing was staged" "changed" "$(G "$R\alpha" status --short)"

    Put "$R\other\o.txt" "o`n"; G "$R\other" add .; G "$R\other" commit -qm "other 1"; G "$R\other" push -q origin main
    $new = G1 "$R\other" rev-parse HEAD; $old = G1 "$R\alpha" rev-parse origin/main
    Check (Open-Screen) "opened for the fetch" "reopen 2"
    Expect "git screen: fetch in a new tab in the selected repository; the screen closed" { K "f" } "f: a fetch tab opened, the screen closed" "fetch tab"
    Check ((Wait-Until { (G1 "$R\alpha" rev-parse origin/main) -eq $new }) -and $new -ne $old) "the tab's git fetch brought origin's new commit into alpha" "fetched" "origin/main $(G1 "$R\alpha" rev-parse --short origin/main)"
}

if ($Part -eq "stage") {
    $l = @(1..20 | ForEach-Object { "l$_" }); Put "$R\alpha\h.txt" (($l -join "`r`n") + "`r`n"); G "$R\alpha" add h.txt; G "$R\alpha" commit -qm "h file"
    $m = @($l); $m[1] = "two"; $m[17] = "eighteen"; Put "$R\alpha\h.txt" (($m -join "`r`n") + "`r`n")
    Check (Open-Screen) "opened for the staging (h.txt has CRLF line ends)" "reopen 3"
    Expect "git screen: changes, 0 staged, 3 not staged" { K "c" } "c: the changes column of alpha, three files not staged" "changes"
    K "down"; Wait-Draw { K "enter" }
    Expect "git screen: hunk refused" { K "s" } "s on a hunk of a CRLF file: refused, as designed" "crlf hunk"
    Check (-not (G "$R\alpha" diff --cached --name-only)) "the refusal left the index as it was" "crlf index"
    K "esc"; Check (Close-Screen) "Esc, Esc, Esc: the diff, the changes and the screen closed" "close crlf"
    Put "$R\alpha\h.txt" (($l -join "`n") + "`n"); G "$R\alpha" add h.txt; G "$R\alpha" commit -qm "h file, LF"
    Put "$R\alpha\h.txt" (($m -join "`n") + "`n")
    Check (Open-Screen) "opened again, h.txt with LF line ends" "reopen 3b"
    Expect "git screen: changes, 0 staged, 3 not staged" { K "c" } "c: the changes column again" "changes lf"
    K "down"; Wait-Draw { K "enter" }; K "]"
    $n = Count "git screen: changes, 1 staged, 3 not staged"
    Expect "git screen: hunk staged" { K "s" } "]: the second hunk is the selected one, s stages it" "hunk staged"
    [void](Wait-Until { ((G "$R\alpha" diff --cached) -join "`n") -match '(?m)^\+eighteen' })
    $idx = (G "$R\alpha" diff --cached) -join "`n"; $wt = (G "$R\alpha" diff -- h.txt) -join "`n"
    Check ($idx -match '(?m)^\+eighteen' -and $idx -notmatch '(?m)^\+two') "the index holds the line-18 change of h.txt and not the line-2 one" "hunk index" $idx
    Check ($wt -match '(?m)^\+two' -and $wt -notmatch '(?m)^\+eighteen') "the working tree differs from the index in the line-2 change only" "hunk worktree" $wt
    Check (Wait-Log "git screen: changes, 1 staged, 3 not staged" ($n + 1)) "the changes were read again: one staged and three not staged" "changes 2"
    K "esc"
    K "up" "up"
    $c0 = Count "git screen: changes, 0 staged, 3 not staged"
    Expect "git screen: unstaged 1 file" { K "space" } "Space on the staged h.txt: unstaged" "unstaged"
    [void](Wait-Log "git screen: changes, 0 staged, 3 not staged" ($c0 + 1)); K "up"
    $c1 = Count "git screen: changes, 1 staged, 2 not staged"
    Expect "git screen: staged 1 file" { K "space" } "Space on the not staged a.txt: staged" "staged"
    Check (Wait-Until { (G "$R\alpha" diff --cached --name-only) -eq "a.txt" }) "only a.txt is in the index" "index a" "$(G "$R\alpha" diff --cached --name-only)"
    [void](Wait-Log "git screen: changes, 1 staged, 2 not staged" ($c1 + 1)); K "c"; Type-In "staged from the screen"
    $c2 = Count "git screen: changes, 0 staged, 2 not staged"; $l2 = Count "git screen: log of the selected repository"
    Expect "git screen: committed" { K "enter" } "c, the message, Enter: committed" "committed"
    Check (Wait-Until { (G1 "$R\alpha" log -1 "--format=%s|%an") -eq "staged from the screen|t" }) "the new commit has the typed subject and the repository's own identity" "commit" "$(G1 "$R\alpha" log -1 "--format=%s|%an")"
    [void](Wait-Log "git screen: changes, 0 staged, 2 not staged" ($c2 + 1)); [void](Wait-Log "git screen: log of the selected repository" ($l2 + 1))
    $par = G1 "$R\alpha" rev-parse HEAD~1; $hd = G1 "$R\alpha" rev-parse HEAD
    Expect "git screen: amended" { K "a" "enter" } "a, Enter on the unchanged subject: amended" "amended"
    Check ((G1 "$R\alpha" rev-parse HEAD~1) -eq $par -and (G1 "$R\alpha" rev-parse HEAD) -ne $hd) "the amend kept the parent and made a new commit" "amend"
    Check (Close-Screen) "Esc, Esc: the screen closed" "close 2"
}

if ($Part -eq "branches") {
    Check (Open-Screen) "opened for the branches" "reopen 4"
    Expect "git screen: branches, 2" { K "b" } "b: the branches column, one row per local branch" "branches"
    $nb = Count "git screen: branches, 3"
    Expect "git screen: branch created" { K "n"; Type-In "g2-b"; K "enter" } "n, a name, Enter: a branch created" "branch created"
    Check ((G1 "$R\alpha" branch --show-current) -eq "g2-b") "alpha is on g2-b" "branch current"
    [void](Wait-Log "git screen: branches, 3" ($nb + 1)); Select-Row (Branch-Row "main")
    $nb2 = Count "git screen: branches, 3"
    Expect "git screen: switched" { K "enter" } "Enter on main: switched" "switched"
    Check ((G1 "$R\alpha" branch --show-current) -eq "main") "alpha is on main again" "switched to"
    [void](Wait-Log "git screen: branches, 3" ($nb2 + 1)); Select-Row (Branch-Row "g2-b")
    Expect "git screen: branch deleted" { K "shift+d" "y" } "shift+D, y: deleted" "branch deleted"
    $b = @(G "$R\alpha" for-each-ref "--format=%(refname:short)" refs/heads) -join ","
    Check ($b -eq "main,side") "g2-b is gone, main and side kept" "branches left" $b
    $uc = G1 "$R\alpha" commit-tree (G1 "$R\alpha" rev-parse "main^{tree}") -p main -m "g2-u only"
    G "$R\alpha" update-ref refs/heads/g2-u $uc
    K "esc"
    Expect "git screen: branches, 3" { K "b" } "b again: read again with the new branch" "branches 2"
    Select-Row (Branch-Row "g2-u")
    Expect "git screen: branch refused" { K "shift+d" "y" } "shift+D, y on an unmerged branch: refused" "branch refused"
    Check ((G1 "$R\alpha" rev-parse --verify -q refs/heads/g2-u) -eq $uc) "the unmerged branch is still there" "branch kept"
    K "esc"
    Expect "git screen: worktrees, 2" { K "w" } "w: the worktrees column, main and the linked one" "worktrees"
    $nw = Count "git screen: worktrees, 3"
    Expect "git screen: worktree added" { K "n"; Type-In "g2-w"; K "enter" } "n, a name, Enter: a worktree added" "worktree added"
    Check ((Test-Path "$R\alpha-worktrees\g2-w") -and (Worktrees) -contains "$R\alpha-worktrees\g2-w") "it is in the fallback folder beside alpha" "worktree folder" "$((Worktrees) -replace [regex]::Escape($W), '<run>' -join ' | ')"
    [void](Wait-Log "git screen: worktrees, 3" ($nw + 1)); Select-Row ([Array]::IndexOf([string[]](Worktrees), "$R\alpha-worktrees\g2-w"))
    Expect "git screen: worktree removed" { K "shift+d" "y" } "shift+D, y: the worktree removed" "worktree removed"
    Check (-not (Test-Path "$R\alpha-worktrees\g2-w") -and (Worktrees) -contains "$R\alpha-wt") "its folder is gone, the other worktree kept" "worktree left"
    Check (Close-Screen) "Esc, Esc: the screen closed" "close 3"
}

if ($Part -eq "sync") {
    G "$R\alpha" commit -qam "clean tree"; G "$R\alpha" merge -q --no-edit origin/main
    Check (Open-Screen) "opened for the push" "reopen 5"
    Expect "git screen: push in a new tab; the screen closed" { K "shift+p" } "P: a push tab opened, the screen closed" "push tab"
    Check (Wait-Until { (G1 "$R\origin.git" rev-parse main) -eq (G1 "$R\alpha" rev-parse main) }) "the tab's push brought origin's main to alpha's main" "pushed"
    G "$R\other" pull -q --ff-only; Put "$R\other\o.txt" "o`no2`n"; G "$R\other" commit -qam "other 2"; G "$R\other" push -q origin main
    $new = G1 "$R\other" rev-parse HEAD
    Check (Open-Screen) "opened for the pull" "reopen 6"
    Expect "git screen: pull in a new tab; the screen closed" { K "p" } "p: a pull tab opened, the screen closed" "pull tab"
    Check (Wait-Until { (G1 "$R\alpha" rev-parse main) -eq $new }) "the tab's pull fast-forwarded alpha's main" "pulled"
    G "$R\alpha" switch -q -c g3-x; Put "$R\alpha\x.txt" "x`n"; G "$R\alpha" add x.txt; G "$R\alpha" commit -qm "g3 x"
    Check (Open-Screen) "opened on a branch without an upstream" "reopen 7"
    Expect "git screen: push asked for an upstream" { K "shift+p" } "P without an upstream: the screen asks first" "push asked"
    Check (-not (G "$R\origin.git" for-each-ref refs/heads/g3-x)) "nothing was pushed before the answer" "asked only"
    Expect "git screen: push in a new tab; the screen closed" { K "y" } "y: the push tab opened, the screen closed" "push upstream"
    Check (Wait-Until { (G1 "$R\alpha" config branch.g3-x.merge) -eq "refs/heads/g3-x" -and (G1 "$R\origin.git" rev-parse refs/heads/g3-x) -eq (G1 "$R\alpha" rev-parse g3-x) }) "origin has the branch and alpha's tracks it" "upstream set"
    G "$R\alpha" switch -q main

    Put "$R\alpha\c.txt" "base`r`n"; G "$R\alpha" add c.txt; G "$R\alpha" commit -qm "c base"
    G "$R\alpha" switch -q -c g3-c; Put "$R\alpha\c.txt" "theirs`r`n"; G "$R\alpha" commit -qam "c theirs"
    G "$R\alpha" switch -q main; Put "$R\alpha\c.txt" "ours`r`n"; G "$R\alpha" commit -qam "c ours"
    $mh = G1 "$R\alpha" rev-parse HEAD
    Check (Open-Screen) "opened for the merge (c.txt has CRLF line ends)" "reopen 8"
    Expect "git screen: branches," { K "b" } "b: the branches read" "branches 3"
    Select-Row (Branch-Row "g3-c"); $n = Count "git screen: log of the selected"
    Expect "git screen: conflicts, 1" { K "shift+m" "y" } "M, y: the merge stopped with one file in conflict" "merge conflicts"
    [void](Wait-Log "git screen: log of the selected" ($n + 1))
    Check ((G1 "$R\alpha" rev-parse -q --verify MERGE_HEAD) -and (Text-Of "$R\alpha\c.txt") -match '(?m)^<<<<<<< ') "the merge is open and the file holds markers" "merge open"
    Wait-Draw { K "enter" }
    Expect "git screen: conflict chosen" { K "t" } "Enter on the file, t: theirs chosen" "chosen"
    Check ((Text-Of "$R\alpha\c.txt") -ceq "theirs`r`n") "the working file holds theirs with its CRLF" "chosen file" ((Text-Of "$R\alpha\c.txt") -replace "`r", '\r' -replace "`n", '\n')
    $n = Count "git screen: log of the selected"
    Expect "git screen: conflict resolved" { K "a" } "a: the file marked resolved" "resolved"
    [void](Wait-Log "git screen: log of the selected" ($n + 1))
    Expect "git screen: continued" { K "shift+c" } "C: the merge continued" "continued"
    Check ((G1 "$R\alpha" rev-parse "HEAD^1") -eq $mh -and (G1 "$R\alpha" rev-parse "HEAD^2") -eq (G1 "$R\alpha" rev-parse g3-c)) "HEAD is a merge commit of the old main and the branch" "merged"
    Check (Close-Screen) "Esc, Esc: the screen closed" "close 4"
    Put "$R\alpha\r.txt" "base`n"; G "$R\alpha" add r.txt; G "$R\alpha" commit -qm "r base"
    G "$R\alpha" switch -q -c g3-ra; Put "$R\alpha\r.txt" "theirs`n"; G "$R\alpha" commit -qam "r theirs"
    G "$R\alpha" switch -q main; G "$R\alpha" switch -q -c g3-rb; Put "$R\alpha\r.txt" "ours`n"; G "$R\alpha" commit -qam "r ours"
    $rh = G1 "$R\alpha" rev-parse HEAD
    Check (Open-Screen) "opened for the rebase" "reopen 9"
    Expect "git screen: branches," { K "b" } "b: the branches read" "branches 4"
    Select-Row (Branch-Row "g3-ra")
    Expect "git screen: conflicts, 1" { K "shift+r" "y" } "R, y: the rebase stopped with one file in conflict" "rebase conflicts"
    Expect "git screen: aborted" { K "shift+a" "y" } "A, y: aborted" "aborted"
    Check (-not (Test-Path "$R\alpha\.git\rebase-merge") -and (G1 "$R\alpha" rev-parse HEAD) -eq $rh -and (Text-Of "$R\alpha\r.txt") -eq "ours`n") "no rebase in progress, the branch and its file as before" "abort state"
    Check (Close-Screen) "Esc, Esc: the screen closed" "close 5"
}

if ($Part -eq "hubs") {
    G "$R\alpha" remote add hub https://github.com/example-org/example-repo.git
    G "$R\beta" remote add ghe https://ghe.example.invalid/team/proj.git
    G "$R\beta" remote add gl git@gitlab.com:grp/sub/proj.git
    Check (-not (Test-Path $H)) "before the hubs column is opened no gh or glab ran" "hub early" (Text-Of $H)
    Put "$R\alpha\a.txt" "changed`n"
    $list = "--state open --limit 30 --json number,title,author,headRefName,isDraft,updatedAt,url"
    Check (Open-Screen) "opened for the hubs" "reopen 10"
    Expect "git screen: hub, pull requests, 2" { K "shift+h" } "H on alpha: its two pull requests" "hub pulls"
    Check (Hub-Has "gh pr list -R github.com/example-org/example-repo $list" "$R\alpha") "gh ran with the exact arguments in alpha, prompts and colour off, no token variable, no GH_HOST" "hub argv" (Text-Of $H)
    Expect "git screen: hub, needs a login" { K "i" } "i: exit 4 of the issues list is shown as a login need" "hub login"
    Expect "git screen: hub, pull requests, 2" { K "i" } "i again: the pull requests" "hub back"
    Expect "git screen: hub, opened in the browser" { K "enter" } "Enter: opened in the browser" "hub open"
    Check (Wait-Until { (Text-Of "$W\opened.log").Trim() -eq "https://github.com/example-org/example-repo/pull/7" }) "the opener got the pull request's https URL" "opened url" (Text-Of "$W\opened.log")
    Expect "git screen: hub, checkout refused" { K "shift+c" } "C on a repository with changes: refused before asking" "hub dirty"
    G "$R\alpha" checkout -- a.txt; G "$R\alpha" stash -u -q
    K "esc"
    Expect "git screen: 4 read" { K "r" } "r: the statuses read again" "hub reread"
    Expect "git screen: hub, pull requests, 2" { K "shift+h" } "H again" "hub alpha 2"
    Expect "git screen: hub, checkout asked" { K "shift+c" } "C: the checkout is asked first" "hub ask"
    K "z"; Start-Sleep 1
    Check ((Text-Of $H) -notmatch 'pr checkout') "another key cancels: no checkout ran" "hub cancel"
    Expect "git screen: hub, checked out" { K "shift+c" "y" } "C, y: checked out" "hub checkout"
    Check ((Hub-Has "gh pr checkout 7 --branch hub-pr-7 -R github.com/example-org/example-repo" "$R\alpha") -and (G1 "$R\alpha" branch --show-current) -eq "hub-pr-7") "alpha is on hub-pr-7, by the fixed arguments" "checkout argv" (Text-Of $H)
    G "$R\alpha" switch -q main
    Expect "git screen: hub, checkout refused" { K "down" "shift+c" "y" } "a failing checkout: refused, the screen stays" "hub fail"
    Check ((G1 "$R\alpha" branch --show-current) -eq "main") "the failed checkout left alpha on main" "hub fail branch"
    K "esc" "down" "down"
    Expect "git screen: hub, pull requests, 2" { K "shift+h" } "H on beta: the host named by the setting goes to gh" "hub ghe"
    Check (Hub-Has "gh pr list -R ghe.example.invalid/team/proj $list" "$R\beta") "with HOST/PATH in beta" "ghe argv" (Text-Of $H)
    Expect "git screen: hub, merge requests, 1" { K "s" } "s: the GitLab remote's merge request" "hub next"
    Check (Hub-Has "glab mr list -R gitlab.com/grp/sub/proj --per-page 30 --output json" "$R\beta") "glab ran with the exact arguments" "glab argv" (Text-Of $H)
    Expect "git screen: hub, issues, 0" { K "i" } "i: GitLab issues, none" "hub glab issues"
    K "esc" "down"
    Expect "git screen: hub, no remote" { K "shift+h" } "H on gamma: no hub remote" "hub none"
    K "esc" "up" "up" "up"
    Expect "git screen: hub, pull requests, 2" { K "shift+h" } "H on alpha" "hub alpha 3"
    Expect "git screen: pull request in a new tab; the screen closed" { K "n" } "n: a pull request tab opened, the screen closed" "hub new"
    Check (Wait-Until { @((Text-Of $H) -split "`n" | Where-Object { $_ -like "CALL gh pr create @ $R\alpha @*" }).Count -eq 1 }) "the tab ran gh pr create in alpha" "hub create" (Text-Of $H)
    Check ((Text-Of $H) -notmatch ' auth') "no auth argument was ever run" "auth argv"
}

Private "no git line of the whole run names a repository, branch, remote, host, file or folder" 'alpha|beta|gamma|\bside\b|\bother\b|g2-|g3-|origin|example|grp|ghe|hub-pr|github|gitlab|staged from|\.txt|[A-Z]:\\'
Check ((Count "panicked") -eq 0) "no panic in the log" "panic"
} catch { Bad "script error" "$($_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber): $($_.Exception.Message)" } finally { Stop-Gui }
Total "git $Part"
exit (Get-HaettyFailed)
