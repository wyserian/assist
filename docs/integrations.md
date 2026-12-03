# Integrations

Optional extras: an AI model, MCP plugins, Telegram and Home Assistant. The index of all documentation is [README.md](README.md).

## Contents

- [AI (optional)](#ai-optional)
- [Plugins (MCP)](#plugins-mcp)
- [Telegram](#telegram)
- [MQTT and Home Assistant](#mqtt-and-home-assistant)

## AI (optional)

assist works without any AI: commands come from phrases. You can add an AI model for what
no phrase matches. It then chats back, proposes a command, or suggests something to
remember. It is off by default.

What the model can and cannot do:

- It only **proposes**. A proposed command is read back and runs only when you say yes, even
  a command that would not ask when typed.
- It may propose only commands from a menu: never shell commands or scripts, and nothing the
  policy denies to an untrusted source (recording, settings, secrets, ...).
- It never sees secrets. With `memory = true` it gets the few memory records that match the
  request (at most 5), nothing else.
- Its words are data: they are shown and spoken, never run.

### Set it up

assist talks to any **OpenAI-compatible** chat API: a local model with Ollama, or a cloud
service.

#### Local, with Ollama (private, free)

1. Install [Ollama](https://ollama.com) and pull a small model:
   ```sh
   ollama pull llama3.2:3b
   ```
2. In `config.toml`:
   ```toml
   [ai]
   enabled = true
   url = "http://localhost:11434/v1"
   model = "llama3.2:3b"
   ```
3. Restart `assist serve`. It prints `AI is on: llama3.2:3b at localhost:11434.`

A 3B model on a laptop without a GPU takes several seconds per answer.

#### Cloud (fast; requests leave the computer)

```toml
[ai]
enabled = true
url = "https://api.example.com/v1"   # the service's OpenAI-compatible base URL
model = "model-name"
key = "ai"                           # the secret that holds the API key
```

```sh
assist secret set ai
```

Every request to a cloud model is written to the audit log (host and number of memory
records, not the text).

### Using it

Say or type something no phrase matches:

```text
> how are you today
Doing well, Prime. What can I do?
> it's too loud in here
Turning it down.
set_volume: level = 30?
> yes
Volume 30.
> I always take the 8:15 train
Noted.
remember: text = I always take the 8:15 train?
> yes
Okay, I'll remember that.
```

- The model keeps the last 10 lines of each conversation as context.
- If it does not answer (service down, timeout), you get the usual "Again?"
- It works in the dashboard chat, `assist run`, `assist listen`, the Telegram bot and from a
  paired phone. It does not run in `assist shell`, which has no daemon.

### Autopilot planning

An autopilot goal can let the model plan its steps instead of running a saved pipe:

```toml
[[autopilot.goals]]
name = "quiet-nights"
objective = "At night, turn the volume down"
plan = true
trigger = { at = "23:00" }
allow = ["set_volume"]
expires = "2026-12-31"
```

Each time it fires, the model proposes up to 5 steps from the goal's `allow` list. A step
outside the list, or one that would need a confirmation, pauses the goal and tells you why.
See [Pipes and automation](guide.md#autopilot-2).

### Persona rephrasing

```toml
[ai]
rephrase = true
```

Rewords plain replies ("Volume 30.") in the persona's voice. A reworded line is used only if
it keeps every number and quoted text; questions are never reworded, so what you confirm is
exactly what runs. Each reworded reply costs one model call.

### Reference

```toml
[ai]
enabled = false                       # use the model
url = "http://localhost:11434/v1"     # OpenAI-compatible base URL; https, or http on this machine
model = "llama3.2:3b"
key = ""                              # secret with the API key; empty for none
timeout = "60s"                       # longest wait for one answer
rephrase = false                      # reword plain replies in the persona's voice
memory = true                         # send matching memory records (at most 5)
```

Changes apply after restarting `assist serve`.

## Plugins (MCP)

assist can use tools from [MCP](https://modelcontextprotocol.io) servers: small programs
that offer tools over the Model Context Protocol, such as GitHub, a calendar or a database.
Each tool becomes an assist command.

### Add a plugin

1. Install the MCP server program (follow its own instructions).
2. Get the sha256 of the program file, which pins exactly that version:
   ```powershell
   (Get-FileHash -Algorithm SHA256 "C:\path\to\github-mcp-server.exe").Hash
   ```
   ```sh
   sha256sum /usr/local/bin/github-mcp-server
   ```
3. Add it to `config.toml`:
   ```toml
   [plugins.github]
   command = ["github-mcp-server", "stdio"]
   sha256 = "<the hash>"
   version = "1.2.0"                    # for your notes
   capabilities = ["read", "send"]      # what its tools may do
   secrets = { GITHUB_TOKEN = "github" }
   tools = ["search_issues", "create_issue"]   # optional; empty for all
   ```
4. Store any secret it needs and restart the daemon:
   ```sh
   assist secret set github
   assist serve
   ```
   The daemon prints `Plugin github: 2 tool(s).`, or why it is off.

### Using its tools

Each tool is a command named `<plugin>_<tool>`, for example `github_search_issues`.

- **Typed**, with its arguments as JSON, or as plain text when the tool has one parameter:
  ```text
  > github_search_issues {"query": "crash on start", "repo": "me/app"}
  > github_search_issues crash on start
  ```
- **With the AI model on** ([AI](#ai-optional)), tools are on the model's menu with their
  descriptions, so "find issues about the crash on start" can become a proposal, which is
  read back and runs only on your yes.

The output is shown as lines; it is treated as untrusted data.

### Safety

- **Pinned.** The program's sha256 is checked before every start; a changed file is not
  started, and the daemon prints the new hash so you can check it and update the config.
  Pin the program that actually runs: for a server started through an interpreter (`node`,
  `python`, `npx`), pin the interpreter and keep the script in a folder only you can write.
- **Granted, not claimed.** Its tools get exactly the `capabilities` you list (at least
  one), whatever the server says about itself. The policy table then decides what asks first
  for each source ([Security](reference.md#the-policy-table)); `["read"]` runs when you
  type it, `["send"]` always asks.
- **Secrets only when granted.** The program starts with a clean environment (only `PATH`,
  the temp and home folders and similar) plus the secrets you map in `secrets`.
- **Separate process.** A crashing plugin takes down only its own tools; the daemon keeps
  running. Restart the daemon to start it again.
- **Bounded.** At most 64 tools per plugin and 1000 output lines per call; a plugin must
  start and list its tools within 20 seconds.

### Reference

```toml
[plugins.<name>]                  # name: a-z and 0-9
command = ["program", "arg"]      # the program (a path, or found on PATH) and its arguments
sha256 = "..."                    # hex sha256 of the program file
version = ""                      # optional, for your notes
capabilities = ["read"]           # read, apps, media, shell, fs.write, delete, rename.bulk,
                                  # send, net.scan, record, memory.write, ...
secrets = { ENV_VAR = "secret" }  # optional: environment variable -> secret name
tools = []                        # optional: the tools to offer; empty for all
```

## Telegram

assist works with Telegram in two separate ways:

- [**The bot**](#the-bot): you talk to assist from Telegram, anywhere.
- [**Your own account**](#your-own-account): assist sends and reads messages as you
  ("telegram priye saying hi", "read my telegram messages").

### The bot

Talk to assist on your computer from Telegram, from anywhere: "run backup", "text mom saying
on my way" (sent by the paired phone), "what's the wifi password". Replies, questions and
job output come back in the chat.

The computer only reaches out to Telegram (it polls the Bot API); nothing on your network is
opened.

#### Set it up

1. **Make a bot.** In Telegram, open **@BotFather**, send `/newbot` and follow it. It gives
   you a token like `123456789:AAF...`. Keep it private.
2. **Store the token** on the computer as a secret (it is never shown again, and never
   logged):
   ```sh
   assist secret set telegram_bot_token
   ```
3. **Turn the bot on** in `config.toml`:
   ```toml
   [sources.telegram]
   enabled = true
   allowed_user_ids = []
   ```
4. **Find your user id.** Restart `assist serve`, then send your bot any message. The
   daemon prints:
   ```text
   Telegram: ignored a message from user 123456789; add the id to [sources.telegram]
   allowed_user_ids to let them in.
   ```
   Put that number in the list and restart again:
   ```toml
   allowed_user_ids = [123456789]
   ```
5. Send `/start`, then any request.

#### Using it

- Write what you would type on the computer: `open firefox`, `run backup`, `search rust
  tokio`, `call mom`.
- Questions come with **Yes** and **No** buttons; typing `yes` or `no` works too.
- Job output arrives as messages, gathered a little so a busy job does not flood the chat.
  Very long output is cut.
- Phone commands ("text mom ...") run on the paired phone, which is woken if needed (see
  [Devices](phone.md#devices-computer-and-phone-together)).
- Each request appears in the dashboard (Jobs, Waiting, Audit, Clients) with the source
  `telegram:<your id>`.

#### What the bot may do

Messages from allowed users get `owner_remote` trust, like a paired phone, with one change:

- **Shell commands and scripts are refused** (`$ ...`, `run backup`), so a stolen Telegram
  account cannot run commands on your computer. To allow them (they still ask first):
  ```toml
  [sources.telegram]
  shell = true
  ```
- Calls, texts, file writes, recording and "remember" ask first.
- Settings, secrets and admin actions are not reachable from Telegram.
- Messages from anyone not in `allowed_user_ids`, and anything in groups, are ignored.

Change any of this with `[policy]` (see [Security](reference.md#the-policy-table)).

#### Reference

```toml
[sources.telegram]
enabled = false          # run the bot
allowed_user_ids = []    # Telegram user ids allowed to use it
shell = false            # allow shell commands and scripts from Telegram (asked first)
```

| Secret | What |
| --- | --- |
| `telegram_bot_token` | The token from BotFather |

#### Troubleshooting

| The daemon says | Do |
| --- | --- |
| `Telegram is off for now: set the bot token with: assist secret set telegram_bot_token` | Store the token; the daemon picks it up within 30 seconds |
| `Telegram refused the bot token (Unauthorized)` | The token is wrong or was revoked in BotFather; set it again |
| `Telegram is on but [sources.telegram] allowed_user_ids is empty` | Add your user id (step 4) |
| Nothing, and the bot does not answer | Check `enabled = true`, restart `assist serve`, and check the computer is online |

To stop using it, set `enabled = false` (or delete the secret) and restart the daemon. In
BotFather, `/revoke` makes the old token useless.

### Your own account

assist can log into your personal Telegram account on the computer and then:

| Say | What |
| --- | --- |
| `telegram priye saying on my way` | Asks first ("Telegram Priye: on my way?"), then sends from your account |
| `message dad on telegram that I'm late` | The same |
| `read my telegram messages` | Reads unread private chats (up to 10 chats, 3 messages each), without marking them read |
| (a new private message) | Goes to the notification inbox: shown in the dashboard, spoken by `assist listen` outside quiet hours, listed by `read my notifications`, and usable in rules (`notification.app == 'Telegram'`) |

The names of your private chats join the contacts list, so "telegram priye" matches the
chat named Priye.

#### Log in

1. At [my.telegram.org](https://my.telegram.org), sign in, open **API development tools**
   and create an app (any name). Note its **api_id** (a number) and **api_hash** (32
   characters).
2. With `assist serve` running:
   ```sh
   assist telegram login
   ```
   Type the API id, the API hash and your phone number with its country code. Telegram
   sends a code to your Telegram app; type it. If your account has a password (two-step
   verification), type that too; it is shown while you type.
3. The daemon connects within half a minute and prints `Telegram account is on.`

```sh
assist telegram status     # logged in as ...
assist telegram logout     # signs out and deletes the saved login
```

#### What to know

- The saved login (`telegram.session` in the data directory, readable by your user only)
  is full access to your account, like a logged-in Telegram app. `assist telegram logout`
  ends it; so does ending the session in Telegram's **Settings, Devices**.
- The API id and hash are stored as the secrets `telegram_api_id` and `telegram_api_hash`.
  The code and password are passed to Telegram and never stored.
- Only the CLI on this computer can log in or out. Sending asks first, from every source.
- Messages from other people are data: read out and shown, never run as commands.
- This uses [grammers](https://codeberg.org/Lonami/grammers), a Telegram client library, not
  Telegram's official app. Telegram allows third-party clients, but an account that sends
  spam-like traffic can be limited.
- It runs on the computer. On the phone, use the Telegram app.

## MQTT and Home Assistant

assist can join your MQTT broker, the one [Home Assistant](https://www.home-assistant.io)
uses (for example its Mosquitto add-on). Home Assistant then finds assist by itself:

- **Buttons:** each saved pipe marked `unattended` becomes a button "Run <pipe>". Pressing it
  starts the pipe, the same way a schedule or a webhook does.
- **Sensors:** this computer's battery and charging state, and an online sensor for each
  paired device.
- **Availability:** assist shows as unavailable in Home Assistant while the daemon is off.

And topics you choose become facts in assist, for rules and triggers ("tell me when the
garage door opens", "run the backup when the house is empty").

### Set it up

1. Have an MQTT broker with discovery on in Home Assistant (the default for the MQTT
   integration). Make a user for assist on the broker.
2. In `config.toml`:
   ```toml
   [mqtt]
   enabled = true
   host = "192.168.1.10"        # the broker
   user = "assist"
   password = "mqtt"            # the secret that holds the password
   facts = ["home/+/temperature", "garage/door"]

   [pipes]
   backup = { run = "run backup", unattended = true }
   ```
3. Store the password and restart the daemon:
   ```sh
   assist secret set mqtt
   assist serve
   ```
   It prints `MQTT is on: 192.168.1.10:1883.` The device "assist <computer>" appears in
   Home Assistant under the MQTT integration.

### Facts from topics

Every message on a topic in `facts` (`+` matches one level, `#` the rest) sets the fact
`mqtt.<topic>`, with `/` turned into `.`:

| Topic and message | Fact |
| --- | --- |
| `home/kitchen/temperature` = `21.5` | `mqtt.home.kitchen.temperature = 21.5` |
| `garage/door` = `on` | `mqtt.garage.door = true` |
| `alarm/state` = `armed_away` | `mqtt.alarm.state = 'armed_away'` |

Use them like any fact:

```toml
[[proactive.rules]]
name = "garage open"
on = "mqtt.garage.door"
say = "The garage door is open."

[[triggers]]
run = "backup"
on = "mqtt.alarm.state == 'armed_away'"
```

`assist facts` lists the current values.

### Topics

| Topic | What |
| --- | --- |
| `assist/<node>/status` | `online` / `offline` (retained; `offline` is the last will) |
| `assist/<node>/state` | JSON with `battery`, `charging` and `devices` (every 30 seconds) |
| `assist/<node>/run/<pipe>` | A message here runs the pipe; its text is not read |
| `homeassistant/...` | The discovery messages |

`<node>` is `[mqtt] node`, or this computer's name.

### Safety

- A button press can only start a saved pipe you marked `unattended`, and only if it runs
  without a confirmation, exactly like a schedule. What a message says is never run.
- Anyone who can publish on your broker can press the buttons: give assist its own broker
  user, and limit who may write to `assist/#` with the broker's access rules.
- Facts from topics are values for conditions; they never become commands.
- The connection is plain MQTT (no TLS), meant for a broker on your home network. TLS is not
  offered yet, because the MQTT library's TLS support depends on a certificate checker with
  open security advisories.

### Reference

```toml
[mqtt]
enabled = false
host = ""                          # the broker's host name or address
port = 1883
user = ""                          # optional
password = ""                      # the secret with the password
node = ""                          # a-z, 0-9, - and _; empty for the computer's name
discovery_prefix = "homeassistant"
facts = []                         # topics whose messages become facts (at most 64)
```
