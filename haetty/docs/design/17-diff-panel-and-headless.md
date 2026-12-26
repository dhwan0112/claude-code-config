# 17. A diff panel beside the tab, or driving Claude Code headlessly (design only)

**Decided 2026-12-21** ([history/2026-12-21-decisions.md](../history/2026-12-21-decisions.md), item 21; the person: "21: 좌우 diff 패널안(헤드리스 Claude 구동은 채택하지 않음)", all as recommended in §17.7): option (a), the panel. Option (b), headless Claude Code, is not adopted: HL0 (§17.6) is not in STAGES and is not built or researched, and §17.7 item 6 (asking Anthropic) is not asked. DF1 to DF4 are in STAGES.md, "PR", with the approvals written there. The text below is as drafted and is not rewritten.

The person's question of 2026-12-21: is a side-by-side diff view on the roadmap, and if not, which of two ways should
haetty take. (a) A diff panel of haetty's own beside the tab: the changed files side by side, with line numbers and
syntax colours. (b) haetty runs Claude Code itself in headless mode (`claude -p --output-format stream-json`) and draws
the conversation, the tool calls and the diffs itself. The reason given: the diff Claude Code draws inside a tab is one
line under the other, so a side-by-side view has to be drawn by haetty. The person asked for the policy position of (b)
under Anthropic's terms, and for how the permission questions would be kept.

This is a document only: no code, protocol, setting or test changed, no protected area edited. Facts about the code were
read in the worktree on 2026-12-21 (file and line given; nothing was run). Facts about Anthropic's pages and about
headless mode are only those in the fetch agent's findings of the same day (the pages are named with their URLs below);
what those pages do not say is marked "not settled". Nothing is said here from memory about Anthropic's terms or about
how OpenCode handles a Claude subscription: the repository's own records on OpenCode are about its interface only
(§13.1, `docs/history/2026-11-17-p3-research.md`), and this document adds nothing to them.

## 17.1 What exists today

Short answer: the side-by-side diff is built twice already. What is missing is syntax colour, a panel that stays beside
the program instead of covering it, and some sources. Each row says exists, partly or missing, with the place.

| Wish | State | Where and what exactly |
|---|---|---|
| A side-by-side view of the edit Claude Code draws in the conversation | **exists** (PD, 0.4.2) | `crates/haetty-gui/src/inline_diff.rs`; design/13 §13.10, DESIGN §2.5. Claude Code's red and green edit block is redrawn in place, before left and after right, when the program area is at least `inline-diff-min-cols` (110) columns and every row of the block matches one edit the hooks reported (else the block shows as drawn). Line numbers on both sides; the changed words get a deeper tint (`inline_diff.rs:412`, `haetty_cc::patch::changed_words`); long lines are cut with `…`. Kept per session: the newest 64 edits (`crates/haetty-cc/src/patch.rs:8`). Settings `inline-diff`, `inline-diff-min-cols`; `⇄` turns a block back. Not done: new files and whole deletions (nothing to split), blocks that do not match (design/13 §13.10 measured 98 % on two real runs) |
| A separate screen with the changed files side by side | **exists** (P3b, PM) | `diffview.rs` (990 lines): the diff overlay, Ctrl+Shift+D, a click on a file in the sidebar's Files (`sidebar.rs:212–230`), the palette. Side by side from `diff-split-cols` (100) columns, else top and bottom (`diffview.rs:388`, `draw` at `:531`); `n`/`p` files, `]`/`[` hunks, `j`/`k`, `g`/`G`, `v`, `m`/Tab, `r`, Esc/`q`. Drawn over the program area beside the docked sidebar (`app.rs:1473`, `diff_cols` = window columns minus the wider of the docked sidebar and the narrow overlay) |
| Line numbers | **exists** in both | overlay: a 5-column number on each side (`diffview.rs:631`, `side`); the stacked layout one number column (in `draw`); inline: the numbers of the block |
| Syntax colours | **missing** | `diffview.rs` draws text only in the normal, dim and strong greys on the theme's tint of colours 2 and 1 (`:583–587`, the row loop after it); no tokeniser anywhere in the repository; the only text-diff dependency is `similar` (`crates/haetty-cc/Cargo.toml:13`). The overlay does not tint changed words either (only the inline form does): **partly** |
| A panel that stays beside the tab | **missing** | The overlay covers the program area; while it is open keys go to it, not to the program (design/13 §13.4 item 6), so Claude Code cannot be watched while a diff is read. Only the sidebar is docked beside the program (it narrows the program's grid, DESIGN §2.1). A docked list of files (sidebar Files) exists, a docked diff does not |
| Source: the last edit | **exists** | `DiffView::new` from `GetEdit` (the PreToolUse snapshot of the file and the text after the edit; 2 MiB, credential-like and binary files not shown: `haetty-cc/src/edit.rs:48`, `snapshot`) |
| Source: one file against HEAD | **exists** | `gitview::head` (`haetty-cc/src/gitview.rs:166`) |
| Source: the working tree (every changed and untracked file) | **exists** | `gitview::tree` (`:202`): `git status --porcelain=v1 -z --untracked-files=all`; limits 300 files, 2 MiB a file, 16 MiB in all, 3 s (`:18`); collected when the overlay opens or on `r`, not continuously |
| Source: this turn, this task's branch since its base, "main branch" (OpenCode's viewer has working tree, main branch, last turn: §13.1) | **missing** | the views are last edit, vs HEAD and working tree only (`diffview.rs:9`) |
| Opened by an edit, kept up to date | **partly** | `diff-after-edit` (default off) opens the overlay on an edit and moves it to the edited file while open (`after_edit`, `app.rs:1505`); without it an open overlay is a snapshot until `r`. Not opened while a permission is asked (`after_edit_allowed`) |
| Changed files of the conversation | **partly** | sidebar Files: the files Claude Code's edit tools touched, with counts (`ClaudeInfo.files`, `haetty-cc/src/state.rs:219`, hooks only). A change made by Bash (`sed -i`, a formatter, `git checkout`) shows only in the working-tree view. A shell tab gets the git summary every 10 s (`app_sidebar.rs:13`, `:590`); a Claude Code tab gets none |
| Worktree tasks | **partly** | a worker's tab has the task's worktree as its folder, so `find_top` finds that worktree and both git views compare it with that worktree's HEAD. Not done: a comparison with the task's base branch (what `haetty merge TASK` compares) |
| Remote tabs | **exists** | the git views are daemon queries (`GetGitDiff`, `haetty-daemon/src/queries.rs:239–262`, `app_query.rs:42`), asked of the tab's own machine through the bridge; `GetEdit` and `GetPatches` likewise; paths are checked to lie in the session's repository (`queries.rs:232`, `inside`) |
| Windows | **partly** | the overlay and the inline form run there: `scripts/e2e/windows/diff.ps1` (26 passed) and `inline-diff.ps1` (18 passed), `docs/history/2026-12-17-pw6.md` lines 108 and 112. Open: the person's real-mouse and HiDPI look, person-checks 38–39 (NORTH-STAR point 1, "Not done") |

