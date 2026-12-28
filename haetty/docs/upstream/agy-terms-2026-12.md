# agy: the terms and haetty's way (2026-12-27)

Two pages were read on 2026-12-27 in the built-in browser by the session itself: https://antigravity.google/terms
("Google Antigravity Additional Terms of Service") and https://antigravity.google/docs/faq. This document paraphrases
them. It is the session's reading, not legal advice, and the person decides whether haetty's way is acceptable. Nothing
was installed, run or signed in to.

## What the two pages say

Forbidden:

- (a) Using the entitlements or credentials (OAuth tokens) that come with an Antigravity account directly in third-party
  software outside the official runtime.
- (b) Modifying or bypassing the runtime, including turning the harness into a raw model proxy for an outside agent loop
  or an inference backend.
- (c) Sharing, pooling or reselling entitlements across users.

Permitted: running the unmodified harness through its supported interfaces. The pages list wrapping it with a
third-party interface (for example over ACP), calling it as a tool or subagent, its headless CLI mode, and configuring
it through the supported customization and extension mechanisms: custom agents, MCP servers, skills, rules, hooks,
plugins and supported prompt extensions.

The FAQ repeats both lists under a question about using third-party software (it names Hermes, OpenClaw, OpenCode and
Claude Code) with an Antigravity account, and says that the unmodified CLI in headless mode (`agy -p`), also as a tool
or subagent of another harness, is allowed, while a raw model proxy and account sharing are not.

Other points: Google records interactions (user data, interaction data, metadata) while the service runs, with a
telemetry switch in the settings. The sanction for a breach is suspension of Antigravity access, with an appeal path,
and the pages say the wider Google account is not affected. The governing documents are Google's Terms of Service, these
additional terms and the Privacy Policy; business or GCP access follows the administrator's terms.

Not addressed by either page: a terminal emulator reading the escapes the CLI writes; reading the CLI's session or
transcript files on disk; a third program reading a hook's stdin.

## haetty's way against the terms

| What haetty does | Terms | Reading |
|---|---|---|
| Runs the unmodified `agy` in an ordinary tab; the person starts it and signs in | permitted: running the unmodified harness through supported interfaces | no change to agy; haetty is the terminal around it |
| Learns the state from the person's own `hooks.json` lines, which call `haetty program-hook agy` | permitted: hooks are named among the supported extension mechanisms | the person adds the lines by hand; haetty never writes them |
| Never reads, copies or moves tokens, keyring entries or anything under `~/.gemini` | forbidden (a) avoided | the hook's stdin is read only for the event name and the `fullyIdle` and `error` fields; no token is in it |
| Sends no input to agy, relays no model, answers no permission question | forbidden (b) avoided | haetty only reads; there is no proxy and no inference backend |
| Does not share, pool or resell any account | forbidden (c) avoided | one person, their own login |

## Not built because the terms do not settle it

- **The status line.** The terms do not name `statusLine` among the supported mechanisms, and its input carries the
  account email, the quota and the plan tier. Its `tool_confirmation_pending` is the only sign of a permission question,
  so without it agy never shows "asks" in haetty. Recorded for the person: if the person wants "asks" for agy, this is
  the choice, and the person decides.
- **Reading transcripts or the conversation database.** The pages say nothing on a third program reading
  `transcript.jsonl` or the SQLite store, and the files sit under `~/.gemini`, next to credentials.
- **OSC 9;4.** agy writes progress with it. The pages do not address a terminal reading it, and it gives only
  "busy or not", which the hooks already give. Not read.

If the person finds any row above too uncertain, the fallback is to turn the setting `programs` off; nothing else of
haetty depends on it.
