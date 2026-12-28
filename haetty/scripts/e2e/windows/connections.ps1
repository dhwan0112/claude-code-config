param([Parameter(Mandatory = $true)][string]$Exe, [switch]$NoWindow)
$env:HAETTY_E2E_QUIET = "1"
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
function Last-Args([int]$Count) {
    if (-not (Wait-Until { @(Fake-Starts).Count -ge $Count } 10000)) { return "" }
    [void](Wait-Until { Test-Path "$W\fake\in\$(Fake-LastPid).args" } 3000)
    @(Fake-Args (Fake-LastPid)) -join " "
}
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

Open-Gui 150 30 "cmd.exe" @("/k") $Proj
$tools = "tools: 3 MCP servers, 2 skills, 0 commands, 1 subagents, 0 plugins, 1 hook events"
if (Wait-Until { (Log-Count $tools) -ge 1 } 20000) { Ok "the sidebar read the project's tools (the project's key spelled $key): $tools" }
else { Bad "sidebar read" (@(Select-String -Path "$W\gui.log" -Pattern 'tools: ' -ErrorAction SilentlyContinue | Select-Object -Last 1 | ForEach-Object { $_.Line }) -join '') }
Opened 1
$n0 = @(Sessions).Count

Keys "{ENTER}"
$a = Last-Args 1
if ($a -eq "mcp get aa-local") { Ok "Enter on a server: claude $a" } else { Bad "get" "$a" }
if (@(Sessions).Count -eq $n0 + 1) { Ok "in a new tab" } else { Bad "tab" "$(@(Sessions).Count) sessions, $n0 before" }
if (Select-String -Path "$W\fake\in\*.args" -Pattern "--settings" -SimpleMatch -Quiet) { Bad "integration" "a command tab got haetty's settings" } else { Ok "the command tab got no --settings" }
$st = @(Fake-Starts)[-1]
if ($st -and ($st -split '\|')[1].TrimEnd('\') -ieq $Proj) { Ok "in the project's folder" } else { Bad "folder" "$st" }
if (Log-Has @("secret-value")) { Bad "log" "a server's value in the log" } else { Ok "no server value in the log" }

Opened 2; Keys "{DOWN}{DOWN}{DOWN}"; Keys "{ENTER}"
$a = Last-Args 2
if ($a -eq "mcp list") { Ok "Check every server's state: claude $a" } else { Bad "list" "$a" }

Opened 3; Keys "{DOWN}"; Keys "x"; Keys "{ESC}"; Keys "{ENTER}"
$a = Last-Args 3
if ($a -eq "mcp get mm-project") { Ok "Esc disarms: Enter gets again" } else { Bad "disarm" "$a" }
Opened 4; Keys "{DOWN}{DOWN}"; Keys "x"; Keys "{ENTER}"
$a = Last-Args 4
if ($a -eq "mcp remove zz-user --scope user") { Ok "x then Enter: claude $a" } else { Bad "remove" "$a" }

Opened 5; Keys "{END}"; Keys "{ENTER}"
[void](Last-Args 5)
$got = @(Fake-Args (Fake-LastPid))
if (@(Fake-Starts).Count -ge 5 -and $got.Count -eq $install.Count -and (($got -join "`n") -ieq ($install -join "`n"))) { Ok "Install haetty's server: claude $($got -join ' ')" } else { Bad "install" "$($got -join ' | ')" }

Opened 6; Keys "{DOWN}{DOWN}{DOWN}{DOWN}"; Keys "{ENTER}" 1500
$screen = (Run-Cli @("status", "--screen", (Newest))).out
if ($screen -match [regex]::Escape("claude mcp add --scope local")) { Ok "Add a server…: the command typed in a new shell tab" } else { Bad "add typed" "$screen" }
if (@(Fake-Starts).Count -eq 5) { Ok "and not run" } else { Bad "add ran" (@(Fake-Starts) -join ' ; ') }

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