NORTH-STAR point 1 names "the side-by-side diff seen right next to the chat". What is built is the diff in place (PD)
and over the chat (P3b); "right next to the chat" in the sense of a pane that stays while Claude Code works is the
missing part, and it is what option (a) below is.

## 17.2 Option (a): a diff panel beside the tab

### 17.2.1 Where it sits, and the width it needs

Facts: the sidebar is docked from 121 window columns, 42 wide (`docked_cols`, `sidebar.rs:110`); the program's grid is
the window minus the sidebar, so a docked sidebar already resizes Claude Code once, when the person opens or closes the
window or presses Ctrl+Shift+S. DESIGN §2.1 says events never change the layout and only the person opens panes, because
each resize makes Claude Code's full-screen renderer redraw. A split needs 100 columns for the panel (`diff-split-cols`)
and Claude Code needs room too. Taking 80 as the least useful program width (a number to confirm in the real-use
check, not a measured limit):

| Window columns | Sidebar | Program | Docked panel possible | What the person gets |
|---|---|---|---|---|
| up to 120 | none (over the terminal on a key) | all | no | the overlay, as today |
| 121–221 | 42 | 79–179 | no: the program would fall under 80 with a 100-column panel | the overlay, as today (the sidebar's Files list stays beside it) |
| 222 or more | 42 | 180+ | yes: 100+ for the panel, 80+ for the program | the docked panel, side by side |
| 180 or more with the sidebar hidden (Ctrl+Shift+S) | none | 180+ | yes | the docked panel |
| a panel of 60–99 columns | | | only where the width allows it | top and bottom (stacked) form |

How many columns the person's monitors give at their font is not known to this document; the Windows PC and kramers
differ. So the panel must be a choice by width with a fallback, never a requirement.

### 17.2.2 Replace, extend, or a third thing: recommendation "extend"

- **Replace** the overlay by the panel: no. Below 222 columns the overlay is all there is; PD's click on a file name in a
  block and the proposal view of the IDE integration (§13.9) open the overlay.
- **A third thing** with its own code: no. It would copy `diffview.rs` (rows, hunks, scroll, layout, 990 lines of tests
  and drawing) for a second place.
- **Extend (recommended):** the one `DiffView` gets a second host. Today it is drawn in a `Rect` over the program area;
  docked, the same `draw` gets a `Rect` of its own beside the program and the program's grid is narrowed by the panel's
  width, as it is by the sidebar. Ctrl+Shift+D opens the overlay now; with a new setting `diff-dock = auto | off`
  (default `off`, the person's choice, in the settings panel) the same key docks the panel when the window is wide
  enough and opens the overlay when it is not. Opening and closing a docked panel is the person's act (a key or a click)
  and resizes the program once, as Ctrl+Shift+S does. **No event opens or moves the panel**: `diff-after-edit` may
  change what the panel shows, never its place or size.

### 17.2.3 Content: side by side, numbers, colours, large and binary files

- Side by side and numbers: as `diffview.rs` now draws them (`side`, 5-column numbers), unchanged.
- **Syntax colours**, the new part. Three ways, all measured before one is taken (the repository's rule: CLAUDE.md
  "Judgement", "report the stripped size change of every new dependency", `docs/STAGES.md` "PQ common rules": no new
  dependency by default; measure the dist size before and after; over +1 MB for the two targets together, do not add and
  report; the budget is 12 MB Linux and 10 MB Windows; RULES #6, #7: no runtime dependency beyond system libraries). At
  present the repository has no highlighter and no regex crate in `Cargo.lock`.

  | Way | Dependency | Licence (to be checked at the stage's start) | Size cost | Notes |
  |---|---|---|---|---|
  | (i) A scanner written in haetty: strings, comments, numbers, keywords and punctuation for about ten languages chosen by file extension, one pass per line with the open-comment and open-string state carried over | none | haetty's own | not measured; code only, no tables | Fits the rule; imprecise on rare syntax; a language not listed shows no colour; `similar` already tokenises words for the tint |
  | (ii) A highlighting crate with bundled syntaxes (the `syntect` family) | one crate and its regex engine | to be read from the crate | **not measured here**; this is the figure the +1 MB rule decides on | Many languages at once; a C regex library would add a C build to both targets, a Rust one adds code; neither was tried |
  | (iii) A grammar library with per-language parsers (the `tree-sitter` family) | the library plus one C grammar per language | to be read from each crate | **not measured here**; grows with each language | Exact trees; every grammar is C code the Windows cross build (`x86_64-pc-windows-gnu` in the gate) must compile |

  Recommendation: build (i) first, behind one function `colour_of(line state, text) -> spans`, so a crate can replace it
  later without touching the drawing. Measure (ii) in the same stage on a branch (stripped Linux and Windows sizes
  before and after, build time, the Windows cross build) and put the numbers in the record; the person decides on a
  dependency only with numbers in hand. No figure for (ii) or (iii) is given here because none was measured.
- **Colours** come from the theme: the foreground, the dim and the strong greys and colours 2, 3, 4, 5, 6 of the theme
  (so every theme works), only while a diff is on screen. The add and remove tints stay the line backgrounds. This is a
  change to DESIGN §2's text (see §17.5).
- **Large files**: the limits stay (2 MiB a file, 300 files, 16 MiB, 3 s); a file over the limit shows its reason, as
  now. The scanner's state is per line, so only the rows on screen are scanned (no work for the rest). A line over 2000
  characters is drawn without colour.
- **Binary and credential-like files**: as now, a note and no content (`looks_secret`, `text_of`); never read.
- **Keys**: the overlay's keys, unchanged. The docked panel does not take the keyboard by itself (keys go to Claude
  Code). The person focuses it as the sidebar is focused (Ctrl+Shift+E, §2.1 "the keyboard reaches the sidebar"): a
  new action `focus_diff` in the palette, its chord taken from the README's key table at build time; while focused,
  `j k n p ] [ v m r` and Esc as in the overlay; Esc gives the keyboard back. The mouse wheel and clicks work without
  focus. While a permission is asked the keyboard goes to the program at once (§17.2.5).

### 17.2.4 Change detection compared

Every source below is read-only and none touches Claude Code's behaviour.

| Source | What it carries | Cost | Covers | Misses |
|---|---|---|---|---|
| Claude Code hooks (what haetty already gets) | PreToolUse with the edit matcher: the tool input (Edit: `file_path`, `old_string`, `new_string`, `replace_all`; Write: `file_path`, `content`: findings, hook inputs) and haetty's copy of the file taken by the synchronous hook; PostToolUse: `tool_response.structuredPatch`, `tool_use_id`, `agent_id` for subagents (`haetty-cc/src/patch.rs`, `agents.rs`); already in the daemon, pushed to the window on every change (`ClaudeInfo`, `patch_gen`) | none extra | the exact edit, when, by which agent; works for a remote tab, a worktree task and Windows alike | Bash, MCP tools, a formatter, the person's own edit, a subagent in its own worktree outside the tab's folder |
| git in the tab's folder (or the task's worktree) | `git status --porcelain=v1 -z` and HEAD blobs, as `gitview::tree` does | up to the 3 s limit on a big tree (a measure test exists, `measure_tree_view`, ignored); the sidebar's summary already runs `git diff --numstat` and `ls-files` every 10 s for shell tabs | everything on disk, including Bash and formatters, untracked files | nothing before the last commit when the work was committed; a change made and reverted between two reads |
| polling or a file watcher | the repository has no watcher dependency (`Cargo.lock` has none) | polling: while the panel is docked, ask `GetGitDiff` every 3 s and at once when `patch_gen` or the file list changes; the panel closed: nothing | | A watcher is a new dependency per platform: not proposed |
| the transcript | `toolUseResult` with `filePath`, `originalFile`, `structuredPatch` (the sample in `haetty-cc/src/convo.rs:707`) | a file read | edits of a conversation after a restart or of a closed tab | reads file contents out of a transcript; STAGES P4 allows transcripts only read, with no message bodies shown. Whether file text counts as a body is the person's call: **not proposed** in the first build |

Recommendation: hooks give the instant "this file just changed" signal, git gives the content and what the hooks miss,
and the poll runs only while the panel is docked. Per tab kind:

- a local Claude Code tab: hooks and git in the tab's folder;
- a worker in a task's worktree: the same, with the worktree as the folder, and one more source later, "since the task's
  base" (`git diff BASE...HEAD` plus the tree, the base `haetty merge` already knows);
- a remote tab: the same two as queries through the bridge: nothing runs on the window's machine;
- Windows: git is the user's `git.exe` as now (`CREATE_NO_WINDOW` is already set, `gitview.rs:59`); the hooks arrive as
  on Linux; a panel's layout is cell drawing and needs no platform code.

"This turn" is a view from the hooks alone: the patches received since the last UserPromptSubmit (the 64 kept per
session cover it unless a turn has more than 64 edits, which the view says).

### 17.2.5 What stays observe-only, and the permission path

- The panel reads: the hooks' data the daemon already holds, and read-only git queries. No new hook event, no hook
  output, nothing printed, exit 0 (`crates/haetty-cc/src/report.rs` is not touched).
- Nothing in the panel answers or approves a permission question. It never sends bytes to the program (design/13
  §13.4 item 6); a click or key in it is not input to Claude Code.
- The one thing that touches the permission path by reading it: while Claude Code asks (attention `Ask`, `asking`), a
  focused panel must give the keyboard back to the program, so the question is answered only by a key the person
  presses in the program, as now. The panel reads the attention state; it changes none of it and does not hold or
  release the input hold. Because this is on the path of Claude Code's permission prompts it is listed as an approval
  (DF-3) and it is the first thing the tests prove.
- The IDE integration's proposal view (§13.9) stays what it is, the one place a diff has `a` and `d`; the dock does not
  show proposals.

## 17.3 Option (b): haetty drives Claude Code headlessly and draws everything

### 17.3.1 What would be built

haetty would start `claude -p` with `--output-format stream-json` (and `--input-format stream-json` for a long
conversation) as a child of the daemon, read its events and draw them itself. The facts about the interface are the
findings of 2026-12-21 (https://code.claude.com/docs/en/headless and https://code.claude.com/docs/en/cli-reference):
`-p/--print`, `--output-format text|json|stream-json`, `--input-format text|stream-json`, `--include-partial-messages`,
`--permission-mode default|acceptEdits|plan|auto|dontAsk|bypassPermissions`, `--allowedTools`, `--permission-prompt-tool`
and `--permission-prompts none`. Not documented in the pages read: whether stream-json output carries an Edit's or a
Write's input (`old_string`/`new_string`/`content`). Hook inputs do carry them, so a diff could still come from the
hooks, as today.

What haetty would have to draw and keep up with, none of which a terminal tab needs now because Claude Code's own
screen does it:

- the conversation: markdown, code blocks, streaming text, scrolling, selection; the person's prompt editor (multi-line,
  history, pasting, `@` file references, images), which today is Claude Code's;
- every tool call and its result (read, bash with live output, edit, MCP tools, web), and the subagents' and background
  tasks' own views (the repository tracks agents only as table rows, `agents.rs`);
- the permission questions, their options and "always allow" choices (§17.3.3);
- plan mode and its approval, auto mode, slash commands and their menus (`/resume`, `/config`, `/model`, `/compact`, ...),
  the status line, usage limits, Ctrl+O's transcript view, Esc to cut a turn: each of these is today shown by Claude
  Code and only observed by haetty (hooks, status line, transcript);
- elicitation dialogs and MCP prompts, the `/ide` flow, login and update messages.

Cost of upkeep: Claude Code's interface is the documented flags and JSON events of each release; haetty would follow
every release for each of the items above, where today the tab follows it for free. The repository's own experience of
following is the unofficial IDE protocol pinned to Claude Code 2.1.329 (§13.9) and PD's replay set that must be
re-recorded when the block shape changes (§13.10). (b) would multiply that work by every item above.

What the existing design already gives (b) nothing extra: the daemon, hooks, status line and transcript observation
exist to watch an interactive Claude Code; a headless child has no terminal to observe, so the tab, the proxy (which
deliberately does not inject into `-p`, STAGES H1, "No injection when: non-interactive") and the screen-based features
(PD, selection, the sidebar's marks that read the screen) would each need a second path.

### 17.3.2 Policy: what the pages say and what is not settled

Quoted from the findings (read 2026-12-21; the quotes are verbatim there). Nothing is added from memory.

Legal and compliance, https://code.claude.com/docs/en/legal-and-compliance :

- "OAuth authentication is intended exclusively for purchasers of Claude Free, Pro, Max, Ultra, Team, and Enterprise
  subscription plans and is designed to support ordinary use of Claude Code and other native Anthropic applications."
- "Developers building products or services that interact with Claude's capabilities, including those using the Agent
  SDK, should use API key authentication through Claude Console or a supported cloud provider."
- "Anthropic does not permit third-party developers to offer Claude.ai login into their own applications, or to route
  requests through Free, Pro, Max, or Ultra plan credentials on behalf of their users."
- "developers may not collect, store, or intermediate Claude.ai credentials or session tokens — sign-in to a Claude
  account must complete through Anthropic's own flow."
- "Nor does it prevent an end user from signing in to the unmodified Claude Code binary with their own Claude
  subscription, including where a platform hosts Claude Code as described under Can customers offer Claude Code in
  their products? above."
- "The Claude Code binary must not be modified."

Agent SDK overview, https://code.claude.com/docs/en/agent-sdk/overview :

- "Unless previously approved, Anthropic does not allow third party developers to offer claude.ai login or rate limits
  for their products, including agents built on the Claude Agent SDK. Use the API key authentication methods described
  in the Quickstart instead."
- "To drive the same agent loop from a language other than Python or TypeScript, run the CLI as a subprocess with the -p
  flag and --output-format json."

Consumer Terms section 3 (a Korean page, paraphrase and not a quote): access through bots, scripts or other automated
means is prohibited except through an Anthropic API key or where Anthropic explicitly permits it.

**Not settled by any page read:** whether a third-party program that spawns the user's own installed `claude -p` under
that user's own subscription login falls under the "unmodified binary" allowance or under the bar on intermediating and
"ordinary use". The pages do not say which authentication plain `claude -p` uses, or whether it works with a
subscription login (bare mode "doesn't use your subscription login" and needs `ANTHROPIC_API_KEY`).

What can be said without settling it:

- With an API key (the Console or a cloud provider) the pages point to this way as the intended one for products. That is
  not the person's subscription, so it does not give what was asked ("구독 로그인").
- With the person's subscription login: not settled. The repository's rule of thumb covers the safe part, which is what
  haetty does now: run the user's installed, unmodified `claude` with its own arguments (except the observing
  `--settings`), never read, store or forward a token (CLAUDE.md "Credentials"). A headless child would keep both, but
  it would be automation by a program: haetty would start `claude` with arguments of its own (`-p`, `--output-format`,
  `--permission-prompt-tool`), which changes the rule "arguments unchanged" in CLAUDE.md as well.
- haetty is published to others (signed releases on GitHub). A reading of "on behalf of their users" that treats a
  distributed program driving each user's subscription as the third-party case is possible; this document does not
  decide it, and a personal build for one person's own use is a different question from a product. Both readings are
  open.
- The only certain answer is Anthropic's own, in writing. Asking is the person's act (not an agent's), and nothing in
  (a) depends on it.

### 17.3.3 Keeping the permission questions

haetty's fixed rule (CLAUDE.md "Permission questions"): only a key the person pressed in the window answers one; haetty,
its command line, its MCP server and remote parties never do. The protected areas include the hook output rules
(observe-only, no stdout, exit 0) and "anything on the path of Claude Code's permission prompts" (CLAUDE.md "Protected
areas"; `tools/protected-paths`).

The documented ways, from the findings:

| Way | What the page says | Collision with the fixed rule | Protected areas it touches |
|---|---|---|---|
| Default in `-p` | "In a Manual mode claude -p run, a call that needs approval is denied unless something approves it, such as a PermissionRequest hook or a --permission-prompt-tool." | No question is ever put to the person: every approval-needing call is refused. Not a collision, but the draw-it-ourselves view would be a conversation where Claude cannot edit or run anything that today asks | none |
| `--allowedTools`, `--permission-mode acceptEdits`, `dontAsk`, `bypassPermissions`, `auto` | listed options | The answer comes from a rule or a mode chosen in advance, not from a key at the moment: a change of meaning from today, where the person sees each question | the injected settings and options path |
| A PermissionRequest hook returning `behavior` allow or deny | "PermissionRequest hook returns a decision object (`behavior` allow\|deny, ...)" | The hook would print a decision. Today's hook prints nothing. If it printed only after the person pressed a key in a haetty-drawn dialog, the key is the person's, but the hook is then the thing that answers: the rule's text ("haetty ... never answer them") would need the person's reading | hook output rule (`report.rs`); permission-prompt path |
| `--permission-prompt-tool mcp__server__tool` | "Specify an MCP tool to handle permission prompts in non-interactive mode" | haetty's MCP server is read-only and by rule never answers a permission question; the tool would be the one that does. The result format of such a tool is **not documented in the pages read** | the MCP server's rule; IPC role checks (an answer path with `Origin::Human` only); the permission path |
| PreToolUse `permissionDecision` allow, deny, ask or defer | "defer is for integrations that run claude -p as a subprocess and read its JSON output, such as an Agent SDK app or a custom UI built on top of Claude Code" | This is the documented way for exactly (b). The hook prints JSON (a protected output rule), and how a deferred call is resumed is not in the pages read | hook output rule; permission-prompt path |

Every way that gives the person a question to answer needs one of the protected areas changed, and one of them
(the prompt tool) needs the fixed rule itself read differently. That is a decision for the person, not something a stage
may do on its own authority (CLAUDE.md: "only a key the person pressed in the window answers one"). The IDE
integration's `openDiff` (§13.9) is the nearest precedent already in the code: Claude Code asks and Claude Code's own
dialog stays; the window's `a` and `d` are the person's keys answering through Claude Code's own protocol. That path
exists only for an interactive Claude Code that shows its own question.

Authentication in (b): the person's own installed unmodified `claude`, never the token, as above. What is unsettled is
the policy question of 17.3.2, not the mechanics.

## 17.4 Comparison, recommendation, what would change it

| | (a) diff panel beside the tab | (b) headless Claude, haetty draws all |
|---|---|---|
| What the person gets | a docked side-by-side diff with numbers and syntax colours, live from hooks and git, in the wide window; the overlay and the inline form stay | haetty's own conversation view with diffs the way haetty draws them everywhere, not only beside Claude Code's tab |
| Cost | syntax scanner (i) ~600–900 lines estimated, dock layout in the window code ~500 lines estimated (both estimates, not measured) | the whole interface of §17.3.1, and every Claude Code release after it |
| Risk | low: observes only; the resize happens only on the person's key | high: policy not settled for a subscription; every question path is protected |
| Policy | nothing new: runs and observes the user's unmodified `claude` as now | **not settled** for subscription login (§17.3.2); API key is the page's own route |
| Protected areas touched | DESIGN §2 sentences (§17.5) and one read of the attention state (DF-3); no hook, IPC or permission-path change | hook output rule or the MCP server's rule, IPC role checks, the permission path, "arguments unchanged" |
| Windows | the same cell drawing; `git.exe` already used; frames and the `.ps1` twin on the Windows PC | a second child-process path and the same drawing, unverified |
| Remote tabs | works through the existing queries; nothing runs locally | the headless child would run on the remote and the stream would cross the bridge: a new kind of session in the daemon |

**Recommendation: (a), built as an extension of the overlay.** It answers the wish the person named (a diff seen beside
the chat, side by side, numbered and coloured) with the data haetty already has, without a new dependency in the first
step and without touching a rule about permissions. (b) is not recommended now: the policy for a subscription is not
settled by the pages read, the permission rule would have to be reread or protected paths opened, and the upkeep is the
whole interface of Claude Code.

What would change the recommendation:

- Anthropic states in writing that a program spawning the user's own `claude -p` under that user's subscription is
  ordinary use, **and** the person decides that a haetty-drawn question dialog counts as "a key the person pressed in the
  window". Then (b) can be designed in earnest, starting with HL0 below.
- Syntax colours cannot be had within the dependency rule (the scanner (i) too weak, (ii) over +1 MB): then (a) ships
  without colours first, and the dependency is the person's decision with numbers.
- The person works mostly in windows narrower than 222 columns: the dock is rarely possible, and the better step is
  in the overlay (colours, "this turn", the task's base) without the dock.

## 17.5 What a later build needs approved

DESIGN §2 (`docs/design/01-principles-and-outer.md`) is protected and not edited here. These are the sentences a build
would need approved, each with its reference frames (a change to §2 goes in a commit that says "DESIGN §2 change,
approved"):

1. §2.1, the diff overlay sentence: "its added and removed tints are the only colours it brings, and only while it is
   open." Syntax colours add colours, so this sentence changes (DF1). Frames of `diff`-family stay the same only if the
   colours are off; the diff frames in `docs/look/` and the reference frames that show the overlay change.
2. §2.1, a new sentence for the docked panel: opened and closed only by the person's key or click; the program's grid
   narrows by the panel's width exactly as by the sidebar; no event opens or moves it; the layout sentence "Events never
   change the layout" stays and is the test of it (DF2). New frames: `diff-dock` (wide window, split), `diff-dock-stacked`,
   `diff-dock-narrow` (overlay, as before), a docked panel beside the sidebar, three themes.
3. §2.2, "the diff view tints added/removed lines with colours 2/1": the colours of the theme used by the scanner
   (DF1). "Idle screen shows no accent colour": syntax colours show only while a diff is on screen; the idle-screen
   grey-only check stays.
4. §2.5, "Colours: ... no new colour" in the inline form: the first build leaves the inline form without syntax colour
   (it stays as PD approved); whether the inline form gets them is a separate answer (DF1-b).
5. Reference frames: the existing `diff*` and `inline-diff*` frames are re-recorded only if colours default on; with the
   setting off by default they stay byte-identical, which a stage can check (the vtdiff and frame check pass unchanged).
6. The permission path (DF-3): the focused panel returning the keyboard while a question is asked.

Not protected, and needing no approval: the scanner as code, the `GetGitDiff` queries already in the protocol, the
poll, the new views ("this turn", "since the task's base") if they use existing queries; a new query variant
(`GetGitDiff` with a base) is a protocol change to the read-only query line and is listed under DF3.

## 17.6 Draft stages (not in STAGES.md until the person decides)

Written in the form of `docs/STAGES.md`; PQ's common rules apply to each. None is started; each starts only after the
person has answered the decisions in §17.7. Order if (a) is chosen: DF1, DF2, DF3, DF4.

### DF1. Syntax colours in the diff screens (point 1)

Scope
- The scanner (way (i), §17.2.3) in `haetty-gui` as one module with the single entry `colour_of`; ten language families
  by extension (Rust, C and C++, Python, JavaScript and TypeScript, shell, JSON, TOML and YAML, Markdown, Go, Java), the
  rest uncoloured; the colours from the theme (§17.2.3); only in the overlay and, later, the dock.
- Setting `diff-syntax = on | off` (default `off` until the person has looked; the settings panel's Claude Code group).
- The measurement of way (ii) on a branch: stripped sizes of both targets before and after, the Windows cross build,
  build time; the numbers go in the record. Nothing merged from the branch.
- The inline form is not changed.

Approvals needed: DESIGN §2 change (items 1 and 3 of §17.5) with reference frames in the same commit; a dependency only
if the person chooses (ii) after seeing the numbers (STAGES PQ rule: over +1 MB for the two targets, not added).

Tests: unit tests per language (a string, a comment spanning lines, a nested quote, a line over the limit); the
overlay's draw test with colour on and off (off is byte-identical to today); the idle-screen grey-only check (5/5);
reference frames for three themes; `scripts/e2e/diff.sh` with a coloured file; its Windows twin written for the Windows
PC (PW line).

Stop when: the scanner needs more than ~1000 lines for the ten families; the frame check differs with the setting off;
a colour is not readable in one of the three themes (recorded, not adjusted by hand).

### DF2. The docked diff panel (point 1)

Scope
- `diff-dock = auto | off` (default `off`); with `auto` Ctrl+Shift+D docks the same `DiffView` when the window leaves at
  least 80 program columns and at least `diff-split-cols` panel columns, else opens the overlay (§17.2.1–17.2.2).
- The program's grid narrows by the panel's width as it does for the sidebar; one resize on opening and on closing; no
  resize from an event.
- `focus_diff` action and its chord from the key table; the keys in the panel as in the overlay; the mouse wheel and
  clicks without focus; the sidebar's file click shows that file in the panel.
- The panel never takes the keyboard while a permission is asked and gives it back at once if it has it (read of
  attention only).

Approvals needed: DESIGN §2 change (items 2 and 5 of §17.5) with reference frames; the permission path (DF-3, §17.5 item
6): a protected-area commit of its own, "protected area, approved", limited to reading attention and `asking` for the
focus rule; no change to the attention state, the input hold, the hooks or the roles.

Tests: layout unit tests (every row of the §17.2.1 table at its edge widths); resize log: 0 lines while a diff changes,
exactly one on opening and one on closing; `tests/permission.rs` gets cases: a question arriving while the panel is
focused (the keyboard goes to the program, the mark and the hold unchanged), a question arriving with the panel docked
and unfocused, `diff-after-edit` on with the panel docked (no layout change); Xvfb e2e `diff-dock.sh`; reference frames
(wide, stacked, narrow = overlay, with the sidebar, three themes); idle CPU and key-to-screen latency with the panel
docked (before and after).

Stop when: opening the panel changes the bytes Claude Code receives other than the resize; any permission test fails;
the program's redraw on resize shows a defect in Claude Code's full-screen renderer that the person must look at
(recorded with frames, no workaround).

### DF3. A live panel and more sources (point 1, point 3)

Scope
- Refresh: the panel asks `GetGitDiff` again at once when the daemon's patch generation or the file list changes, and
  every 3 s while docked; nothing while closed; the scroll position and the shown file are kept.
- New views: "this turn" (the hooks' patches since the last UserPromptSubmit), "since the task's base" for a worker in a
  task worktree (the base branch recorded for `haetty merge`), keeping last edit, vs HEAD and working tree.
- Files changed by Bash appear in the panel's file list from git, marked as not seen by the hooks.
- Remote tabs: the same queries through the bridge; a protocol change only if "since the base" needs a new field on
  `GetGitDiff` (read-only query line).

Approvals needed: none for the poll and "this turn"; a read-only protocol addition for "since the base" is reported with
the protocol number.

Tests: unit (the view of a turn with more than 64 edits says so); a daemon test with a real repository and a
worktree; the remote case through a bridge test; the poll's cost (CPU with the panel docked and idle, 3 s period)
against the idle budget; a Windows twin.

Stop when: the poll's idle CPU is above the existing idle budget (design/08 §10.3 and §3.4); the git read exceeds its 3 s
limit on the repository of this project.

### DF4. Windows and remote checks (point 1, point 2)

Scope: the Windows frames and `diff-dock.ps1`, `diff-syntax.ps1`; the remote case from a Windows window (`ssh.exe`) and
from Linux; the person's real-mouse and HiDPI look (person-checks 38–39 extended with the dock). Lines added to PW's
list in HANDOFF.

Approvals needed: none. Done on the Windows PC's branch (`windows/<date>-<stage>`); kramers merges.

Stop when: a frame differs beyond the approved change (recorded with a difference image, not updated).

### HL0. Headless Claude Code: the open questions (research, only if the person wants (b) explored)

Not recommended now (§17.4). If asked for: one session, no product code, no new dependency.
- What the pages left open, settled by reading and by up to three short real runs of a dev instance's own `claude -p
  --output-format stream-json` (Haiku, a test repository, no permission question answered by a tool): which
  authentication plain `claude -p` uses; whether the stream carries an Edit's old and new text; the format of the
  permission prompt tool's result; how a PreToolUse `defer` resumes.
- A table of what the TUI gives that (b) would draw (§17.3.1), each with its source in the output.
- The person writes to Anthropic about subscription use; the answer, with its date, goes to the record. No stage after
  this one is written before that answer.

Approvals needed: up to three real Claude Code runs (STAGES "real runs" rule); no protected area.

Stop when: a run would need an answer to a permission question from a tool or from the stage; any page or answer says a
program of this kind is not allowed for a subscription (the record says so and (b) is closed).

## 17.7 What the person decides

Numbered from 1 for this document; to be moved to `docs/waiting-for-person.md` by the coordinator.

1. **Which way:** (a) a diff panel beside the tab, (b) headless Claude, (c) neither yet. **Recommendation: (a).**
2. **How the panel relates to the overlay:** (a) extend, one `DiffView` with a docked host and the overlay as the
   fallback; (b) replace the overlay; (c) a third, separate code path. **Recommendation: (a).** Stages DF2.
3. **Syntax colours:** (a) a scanner written in haetty first, a crate measured beside it; (b) a crate at once; (c) no
   colours. **Recommendation: (a).** Stage DF1. The size rule is +1 MB for both targets (STAGES PQ).
4. **The permission rule for the docked panel:** the panel reads attention and returns the keyboard to the program
   while a question is asked (DF-3, a protected-area commit of its own); or the panel never takes the keyboard at all
   (mouse only, no `focus_diff`). **Recommendation: the first**, with the tests of DF2; the second needs no approval and
   is the fallback.
5. **DESIGN §2 changes** (§17.5 items 1–5) and their reference frames, for DF1 and DF2. **Recommendation: approve with
   the stage that builds them**, one commit each ("DESIGN §2 change, approved").
6. **(b) and Anthropic:** if (b) is still wanted, whether the person asks Anthropic in writing about subscription use;
   no agent does. **Recommendation: not now.**
7. **The default of `diff-dock` and `diff-syntax`:** `off` until the person has looked, then `auto` and `on` in a later
   commit. **Recommendation: `off`.**
