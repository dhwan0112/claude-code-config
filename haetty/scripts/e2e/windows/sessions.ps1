# Windows: the session browser end to end (the Linux sessions.sh; stage P4, record docs/history/2026-12-02-p4.md).
# Fake Claude Code transcripts are written by this script (no Python: fake-transcripts.py's shapes in PowerShell) into
# a folder shaped like %USERPROFILE%\.claude inside the run directory: -Count conversations over five projects (one
# with broken lines, one whose last line is still being written, one without any name, one named with /rename, one with
# an Edit result, some with subagents), one of -BigMB megabytes (default 20; the test folder has a size limit,
# HAETTY_TEST_TMP_MAX_MB), and what Windows adds: one project folder whose transcripts spell its path four ways (drive
# letter in either case, \ or /, a separator at the end), a path whose parts start with the letters of JSON escapes
# (\t \n \r \b \f \u), a Hangul folder with a space, a transcript without any folder in it.
#
# First, without a window (-NoWindow runs this half alone: no window, no keys, no daemon, so it needs no idle desktop):
# `haetty sessions --json` cold and from the saved index (read by a strict JSON parser; every `project` and
# `transcript` compared with the path as it was written), counts, names, tokens, times, subagents, the saved index,
# the marks file, the text list with the home folder as ~, the Claude folder found through USERPROFILE alone and
# through CLAUDE_CONFIG_DIR in another spelling, nothing written under the Claude folder, no daemon started. The
# Linux budgets (200 ms from the saved index, +10 MB) are reported: a slower Windows run prints INFO, not FAIL.
# Then a window with a cmd tab: the overlay from Ctrl+Shift+O and the palette; Enter continues a closed conversation in
# a new tab (`--resume ID` to the configured claude, the fake of kit.ps1) and then goes to that tab instead of a second
# one; f forks (`--resume ID --fork-session`); d shows the last Edit; r names, p pins, h hides (haetty's state folder
# only); no name or prompt in the log. Not ported: `integration off` (fgproc.rs reads /proc; README, Windows), mode
# 600 of the index file, the frame PNGs. Writes only in its run directory; the real profile and the real
# %USERPROFILE%\.claude are never read, listed or written, and the installed claude is never started.
#   $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"; pwsh -File sessions.ps1 -Exe C:\...\haetty.exe [-NoWindow] [-Count 500] [-BigMB 20]
# Without -NoWindow the haetty window must stay in the foreground. Exit code: the number of failed checks; 77 the
# desktop was in use (SKIP); 2 stopped.
param([Parameter(Mandatory = $true)][string]$Exe, [switch]$NoWindow, [int]$Count = 500, [int]$BigMB = 20)
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
if ($Count -lt 10 -or $Count -gt 60000) { throw "sessions.ps1: -Count must be 10 to 60000" }
$Exe = (Resolve-Path -LiteralPath $Exe).ProviderPath
$Utf8 = New-Object Text.UTF8Encoding $false
$Total = $Count + 8
if (-not ('HaettyMem' -as [type])) {
    Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class HaettyMem {
  [StructLayout(LayoutKind.Sequential)] struct Counters {
    public uint cb; public uint PageFaultCount; public UIntPtr PeakWorkingSetSize; public UIntPtr WorkingSetSize;
    public UIntPtr QuotaPeakPagedPoolUsage; public UIntPtr QuotaPagedPoolUsage; public UIntPtr QuotaPeakNonPagedPoolUsage;
    public UIntPtr QuotaNonPagedPoolUsage; public UIntPtr PagefileUsage; public UIntPtr PeakPagefileUsage;
  }
  [DllImport("psapi.dll", SetLastError = true)] static extern bool GetProcessMemoryInfo(IntPtr process, out Counters c, uint cb);
  public static long PeakKB(IntPtr process) {
    Counters c; uint size = (uint)Marshal.SizeOf(typeof(Counters));
    return GetProcessMemoryInfo(process, out c, size) ? (long)(c.PeakWorkingSetSize.ToUInt64() / 1024) : -1;
  }
}
'@
}

function New-WindowlessRun([string]$Name) {
    $run = Initialize-HaettyGuard -Name HAETTY_TEST_TMP
    Set-HaettyClaudeGuard
    $made = Join-Path $run $Name; Assert-HaettyPath $made
    foreach ($d in $made, "$made\state", "$made\cfg") { New-Item -ItemType Directory -Force $d | Out-Null }
    foreach ($v in "HAETTY_SESSION_ID", "HAETTY_LOG_FILE", "HAETTY_DUMP_FRAME") { Remove-Item "env:$v" -ErrorAction SilentlyContinue }
    $env:HAETTY_INSTANCE = "dev"; $env:HAETTY_SOCKET = "\\.\pipe\haetty-e2e-$Name-$PID"
    $env:HAETTY_STATE_DIR = "$made\state"; $env:HAETTY_CONFIG_DIR = "$made\cfg"
    $made
}
# A profile in the run folder: %USERPROFILE%, its AppData and its .claude.
function Set-SessionsProfile {
    $script:UserHome = "$W\home"; $script:ClaudeDir = "$W\home\.claude"; $script:Projects = "$W\home\.claude\projects"
    foreach ($d in $script:UserHome, "$W\home\AppData\Local", "$W\home\AppData\Roaming", $script:Projects, "$W\p") { Assert-HaettyPath $d; New-Item -ItemType Directory -Force $d | Out-Null }
    $env:USERPROFILE = $script:UserHome; $env:HOME = $script:UserHome
    $env:LOCALAPPDATA = "$W\home\AppData\Local"; $env:APPDATA = "$W\home\AppData\Roaming"
    $env:CLAUDE_CONFIG_DIR = $script:ClaudeDir
}

