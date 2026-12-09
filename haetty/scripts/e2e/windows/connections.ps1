# Windows: the Connections screen end to end (the Linux connections.sh; stage P5). A made-up Claude Code configuration
# in the run folder (CLAUDE_CONFIG_DIR): a local, a project and a user MCP server, two skills, a subagent, a hook. The
# project's key in .claude.json is written with `/` and a lower-case drive letter, the tab's folder has `\` and the
# drive letter as Windows gives it: the lookup must find the local server all the same. The palette opens the screen;
# Enter runs Claude Code's own command (the recording fake claude.exe of kit.ps1, first on PATH) in a new tab without
# haetty's settings: `mcp get`, `mcp list`, `x` then Enter `mcp remove … --scope`, haetty's own `mcp add`; "Add a
# server…" types the command in a shell tab and runs nothing; no command tab is saved in a tab set; Claude Code's files
# are never written; no server, header or hook value is in a log; `haetty mcp install --print` names the same command,
# as a line cmd, PowerShell and Git Bash read alike (`claude`, this haetty.exe in double quotes). Not ported: the
# frame dumps (PNG files only). Writes only in its run directory.
#   $env:HAETTY_TEST_TMP = "$env:PUBLIC\haetty-test"; pwsh -File connections.ps1 -Exe C:\...\haetty.exe [-NoWindow]
# -NoWindow runs what comes before the window alone (the made-up configuration, `haetty mcp install --print`): no
# window, no keys, no daemon, so it needs no idle desktop. Without it the haetty window must stay in the foreground.
# Exit code: the number of failed checks; 77 the desktop was in use (SKIP); 2 stopped.
param([Parameter(Mandatory = $true)][string]$Exe, [switch]$NoWindow)
. (Join-Path $PSScriptRoot "lib.ps1")
. (Join-Path $PSScriptRoot "kit.ps1")
$W = New-HaettyRun "conn" -NoDesktop:$NoWindow
if (-not $W) { throw "connections.ps1: no run folder (lib.ps1 failed)" }
[void](New-Fakes)
Remove-Item env:HAETTY_PROXY_DIR -ErrorAction SilentlyContinue
"sidebar = true" | Set-Content "$W\cfg\config" -Encoding ascii
$Proj = "$W\p\proj"
foreach ($d in "$Proj\.git", "$W\claude\skills\one", "$Proj\.claude\skills\two", "$W\claude\agents") { New-Item -ItemType Directory -Force $d | Out-Null }
$noMark = New-Object Text.UTF8Encoding $false
$key = ($Proj -replace '\\', '/'); $key = $key.Substring(0, 1).ToLowerInvariant() + $key.Substring(1)
$claudeJson = '{"mcpServers":{"zz-user":{"type":"stdio","command":"C:/none/true.exe","env":{"KEY":"secret-value-1"}}},' + "`n" +
    ' "projects":{"' + $key + '":{"mcpServers":{"aa-local":{"type":"http","url":"https://example.invalid/mcp?k=secret-value-2"}}}}}' + "`n"
