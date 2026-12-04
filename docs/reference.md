# Configuration and security

Every config.toml key, phrases and replies, and what keeps assist safe. The index of all documentation is [README.md](README.md).

## Contents

- [Configuration](#configuration)
- [Phrases and replies](#phrases-and-replies)
- [Security](#security)

## Configuration

assist reads one TOML file, `config.toml`:

- Windows: `%APPDATA%\assist\config\config.toml`
- Linux: `~/.config/assist/config.toml`
- Phone: `config.toml` in the app's files (see [Android app](phone.md#the-phones-config))
- Or any file with `--config <file>`

Every section is optional; without a file assist runs with the defaults below. Unknown
sections and keys are errors that name the problem, so a typo never passes silently. A
starting point with comments is [`config/config.example.toml`](../config/config.example.toml).

The dashboard's Settings tab edits some of these keys and keeps your comments.

Durations are a number with `s`, `m`, `h` or `d`: `30s`, `10m`, `2h`, `1d`.

### Sections

| Section | What |
| --- | --- |
| [`config_version`](#config_version) | The format version |
| [`[apps]`](#apps) | Apps you can open and close by name |
| [`[scripts]`](#scripts) | Named scripts for "run <name>" |
| [`[pipes]`](#pipes) | Saved pipes |
| [`[contacts]`](#contacts) | Names and numbers for calls and texts |
| [`[commands.<name>]`](#commandsname) | Per command: always ask, own questions |
| [`[policy]`](#policy) | Overrides of the trust and confirmation table |
| [`[lanes]`](#lanes) | How many jobs run at once |
| [`[jobs]`](#jobs) | Timeouts, output and history limits |
| [`[search]`](#search) | The search engine |
| [`[server]`](#server) | Where the daemon listens |
| [`[persona]`](#persona) | The assistant's name, how it addresses you, the wake word |
| [`[voice]`](#voice) | Voiceprint threshold, awake window |
| [`[replies]`](#replies) | Your wording for any reply |
| [`[sources.telegram]`](#sourcestelegram) | The Telegram bot |
| [`[webhooks]`](#webhooks) | HTTP calls that start saved pipes |
| [`[notifications]`](#notifications) | Which phone apps' notifications assist sees |
| [`[ai]`](#ai) | The optional AI model |
| [`[plugins.<name>]`](#pluginsname) | MCP servers whose tools become commands |
| [`[net]`](#net) | Where the network tools may point |
| [`[mqtt]`](#mqtt) | MQTT broker: Home Assistant and facts |
| [`[[schedules]]`](#schedules-triggers-proactive-autopilot) | Timed saved pipes |
| [`[[triggers]]`](#schedules-triggers-proactive-autopilot) | Saved pipes on facts or folder changes |
| [`[proactive]`](#schedules-triggers-proactive-autopilot) | Messages it sends unasked |
| [`[autopilot]`](#schedules-triggers-proactive-autopilot) | Standing goals |

### config_version

```toml
config_version = 1
```

Default `1`, the only version so far.

### [apps]

```toml
[apps]
firefox  = { windows = "firefox.exe", linux = "firefox", android = "org.mozilla.firefox" }
code     = { windows = "code.cmd", linux = "code" }
notes    = "C:/Tools/notes.exe"
```

The key is the name you say ("open code"). The value is a program name or path, or a table
with one per OS (`windows`, `linux`, `android`). On Windows, the installed apps are added
automatically; entries here win on a clash. On the phone, its launcher apps are added by
label.

### [scripts]

```toml
[scripts]
backup = { windows = "C:/scripts/backup.ps1", linux = "~/scripts/backup.sh" }
build  = { run = "cargo build", lane = "background" }
deploy = "just deploy"
```

The key is the name ("run backup"). The value is a command string, or a table with `run` or
per-OS commands, and an optional `lane` (`interactive`, the default, or `background`).
The command goes to the shell as written, so quote paths with spaces. Scripts ask before
they run.

### [pipes]

```toml
[pipes]
errors = { run = "run build | filter error | save build-errors.txt", retry = 1 }
```

| Key | Default | What |
| --- | --- | --- |
| `run` | required | The pipe, as you would type it |
| `retry` | `0` | Extra tries when it fails (at most 10), 2 s apart |
| `on_error` | none | A pipe or saved pipe name to run when the last try failed |
| `if` | none | A condition over facts; skipped when false |
| `unattended` | `false` | May start from schedules, triggers and goals |

Details in [Pipes and automation](guide.md#saved-pipes).

### [contacts]

```toml
[contacts]
mom = "+15551234567"
"Dr Rao" = "+15557654321"
```

Names for "call ..." and "text ...". On the phone, the address book is added; entries here
win on a clash. On the computer the paired phone's contact names are added too (the numbers
stay on the phone). Names match loosely, so small misspellings still find the contact, and
assist asks which one when several are close.

### [commands.<name>]

```toml
[commands.send_sms]
risky = true
ask.text = "What should the message say?"
```

| Key | Default | What |
| --- | --- | --- |
| `risky` | `false` | Always ask before running this command, from anywhere |
| `ask.<slot>` | the phrase file's question | The question for a missing slot |

`<name>` is a command name from [Commands](guide.md#commands) (`open_app`, `run_script`, ...).
An unknown name is an error.

### [policy]

```toml
[policy]
shell = { owner_remote = "deny" }
"fs.write" = { local = "allow" }
```

Replaces cells of the default table: per capability, per trust level, `allow`, `confirm` or
`deny`. Capability names with a dot need quotes. The table and the names are in
[Security](#the-policy-table).

### [lanes]

```toml
[lanes]
interactive = 2
background = 3
```

How many jobs (or pipes) run at once per lane. Background jobs run at low OS priority.
Defaults: `interactive = 2`, `background = 3`. Changes apply after a restart.

### [jobs]

```toml
[jobs]
timeout = "10m"
output_tail_kb = 64
retention_days = 7
log_cap_mb = 500
```

| Key | Default | What |
| --- | --- | --- |
| `timeout` | `10m` | A job running longer is stopped (`timed_out`) |
| `output_tail_kb` | `64` | Output kept for `assist job log` and the dashboard |
| `retention_days` | `7` | Finished jobs and logs kept this long |
| `log_cap_mb` | `500` | Job logs kept up to this size; the oldest go first |

### [search]

```toml
[search]
url = "https://duckduckgo.com/?q={query}"
```

An `http://` or `https://` URL with `{query}` where the encoded search goes.

### [server]

```toml
[server]
bind = "127.0.0.1:7720"
```

The daemon's address. Only loopback addresses are accepted. Change the port if 7720 is
taken.

### [persona]

```toml
[persona]
name = "Bee"
address = "Prime"
wake_word = ""
```

| Key | Default | What |
| --- | --- | --- |
| `name` | `Bee` | The assistant's name |
| `address` | `Prime` | What it calls you, in `{address}` of replies; `""` for nothing |
| `wake_word` | `""` | The wake phrase. Empty means "hey <name>", "okay <name>" or "ok <name>". A longer word (`"bumblebee"`) helps when a short name wakes it by mistake |

### [voice]

```toml
[voice]
speaker_threshold = 0.35
awake = "60s"
```

| Key | Default | What |
| --- | --- | --- |
| `speaker_threshold` | `0.35` | How close (0 to 1) a voice must be to your voiceprint for a spoken "yes" to confirm. Raise it if others get through, lower it if you do not |
| `awake` | `60s` | After a request, follow-ups in this time need no wake phrase |

### [replies]

```toml
[replies]
cancelled = "Stopped, {address}."
not_understood = "Say that again?"
```

Rewords any reply. The keys and default texts are in
[`config/phrases/en/replies.toml`](../config/phrases/en/replies.toml); see
[Phrases and replies](#rewording-replies).

### [sources.telegram]

```toml
[sources.telegram]
enabled = false
allowed_user_ids = []
shell = false
```

| Key | Default | What |
| --- | --- | --- |
| `enabled` | `false` | Run the Telegram bot; needs the secret `telegram_bot_token` |
| `allowed_user_ids` | `[]` | Telegram user ids allowed to use it; everyone else is ignored |
| `shell` | `false` | Allow shell commands and scripts from Telegram (they still ask first) |

Changes apply after a restart. See [Telegram](integrations.md#telegram).

### [webhooks]

```toml
[webhooks]
downloads = { run = "sort-downloads" }
```

`POST /hook/<name>` with `Authorization: Bearer <token>` starts the saved pipe `run`, which
must be marked `unattended`. The token is the secret `webhook_<name>`. Names use `a-z`, `0-9`,
`_` and `-`. See [Pipes and automation](guide.md#webhooks).

### [notifications]

```toml
[notifications]
apps = ["com.whatsapp", "org.telegram.messenger", "com.google.android.apps.messaging"]
mirror = true
```

In the phone's config. Only notifications from these Android package names reach assist;
the default is none, so one-time codes and bank messages stay out unless you list their app.

| Key | Default | What |
| --- | --- | --- |
| `apps` | `[]` | Package names whose notifications assist keeps (the newest 50) |
| `mirror` | `true` | Also send them to the paired computer while connected |

See [Android app](phone.md#notifications).

### [ai]

```toml
[ai]
enabled = false
url = "http://localhost:11434/v1"
model = "llama3.2:3b"
key = ""
timeout = "60s"
rephrase = false
memory = true
```

| Key | Default | What |
| --- | --- | --- |
| `enabled` | `false` | Send sentences no phrase matched to the model |
| `url` | `http://localhost:11434/v1` | An OpenAI-compatible API base: https, or http on this machine |
| `model` | `llama3.2:3b` | The model name |
| `key` | `""` | The secret with the API key; empty for none |
| `timeout` | `60s` | Longest wait for one answer |
| `rephrase` | `false` | Reword plain replies in the persona's voice |
| `memory` | `true` | Send the matching memory records (at most 5) with a request |

See [AI](integrations.md#ai-optional).

### [plugins.<name>]

```toml
[plugins.github]
command = ["github-mcp-server", "stdio"]
sha256 = "<hex sha256 of the program>"
capabilities = ["read", "send"]
secrets = { GITHUB_TOKEN = "github" }
tools = []
```

| Key | Default | What |
| --- | --- | --- |
| `command` | required | The program and its arguments |
| `sha256` | required | The program file's sha256; a changed file is not started |
| `version` | `""` | For your notes |
| `capabilities` | required | What its tools may do (at least one) |
| `secrets` | `{}` | Environment variable -> secret name |
| `tools` | `[]` | The tools to offer; empty for all |

See [Plugins](integrations.md#plugins-mcp).

### [net]

```toml
[net]
scan_scope = ["192.168.1.0/24", "test.lan"]
wordlist = "C:/tools/wordlists/common.txt"
```

| Key | Default | What |
| --- | --- | --- |
| `scan_scope` | `[]` | Networks (`a.b.c.d/n`, IPv6 too), addresses and host names you own or may test; empty refuses every scan |
| `wordlist` | `""` | The word list file `fuzz` tries |

See [Commands](guide.md#network-tools-your-own-networks-only).

### [mqtt]

```toml
[mqtt]
enabled = true
host = "192.168.1.10"
port = 1883
user = "assist"
password = "mqtt"
node = ""
discovery_prefix = "homeassistant"
facts = ["home/+/temperature"]
```

| Key | Default | What |
| --- | --- | --- |
| `enabled` | `false` | Connect to the broker |
| `host` | `""` | The broker's host name or address (needed when enabled) |
| `port` | `1883` | The broker's port (plain MQTT) |
| `user` | `""` | The broker user, if it needs one |
| `password` | `""` | The secret that holds the password |
| `node` | `""` | This assistant's name on the broker; empty for the computer's name |
| `discovery_prefix` | `homeassistant` | Home Assistant's discovery prefix |
| `facts` | `[]` | Topics (`+`, `#` allowed) whose messages become facts `mqtt.<topic>` |

See [Home Assistant](integrations.md#mqtt-and-home-assistant).

### Schedules, triggers, proactive, autopilot

These sections are described with examples in [Pipes and automation](guide.md#pipes-and-automation):

```toml
[[schedules]]
run = "errors"             # a saved pipe marked unattended
at = "07:30 mon-fri"       # or every = "1h"
missed = "skip"            # or "run"

[[triggers]]
run = "errors"
on = "node.battery < 20"   # or watch = "~/Downloads"

[proactive]
quiet_hours = "23:00-07:00"
max_per_hour = 4
sink = "speak"             # or "notify"

[[proactive.rules]]
name = "background failed"
on = "job.failed and job.lane == 'background'"
say = "{address}, {title} failed."
every = "10m"

[autopilot]
enabled = false

[[autopilot.goals]]
name = "nightly-errors"
objective = "Collect build errors every night"
run = "errors"
trigger = { at = "02:00" }
allow = ["run_script", "filter", "save"]
budget = { jobs_per_day = 20, max_runtime = "10m" }
expires = "2026-12-31"
```

### Checking a config

`assist shell` and `assist serve` load the config first and stop with the reason if
something is wrong: the file, the key and what was expected (for example an unknown field
`timout` in `[jobs]`, or a saved pipe that names an unknown command).

`assist run --explain <text>` shows how a sentence is understood with the current config.

## Phrases and replies

assist understands sentences through phrase files: TOML files that list each command, its
slots and the ways of saying it. The built-in English ones are in
[`config/phrases/en/`](../config/phrases/en/) and are built into the program. You can add
your own, override the built-in ones, and reword every reply.

### A phrase file

```toml
[send_sms]
slots   = { contact = "list:contacts", text = "text" }
ask     = { contact = "To whom?", text = "What's the message?" }
confirm = "Text {contact}: {text}?"
reply   = "Sending."
phrases = [
    "(send (a)? (message|text|sms)|text|message) (to)? .contact. ((saying|that) .text.)?",
]
```

| Key | What |
| --- | --- |
| `[name]` | The command. It must be a command assist has (see [Commands](guide.md#commands)) |
| `slots` | Slot name to type, see below |
| `phrases` | The ways of saying it |
| `ask` | The question per slot when it is missing; without one assist asks "Which <slot>?" |
| `confirm` | The confirmation question, with slot values filled in |
| `reply` | What it says when the command starts |

### Phrase syntax

| Syntax | Means | Example |
| --- | --- | --- |
| `word` | That word | `call` |
| `a\|b` | Either | `call\|ring` |
| `( )` | A group | `(send a message\|text)` |
| `?` | The thing before it is optional | `(the)?` |
| `.name.` | A slot | `.contact.` |

Matching ignores case and punctuation. When several phrases match, the one with the most
literal words wins. When the sentence as said matches nothing, assist tries again without
filler words at the start and end ("okay so can you", "please").

### Slot types

| Type | Matches | Example |
| --- | --- | --- |
| `list:apps` | A name from `[apps]` and the found apps | `open .app.` |
| `list:contacts` | A name from `[contacts]` and the address book | `call .contact.` |
| `list:scripts` | A name from `[scripts]` | `run .script.` |
| `list:pipes` | A name from `[pipes]` | `run .pipe.` |
| `list:rules` | A proactive rule name | `mute .rule.` |
| `number` | A number, digits or words ("forty") | `volume .level.` |
| `text` | Any text | `search .query.` |

List slots match loosely: small misspellings still match, and when a value is close to
several names assist asks "Did you mean A or B?".

### Your own phrases

Put TOML files in the `phrases` folder next to your config:

- Windows: `%APPDATA%\assist\config\phrases\`
- Linux: `~/.config/assist/phrases/`

Every `*.toml` there is read in name order. A command in your file **replaces** the built-in
entry of the same name, so copy the built-in phrases you want to keep:

```toml
# phrases/mine.toml
[open_app]
slots = { app = "list:apps" }
reply = "Opening {app}."
phrases = [
    "(open|launch|start) (the)? .app. (app)?",
    "bring up .app.",
    "fire up .app.",
]
```

Restart the daemon (or the shell) to load hand-edited files.

### Learning from misses

Sentences assist did not understand are kept. In the dashboard's **Commands** tab, under
"Not understood recently", pick the command a sentence meant and save it. assist writes the
phrase to `phrases/user.toml` (copying the built-in entry in first, since a user entry
replaces it) and uses it at once.

To remove a learned phrase, edit `phrases/user.toml` and restart.

### Testing a sentence

```sh
assist run --explain fire up chrome
```

Prints the command, the slots, the readback and the policy decision, without running
anything. The Commands tab has the same test box.

### Rewording replies

Every fixed reply has a key. The defaults are in
[`config/phrases/en/replies.toml`](../config/phrases/en/replies.toml). Override any of them in
`config.toml`:

```toml
[replies]
greeting = "Hi {address}."
cancelled = "Stopped, {address}."
not_understood = "Say that again?"
```

| Placeholder | Filled with |
| --- | --- |
| `{address}` | `[persona] address` |
| `{text}` | What you said, where the reply quotes it |
| `{slot}` | The slot's name, in `missing_slot` |
| `{options}` | The choices, in `did_you_mean` |
| `{source}` | Where a request came from, in `not_allowed` and `other_owner` |
| `{action}` | The readback, in `confirm` |
| `{condition}` | The condition, in `skipped` |

Command replies (`reply` and `confirm` in phrase files) use the command's slots, such as
`{app}` or `{contact}`.

### Adding a language

Only English exists today. A language is a folder of phrase files like `config/phrases/en/`
plus its `replies.toml`; see [development.md](development.md).

## Security

assist can open apps, run commands, call and text. This section explains what keeps that under
your control: who may connect, how much each source is trusted, what asks first, and what is
recorded.

### Who can connect

- **Loopback only.** The daemon listens on `127.0.0.1:7720` (`[server] bind` accepts only
  loopback addresses). Nothing on your network can reach it.
- **The CLI** sends the random token from `<data dir>/token` (readable by your user only).
  Tokens are compared in constant time, and failed attempts are slowed down.
- **The browser** signs in through `assist serve --open`: a one-time code in the link's `#` fragment
  is exchanged for an `HttpOnly`, `SameSite=Strict` session cookie.
- **Host and Origin** are checked on every HTTP and WebSocket request, which stops other
  websites and DNS rebinding.
- **Paired devices** connect over iroh with their own key; the computer accepts only keys it
  paired. An unknown key may only pair, with a one-time code that works once for 5 minutes.
  See [Devices](phone.md#devices-computer-and-phone-together).
- **Webhooks** (`POST /hook/<name>`) need that hook's own token (the secret
  `webhook_<name>`), are limited to one call a second, and only start a saved pipe marked
  `unattended`; the request body is never read.
- **Revoking** a client in the dashboard's Clients tab disconnects it at once.

### Trust levels

Every request carries where it came from and a trust level:

| Trust | Who |
| --- | --- |
| `local` | The CLI with the token, the dashboard, the phone app used on the phone itself |
| `owner_remote` | A paired device acting on the computer, the computer's requests on the phone, an allowed Telegram user |
| `voice` | A microphone: anyone in the room, a TV included |
| `untrusted` | Content: OCR, transcripts, messages, web pages, AI model proposals |
| `autopilot` | Autopilot goals, running with nobody watching |

A client can lower its own trust (`assist listen` asks for `voice`), never raise it.
Schedules and triggers are unattended: they run only saved pipes marked `unattended` and
can never confirm anything.

### The policy table

Each action declares capabilities. For each capability and trust level the table decides
`allow`, `confirm` or `deny`; the strictest of the action's capabilities wins.

| Capability | Used by | local | owner_remote | voice | untrusted | autopilot |
| --- | --- | --- | --- | --- | --- | --- |
| `read` | search, ocr, screenshot, recall, stop recording | allow | allow | allow | confirm | allow |
| `apps` | open and close apps | allow | allow | allow | confirm | allow |
| `media` | volume, lock | allow | allow | allow | confirm | allow |
| `shell` | `$ cmd`, scripts | confirm (typed `$ cmd`: allow) | confirm | deny | confirm | deny |
| `fs.write` | `save`, file writes | confirm | confirm | confirm | confirm | confirm |
| `delete` | forget, deletes | confirm | confirm | confirm | confirm | confirm |
| `rename.bulk` | rename, undo | confirm | confirm | confirm | confirm | confirm |
| `send` | call, send_sms, send_whatsapp | confirm | confirm | confirm | confirm | confirm |
| `net.scan` | portscan, fuzz, vulnscan | confirm | deny | deny | deny | deny |
| `secrets.write` | setting secrets | allow | deny | deny | deny | deny |
| `config.write` | changing settings | allow | deny | deny | deny | deny |
| `admin` | stop all, revoking clients | allow | deny | deny | deny | deny |
| `record` | microphone and screen recording | allow | confirm | confirm | deny | deny |
| `memory.write` | remember | allow | confirm | confirm | deny | deny |

- The Telegram bot is also denied `shell` (shell commands and scripts) unless
  `[sources.telegram] shell = true`.
- `risky = true` on a command (`[commands.<name>]` or the dashboard) always asks first.
- `[policy]` in the config replaces single cells (see [Configuration](#policy)):
  ```toml
  [policy]
  shell = { owner_remote = "deny" }
  "fs.write" = { local = "allow" }
  ```
- `assist run --explain <text>` shows the decision for a sentence without running it.

### Confirmations

- A confirmation reads back exactly what will run ("Text Mom: running late?", every file of
  a rename, every stage of a pipe), and the "yes" is bound to that plan: nothing else runs on
  it.
- A question expires after 60 seconds.
- A conversation belongs to its client: another client cannot answer it, except you from the
  dashboard's Waiting tab.
- By voice, a "yes" confirms only when it matches your voiceprint (`assist listen --enroll`);
  otherwise it must be confirmed on screen.
- A command the computer runs on the paired phone is confirmed on the computer; the phone
  does not ask again, and runs only its own phone commands.

### Data is never a command

Text from OCR, transcripts, recordings, notifications, messages, web pages and push messages is data. It can
fill a pipe or propose an action, but it never goes back into the matcher, so text on a
screen that says "delete everything" does nothing. A push wake-up carries no content at all.

### Secrets

- Stored in the OS keystore (Windows Credential Manager, Secret Service on Linux), with only
  their names and metadata in `secrets.json`.
- Write-only: you can list names and the last 4 characters, set, replace and delete; nothing
  reads a value back over the wire.
- Values are redacted from job output, logs and the audit log.
- Only local clients may change them.

### Audit log

Every job (who asked, what ran, the decision, the result) and every admin change is written
to `<data dir>/audit/YYYY-MM.jsonl`. Each record holds the hash of the one before, so an edit
or deletion breaks the chain. Secrets are redacted. View it in the dashboard's Audit tab.

### Files and processes

- Everything in the config and data directories is created readable by your user only.
- Stopping a job, or its timeout, kills its whole process tree.
- Input is bounded: input lines, messages (1 MiB frames), job output, histories and queues
  all have limits.
- GPL programs (speech-dispatcher, ffmpeg builds) run as separate processes, never linked.

### MQTT

- A Home Assistant button can only start a saved pipe marked `unattended` that runs without
  a confirmation, like a schedule; message text is never read as a command.
- Facts from topics are only values for conditions.
- Anyone who can publish on the broker can press the buttons: use a broker user for assist
  and broker access rules. The connection is plain MQTT, for a broker on the home network.

### Network tools

`portscan`, `fuzz` and `vulnscan` run only against `[net] scan_scope`, checked before the
tool starts, and have the `net.scan` capability: they always ask on this computer and are
refused from everywhere else, including the AI model and autopilot. Targets are passed after
the tools' options, so a target cannot become an option.

### Plugins (MCP)

- A plugin's program is pinned by sha256 and checked before every start.
- Its tools get only the capabilities granted in config, and the policy decides from those.
- It starts with a clean environment plus only the secrets mapped to it, as a separate
  process; its output is untrusted.

### The AI model

- Off by default (`[ai] enabled`). It only proposes: every proposed command is read back and
  runs only on your yes, even one that would not ask when typed.
- It may propose only commands without the `shell` capability and not denied to
  `untrusted`; a memory suggestion is a `remember` you confirm.
- It never sees secrets; with `memory = true` it gets at most 5 matching memory records.
- A cloud model must be reached over https; every request to it is audited (host and number
  of records, not the text).

### Memory and privacy

- Your own Telegram login (`assist telegram login`) is kept in `telegram.session`,
  user-only; it is full access to the account until `assist telegram logout`. Only the
  CLI can log in or out, and sending always asks first.
- Phone notifications reach assist only from apps listed in `[notifications] apps`; the
  newest 50 are kept in memory, never on disk, and go to the paired computer only with
  `mirror`.
- Notes ("remember ...") stay on the device, are listed with their source, and can be
  forgotten one by one or all at once.
- The voiceprint stays in the data directory.
- Voice is processed on the device; the voice models are downloaded only after you agree.
- With a cloud AI model, unmatched sentences, the conversation's last lines and the matching
  memory records go to that service.
- Network traffic: the iroh link between your devices (end-to-end encrypted, possibly through
  n0's relays), the ntfy push (empty messages), the Telegram Bot API when the bot is on (your
  messages and replies pass through Telegram), web searches you ask for and model downloads.

### Reporting a problem

Found a security issue? Open a private security advisory on the GitHub repository instead of
a public issue.