function Cid([int]$I) { "{0:x4}cafe-5e55-4000-8000-0123456789ab" -f $I }
function Id-Start([string]$Id) { $Id.Substring(0, 8) }
function Project-Key([string]$Folder) { $Folder -replace '[^A-Za-z0-9]', '-' }
function Other-Drive([string]$Path) { $(if ([char]::IsUpper($Path[0])) { $Path.Substring(0, 1).ToLowerInvariant() } else { $Path.Substring(0, 1).ToUpperInvariant() }) + $Path.Substring(1) }
function JS([string]$Text) { '"' + $Text.Replace('\', '\\').Replace('"', '\"') + '"' }
function Stamp([int]$I, [int]$K) { "2026-11-{0:d2}T{1:d2}:{2:d2}:{3:d2}" -f (1 + $I % 28), ([int][Math]::Floor($I / 28) % 24), ([int][Math]::Floor($K / 60) % 60), ($K % 60) }
function Rec([string]$Kind, [int]$I, [int]$K, [string]$CwdJson, [string]$More) {
    '{"type":"' + $Kind + '","timestamp":"' + (Stamp $I $K) + '.000Z","sessionId":"' + (Cid $I) + '","cwd":' + $CwdJson + ',"gitBranch":"main","isSidechain":false,' + $More + '}'
}
function Title-Line([string]$Kind, [string]$Field, [string]$Text, [int]$I) { '{"type":"' + $Kind + '","' + $Field + '":' + (JS $Text) + ',"sessionId":"' + (Cid $I) + '"}' }
function Conversation-Lines([int]$I, [string]$Cwd, [bool]$Title = $true, [bool]$Prompt = $true, [int]$Responses = 6) {
    $cj = JS $Cwd
    $lines = New-Object System.Collections.Generic.List[string]
    $lines.Add('{"type":"mode","mode":"normal","sessionId":"' + (Cid $I) + '"}')
    if ($Prompt) { $lines.Add((Rec "user" $I 0 $cj ('"message":{"role":"user","content":"task ' + $I + ': make the parser faster"}'))) }
    $model = if ($I % 3) { "claude-sonnet-5-5" } else { "claude-opus-5-5" }
    for ($k = 0; $k -lt $Responses; $k++) {
        $lines.Add((Rec "assistant" $I ($k + 1) $cj ('"message":{"id":"msg_' + $I + '_' + $k + '","model":"' + $model + '","usage":{"input_tokens":10,"output_tokens":100,"cache_creation_input_tokens":0,"cache_read_input_tokens":890}}')))
    }
    if ($Title) { $lines.Add((Title-Line "ai-title" "aiTitle" "Conversation $I" $I)) }
    , $lines
}
# One transcript in the project folder Claude Code names after $KeyFolder; $Cwd is what its records say ("": nothing;
# its project is then $FolderCwd, what the other transcripts of that folder say, or without any the folder's name).
function Write-Transcript([int]$I, [string]$KeyFolder, [string]$Cwd, $Lines, [string]$Tail = "", [string]$FolderCwd = "") {
    $dir = Join-Path $script:Projects (Project-Key $KeyFolder)
    if (-not (Test-Path -LiteralPath $dir)) { Assert-HaettyPath $dir; New-Item -ItemType Directory -Force $dir | Out-Null }
    $file = Join-Path $dir "$(Cid $I).jsonl"
    [IO.File]::WriteAllText($file, (($Lines -join "`n") + "`n" + $Tail), $Utf8)
    $project = if ($Cwd) { $Cwd } elseif ($FolderCwd) { $FolderCwd } else { Project-Key $KeyFolder }
    $script:Want[(Cid $I)] = @{ project = $project; transcript = $file }
    $script:PerFolder[$project] = 1 + [int]$script:PerFolder[$project]
    $file
}
function New-Transcripts {
    $script:Want = @{}
    $script:Folders = @("alpha", "beta", "gamma", "delta", "epsilon" | ForEach-Object { "$W\p\$_" })
    $script:Spell = "$script:UserHome\spell"
    $script:Tricky = "$W\p\tab\new\ret\back\form\u0041"
    $script:Hangul = "$W\p\한글 폴더"
    foreach ($d in $script:Folders + @("$W\p\big", $script:Spell, $script:Tricky, $script:Hangul)) { Assert-HaettyPath $d; New-Item -ItemType Directory -Force $d | Out-Null }
    $script:PerFolder = New-Object System.Collections.Hashtable ([StringComparer]::Ordinal)
    for ($i = 0; $i -lt $Count; $i++) {
        $cwd = $script:Folders[$i % 5]
        $lines = Conversation-Lines $i $cwd
        $tail = ""
        if ($i -eq 1) { $lines.Insert(2, '{broken'); $lines.Insert(4, '{"type":"user", "message":') }
        if ($i -eq 2) { $tail = '{"type":"custom-title","customTitle":"unfinis' }
        if ($i -eq 3) { $lines = Conversation-Lines $i $cwd -Title $false -Prompt $false }
        if ($i -eq 4) { $lines.Add((Title-Line "custom-title" "customTitle" "Renamed by /rename" $i)) }
        if ($i -eq 6) {
            $edit = '"toolUseResult":{"filePath":' + (JS "$cwd\a.py") + ',"originalFile":"a = 1\nb = 2\n","oldString":"a = 1","newString":"a = 3","replaceAll":false},"message":{"content":[{"type":"tool_result","content":"ok"}]}'
            $lines.Add((Rec "user" $i 50 (JS $cwd) $edit))
        }
        $file = Write-Transcript $i $cwd $cwd $lines $tail
        if ($i % 50 -eq 5) {
            $sub = Join-Path ($file -replace '\.jsonl$', '') "subagents"; New-Item -ItemType Directory -Force $sub | Out-Null
            foreach ($a in 0, 1) { [IO.File]::WriteAllText("$sub\agent-a$a.jsonl", "{}`n", $Utf8); [IO.File]::WriteAllText("$sub\agent-a$a.meta.json", '{"agentType":"Explore"}', $Utf8) }
        }
    }
    $bigCwd = "$W\p\big"; $bigJson = JS $bigCwd
    $bigFile = Write-Transcript $Count $bigCwd $bigCwd (Conversation-Lines $Count $bigCwd -Responses 0)
    $pad = "x" * 8000; $size = 0; $pairs = 0
    $out = New-Object IO.StreamWriter($bigFile, $true, $Utf8); $out.NewLine = "`n"
    try {
        while ($size -lt $BigMB * 1MB) {
            $pairs++
            $one = Rec "assistant" $Count ($pairs % 3600) $bigJson ('"message":{"id":"big_' + $pairs + '","model":"claude-opus-5-5","usage":{"input_tokens":1,"output_tokens":1}}')
            $two = Rec "user" $Count ($pairs % 3600) $bigJson ('"toolUseResult":{},"message":{"content":[{"type":"tool_result","content":"' + $pad + '"}]}')
            $out.WriteLine($one); $out.WriteLine($two); $size += $one.Length + $two.Length + 2
        }
    } finally { $out.Dispose() }
    $script:BigTokens = 2 * $pairs
    $script:SpellAs = @($script:Spell, (Other-Drive $script:Spell), $script:Spell.Replace('\', '/'), ((Other-Drive $script:Spell).Replace('\', '/') + '/'))
    for ($s = 0; $s -lt 4; $s++) { [void](Write-Transcript ($Count + 1 + $s) $script:Spell $script:SpellAs[$s] (Conversation-Lines ($Count + 1 + $s) $script:SpellAs[$s])) }
    $lines = Conversation-Lines ($Count + 5) $script:Tricky
    $lines.Add((Title-Line "custom-title" "customTitle" 'Say "C:\new\table"' ($Count + 5)))
    [void](Write-Transcript ($Count + 5) $script:Tricky $script:Tricky $lines)
    $lines = Conversation-Lines ($Count + 6) $script:Hangul
    $lines.Add((Title-Line "custom-title" "customTitle" "한글 제목" ($Count + 6)))
    [void](Write-Transcript ($Count + 6) $script:Hangul $script:Hangul $lines)
    $bare = New-Object System.Collections.Generic.List[string]
    $bare.Add('{"type":"mode","mode":"normal","sessionId":"' + (Cid ($Count + 7)) + '"}'); $bare.Add((Title-Line "ai-title" "aiTitle" "No folder in it" ($Count + 7)))
    [void](Write-Transcript ($Count + 7) ($script:Folders[0]) "" $bare -FolderCwd ($script:Folders[0]))
    $mb = [Math]::Round((Get-HaettyTreeBytes $script:Projects) / 1MB, 1)
    Write-Host "INFO transcripts: $Total files, $mb MB under <run>\home\.claude\projects (the big one $BigMB MB, $pairs record pairs)"
}

function JV($El, [string]$Name) {
    if ($null -eq $El) { return $null }
    $v = New-Object System.Text.Json.JsonElement
    if (-not $El.TryGetProperty($Name, [ref]$v)) { return $null }
    switch ("$($v.ValueKind)") {
        "String" { return $v.GetString() }
        "Number" { return $v.GetInt64() }
        "True" { return $true }
        "False" { return $false }
    }
    $null
}
# `haetty sessions --json` once: exit code, the time of the whole call, the peak working set, the document read by
# System.Text.Json (strict: a wrong escape is an error), its conversations in order and by id.
function Read-List([hashtable]$Env = @{}) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $call = Start-Cli @("sessions", "--json") $Env
    $res = Finish-Cli $call 600000
    $watch.Stop()
    $peak = -1; try { $peak = [HaettyMem]::PeakKB($call.Handle) } catch {}
    $got = [pscustomobject]@{ rc = $res.rc; err = $res.err; raw = $res.out; wall = [int]$watch.ElapsedMilliseconds; peak = $peak; root = $null; order = @(); by = @{}; why = "" }
    try {
        $doc = [System.Text.Json.JsonDocument]::Parse($res.out)
        $list = New-Object System.Collections.Generic.List[object]
        foreach ($el in $doc.RootElement.GetProperty("conversations").EnumerateArray()) { $got.by[$el.GetProperty("id").GetString()] = $el; $list.Add($el) }
        $got.order = $list; $got.root = $doc.RootElement
    } catch { $got.why = $_.Exception.Message }
    $got
}
function Check($Cond, [string]$What, [string]$Why = "") { if ($Cond) { Ok $What } else { Bad $What $Why } }
function Claude-Tree {
    $all = @(Get-ChildItem -LiteralPath $script:ClaudeDir -Recurse -Force)
    $files = @($all | Where-Object { -not $_.PSIsContainer })
    "{0} folders, {1} files, {2} bytes, newest write {3}" -f ($all.Count - $files.Count), $files.Count, ($files | Measure-Object Length -Sum).Sum, ($files | Measure-Object LastWriteTimeUtc -Maximum).Maximum.Ticks
}
function Middle([long[]]$Numbers) { (@($Numbers | Sort-Object))[[int][Math]::Floor($Numbers.Count / 2)] }

function Test-SessionsCli {
    $tree0 = Claude-Tree
    Write-Host "INFO $((Run-Cli @('--version')).out)"
    $cold = Read-List
    if ($null -eq $cold.root) {
        Bad "haetty sessions --json" "exit $($cold.rc); not read as JSON: $($cold.why); stderr: $($cold.err); it starts: $($cold.raw.Substring(0, [Math]::Min(200, $cold.raw.Length)))"
        return
    }
    Ok "haetty sessions --json: exit $($cold.rc), valid JSON for a strict parser ($($cold.raw.Length) characters)"
    $listed = $cold.order.Count; $files = JV $cold.root "files"; $read = JV $cold.root "files_read"
    Check ($listed -eq $Total -and $files -eq $Total -and $read -eq $Total) "$Total conversations listed, every transcript read (cold: read_ms $(JV $cold.root 'read_ms'), the whole call $($cold.wall) ms, $(JV $cold.root 'bytes_read') bytes, peak working set $($cold.peak) KB)" "listed $listed, files $files, read $read; stderr: $($cold.err)"
    Check ((JV $cold.root "projects") -ceq $script:Projects) "`"projects`" is the Windows path as it is (backslashes, the drive letter)" "$(JV $cold.root 'projects') instead of $script:Projects"
    $wrong = @()
    foreach ($id in $script:Want.Keys) {
        $el = $cold.by[$id]
        if ($null -eq $el) { $wrong += "$id is not listed"; continue }
        foreach ($k in "project", "transcript") { if ((JV $el $k) -cne $script:Want[$id][$k]) { $wrong += "$id ${k}: '$(JV $el $k)' instead of '$($script:Want[$id][$k])'" } }
    }
    Check (-not $wrong.Count) "every `"project`" and `"transcript`" is the path as it was written ($($script:Want.Count) conversations compared)" "$($wrong.Count) differ: $(($wrong | Select-Object -First 3) -join ' | ')"
    $per = New-Object System.Collections.Hashtable ([StringComparer]::Ordinal)
    foreach ($el in $cold.order) { $pr = JV $el "project"; $per[$pr] = 1 + [int]$per[$pr] }
    $off = @($script:Folders | Where-Object { $per[$_] -ne $script:PerFolder[$_] } | ForEach-Object { "$(Split-Path -Leaf $_): $($per[$_]) of $($script:PerFolder[$_])" })
    Check (-not $off.Count) "the five projects hold their conversations ($(($script:Folders | ForEach-Object { $per[$_] }) -join ', '))" ($off -join '; ')
    $c = @(0..7 | ForEach-Object { $cold.by[(Cid $_)] })
    Check ((JV $c[1] "bad_lines") -eq 2) "broken lines counted, the rest read" "bad_lines $(JV $c[1] 'bad_lines')"
    Check ((JV $c[2] "name") -ceq "Conversation 2") "a line still being written is left for later" "name '$(JV $c[2] 'name')'"
    Check ((JV $c[3] "name") -ceq "(no name)") "a conversation without a title or a prompt: (no name)" "name '$(JV $c[3] 'name')'"
    Check ((JV $c[4] "name") -ceq "Renamed by /rename" -and (JV $c[4] "custom_title") -ceq "Renamed by /rename" -and (JV $c[4] "ai_title") -ceq "Conversation 4") "/rename's title wins over the generated one" "name '$(JV $c[4] 'name')', custom_title '$(JV $c[4] 'custom_title')', ai_title '$(JV $c[4] 'ai_title')'"
    Check ((JV $c[5] "agents") -eq 2 -and (JV $c[0] "agents") -eq 0) "subagents counted" "agents $(JV $c[5] 'agents') and $(JV $c[0] 'agents')"
    $first = "$(Stamp 0 0)Z"; $last = "$(Stamp 0 6)Z"
    $ok0 = (JV $c[0] "tokens") -eq 6000 -and (JV $c[0] "model") -ceq "claude-opus-5-5" -and (JV $c[1] "model") -ceq "claude-sonnet-5-5" -and (JV $c[0] "branch") -ceq "main" -and (JV $c[0] "first") -ceq $first -and (JV $c[0] "last") -ceq $last
    Check $ok0 "tokens, model, branch, first and last time of a conversation (6000, opus, main, $first to $last)" "tokens $(JV $c[0] 'tokens'), model $(JV $c[0] 'model') / $(JV $c[1] 'model'), branch $(JV $c[0] 'branch'), $(JV $c[0] 'first') to $(JV $c[0] 'last')"
    $notClosed = @($cold.order | Where-Object { (JV $_ "state") -cne "closed" -or $null -ne (JV $_ "session") }).Count
    Check ($notClosed -eq 0) "without a daemon every conversation is closed, in no session" "$notClosed are not"
    $big = $cold.by[(Cid $Count)]
    Check ((JV $big "tokens") -eq $script:BigTokens) "the big transcript read to its end ($script:BigTokens tokens)" "tokens $(JV $big 'tokens') of $script:BigTokens"
    $tricky = $cold.by[(Cid ($Count + 5))]
    Check ((JV $tricky "project") -ceq $script:Tricky -and (JV $tricky "name") -ceq 'Say "C:\new\table"') "a path whose parts begin like JSON escapes (\tab\new\ret\back\form\u0041) and a name with quotes and backslashes arrive whole" "project '$(JV $tricky 'project')', name '$(JV $tricky 'name')'"
    $hangul = $cold.by[(Cid ($Count + 6))]
    Check ((JV $hangul "project") -ceq $script:Hangul -and (JV $hangul "name") -ceq "한글 제목") "a Hangul folder with a space and a Hangul name arrive whole (UTF-8)" "project '$(JV $hangul 'project')', name '$(JV $hangul 'name')'"
    $spelled = @(1..4 | ForEach-Object { $cold.by[(Cid ($Count + $_))] })
    $folders = @($spelled | ForEach-Object { JV $_ "transcript" } | Where-Object { $_ } | ForEach-Object { Split-Path $_ } | Sort-Object -Unique)
    $asWritten = @(0..3 | Where-Object { (JV $spelled[$_] "project") -ceq $script:SpellAs[$_] }).Count
    Check ($asWritten -eq 4 -and $folders.Count -eq 1) "one project folder, its path spelled four ways (drive letter in either case, \ or /, a separator at the end): four conversations, each `"project`" as its transcript says, all in <projects>\$(Project-Key $script:Spell)" "$asWritten of 4 as written, $($folders.Count) folders: $(($spelled | ForEach-Object { JV $_ 'project' }) -join ' | ')"
    Write-Host "INFO the browser's one group for these four spellings is a unit test (sessionview: one_group_for_a_windows_folder_in_any_spelling); `"project`" stays the path as written"
    $bare = $cold.by[(Cid ($Count + 7))]
    Check ((JV $bare "name") -ceq "No folder in it" -and (JV $bare "project") -ceq $script:Folders[0] -and (Split-Path -Leaf (Split-Path (JV $bare "transcript"))) -ceq (Project-Key "$W\p\alpha")) "a transcript without a folder in it is listed, in the project its folder's other transcripts name (...\p\alpha)" "name '$(JV $bare 'name')', project '$(JV $bare 'project')'"
    $before = [long]::MaxValue; $unsorted = 0
    foreach ($el in $cold.order) { $ms = JV $el "last_ms"; if ($ms -gt $before) { $unsorted++ }; $before = $ms }
    Check ($unsorted -eq 0) "listed newest first" "$unsorted out of order"
    $idxFile = "$env:HAETTY_STATE_DIR\conversations.idx"
    $idxText = if (Test-Path -LiteralPath $idxFile) { [IO.File]::ReadAllText($idxFile, [Text.Encoding]::UTF8) } else { "" }
    $idxLines = @($idxText -split "`n" | Where-Object { $_ }).Count
    Check ($idxLines -eq $Total + 1 -and -not $idxText.Contains("xxxxxxxx") -and -not $idxText.Contains("a = 3")) "the saved index: one line per conversation, no tool output in it" "$idxLines lines for $Total conversations; tool output in it: $($idxText.Contains('xxxxxxxx') -or $idxText.Contains('a = 3'))"
    Write-Host "SKIP the index file's mode 600 (sessions.sh): Windows has no file mode; the file takes the state folder's access list"

    $warm = @((Read-List), (Read-List), (Read-List))
    $same = @($warm | Where-Object { $null -ne $_.root -and $_.order.Count -eq $Total -and (JV $_.root "files_read") -eq 0 }).Count
    $renamed = JV $warm[0].by[(Cid 4)] "name"
    Check ($same -eq 3 -and $renamed -ceq "Renamed by /rename") "from the saved index: the same $Total conversations, no transcript read again (three calls)" "$same of 3 calls; files_read $(($warm | ForEach-Object { JV $_.root 'files_read' }) -join ', '); name '$renamed'"
    $readMs = @($warm | ForEach-Object { [long](JV $_.root "read_ms") }); $walls = @($warm | ForEach-Object { [long]$_.wall })
    $numbers = "read_ms $($readMs -join ', ') (the whole call: $($walls -join ', ') ms)"
    if ((Middle $readMs) -lt 200) { Ok "from the saved index: $numbers; budget 200 ms" }
    else { Write-Host "INFO from the saved index: ${numbers}: over the Linux budget of 200 ms; reported, not counted as a failure on Windows" }
    $noneDir = "$W\none\.claude"; Assert-HaettyPath $noneDir; New-Item -ItemType Directory -Force "$noneDir\projects" | Out-Null
    $none = Read-List @{ CLAUDE_CONFIG_DIR = $noneDir; HAETTY_STATE_DIR = "$W\state-none" }
    $peakWarm = Middle @($warm | ForEach-Object { [long]$_.peak })
    if ($none.peak -le 0 -or $peakWarm -le 0 -or $null -eq $none.root) { Write-Host "INFO index memory: not measured (GetProcessMemoryInfo gave nothing, or the call without transcripts failed: $($none.why))" }
    else {
        $delta = [Math]::Round(($peakWarm - $none.peak) / 1024, 1)
        $memory = "peak working set $($none.peak) KB without transcripts, $peakWarm KB with $Total indexed: +$delta MB"
        if ($delta -le 10) { Ok "index memory: $memory (budget +10 MB)" } else { Write-Host "INFO index memory: ${memory}: over the Linux budget of +10 MB (max RSS there); reported, not counted as a failure on Windows" }
    }

    $viaProfile = Read-List @{ CLAUDE_CONFIG_DIR = $null; HOME = $null }
    Check ($viaProfile.order.Count -eq $Total -and (JV $viaProfile.root "projects") -ceq $script:Projects -and (JV $viaProfile.root "files_read") -eq 0) "without CLAUDE_CONFIG_DIR and HOME: %USERPROFILE%\.claude\projects, the same saved index" "listed $($viaProfile.order.Count), projects '$(JV $viaProfile.root 'projects')', read again $(JV $viaProfile.root 'files_read'); $($viaProfile.why)"
    $otherHome = "$W\home2"; Assert-HaettyPath $otherHome; New-Item -ItemType Directory -Force $otherHome | Out-Null
    $viaHome = Read-List @{ CLAUDE_CONFIG_DIR = $null; HOME = $otherHome; HAETTY_STATE_DIR = "$W\state-home2" }
    Check ($viaHome.order.Count -eq $Total -and (JV $viaHome.root "projects") -ceq $script:Projects) "HOME set to another folder than USERPROFILE (both in the run folder), no CLAUDE_CONFIG_DIR: %USERPROFILE%\.claude\projects, not HOME's" "listed $($viaHome.order.Count), projects '$((JV $viaHome.root 'projects') -replace [regex]::Escape($W), '<run>')'; $($viaHome.why)"
    $alt = (Other-Drive $script:ClaudeDir).Replace('\', '/')
    $viaAlt = Read-List @{ CLAUDE_CONFIG_DIR = $alt }
    Check ($viaAlt.order.Count -eq $Total -and (JV $viaAlt.by[(Cid 4)] "name") -ceq "Renamed by /rename" -and (JV $viaAlt.root "files_read") -eq 0) "CLAUDE_CONFIG_DIR in another spelling (the other drive-letter case, forward slashes): the same $Total conversations from the same saved index" "listed $($viaAlt.order.Count), $(JV $viaAlt.root 'files_read') transcripts read again; $($viaAlt.why)"
    $coldAgain = Read-List @{ HAETTY_STATE_DIR = "$W\state-cold" }
    Write-Host "INFO cold once more (another state folder, the transcripts read once before): read_ms $(JV $coldAgain.root 'read_ms'), $(JV $coldAgain.root 'files_read') transcripts; the first cold read, of files just written, took $(JV $cold.root 'read_ms') ms"

    $marked = Cid 7
    $marksFile = "$env:HAETTY_STATE_DIR\conversation-marks.tsv"; Assert-HaettyPath $marksFile
    [IO.File]::WriteAllText($marksFile, "# haetty conversation marks 1: id, name, pinned, hidden`n$marked`tseeded label`t1`t1`n", $Utf8)
    $withMark = Read-List
    $m = $withMark.by[$marked]
    Check ((JV $m "haetty_name") -ceq "seeded label" -and (JV $m "name") -ceq "seeded label" -and (JV $m "pinned") -eq $true -and (JV $m "hidden") -eq $true -and (JV $withMark.by[(Cid 8)] "pinned") -eq $false) "a mark in haetty's state folder: its name, pinned, hidden" "haetty_name '$(JV $m 'haetty_name')', name '$(JV $m 'name')', pinned $(JV $m 'pinned'), hidden $(JV $m 'hidden')"
    $text = Run-Cli @("sessions")
    $rows = @($text.out -split "`r?`n")
    Check ($text.rc -eq 0 -and $rows[0] -cmatch "^$Total conversations \(read in \d+ ms\)$" -and $rows.Count -eq $Total) "the text list: $Total conversations, one line each but the hidden one" "exit $($text.rc), $($rows.Count) lines, the first: $($rows[0]); stderr: $($text.err)"
    Check (-not $text.out.Contains("seeded label") -and -not @($rows | Where-Object { $_.StartsWith((Id-Start $marked)) }).Count) "a hidden one is left out of the text list" "it is listed"
    $row4 = @($rows | Where-Object { $_.StartsWith((Id-Start (Cid 4))) }) -join ' / '
    Check ($row4.Contains("closed") -and $row4.Contains($script:Folders[4]) -and $row4.EndsWith("Renamed by /rename  (main)")) "a row of the text list: id, age, closed, the folder, the name, the branch" $row4
    $short = @(0..3 | ForEach-Object { "~" + $script:SpellAs[$_].Substring($script:UserHome.Length) })
    $shown = @(0..3 | Where-Object { $want = "  $($short[$_])  Conversation"; $start = Id-Start (Cid ($Count + 1 + $_)); @($rows | Where-Object { $_.StartsWith($start) -and $_.Contains($want) }).Count -eq 1 }).Count
    Check ($shown -eq 4) "the home folder is ~ in each of the four spellings ($($short -join '  '))" "$shown of 4: $((@($rows | Where-Object { $_ -match 'Conversation (' + (($Count + 1)..($Count + 4) -join '|') + ')' })) -join ' / ')"
    Remove-Item -LiteralPath $marksFile -Force
    $tree1 = Claude-Tree
    Check ($tree1 -ceq $tree0) "nothing written under the Claude folder ($tree1)" "before: $tree0; after: $tree1"
    $status = (Run-Cli @("status", "--json")).out
    Check ($status -match '"daemon_pid":null') "no daemon was started by haetty sessions" $status
}

if ($NoWindow) {
    $W = New-WindowlessRun "sessions"
    try { Set-SessionsProfile; New-Transcripts; Test-SessionsCli } catch { Script-Error $_ }
    Total "sessions -NoWindow (Windows)"
    Complete-HaettyRun (Get-HaettyFailed)
    exit (Get-HaettyFailed)
}

$W = New-HaettyRun "sessrun"
if (-not $W) { throw "sessions.ps1: no run folder (lib.ps1 failed)" }
function Log-Lines([string]$Text) { @(Select-String -LiteralPath "$W\gui.log" -Pattern $Text -SimpleMatch -CaseSensitive -ErrorAction SilentlyContinue).Count }
function Wait-Log([string]$Text, [int]$Times = 1) { Wait-Until { (Log-Lines $Text) -ge $Times } 20000 }
function Log-Tail([string]$Text) { (@(Select-String -LiteralPath "$W\gui.log" -Pattern $Text -SimpleMatch -CaseSensitive -ErrorAction SilentlyContinue | ForEach-Object { $_.Line -replace '^.*(sessions: )', '$1' }) | Select-Object -Last 2) -join ' / ' }
function Running-Count { @(Sessions | Where-Object { $_.state -eq "running" }).Count }
function Args-Files { @(Get-ChildItem -LiteralPath "$W\fake\in" -Filter *.args -ErrorAction SilentlyContinue) }
function Args-With([string[]]$Words) {
    foreach ($file in Args-Files) {
        $lines = @([IO.File]::ReadAllText($file.FullName, [Text.Encoding]::UTF8) -split "`n")
        if (-not @($Words | Where-Object { $lines -cnotcontains $_ }).Count) { return , $lines }
    }
    $null
}
function All-Args { (Args-Files | ForEach-Object { "[" + (([IO.File]::ReadAllText($_.FullName, [Text.Encoding]::UTF8) -split "`n") -join ' ') + "]" }) -join ' ' }
function Conv-Field([string]$Id, [string]$Name) { JV (Read-List).by[$Id] $Name }
function Open-Browser { $n = Log-Lines "sessions: $Total shown"; Keys "^+o"; [void](Wait-Log "sessions: $Total shown" ($n + 1)) }
function Filter-To([string]$Typed) { Keys "/"; Keys $Typed 300; Keys "{ENTER}" }

try {
Set-SessionsProfile
New-Transcripts
Test-SessionsCli
[void](New-Fakes)
"worker-command = $W\bin\claude.exe`nsidebar = false" | Set-Content "$W\cfg\config" -Encoding ascii
$C3 = Cid 3; $C4 = Cid 4; $C6 = Cid 6
Open-Gui 160 32 "cmd.exe" @("/k") ($script:Folders[2])
Write-Host "SKIP integration off (two checks of sessions.sh: the state of a claude started in the shell tab without the proxy, and Enter going to that tab): fgproc.rs finds such a claude through /proc, on Windows it never does (scripts\e2e\README.md, Windows)"
if ((Running-Count) -eq 1) { Ok "a window with a cmd tab in the project gamma" } else { Bad "window" "$(Running-Count) running sessions" }

Keys "^+o"
if (Wait-Log "sessions: $Total shown") { Ok "Ctrl+Shift+O: $(Log-Tail "sessions: $Total shown")" } else { Bad "open" (Log-Tail "sessions:") }
if (Wait-Log "sessions: $Total transcripts") { Ok "the background read: $(Log-Tail "sessions: $Total transcripts")" } else { Bad "read" (Log-Tail "sessions:") }
Filter-To "renamed"; Keys "{ENTER}" 1500
[void](Wait-Until { $null -ne (Args-With @($C4)) } 15000)
$resumed = Args-With @("--resume", $C4)
$at = if ($resumed) { [Array]::IndexOf($resumed, "--resume") } else { -1 }
if ($at -ge 0 -and $resumed[$at + 1] -ceq $C4) { Ok "Enter on a closed conversation: a new tab with --resume ID" } else { Bad "resume" (All-Args) }
if ((Running-Count) -eq 2) { Ok "one new tab" } else { Bad "tabs" "$(Running-Count) running sessions" }
if ((Conv-Field $C4 "state") -ceq "open") { Ok "haetty sessions: it is open now" } else { Bad "state" (Conv-Field $C4 "state") }
Open-Browser; Filter-To "renamed"; Keys "{ENTER}" 1000
if ((Running-Count) -eq 2 -and (Args-Files).Count -eq 1) { Ok "Enter again goes to its tab: never continued twice" } else { Bad "twice" "$(Running-Count) running sessions, $((Args-Files).Count) claude starts: $(All-Args)" }
Open-Browser; Filter-To "renamed"; Keys "f" 1500
[void](Wait-Until { $null -ne (Args-With @("--fork-session")) } 15000)
if (Args-With @("--fork-session", "--resume", $C4)) { Ok "f forks: --resume ID --fork-session in a new tab" } else { Bad "fork" (All-Args) }

Open-Browser; Filter-To (Id-Start $C6); Keys "d"
if (Wait-Log "sessions: last change shown (+1 -1)") { Ok "d: the last Edit of its transcript (a Windows file path) in the diff screen" } else { Bad "d" (Log-Tail "sessions:") }
Keys "{ESC}" 300

$opened = Log-Lines "sessions: $Total shown"
Palette "Sessions"
if (Wait-Log "sessions: $Total shown" ($opened + 1)) { Ok "the palette's Sessions opens it" } else { Bad "palette" "$(Log-Lines "sessions: $Total shown") times shown, $opened before" }
Filter-To (Id-Start $C3)
Keys "r"; Keys "my label" 300; Keys "{ENTER}"; Start-Sleep -Milliseconds 500
if ((Conv-Field $C3 "haetty_name") -ceq "my label" -and (Conv-Field $C3 "name") -ceq "my label") { Ok "r names it in haetty" } else { Bad "rename" (Conv-Field $C3 "name") }
Keys "p"; Keys "h" 300
if ((Conv-Field $C3 "pinned") -eq $true -and (Conv-Field $C3 "hidden") -eq $true) { Ok "p pins, h hides" } else { Bad "marks" "pinned $(Conv-Field $C3 'pinned'), hidden $(Conv-Field $C3 'hidden')" }
if (-not (Run-Cli @("sessions")).out.Contains("my label")) { Ok "a hidden one is left out of the text list" } else { Bad "hidden text" "listed" }
$touched = @(Get-ChildItem -LiteralPath $script:ClaudeDir -Recurse -Force -File | Where-Object { Select-String -LiteralPath $_.FullName -Pattern "my label" -SimpleMatch -Quiet })
if (-not $touched.Count) { Ok "Claude Code's files untouched" } else { Bad "claude files" "the name is in $($touched.Count) file(s) under the Claude folder" }
Keys "{ESC}"; Keys "{ESC}" 300
$leak = Log-Has @("make the parser faster", "Conversation 4", "my label")
if ((Log-Lines "sessions:") -gt 0 -and -not $leak) { Ok "no names or prompts in the log" } else { Bad "log" "in a log: '$leak'; $(Log-Lines 'sessions:') sessions: lines" }
Write-Host "SKIP the four frame PNGs of sessions.sh (p4-e2e-*): pictures for a person, no check; the Windows reference frame sessions-overlay (reftest) covers the look"
} catch { Script-Error $_ } finally { Stop-All }
Total "sessions (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