[IO.File]::WriteAllText("$W\claude\.claude.json", $claudeJson, $noMark)
[IO.File]::WriteAllText("$Proj\.mcp.json", '{"mcpServers":{"mm-project":{"command":"C:/none/false.exe","args":["secret-value-3"]}}}' + "`n", $noMark)
[IO.File]::WriteAllText("$W\claude\skills\one\SKILL.md", "x`n", $noMark)
[IO.File]::WriteAllText("$Proj\.claude\skills\two\SKILL.md", "x`n", $noMark)
[IO.File]::WriteAllText("$W\claude\agents\rev.md", "---`nname: rev`ndescription: reviews`n---`n", $noMark)
[IO.File]::WriteAllText("$W\claude\settings.json", '{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"secret-value-4"}]}]}}' + "`n", $noMark)
$watched = "$W\claude\.claude.json", "$Proj\.mcp.json", "$W\claude\settings.json"
function Sums { (@($watched | ForEach-Object { (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash }) -join " ") }
$sums = Sums
$exeFull = (Resolve-Path -LiteralPath $Exe).ProviderPath
$install = @("mcp", "add", "--scope", "user", "haetty-dev", "-e", "HAETTY_INSTANCE=dev", "--", $exeFull, "mcp")
function Newest { @(Sessions | Sort-Object created_ms)[-1].id }
function Opened([int]$Times) {
    Palette "Connections"
    if (-not (Wait-Until { (Log-Count "connections: opened") -ge $Times } 20000)) { Bad "open $Times" "$(Log-Count 'connections: opened') times in the log" }
}
# The arguments of the fake claude's $Count-th start, joined by spaces ("" when it did not start in time).
function Last-Args([int]$Count) {
    if (-not (Wait-Until { @(Fake-Starts).Count -ge $Count } 10000)) { return "" }
    [void](Wait-Until { Test-Path "$W\fake\in\$(Fake-LastPid).args" } 3000)
    @(Fake-Args (Fake-LastPid)) -join " "
}
# 1. haetty mcp install --print: the command the screen runs, as one line every shell reads the same way.
function Test-McpPrint {
    $res = Run-Cli @("mcp", "install", "--print")
    $want = "claude mcp add --scope user haetty-dev -e HAETTY_INSTANCE=dev -- `"$exeFull`" mcp"
    if ($res.rc -eq 0 -and $res.out -ieq $want) { Ok "mcp install --print: $($res.out)" } else { Bad "print" "$($res.rc) $($res.all) (wanted $want)" }
    if (@(Fake-Starts).Count -eq 0) { Ok "--print runs nothing" } else { Bad "print ran" (@(Fake-Starts) -join ' ; ') }
}

if ($NoWindow) {
    try { Test-McpPrint } catch { Script-Error $_ } finally { Stop-All }
    Total "connections -NoWindow (Windows)"
    Complete-HaettyRun (Get-HaettyFailed)
    exit (Get-HaettyFailed)
}

try {
Test-McpPrint

# 2. The window: a cmd tab in the project; the sidebar reads the project's tools.
Open-Gui 150 30 "cmd.exe" @("/k") $Proj
$tools = "tools: 3 MCP servers, 2 skills, 0 commands, 1 subagents, 0 plugins, 1 hook events"
if (Wait-Until { (Log-Count $tools) -ge 1 } 20000) { Ok "the sidebar read the project's tools (the project's key spelled $key): $tools" }
else { Bad "sidebar read" (@(Select-String -Path "$W\gui.log" -Pattern 'tools: ' -ErrorAction SilentlyContinue | Select-Object -Last 1 | ForEach-Object { $_.Line }) -join '') }
Opened 1
$n0 = @(Sessions).Count

# 3. Enter on the first server (the local one): `claude mcp get NAME` in a new tab, no --settings.
Keys "{ENTER}"
$a = Last-Args 1
if ($a -eq "mcp get aa-local") { Ok "Enter on a server: claude $a" } else { Bad "get" "$a" }
if (@(Sessions).Count -eq $n0 + 1) { Ok "in a new tab" } else { Bad "tab" "$(@(Sessions).Count) sessions, $n0 before" }
if (Select-String -Path "$W\fake\in\*.args" -Pattern "--settings" -SimpleMatch -Quiet) { Bad "integration" "a command tab got haetty's settings" } else { Ok "the command tab got no --settings" }
$st = @(Fake-Starts)[-1]
if ($st -and ($st -split '\|')[1].TrimEnd('\') -ieq $Proj) { Ok "in the project's folder" } else { Bad "folder" "$st" }
if (Log-Has @("secret-value")) { Bad "log" "a server's value in the log" } else { Ok "no server value in the log" }

# 4. Check every server's state: `claude mcp list`.
Opened 2; Keys "{DOWN}{DOWN}{DOWN}"; Keys "{ENTER}"
$a = Last-Args 2
if ($a -eq "mcp list") { Ok "Check every server's state: claude $a" } else { Bad "list" "$a" }

# 5. x arms a removal; Esc disarms; x then Enter removes with the scope.
Opened 3; Keys "{DOWN}"; Keys "x"; Keys "{ESC}"; Keys "{ENTER}"
$a = Last-Args 3
if ($a -eq "mcp get mm-project") { Ok "Esc disarms: Enter gets again" } else { Bad "disarm" "$a" }
Opened 4; Keys "{DOWN}{DOWN}"; Keys "x"; Keys "{ENTER}"
$a = Last-Args 4
if ($a -eq "mcp remove zz-user --scope user") { Ok "x then Enter: claude $a" } else { Bad "remove" "$a" }

# 6. Install haetty's server: the same arguments as mcp install, this haetty.exe as one argument.
Opened 5; Keys "{END}"; Keys "{ENTER}"
[void](Last-Args 5)
$got = @(Fake-Args (Fake-LastPid))
if (@(Fake-Starts).Count -ge 5 -and $got.Count -eq $install.Count -and (($got -join "`n") -ieq ($install -join "`n"))) { Ok "Install haetty's server: claude $($got -join ' ')" } else { Bad "install" "$($got -join ' | ')" }

# 7. Add a server…: a shell tab with the command typed, nothing run.
Opened 6; Keys "{DOWN}{DOWN}{DOWN}{DOWN}"; Keys "{ENTER}" 1500
$screen = (Run-Cli @("status", "--screen", (Newest))).out
if ($screen -match [regex]::Escape("claude mcp add --scope local")) { Ok "Add a server…: the command typed in a new shell tab" } else { Bad "add typed" "$screen" }
if (@(Fake-Starts).Count -eq 5) { Ok "and not run" } else { Bad "add ran" (@(Fake-Starts) -join ' ; ') }

# 8. The filter; Esc closes; nothing of Claude Code's written; no command tab in the saved tab set; no value in a log.
Opened 7; Keys "/"; Keys "proj" 300; Keys "{ENTER}"; Keys "{ENTER}"
$a = Last-Args 6
if ($a -eq "mcp get mm-project") { Ok "/ filters the servers" } else { Bad "filter" "$a" }
Opened 8; Keys "{ESC}" 300
if ((Sums) -eq $sums) { Ok "Claude Code's files untouched" } else { Bad "files" "changed" }
Keys "^+t" 1500
$sets = @(Get-ChildItem "$W\state\tabs" -File -ErrorAction SilentlyContinue)
$withMcp = @($sets | Where-Object { Select-String -LiteralPath $_.FullName -Pattern "mcp" -SimpleMatch -Quiet })
if ($sets.Count -and -not $withMcp.Count) { Ok "no command tab in the saved tab set ($($sets.Name -join ' '))" } else { Bad "tab set" "$($sets.Name -join ' '); with mcp: $($withMcp.Name -join ' ')" }
if (Log-Has @("secret-value")) { Bad "values" "in a log" } else { Ok "no server, hook or header value in any log" }
} catch { Script-Error $_ } finally { Stop-All }
Total "connections (Windows)"
Complete-HaettyRun (Get-HaettyFailed)
exit (Get-HaettyFailed)
