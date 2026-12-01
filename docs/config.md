# Configuration

assist reads one TOML file, `config.toml`:

- Windows: `%APPDATA%\assist\config\config.toml`
- Linux: `~/.config/assist/config.toml`
- Phone: `config.toml` in the app's files (see [android.md](android.md#the-phones-config))
- Or any file with `--config <file>`

Every section is optional; without a file assist runs with the defaults below. Unknown
sections and keys are errors that name the problem, so a typo never passes silently. A
starting point with comments is [`config/config.example.toml`](../config/config.example.toml).

The dashboard's Settings tab edits some of these keys and keeps your comments.

Durations are a number with `s`, `m`, `h` or `d`: `30s`, `10m`, `2h`, `1d`.

## Sections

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

## config_version

```toml
config_version = 1
```

Default `1`, the only version so far.

## [apps]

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

## [scripts]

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

## [pipes]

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

Details in [automation.md](automation.md#saved-pipes).

## [contacts]

```toml
[contacts]
mom = "+15551234567"
"Dr Rao" = "+15557654321"
```

Names for "call ..." and "text ...". On the phone, the address book is added; entries here
win on a clash. On the computer the paired phone's contact names are added too (the numbers
stay on the phone). Names match loosely, so small misspellings still find the contact, and
assist asks which one when several are close.

## [commands.<name>]

```toml
[commands.send_sms]
risky = true
ask.text = "What should the message say?"
```

| Key | Default | What |
| --- | --- | --- |
| `risky` | `false` | Always ask before running this command, from anywhere |
| `ask.<slot>` | the phrase file's question | The question for a missing slot |

`<name>` is a command name from [commands.md](commands.md) (`open_app`, `run_script`, ...).
An unknown name is an error.

## [policy]

```toml
[policy]
shell = { owner_remote = "deny" }
"fs.write" = { local = "allow" }
```

Replaces cells of the default table: per capability, per trust level, `allow`, `confirm` or
`deny`. Capability names with a dot need quotes. The table and the names are in
[security.md](security.md#the-policy-table).

## [lanes]

```toml
[lanes]
interactive = 2
background = 3
```

How many jobs (or pipes) run at once per lane. Background jobs run at low OS priority.
Defaults: `interactive = 2`, `background = 3`. Changes apply after a restart.

## [jobs]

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
| `output_tail_kb` | `64` | Output kept for `assist log` and the dashboard |
| `retention_days` | `7` | Finished jobs and logs kept this long |
| `log_cap_mb` | `500` | Job logs kept up to this size; the oldest go first |

## [search]

```toml
[search]
url = "https://duckduckgo.com/?q={query}"
```

An `http://` or `https://` URL with `{query}` where the encoded search goes.

## [server]

```toml
[server]
bind = "127.0.0.1:7720"
```

The daemon's address. Only loopback addresses are accepted. Change the port if 7720 is
taken.

## [persona]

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

## [voice]

```toml
[voice]
speaker_threshold = 0.35
awake = "60s"
```

| Key | Default | What |
| --- | --- | --- |
| `speaker_threshold` | `0.35` | How close (0 to 1) a voice must be to your voiceprint for a spoken "yes" to confirm. Raise it if others get through, lower it if you do not |
| `awake` | `60s` | After a request, follow-ups in this time need no wake phrase |

## [replies]

```toml
[replies]
cancelled = "Stopped, {address}."
not_understood = "Say that again?"
```

Rewords any reply. The keys and default texts are in
[`config/phrases/en/replies.toml`](../config/phrases/en/replies.toml); see
[phrases.md](phrases.md#rewording-replies).

## [sources.telegram]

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

Changes apply after a restart. See [telegram.md](telegram.md).

## [webhooks]

```toml
[webhooks]
downloads = { run = "sort-downloads" }
```

`POST /hook/<name>` with `Authorization: Bearer <token>` starts the saved pipe `run`, which
must be marked `unattended`. The token is the secret `webhook_<name>`. Names use `a-z`, `0-9`,
`_` and `-`. See [automation.md](automation.md#webhooks).

## [notifications]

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

See [android.md](android.md#notifications).

## [ai]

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

See [ai.md](ai.md).

## [plugins.<name>]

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

See [plugins.md](plugins.md).

## [net]

```toml
[net]
scan_scope = ["192.168.1.0/24", "test.lan"]
wordlist = "C:/tools/wordlists/common.txt"
```

| Key | Default | What |
| --- | --- | --- |
| `scan_scope` | `[]` | Networks (`a.b.c.d/n`, IPv6 too), addresses and host names you own or may test; empty refuses every scan |
| `wordlist` | `""` | The word list file `fuzz` tries |

See [commands.md](commands.md#network-tools-your-own-networks-only).

## [mqtt]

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

See [home-assistant.md](home-assistant.md).

## Schedules, triggers, proactive, autopilot

These sections are described with examples in [automation.md](automation.md):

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

## Checking a config

`assist shell` and `assist serve` load the config first and stop with the reason if
something is wrong: the file, the key and what was expected (for example an unknown field
`timout` in `[jobs]`, or a saved pipe that names an unknown command).

`assist explain <text>` shows how a sentence is understood with the current config.
