# How assist works: the map

One page that shows the whole of assist: how a request flows, every CLI command and
subcommand, every phrase command, pipes, automation, voice, the phone, integrations, the
dashboard, security and files. Each branch links to the page that explains it in full.

The same map is also interactive, with collapsible branches and a filter box:
[mindmap.html](mindmap.html). Open it in a browser from your clone (GitHub shows its source
instead of the page).

## Contents

- [The flow of a request](#the-flow-of-a-request)
- [The map at a glance](#the-map-at-a-glance)
- [Request flow](#request-flow)
- [CLI](#cli)
- [Phrase commands](#phrase-commands)
- [Typed-form commands](#typed-form-commands)
- [Pipe stages](#pipe-stages)
- [Dialog words](#dialog-words)
- [Automation](#automation)
- [Voice](#voice)
- [Phone app and devices](#phone-app-and-devices)
- [Integrations](#integrations)
- [Dashboard](#dashboard)
- [Security](#security)
- [Files](#files)

## The flow of a request

Every request takes the same path, wherever it comes from:

```mermaid
flowchart TD
    typed["Typed: CLI, shell, dashboard"] --> matcher
    voice["Voice: assist listen, phone mic"] --> matcher
    remote["Remote: paired phone, Telegram"] --> matcher
    auto["Automatic: schedules, triggers, webhooks"] --> matcher
    subgraph daemon["Daemon: assist serve, a text-only core"]
        matcher["Matcher: phrases to a command"] --> dialog["Dialog: asks what is missing"]
        dialog --> policy["Policy: allow, confirm or deny"]
        policy --> scheduler["Scheduler: jobs, lanes, pipes"]
    end
    scheduler --> actions["Actions: computer, phone, plugins"]
    scheduler --> replies["Replies: text and speech"]
    scheduler --> records["Records: job log, audit chain"]
```

1. **One core, many inputs.** The daemon holds the core. The CLI, `assist listen`, the
   dashboard, the paired phone, Telegram and the automations all send it plain text.
2. **Text becomes a plan.** The matcher picks a command from the phrase files, the dialog
   fills in what is missing, and the policy weighs what the command can do against where the
   request came from.
3. **The plan runs as jobs.** The scheduler runs each job in a lane with a timeout; jobs chain
   into pipes, can be paused or stopped, and every state change is audited.
4. **Actions do the work.** Computer actions, phone actions and plugins sit behind features;
   the core touches only its own data directory.
5. **Data is never a command.** Screen text, messages, web pages and AI answers can only
   propose an action, which then asks first.

## The map at a glance

```mermaid
mindmap
  root((assist))
    Request flow
      Matcher
      Dialog
      Policy
      Scheduler
    CLI
      serve
      shell
      run
      job
      fact
      node
      memory
      autopilot
      secret
      telegram
      listen
      install-autostart
    Phrase commands
      Apps
      Search
      Scripts and pipes
      Projects
      People
      Phone and media
      Screen
      Memory
      Proactive
      Autopilot
      Assistant
    Typed forms
      Shell
      Transcribe
      Web pages
      Network scans
      Rename and undo
    Pipes
      Stages
      Saved pipes
    Automation
      Schedules
      Triggers
      Webhooks
      Proactive rules
      Autopilot goals
    Voice
      Wake word
      Speech to text
      Voiceprint
    Phone and devices
      Phone app
      Pairing
      Push wake
    Integrations
      AI
      MCP plugins
      Telegram
      Home Assistant
    Dashboard
    Security
    Files
```

The rest of this page is the same map in full, branch by branch.

## Request flow

Details: [How a request flows](development.md#how-a-request-flows),
[Security](reference.md#security).

- **Input**
  - Typed: `assist run`, `assist shell`, the `assist listen` prompt, the dashboard chat
  - Voice: `assist listen`, the phone's push-to-talk or wake word
  - Remote: the paired phone, the Telegram bot
  - Automatic: schedules, triggers, webhooks, proactive rules, autopilot
  - Every request carries a principal: its source and trust level
- **Matcher**
  - Phrase files in `config/phrases/en/*.toml`, compiled to regexes
  - Slots: `.app.`, `.contact.`, `.text.`, numbers, lists
  - Filler words ignored ("okay so can you ... please")
  - Phrases learned in the dashboard
- **Dialog**
  - Asks for missing slots: "Which app?", "To whom?", also after a bare open, close, call, text or search
  - "Did you mean A or B?": pick `1`, `2` or the name
  - Corrections: "no, I meant dad"
  - Pronouns: "close it", "call him"
  - Several requests at once: `and`, `then`
  - A question expires after 60 seconds
  - Nothing matched: typed text is offered for the system shell
- **Policy**
  - The action's capabilities against the source's trust level
  - Decision: allow, confirm or deny
  - `risky = true` in the config always asks
  - A confirmation is bound to the exact plan it asked about
- **Scheduler**
  - Runs the plan as a job (`#12`) in a lane
  - Timeouts, pause, resume, stop, STOP ALL
  - Pipes: stages joined with `|`
  - Every state change goes to the audit log
- **Output**
  - The reply as text, spoken when the request was spoken
  - Job output lines: `[#12] ...`
  - Job history and logs, the hash-chained audit log

## CLI

Details: [CLI reference](guide.md#cli-reference).

- **Global options:** `--config <file>`, `--data-dir <dir>`, `--help`, `--version`
- **`serve`:** run the daemon on `127.0.0.1:7720`
  - `--open`: also open the dashboard, signed in
- **`shell`:** the whole assistant in a terminal, no daemon
  - Any request, `$ <command>`, `$ cd <dir>`
  - `jobs`, `log <id>`, `stop <id>`, `stop all`, `cancel`, `help`, `exit`
- **`run <text>`:** say it, follow the jobs, exit code 0 or 1
  - `--explain`: show the command, slots and decision without running it
- **`job`:** list active and recent jobs
  - `job log <id>`, `job stop <id|all>`, `job pause <id>`, `job resume <id>`
- **`fact`:** device facts for conditions: `node.battery`, `node.charging`, `app.focused`,
  `user.idle`, `screen.locked`
- **`node`:** list paired devices
  - `node pair`: a QR code that works once, for 5 minutes
  - `node remove <device>`: unpair, asks first
- **`memory`:** list remembered notes
  - `memory forget <id|all>`
- **`autopilot`:** list goals
  - `on`, `off`, `pause <goal>`, `resume <goal>`
- **`secret`:** `secret list`, `secret set <name>` (value from stdin), `secret delete <name>`
- **`telegram`:** status
  - `login`, `logout`
- **`listen`:** talk by voice; its `>` prompt takes typed requests too
  - `--device <text>`, `--enroll` (record your voiceprint), `--enroll --forget`
  - Enter alone pauses and resumes the microphone
- **`install-autostart`:** start `serve --open` at login
  - `--remove`

## Phrase commands

Details: [Commands](guide.md#commands), [Phrases and replies](reference.md#phrases-and-replies).

- **Apps**
  - `open_app`: "open firefox", "launch code", "bring up terminal"
  - `close_app`: "close firefox", "quit notepad"
  - A bare "open" or "close" asks "Which app?"
- **Search**
  - `search`: "search rust tokio", "look up the weather"
- **Scripts and pipes**
  - `run_script`: "run backup" (asks first)
  - `run_pipe`: "run errors"
- **Projects** (ask first, refused by voice)
  - `build_project`: "build the project", "compile"
  - `test_project`: "run the tests"
  - `lint_project`: "lint the code", "run the linter"
- **People**
  - `call`: "call mom", "ring dad"
  - `send_sms`: "text mom saying running late"
  - `send_whatsapp`: "whatsapp mom saying on my way"
  - `send_telegram`: "telegram priye saying hi"
  - `read_telegram`: "read my telegram messages"
  - `read_notifications`: "what did I miss"
- **Phone and media**
  - `set_volume`: "volume 30"
  - `lock`: "lock the phone"
- **Screen**
  - `screenshot`: "take a screenshot"
  - `ocr`: "read the screen"
  - `record`: "record screen for 30s to demo.mkv"
  - `stop_recording`: "stop recording" (the file is kept)
- **Memory**
  - `remember`: "remember the spare key is in the drawer"
  - `recall`: "where is the spare key", "what's the wifi password"
  - `forget`: "forget the spare key"
- **Proactive**
  - `mute`: "stop telling me about battery low"
  - `unmute`: "tell me about battery low again"
- **Autopilot**
  - `stop_autopilot`: anyone, from anywhere
  - `start_autopilot`: the owner only
- **Assistant**
  - `shutdown`: "shut down"
  - The wake phrase alone gets "Yes, Prime?"

## Typed-form commands

Details: [Commands](guide.md#commands).

- **Shell:** `$ git status`: typed on the computer runs at once, suggested asks, by voice
  refused
- **Audio:** `transcribe talk.mka`
- **Web pages:** `read_page <url>`, `page_links <url>`: no scripts, no local addresses, at most
  2 MB and 200 lines
- **Network scans** (only inside `[net] scan_scope`, always ask)
  - `portscan 192.168.1.0/24` (nmap)
  - `fuzz http://test.lan/FUZZ` (ffuf)
  - `vulnscan http://test.lan` (nuclei)
- **Files:** `rename IMG_ to trip_ in ~/Pictures`, then `undo` or `undo 12`

## Pipe stages

Details: [Pipes](guide.md#pipes).

- `head <n>`, `filter <text>`, `grep <regex>`, `count`, `sort`, `uniq`
- `save <path>` (asks first)
- Example: `ocr screen | filter error | count`

## Dialog words

Details: [Talking to assist](guide.md#talking-to-assist).

- **Yes:** `yes`, `y`, `sure`, `ok`, `do it`, `go ahead`
- **No:** `no`, `n`, `nope`, `don't`
- **Cancel:** `cancel`, `stop`, `abort`, `never mind`
- **Pick:** `1`, `2`, `first`, `second` or the name
- **Correct:** "no, I meant dad"

## Automation

Details: [Pipes and automation](guide.md#pipes-and-automation).

- **Saved pipes:** `[pipes]` with stages, retry, `on_error`, `if` conditions, taint
- **Schedules:** `[[schedules]]`, e.g. "07:30 mon-fri"
- **Triggers:** `[[triggers]]`
  - `on`: a fact condition turns true ("node.battery < 20")
  - `watch`: a folder changes
- **Webhooks:** `[webhooks]`, local HTTP calls with the secret `webhook_<name>`
- **Proactive rules:** `[[proactive.rules]]`, quiet hours, limits, mute by voice
- **Autopilot goals:** `[autopilot]`, opt-in, allowlists, budgets, expiry; planned by rules or
  by the AI model, with their own trust level
- **Home Assistant buttons:** saved pipes started over MQTT

## Voice

Details: [Voice](guide.md#voice).

- Wake word "hey Bee" (set in `[persona]`)
- Awake window: follow-ups within 60 seconds need no wake word
- Barge-in: talking stops the spoken reply
- Speech to text offline with sherpa-onnx (Kroko model)
- Replies through the operating system's voice
- Voiceprint: a spoken "yes" confirms only for you
- A connected headset microphone is preferred
- Models download once, checked by sha256

## Phone app and devices

Details: [Android app](phone.md#android-app),
[Devices](phone.md#devices-computer-and-phone-together).

- **The app does:** calls, texts, WhatsApp, volume, lock, open apps, screenshots, screen OCR,
  recording, notifications from the apps you list, battery and screen facts, proactive rules
- **Talking to it:** typing, the mic button, the wake word, the phone's assistant gesture
- **Link to computer:** scan the code from `assist node pair`; **Send to computer** sends
  every request there
- **Pairing:** over iroh with device keys; an unknown key can only pair
- **From the computer:** phone commands run on the phone; an away phone gets them queued for
  up to 10 minutes and is woken by push (ntfy)
- **On the computer:** the phone's facts and mirrored notifications

## Integrations

Details: [Integrations](integrations.md).

- **AI** (optional, off by default): Ollama or a cloud model with an OpenAI-compatible API;
  answers when no phrase matches and may propose a command or a memory, which always asks
- **MCP plugins:** each tool becomes a command; the program is pinned by sha256 and gets only
  the capabilities you grant
- **Telegram:** a bot to talk from anywhere (`telegram_bot_token` secret), and your own
  account to send and read as you
- **MQTT and Home Assistant:** saved pipes become buttons, battery and devices become sensors,
  topics become facts

## Dashboard

Details: [Dashboard](guide.md#dashboard).

- Chat, Jobs, Waiting, Memory, Autopilot, Secrets
- Commands: explain a sentence, learn phrases from misses
- Settings: the `risky` switch per command, lanes and job limits
- Audit, Nodes, Clients
- The STOP ALL button

## Security

Details: [Security](reference.md#security).

- Loopback only: `127.0.0.1:7720`
- Every connection needs the token or a one-time sign-in link
- Browsers are checked for Host and Origin
- Trust levels: `local`, `owner_remote`, `voice`, `untrusted`, `autopilot`
- The policy table: capability against trust level
- Secrets are write-only and redacted from logs
- A hash-chained audit log of every action
- Network scans only inside `scan_scope`

## Files

Details: [Where assist keeps its files](guide.md#where-assist-keeps-its-files),
[Configuration](reference.md#configuration).

- **Config directory:** `config.toml`
  - `[apps]`, `[scripts]`, `[pipes]`, `[contacts]`, `[commands.<name>]`, `[policy]`
  - `[lanes]`, `[jobs]`, `[search]`, `[server]`, `[persona]`, `[voice]`, `[replies]`
  - `[sources.telegram]`, `[webhooks]`, `[notifications]`, `[ai]`, `[plugins.<name>]`
  - `[net]`, `[mqtt]`, `[[schedules]]`, `[[triggers]]`, `[proactive]`, `[autopilot]`
- **Data directory**
  - Daemon: `token`, `daemon.addr`
  - Jobs: `assist.db`, `jobs/<id>.log`, `undo/<job>.json`
  - Audit: `audit/YYYY-MM.jsonl`
  - State: `memory.json`, `muted.json`, `autopilot.json`, `secrets.json`
  - Voice: `models/`, `voiceprint.txt`
  - Devices and accounts: `node.key`, `peers.json`, `telegram.session`
