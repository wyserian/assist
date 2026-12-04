# assist

An offline-first personal assistant you control by typing or by voice. It runs on your
computer (Windows and Linux) and on your Android phone, keeps everything on your own devices,
and asks before it does anything risky.

```text
> open firefox
Opening firefox.
> text mom saying running late
Text mom: running late?
> yes
Sending.
> run build | filter error | save build-errors.txt
```

Version 0.12.0, plus the unreleased changes on `main` listed under [Status](#status).
Pre-release: the desktop, the phone app, the link between them, messaging,
plugins, optional AI, dev tools and Home Assistant work; see [Status](#status) for what comes
next.

## Contents

- [Features](#features)
- [Quick start: computer](#quick-start-computer)
- [Quick start: phone](#quick-start-phone)
- [Examples](#examples)
- [Documentation](#documentation)
- [How it works](#how-it-works)
- [Security](#security)
- [Status](#status)
- [Building from source](#building-from-source)
- [Repository layout](#repository-layout)
- [License](#license)

## Features

- **Commands in plain words.** "open firefox", "close code", "search rust tokio", "run
  backup", "set volume to 40", "remember the wifi password is on the fridge". Phrases are
  editable TOML, and sentences it did not understand can be learned from the dashboard.
- **Voice, offline.** Wake word ("hey Bee"), speech to text and spoken replies on the device,
  with no cloud service. A recorded voiceprint lets a spoken "yes" confirm calls and texts.
- **Jobs.** Everything runs as a job you can list, pause, resume, stop and read the log of.
  Jobs run in parallel lanes with timeouts. STOP ALL stops everything.
- **Pipes.** Chain commands and filters: `ocr screen | filter error | save errors.txt`.
  Saved pipes, retries, error handlers and conditions over device facts.
- **Automation.** Schedules ("07:30 mon-fri"), folder watches, fact triggers ("battery below
  20"), local webhooks, proactive messages with quiet hours, and opt-in autopilot goals with
  budgets.
- **Desktop.** Open, close and switch apps (found automatically on Windows), scripts, the system shell
  (`$ ls`), screenshots, screen OCR (Windows), screen and audio recording, transcription,
  bulk rename with undo, web search.
- **Phone app.** Calls, texts and WhatsApp messages by contact name, volume, lock, open apps, screenshots, screen
  OCR, recording, battery rules, notifications from apps you list, push-to-talk and a
  hands-free wake word.
- **Computer and phone together.** Pair the phone with a QR code. Say "call mom" on the
  computer and the phone makes the call. A phone that is away is woken by push.
- **Telegram.** Talk to assist from anywhere through your own Telegram bot (shell stays off
  unless you allow it), and let it send and read messages as you from your own account.
- **Dev and security tools.** "Build the project", "run the tests"; read web pages; nmap,
  ffuf and nuclei only within the networks you list, always asking first.
- **Home Assistant.** Over MQTT: saved pipes become buttons, battery and devices become
  sensors, and topics you pick become facts for rules.
- **Plugins.** MCP servers' tools become commands; each program is pinned by sha256 and its
  tools get only the capabilities you grant.
- **Optional AI.** A local (Ollama) or cloud model answers what no phrase matches and may
  propose a command or a memory, which always asks first. Off by default.
- **Dashboard.** A local web page with chat, jobs, pending confirmations, memory, autopilot,
  secrets, commands, settings, audit log, paired devices and connected clients.

## Quick start: computer

You need [Rust](https://rustup.rs) (the version in `rust-toolchain.toml` installs itself).

```sh
git clone https://github.com/wyserian/assist.git
cd assist
cargo install --path crates/assist-cli
```

Try it without a daemon:

```sh
assist shell
```

Or run the daemon and talk to it:

```sh
assist serve --open         # keep this running; opens the dashboard, signed in
assist run open firefox     # in another terminal
assist listen               # voice; asks before downloading the models
```

To start the daemon at login, with the dashboard: `assist install-autostart`.

Configuration lives in `config.toml` in your config directory (`%APPDATA%\assist\config` on
Windows, `~/.config/assist` on Linux). Start from
[`config/config.example.toml`](config/config.example.toml). Details:
[Install](docs/guide.md#install) and [Configuration](docs/reference.md#configuration).

## Quick start: phone

1. Build and install the app (see [Android app](docs/phone.md#android-app)):
   ```sh
   just android            # debug build, or: just android-release (signed with your key)
   adb install -r android/app/build/outputs/apk/debug/app-debug.apk
   ```
2. Open Assist and allow contacts. Type, or tap the mic and say what you want.
3. To link it with the computer, run `assist node pair` there and scan the code in the app with
   **Link to computer**.
4. Optional: install the **ntfy** app so the computer can wake the phone while Assist is
   closed.

## Examples

| You say or type | What happens |
| --- | --- |
| `open firefox` / `close firefox` | Opens the app, or brings it to the front if it is open; closes it |
| `search rust tokio` | Opens a web search |
| `run backup` | Runs a script from `[scripts]`, after asking |
| `$ git status` | Runs in the system shell |
| `call mom` / `text mom saying hi` | Calls or texts, after asking; from the computer it runs on the paired phone |
| `set volume to 30` | Sets the volume |
| `take a screenshot` / `read the screen` | Saves a screenshot / reads the text on screen |
| `record screen` / `stop recording` | Records the screen until you stop it, then saves the file (needs ffmpeg on the computer); `record screen for 30s to demo.mkv` sets a length and a name |
| `rename IMG_ to trip_ in ~/Pictures` | Previews every change, asks, renames; `undo` reverses it |
| `remember the spare key is in the drawer` | Stores a note; `where is the spare key` finds it |
| `ocr screen \| filter error \| count` | A pipe of three stages |
| `assist job stop all` | Stops every job (also the STOP ALL button, or `stop all` in the shell) |

The full list is in [Commands](docs/guide.md#commands).

## Documentation

| File | Covers |
| --- | --- |
| [docs/README.md](docs/README.md) | Index of the documentation, with a topic finder and the words used |
| [The map](docs/mindmap.md) | How assist works on one page: the request flow and every command, phrase and feature; [interactive and searchable](docs/mindmap.html) in a browser |
| [Using assist](docs/guide.md) | [Install](docs/guide.md#install), [CLI](docs/guide.md#cli-reference), [commands](docs/guide.md#commands), [pipes and automation](docs/guide.md#pipes-and-automation), [voice](docs/guide.md#voice), [dashboard](docs/guide.md#dashboard) |
| [Phone and devices](docs/phone.md) | [Android app](docs/phone.md#android-app), [pairing and phone commands from the computer](docs/phone.md#devices-computer-and-phone-together) |
| [Integrations](docs/integrations.md) | [AI](docs/integrations.md#ai-optional), [MCP plugins](docs/integrations.md#plugins-mcp), [Telegram](docs/integrations.md#telegram), [Home Assistant](docs/integrations.md#mqtt-and-home-assistant) |
| [Configuration and security](docs/reference.md) | [Every config key](docs/reference.md#configuration), [phrases and replies](docs/reference.md#phrases-and-replies), [security](docs/reference.md#security) |
| [Development](docs/development.md) | Workspace, build recipes, tests, code rules, contributing |

[PLAN.md](PLAN.md) is the design document: architecture, roadmap and decision log.

## How it works

```text
 text or voice                    proposals only
      |                                 ^
      v                                 |
  matcher (phrases) -> dialog (slots, confirm) -> policy -> scheduler -> actions
                                                                |
                                                     jobs, audit log, replies
```

- A Rust core (`assist-core`) turns text into a plan, asks for what is missing, checks the
  policy and runs the plan as jobs. It touches nothing but its own data directory.
- Actions (apps, shell, screen, phone, ...) plug in behind Cargo features.
- The daemon (`assist serve`) serves the CLI, the dashboard and paired devices on
  `127.0.0.1:7720`.
- The Android app is a thin Kotlin shell around the same core (through UniFFI).
- Output of OCR, transcription, messages or the network is data, never a command: it can
  propose an action but not run one.

## Security

- The daemon listens on loopback only. Every connection needs the token in the data
  directory or a one-time sign-in link; browsers are checked for Host and Origin.
- Calls, texts, file writes, shell suggestions and anything marked `risky` are confirmed
  first. Voice and remote requests get less trust than typing on the computer.
- Secrets are write-only: they can be set and deleted, never read back, and are redacted from
  logs.
- Every action is recorded in a hash-chained audit log.
- Paired devices are known by their key; an unknown key can only pair, with a one-time code.

More in [Security](docs/reference.md#security).

## Status

| Phase | What | State |
| --- | --- | --- |
| 0, 1a, 1b | Core, CLI, daemon, dashboard | Done |
| 2 | Desktop voice | Done |
| 3 | Desktop features, pipes, automation | Done |
| 4 | Android app | Done (v0.6.0) |
| 5 | Multiple devices | Done (v0.7.0): pairing, phone commands from the computer, push wake, Nodes tab, Telegram bot, local webhooks |
| 6 | Messaging as you | Done (v0.8.0): WhatsApp, phone notifications (read, mirrored, in rules), Telegram from your own account |
| 7 | Plugins and optional AI | Done (v0.9.0): AI fallback with conversation, rephrasing and memory suggestions, planned autopilot goals, MCP plugins. MCP server and echo cancellation deferred |
| 8 | Dev and security tooling | Done (v0.10.0): build/test/lint helpers, reading web pages, nmap/ffuf/nuclei within your scan scope |
| 9 | Hardware | In progress: MQTT with Home Assistant done (v0.11.0); Raspberry Pi and GPIO, Arduino, ESP32 and room microphones wait for boards |

v0.12.0 polishes what is there: `assist serve --open` replaces `assist ui` (autostart opens
the dashboard); `assist listen` takes typed requests at a `>` prompt; `assist shell` keeps its
prompt after job output; color codes are removed from program output; the phone app has a
single send-or-mic button, an app icon, the id `com.wyserian.assist`, and sends wake-word
requests to the computer too when **Send to <computer>** is on; `just android-release` builds
a signed APK; the docs are one file per topic.

Unreleased on `main` since v0.12.0:

- The CLI has 12 commands with singular names, grouped by what they act on: `assist job`
  (with `log`, `stop`, `pause`, `resume`), `assist node` (with `pair`, `remove`), `assist fact`,
  `assist run --explain` and `assist listen --enroll` replace the old separate commands. See
  the [CLI reference](docs/guide.md#cli-reference).
- `assist listen` prints the output of the jobs it starts.
- A bare `open`, `close`, `call`, `text` or `search` asks for what is missing.
- `stop recording` ends a recording on the computer or the phone; a stopped recording is
  saved and playable.
- [How assist works](docs/mindmap.md): a one-page map of commands, phrases and parts, also
  as an [interactive, searchable page](docs/mindmap.html).

## Building from source

Install [just](https://github.com/casey/just) and
[cargo-nextest](https://nexte.st), then:

```sh
just build      # cargo build --workspace
just test       # all tests
just lint       # fmt, clippy (warnings are errors), cargo deny
just shell      # the interactive shell from source
just run        # the daemon from source
just android    # the Android APK (needs the NDK, see docs/phone.md)
just android-release  # the signed release APK (your key, see docs/phone.md)
```

See [docs/development.md](docs/development.md).

## Repository layout

```text
crates/
  assist-core      the core: config, matcher, dialog, policy, scheduler, facts, memory
  assist-actions   built-in actions, each behind a Cargo feature
  assist-proto     the wire protocol (versioned JSON envelopes)
  assist-server    the daemon: WebSocket, HTTP, auth, rpc, paired devices
  assist-cli       the `assist` program
  assist-voice     microphone, speech to text, wake word, voiceprint
  assist-net       device keys, pairing, the iroh network
  assist-ffi       the core for Android (UniFFI)
  assist-telegram  Telegram as you: login, sending, reading
  assist-ai        the optional AI model (OpenAI-compatible APIs)
  assist-mcp       MCP plugins, each pinned by sha256
  assist-mqtt      MQTT and Home Assistant
android/           the Android app (Kotlin, Compose)
web/               the dashboard (plain HTML, CSS, JS)
config/            example config, built-in phrases, matcher test cases
docs/              documentation
spikes/            throwaway experiments behind decisions
```

## License

MIT OR Apache-2.0, at your option (see `Cargo.toml`). GPL tools such as Piper are only ever
run as separate programs, never linked.
