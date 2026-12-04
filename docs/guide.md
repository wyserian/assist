# Using assist

Installing assist on the computer and using it: the CLI, what you can say, pipes and automation, voice and the dashboard. The index of all documentation is [README.md](README.md).

## Contents

- [Install](#install)
- [CLI reference](#cli-reference)
- [Commands](#commands)
- [Pipes and automation](#pipes-and-automation)
- [Voice](#voice)
- [Dashboard](#dashboard)

## Install

How to install assist on a computer, keep it running, and where it keeps its files. For the
phone, see [Android app](phone.md#android-app).

### Requirements

| What | Needed for | Notes |
| --- | --- | --- |
| Windows 10/11 or Linux (X11) | Everything | Wayland is not supported yet |
| [Rust](https://rustup.rs) | Building | `rust-toolchain.toml` pins the version (1.95+); rustup installs it |
| A C toolchain | Building | Visual Studio Build Tools on Windows, `build-essential` on Linux |
| `curl` | Voice model downloads, waking the phone | Included in Windows 10+ and most Linux systems |
| `ffmpeg` | `record`, and `transcribe` of non-WAV files | Optional |
| speech-dispatcher (`spd-say`) | Spoken replies on Linux | Optional; Windows uses its built-in voice |
| A microphone | `assist listen` | Optional |

### Install from source

```sh
git clone https://github.com/wyserian/assist.git
cd assist
cargo install --path crates/assist-cli
```

This puts `assist` in `~/.cargo/bin` (on Windows `%USERPROFILE%\.cargo\bin`), which rustup
adds to your PATH. Check it:

```sh
assist --version
```

Without voice (smaller and faster to build, no microphone code):

```sh
cargo install --path crates/assist-cli --no-default-features
```

### First run

1. Copy the example config and edit it:
   ```sh
   # Windows (PowerShell)
   mkdir $env:APPDATA\assist\config
   copy config\config.example.toml $env:APPDATA\assist\config\config.toml
   # Linux
   mkdir -p ~/.config/assist && cp config/config.example.toml ~/.config/assist/config.toml
   ```
   Without a config file assist still runs with defaults. Unknown keys are errors, so a typo
   is reported instead of ignored. See [Configuration](reference.md#configuration).
2. Try the interactive shell (no daemon needed):
   ```sh
   assist shell
   ```
   Type `help`, then for example `open firefox`.
3. Start the daemon, which the dashboard, `assist run`, `assist listen` and the phone need:
   ```sh
   assist serve --open
   ```
   `--open` also opens the dashboard in your browser, signed in.
4. In another terminal:
   ```sh
   assist run search rust tokio
   ```

### Start at login

```sh
assist install-autostart
```

- **Windows:** a shortcut in the Startup folder that starts `assist serve --open` with no
  window.
- **Linux:** a systemd user service running `assist serve --open`.

At login the dashboard opens in your browser, signed in.

The entry uses the same `--config` and `--data-dir` you passed, if any. Remove it with:

```sh
assist install-autostart --remove
```

### Where assist keeps its files

| What | Windows | Linux |
| --- | --- | --- |
| Config (`config.toml`) | `%APPDATA%\assist\config\` | `~/.config/assist/` |
| Your phrases (`phrases/*.toml`, `phrases/user.toml`) | `%APPDATA%\assist\config\phrases\` | `~/.config/assist/phrases/` |
| Data directory | `%APPDATA%\assist\data\` | `~/.local/share/assist/` |

Override them for any command with `--config <file>` and `--data-dir <dir>`.

The data directory holds (all readable by your user only):

| File | What |
| --- | --- |
| `token` | The daemon's access token; the CLI reads it to connect |
| `daemon.addr` | The address the running daemon listens on |
| `assist.db` | Job history and output tails (SQLite) |
| `jobs/<id>.log` | Full job output, kept 7 days or 500 MB |
| `audit/YYYY-MM.jsonl` | The hash-chained audit log |
| `memory.json` | What you asked it to remember |
| `muted.json` | Muted proactive rules |
| `autopilot.json` | Autopilot state |
| `secrets.json` | Secret names and metadata (never the values) |
| `models/` | Voice models, after you agree to download them |
| `voiceprint.txt` | Your voiceprint, after `assist listen --enroll` |
| `node.key` | This device's network key, for pairing |
| `peers.json` | Paired devices |
| `telegram.session` | Your Telegram login, after `assist telegram login` |
| `undo/<job>.json` | Undo records of bulk renames |

Secret values are not in the data directory: they are in the OS keystore (Windows Credential
Manager, or the Secret Service on Linux).

### Update

```sh
cd assist
git pull
cargo install --path crates/assist-cli
```

Then restart the daemon: stop it with Ctrl+C (or `assist run shutdown`, see
[Commands](#commands)) and run `assist serve` again. Your config, phrases and data are
kept.

### Uninstall

```sh
assist install-autostart --remove
cargo uninstall assist-cli
```

Then delete the config and data directories above if you want your data gone too.

## CLI reference

`assist` is one program with subcommands. Most of them talk to the running daemon
(`assist serve`); `shell`, `install-autostart` and `listen --enroll` work without it.

```text
assist [--config <file>] [--data-dir <dir>] <command> [args]
```

### Global options

| Option | Default | What |
| --- | --- | --- |
| `--config <file>` | `config.toml` in the user config directory | The config file to use |
| `--data-dir <dir>` | The user data directory | Where the token, job history, audit log and models live |
| `--help` | | Help for `assist` or for one command (`assist node --help`) |
| `--version` | | The version |

Directories per OS are listed in [Install](#where-assist-keeps-its-files). A
daemon and the commands that talk to it must use the same `--data-dir`.

### Commands at a glance

| Command | Needs the daemon | What |
| --- | --- | --- |
| [`serve`](#serve) | | Run the daemon |
| [`shell`](#shell) | | Interactive shell with the core in-process |
| [`run <text>`](#run) | yes | Say something and follow the jobs it starts; `--explain` only shows what it would do |
| [`job`](#job) | yes | List jobs; `log`, `stop`, `pause` or `resume` one |
| [`fact`](#fact) | yes | Show device facts for conditions |
| [`memory`](#memory) | yes | List or forget remembered notes |
| [`autopilot`](#autopilot) | yes | List, switch or pause autopilot goals |
| [`secret`](#secret) | yes | List, set or delete secrets |
| [`node`](#node) | yes | List paired devices; `pair` a phone or `remove` one |
| [`telegram`](#telegram) | yes | Log your own Telegram account in or out |
| [`listen`](#listen) | yes | Talk to the daemon by voice; `--enroll` records your voiceprint |
| [`install-autostart`](#install-autostart) | | Start the daemon at login |

`listen` exists only in builds with the `voice` feature (the default).

When a command needs the daemon and none runs, it says:
`No daemon running. Start it with: assist serve`.

### serve

```sh
assist serve
assist serve --open
```

Runs the daemon in the foreground until Ctrl+C. With `--open` it also opens the dashboard in
the default browser, signed in with a one-time link (or prints the link when no browser
opens); when a daemon already runs, `--open` only opens its dashboard. See
[Dashboard](#dashboard). It:

- listens on `[server] bind` (default `127.0.0.1:7720`; only loopback addresses are
  accepted),
- serves the dashboard, the CLI, `assist listen` and paired devices,
- runs schedules, triggers, proactive rules and autopilot goals,
- writes `token` and `daemon.addr` into the data directory so the other commands can find
  and authenticate to it,
- accepts paired devices over the iroh network (see [Devices](phone.md#devices-computer-and-phone-together)); if the network
  cannot start it says `Paired devices are off: ...` and serves this machine anyway.

Settings saved in the dashboard are written to `config.toml` (comments kept); `risky` applies
at once, lanes and job limits after a restart. Edits to `config.toml` by hand are read at the
next start.

### shell

```sh
assist shell
```

An interactive shell with the whole assistant in-process, no daemon needed. Type what you
want (`open firefox`, `run build`, `search rust tokio`). Words the shell handles itself:

| Input | What |
| --- | --- |
| `$ <command>` | Run in the system shell. `$ cd <dir>` changes the shell's directory |
| `jobs` | List jobs |
| `log <id>` | Show the last output of a job |
| `stop <id>` | Stop a job |
| `stop all` | Stop every job |
| `cancel` | Drop the current question |
| `help` | Show this list |
| `exit` | Stop all jobs and quit (Ctrl+C does the same) |

Job output is printed as `[#id] line`, without the color codes programs add, and the `>`
prompt comes back after it. Input lines longer than 8 KB are refused. With input
piped in (`echo "run build" | assist shell`) the shell waits for the jobs to finish.

The shell does not reach paired devices: phone commands ("call mom") need the daemon, so use
`assist run`, the dashboard or `assist listen` for them.

### run

```sh
assist run <text...>
```

Says `<text>` to the daemon, answers its questions on the terminal and follows the started
jobs to the end. Quotes are optional: the rest of the line is the text.

```sh
assist run open firefox
assist run "text mom saying running late"     # asks "Text mom: running late?"; type yes
assist run backup
assist run "ocr screen | filter error | save errors.txt"
```

The exit code is 0 when every job finished well, 1 otherwise, so it works in scripts.

`--explain` (before the text) shows how a sentence is understood and what the policy would
decide, without running it:

```text
$ assist run --explain text priye saying hello
command:  send_sms
  contact = Priye
  text = hello
action:   Text Priye: hello?
decision: confirm
```

`No command matches that.` means no phrase matched; teach one in the dashboard (see
[Phrases and replies](reference.md#phrases-and-replies)).

### job

```sh
assist job                  # list active and recent jobs
assist job log <id>         # the last output of a job
assist job stop <id>        # stop one job (and its whole process tree)
assist job stop all         # stop every job
assist job pause <id>
assist job resume <id>
```

The list shows id, state and title. States: `queued`, `running`, `paused`, `done`, `failed`,
`cancelled`, `timed_out`, `interrupted` (the daemon stopped while it ran).

`log` prints up to `[jobs] output_tail_kb`; the full output is in `jobs/<id>.log` in the data
directory. `pause` suspends a running job, all of its pipe and its processes (SIGSTOP on
Linux, `NtSuspendProcess` on Windows), and `resume` continues it.

### fact

```sh
assist fact
```

Prints the device facts, `name = value`, that conditions can use:

| Fact | Where | What |
| --- | --- | --- |
| `node.battery` | Laptops, phone | Battery percent |
| `node.charging` | Laptops, phone | `true` when plugged in |
| `app.focused` | Windows | File name of the app in front, e.g. `code.exe` |
| `user.idle` | Windows | Seconds since the last keyboard or mouse input |
| `screen.locked` | Phone | `true` when the screen is locked |

Facts are read every 30 seconds; a fact the device cannot tell is left out. See
[Pipes and automation](#conditions).

### memory

```sh
assist memory                 # list remembered notes with their ids
assist memory forget <id>     # forget one
assist memory forget all      # forget everything
```

Notes come from "remember ..." (see [Commands](#memory-1)).

### autopilot

```sh
assist autopilot              # list goals, state and budget used
assist autopilot on           # switch autopilot on
assist autopilot off          # switch it off
assist autopilot pause <goal>
assist autopilot resume <goal>
```

Goals are configured in `[autopilot]` (see [Pipes and automation](#autopilot-2)).

### secret

```sh
assist secret list
assist secret set <name>      # reads the value from stdin
assist secret delete <name>
```

Secrets are write-only: `list` shows names and the last 4 characters, never a value. Names
use `a-z`, `0-9`, `_` and `-`.

`set` reads one line. Typed at the prompt the value is visible while you type, but it never
lands in your shell history. To keep it off the screen, pipe it in or use the dashboard's
Secrets tab:

```sh
assist secret set github_token            # then type or paste the value and press Enter
cat token.txt | assist secret set github_token
```

### node

```sh
assist node                    # list paired devices
assist node pair               # show a code to pair a phone
assist node remove <device>    # unpair one, by name or key; asks first
```

The list shows each device: connected or away, whether it can be woken by push, requests
running on it or waiting for it, what it can do and its key.

`pair` shows a QR code and its text (`assist-pair:...`) for the Assist phone app. The code
works once, for 5 minutes. Only a CLI connection (with the token) can make codes. See
[Devices](phone.md#devices-computer-and-phone-together).

`remove` drops the device's connection at once; it must pair again to connect. See
[Devices](phone.md#seeing-your-devices).

### telegram

```sh
assist telegram            # status: logged in as ...
assist telegram login      # asks for the API id and hash, your number, the code, your password
assist telegram logout     # signs out and deletes the saved login
```

Logs the daemon into your own Telegram account, so "telegram priye saying hi" and "read my
telegram messages" work. Only the CLI can log in or out. See
[Telegram](integrations.md#your-own-account).

### listen

```sh
assist listen
assist listen --device "USB"
assist listen --enroll             # record your voiceprint
assist listen --enroll --forget    # delete it
```

Talks to the daemon by voice and speaks its replies; its `>` prompt takes typed requests too. The first time it asks before
downloading the voice models (about 100 MB). Say the wake phrase first ("hey Bee"); after a
request, follow-ups within `[voice] awake` (default 60 s) need no wake phrase.

| Key | What |
| --- | --- |
| A typed line, then Enter | Runs it like `assist run` (keyboard trust, not spoken) and prints its output |
| Enter alone | Pause or resume the microphone |
| Ctrl+C | Quit |

| Option | What |
| --- | --- |
| `--device <text>` | Use the microphone whose name contains `<text>`. Default: a connected headset, else the system default |
| `--enroll` | Record your voiceprint instead, so a spoken "yes" from you can confirm calls and texts. Without one, risky voice requests are confirmed on screen. Needs no daemon |
| `--enroll --forget` | Delete the voiceprint |

See [Voice](#voice).

### install-autostart

```sh
assist install-autostart
assist install-autostart --remove
```

Starts `assist serve` at login with the same `--config` and `--data-dir`: a Startup-folder
entry with no window on Windows, a systemd user service on Linux. `--remove` deletes it.

## Commands

Everything you can say or type to assist: in `assist shell`, `assist run`, the dashboard
chat, `assist listen` and the phone app. Words are not case sensitive, and small extra
words ("okay so can you ... please") are ignored when the sentence would not match
otherwise.

The phrases below are the built-in English ones from `config/phrases/en/`. In the patterns,
`(a|b)` means either word, `(...)?` means optional, and `.name.` is a slot you fill in. You
can add your own phrases and override these (see [Phrases and replies](reference.md#phrases-and-replies)).

"Asks first" is the default for typing on the computer. Voice and remote requests ask more
often or are refused; see [Security](reference.md#the-policy-table).

### Talking to assist

| Say | What |
| --- | --- |
| `yes`, `y`, `yeah`, `yep`, `sure`, `ok`, `okay`, `confirm`, `do it`, `go ahead` | Confirm the question |
| `no`, `n`, `nope`, `don't` | Decline |
| `cancel`, `stop`, `abort`, `never mind`, `forget it` | Drop the current question (works at any point) |
| `1`, `2`, `first`, `second` ... or the name | Pick from "Did you mean A or B?" |
| `no, I meant dad` / `I mean dad` | Correct a slot of the last request |
| `close it`, `call him` | Refer back to the last app or contact |
| `open firefox and search rust` | Several requests at once (`and`, `then`) |

A question waits 60 seconds; after that "That question expired."

When a request leaves out a slot, assist asks for it ("To whom?", "Which app?"), also for a
bare `open`, `close`, `call`, `text` or `search`. When a name
is close to several (`call sa` with Sam and Sarah), it asks which one.

When nothing matches, typed text is offered for the system
shell: `I don't know that command. Run "git pull" in the shell?` (only on the computer, and
only when you type it). The sentence is also kept for the dashboard's "Not understood
recently" list.

### Apps

| Command | Phrases | Examples | Asks first |
| --- | --- | --- | --- |
| `open_app` | `(open\|launch\|start) (the)? .app. (app)?`, `bring up .app.` | `open firefox`, `launch the code app`, `bring up terminal` | no |
| `close_app` | `(close\|quit\|exit) (the)? .app. (app)?` | `close firefox`, `quit the notepad app` | no |

- **Computer:** on Windows the installed apps are found automatically (the Start menu's
  app list) and joined with `[apps]` in the config, which wins on a clash. On Linux only
  `[apps]` is used. On Windows, `open` brings an app that is already open to the front, and
  `close` closes its windows; on Linux `open` always starts it and `close` is not supported
  yet.
- **Phone:** the phone's launcher apps, by their label (`open camera`).

### Search

| Command | Phrases | Example | Asks first |
| --- | --- | --- | --- |
| `search` | `(search\|google\|look up) (for)? .query.`, `search the web for .query.` | `search rust tokio` | no |

Opens `[search] url` (DuckDuckGo by default) in the browser.

### Scripts, pipes and the shell

| Command | Phrases | Example | Asks first |
| --- | --- | --- | --- |
| `run_script` | `(run\|execute) (the)? .script. (script)?`, `start (the)? .script. script` | `run backup`, `run the build script` | yes |
| `run_pipe` | `(run\|start) (the)? .pipe. (pipe)?` | `run errors` | when a stage asks |
| `shell` | `$ <command>` | `$ git status`, `$ cd ~/src` | typed on the computer: no; suggested: yes; by voice: refused |

Scripts and saved pipes are defined in `[scripts]` and `[pipes]` (see
[Configuration](reference.md#configuration)). `$ a | b` stays a pipe of the system shell. Pipes of assist
commands are in [Pipes and automation](#pipes).

### Projects

| Command | Phrases | Examples | Asks first |
| --- | --- | --- | --- |
| `build_project` | `(build\|compile) (the\|this)? (project\|code\|app)`, `compile` | `build the project` | yes; refused by voice |
| `test_project` | `(run\|start) (the)? tests`, `test (the\|this)? (project\|code\|app)` | `run the tests` | yes; refused by voice |
| `lint_project` | `lint (the\|this)? (project\|code\|app)?`, `run (the)? (linter\|lint)` | `lint the code` | yes; refused by voice |

They look at the job's folder (the CLI's current folder, or `$ cd` in the shell) and run the
project's own command, first match wins:

| Project | Build | Test | Lint |
| --- | --- | --- | --- |
| `justfile` with a `build`, `test`, `lint` or `check` recipe | `just build` | `just test` | `just lint` / `just check` |
| `Cargo.toml` | `cargo build` | `cargo test` | `cargo clippy` |
| `package.json` with the script | `npm run build` | `npm test` | `npm run lint` |
| `go.mod` | `go build ./...` | `go test ./...` | `go vet ./...` |
| `Makefile` with the target | `make build` | `make test` | `make lint` / `make check` |
| `pyproject.toml` or `setup.py` | | `python -m pytest` | `python -m ruff check .` |

The job's first line says what runs and where. These commands run code from the project's
files, so they count as shell: they ask first and are refused by voice. They run in the
background lane.

### Calls, texts and WhatsApp

| Command | Phrases | Examples | Asks first |
| --- | --- | --- | --- |
| `call` | `(call\|phone\|ring\|dial) .contact.` | `call mom`, `ring dad` | yes: "Call Mom?" |
| `send_sms` | `(send (a)? (message\|text\|sms)\|text\|message) (to)? .contact. ((saying\|that) .text.)?` | `text mom saying running late`, `send a message to dad` | yes: "Text Mom: running late?" |
| `send_whatsapp` | `whatsapp .contact. ((saying\|that) .text.)?`, `send (a)? whatsapp (message)? (to)? .contact. ...`, `(message\|text) .contact. on whatsapp ...` | `whatsapp mom saying on my way`, `message dad on whatsapp that I'm late` | yes: "WhatsApp Mom: on my way?" |

- Contacts come from the phone's address book, plus `[contacts]` in the config.
- Without the message, it asks "What's the message?".
- On the phone these run there. On the computer they run on the paired phone (see
  [Devices](phone.md#devices-computer-and-phone-together)); the reply starts with "On <phone>.".
- `send_telegram` (`telegram .contact. ((saying\|that) .text.)?`, `send (a)? telegram (message)? (to)? .contact. ...`, `(message\|text) .contact. on telegram ...`) sends from your own Telegram account on the computer, after asking; `read_telegram` (`read my telegram messages`, `any new telegram messages`) reads unread private chats. See [Telegram](integrations.md#your-own-account).
- WhatsApp has no official way to send for you: assist opens WhatsApp (or WhatsApp
  Business) on the contact's chat with the message typed in, and you tap **Send**. The
  contact's number needs its country code (`+91 ...`). From the computer this works when
  the phone is unlocked; Android may block opening WhatsApp while Assist is in the
  background.

### Phone and media

| Command | Phrases | Examples | Asks first |
| --- | --- | --- | --- |
| `set_volume` | `(set)? (the)? volume (to)? .level. (percent)?`, `turn (the)? volume (to)? .level. (percent)?` | `volume 30`, `set the volume to 50 percent` | no |
| `lock` | `lock (the\|my)? (phone\|screen\|device)` | `lock the phone` | no |

`lock` on the phone needs the Assist accessibility service (see [Android app](phone.md#android-app)).

### Screen

| Command | Phrases | Examples | Asks first |
| --- | --- | --- | --- |
| `screenshot` | `(take\|grab\|capture) (a)? (screenshot\|screen shot\|screen grab)`, `screenshot (please)?` | `take a screenshot`, `screenshot` | no |
| `ocr` | `(read\|scan) (the)? (text on)? (the)? screen`, `what does the screen say` | `read the screen`, `ocr screen`, `ocr shot.png` | no |
| `record` | `(start)? (record\|recording) .spec.` | `record screen`, `record audio for 2 min to talk.mka`, `record screen for 30s to demo.mkv` | voice: yes |
| `stop_recording` | `(stop\|end\|finish) (the)? (recording\|recorder)`, `stop recording (the)? (screen\|audio)` | `stop recording`, `end the recording` | no |
| `transcribe` | `transcribe <file>` | `transcribe talk.mka` | no |

- `screenshot [file]` saves a PNG and prints where. On the phone it goes to the gallery,
  `Pictures/Assist`.
- `ocr [screen | image file]` prints the text it reads, with the Windows OCR on Windows. The
  phone reads its screen only (with `ocrs`). Linux desktop OCR is not available yet.
- `record screen|audio [for <length>] [to <file>]`: lengths like `30s`, `30 seconds`,
  `2 min`, `1 hour`, at most 4 hours. Without `for` it records until you say "stop recording"
  (or stop the job), and at most for `[jobs] timeout` (10 minutes by default); a longer `for`
  needs a longer timeout. Needs `ffmpeg` on the computer.
- `stop recording` ends every recording on the device you say it to, computer or phone, and
  saves it; the job ends as done. On the phone, Stop in the recording notification does the
  same. On the computer, however a recording ends (this, stopping its job, its timeout),
  ffmpeg gets a few seconds to finish the file, so it stays playable.
- `transcribe <file>` writes the speech in an audio file as text, one line per sentence,
  with the same offline model as `assist listen`. WAV is read directly; other formats go
  through ffmpeg.
- Text from the screen or a recording is data: it is never run as a command.

### Web pages

| Command | Form | Example | Asks first |
| --- | --- | --- | --- |
| `read_page` | `read_page <url>` | `read_page https://example.com/news` | no |
| `page_links` | `page_links <url>` | `page_links example.com` | no |

`read_page` gives the page's title and the text of its headings, paragraphs and list items;
`page_links` gives `text - address` for each link. At most 200 lines, pages up to 2 MB;
`https://` is added when you leave it out. No scripts run. Addresses on this computer
(`localhost`, `127.0.0.1`) are refused, so a page cannot be used to reach the daemon or other
local services; your own network is fine. What a page says is data, never a command.

Addresses lose their dots and slashes in spoken sentences, so these are typed. With the AI
model on, "what does example.com say" can become a `read_page` proposal (see [AI](integrations.md#ai-optional)).

### Network tools (your own networks only)

| Command | Form | Example | Runs |
| --- | --- | --- | --- |
| `portscan` | `portscan <address, network or host>` | `portscan 192.168.1.0/24` | `nmap -sV -T4 --top-ports 100` |
| `fuzz` | `fuzz <url with FUZZ>` | `fuzz http://test.lan/FUZZ` | `ffuf` with `[net] wordlist` |
| `vulnscan` | `vulnscan <url>` | `vulnscan http://test.lan` | `nuclei` |

- Every target must be inside `[net] scan_scope`: an address or network inside a listed
  network, or a host name listed exactly. Anything else is refused before the tool starts.
  With an empty scope every scan is refused.
- They always ask first when typed on this computer, and are refused by voice, from a paired
  phone, from Telegram, from the AI model and in autopilot.
- The tools are separate programs you install yourself (nmap, ffuf, nuclei); results come
  back as short lines (`192.168.1.20 22/tcp ssh OpenSSH 9.6`, `301 http://test.lan/admin
  (169 bytes)`, `medium: Git config exposed at ...`), treated as untrusted.

Use them only on networks and hosts you own or have written permission to test.

### Files

| Command | Form | Example | Asks first |
| --- | --- | --- | --- |
| `rename` | `rename <find> [to] <replace> in <folder>` | `rename IMG_ to trip_ in ~/Pictures` | yes, with every change listed |
| `undo` | `undo [job]` | `undo`, `undo 12` | yes, with every change listed |

`rename` replaces text in the names of the files in one folder. The confirmation lists the
changes (the first 20, then a count) and the run refuses if the folder changed in between.
Each rename leaves an undo record; `undo` reverses the last one, `undo 12` the rename of job
12.

### Memory

| Command | Phrases | Examples | Asks first |
| --- | --- | --- | --- |
| `remember` | `remember (that)? .text.`, `make a note (that)? .text.` | `remember the spare key is in the drawer` | voice: yes |
| `recall` | `(what is\|what's\|what are) .subject.`, `do you remember .subject.`, `what do you know about .subject.`, `where did i .subject.`, `where (is\|are) .subject.` | `where is the spare key`, `what's the wifi password` | no |
| `forget` | `forget (about)? .subject.` | `forget the spare key` | yes |

Notes stay on the device (`memory.json`). List and forget them with `assist memory` or the
dashboard's Memory tab.

### Notifications

| Command | Phrases | Examples | Asks first |
| --- | --- | --- | --- |
| `read_notifications` | `(read\|show) (me)? (my)? (new\|latest\|recent)? notifications`, `(what are\|any) (my)? (new)? notifications`, `(do i have\|are there) any (new)? notifications`, `what did i miss` | `read my notifications`, `what did I miss` | no |

Reads the newest notifications (up to 10) from the apps in `[notifications] apps`, like
`WhatsApp, Priye: on my way`. On the phone they are its own; on the computer, those the
paired phone mirrored. The text comes from other people: it is read out, never run. To make
it ask first (anyone in the room can say it), set `[commands.read_notifications] risky = true`.
See [Android app](phone.md#notifications).

### Proactive messages

| Command | Phrases | Example |
| --- | --- | --- |
| `mute` | `stop telling me about (the)? .rule.`, `mute (the)? .rule. (rule\|alerts\|messages)?` | `stop telling me about background failed` |
| `unmute` | `(start)? tell me about (the)? .rule. again`, `unmute (the)? .rule. (rule\|alerts\|messages)?` | `tell me about background failed again` |

`.rule.` is the `name` of a rule in `[[proactive.rules]]` (see
[Pipes and automation](#proactive-messages-1)).

### Autopilot

| Command | Phrases | Who may say it |
| --- | --- | --- |
| `stop_autopilot` | `(stop\|pause\|halt) (the)? autopilot`, `autopilot off` | anyone, from anywhere |
| `start_autopilot` | `(start\|resume) (the)? autopilot`, `autopilot on` | the owner |

### The assistant itself

| Command | Phrases | Example |
| --- | --- | --- |
| `shutdown` | `shut (yourself)? down`, `shutdown`, `turn yourself off` | `shut down` |

On the computer this stops the daemon (and `assist listen` with it).

Saying the wake phrase alone ("hey Bee") gets "Yes, Prime?"; then say the request.

### Pipe stages

These work as stages after `|` (see [Pipes and automation](#pipes)):

| Stage | What | Example |
| --- | --- | --- |
| `head <n>` | The first `n` lines | `head 3` |
| `filter <text>` | Lines that contain the text (any case) | `filter error` |
| `grep <regex>` | Lines that match a regular expression | `grep ^E[0-9]+` |
| `count` | The number of lines | `count` |
| `sort` | Lines sorted (at most 100,000) | `sort` |
| `uniq` | Drops repeated lines next to each other | `uniq` |
| `save <path>` | Writes the lines to a file; asks first | `save errors.txt` |

### What works where

| Command | Windows | Linux | Phone | Computer, run on the phone |
| --- | --- | --- | --- | --- |
| open_app | yes | yes | yes | |
| close_app | yes | | | |
| search | yes | yes | | |
| shell, run_script, run_pipe | yes | yes | | |
| call, send_sms, send_whatsapp | | | yes | yes |
| set_volume, lock | | | yes | yes |
| screenshot, ocr | yes | screenshot needs xcap libraries | yes | |
| record | yes (ffmpeg) | yes (ffmpeg) | yes | |
| stop_recording | yes | yes | yes | |
| transcribe | yes | yes | | |
| rename, undo | yes | yes | | |
| build_project, test_project, lint_project | yes | yes | | |
| read_page, page_links | yes | yes | | |
| portscan, fuzz, vulnscan | if installed | if installed | | |
| pipe stages (transforms) | yes | yes | yes | |
| remember, recall, forget | yes | yes | yes | |
| mute, unmute, autopilot | yes | yes | mute, unmute | |
| read_notifications | mirrored | mirrored | yes | |
| send_telegram, read_telegram | yes | yes | | |

A command a device cannot do answers "I can't do that on this device."

## Pipes and automation

How to chain commands, save them, run them on a schedule or when something changes, have
assist speak up on its own, and give it standing goals.

- [Pipes](#pipes)
- [Saved pipes](#saved-pipes)
- [Conditions](#conditions)
- [Schedules](#schedules)
- [Triggers](#triggers)
- [Webhooks](#webhooks)
- [Proactive messages](#proactive-messages)
- [Autopilot](#autopilot)

### Pipes

Join commands with `|`. Each stage reads the lines the stage before it wrote:

```text
run build | filter error | save build-errors.txt
ocr screen | grep ^Error | count
$ git log --oneline | head 5
```

- A stage is either a transform (`head`, `filter`, `grep`, `count`, `sort`, `uniq`, `save`;
  see [Commands](#pipe-stages)) written `<name> <arg>`, or any command that
  needs no question (`run build`, `ocr screen`).
- `$ a | b` is one system-shell command with its own pipe; `$` must come first.
- Stages are checked before anything runs: a stage that cannot take input, or one after a
  stage with no output, is refused with a reason.
- One confirmation covers the whole pipe. The readback lists every stage that may run.
- The pipe is one group of jobs that takes one lane slot. Stopping any stage stops the pipe;
  a failed stage cancels the later ones; a stage that stops reading (`head 3`) ends the
  earlier ones.
- Only the last stage's output is logged.

### Saved pipes

Give a pipe a name in `config.toml` and run it with "run <name>":

```toml
[pipes]
errors  = { run = "run build | filter error | save build-errors.txt", retry = 1 }
nightly = { run = "run backup", on_error = "errors", if = "node.charging", unattended = true }
```

| Key | Default | What |
| --- | --- | --- |
| `run` | required | The pipe |
| `retry` | `0` | Run it again this many times if it fails, 2 seconds apart |
| `on_error` | none | A pipe, or another saved pipe's name, to run when the last try failed |
| `if` | none | A [condition](#conditions); when false the pipe is skipped with "Not running ...: ... is not true." |
| `unattended` | `false` | Allowed to start from a schedule, trigger or goal, with nobody there |

Retries and `on_error` run in the same lane slot. A saved pipe that cannot work (an unknown
command, a bad stage) makes config loading fail with the reason; a stage this device lacks
does not.

An unattended pipe may not need a confirmation: nobody is there to give one. If a stage would
ask (a `save`, a script), the run is refused.

### Conditions

Conditions are used by `if` on saved pipes, `on` of triggers, proactive rules and goals.

```text
node.battery < 20 and not node.charging
app.focused == 'code.exe' or user.idle > 600
(node.battery <= 15) or screen.locked
```

- Operators: `==`, `!=`, `<`, `<=`, `>`, `>=`; combine with `and`, `or`, `not` and
  parentheses.
- Values: fact names, numbers, `'text'` in single quotes, `true`, `false`. A fact alone
  means "is true".
- A fact that is not set makes its comparison false.
- Facts on this device: `assist fact` (see [CLI reference](#fact)).

For proactive rules, a notification that arrives sets `notification.app`,
`notification.title` (usually the sender) and `notification.text`, for example
`notification.app == 'WhatsApp' and notification.title == 'Priye'`.

For proactive rules, a job that ends also sets `job.` facts: `job.failed` (failed or timed
out), `job.done`, `job.state`, `job.command`, `job.title`, `job.lane`, `job.source`,
`job.id` and, when it failed, `job.error`.

### Schedules

Run a saved pipe (marked `unattended`) at a time or interval:

```toml
[[schedules]]
run = "errors"
at = "07:30 mon-fri"

[[schedules]]
run = "nightly"
every = "1h"
missed = "run"
```

| Key | What |
| --- | --- |
| `run` | The saved pipe |
| `at` | A local time `HH:MM`, optionally with weekdays: `mon-fri`, `sat,sun`, `mon,wed,fri` |
| `every` | An interval: `90s`, `15m`, `1h`, `1d` (at least 1 minute) |
| `missed` | `skip` (default): wait for the next time. `run`: run once after the computer wakes up if a time was missed |

Give exactly one of `at` or `every`. A run more than 2 minutes late counts as missed.

### Triggers

Run a saved pipe (marked `unattended`) when a fact condition turns true, or when a folder
changes:

```toml
[[triggers]]
run = "errors"
on = "node.battery < 20"

[[triggers]]
run = "sort-downloads"
watch = "~/Downloads"
```

| Key | What |
| --- | --- |
| `run` | The saved pipe |
| `on` | A condition; fires when it turns true, not again while it stays true |
| `watch` | A folder; fires after changes settle for 2 seconds (a copy of many files fires once). Changes in the 10 seconds after it fired are ignored, so a pipe writing into the folder does not loop |

Give exactly one of `on` or `watch`.

### Webhooks

Let another program on this computer start a saved pipe with an HTTP call, for example a
backup tool when it finishes, a home automation server, or a script:

```toml
[pipes]
sort-downloads = { run = "run sort_downloads", unattended = true }

[webhooks]
downloads = { run = "sort-downloads" }
```

Give the hook a token (any long random text), stored as the secret `webhook_<name>`:

```sh
assist secret set webhook_downloads
```

Then call it:

```sh
curl -X POST -H "Authorization: Bearer <token>" http://127.0.0.1:7720/hook/downloads
```

| Answer | Means |
| --- | --- |
| `202 {"run": "...", "jobs": [12]}` | Started; the job ids |
| `200 {"skipped": "..."}` | The pipe's `if` does not hold |
| `401` | Wrong or missing token (the daemon prints a hint when no token is set) |
| `404` | No hook with that name |
| `409 {"error": "..."}` | The pipe may not run unattended, with the reason |
| `429` | Called again within a second |

Rules:

- A hook is a trigger like a schedule: the caller decides **when** the pipe runs, never
  **what**. The request body is not read, so nothing in it can become a command.
- The pipe must be marked `unattended` and run without any confirmation. The job's source is
  `webhook:<name>`, so it shows in Jobs and Audit.
- Hook names use `a-z`, `0-9`, `_` and `-` (at most 40 characters).
- Each hook runs at most once a second; this also slows down guessing tokens.
- The daemon listens on `127.0.0.1` only, so only programs on this computer can call hooks.
  The Host header must be `127.0.0.1:<port>` (or `localhost:<port>`).

### Proactive messages

Rules that make assist speak up unasked:

```toml
[proactive]
quiet_hours = "23:00-07:00"
max_per_hour = 4
sink = "speak"

[[proactive.rules]]
name = "background failed"
on = "job.failed and job.lane == 'background'"
say = "{address}, {title} failed."

[[proactive.rules]]
name = "priye"
on = "notification.title == 'Priye'"
say = "Priye on {app}: {text}"

[[proactive.rules]]
name = "battery low"
on = "node.battery < 15 and not node.charging"
say = "Battery at {node.battery} percent."
every = "30m"
sink = "notify"
```

| Key | Default | What |
| --- | --- | --- |
| `quiet_hours` | none | No messages in this window (it may cross midnight) |
| `max_per_hour` | `4` | Limit for all rules together |
| `sink` | `speak` | `speak`: `assist listen` says it and the dashboard shows it. `notify`: a desktop notification |
| `rules[].name` | required | The name you mute it by |
| `rules[].on` | required | A condition. With `job.` facts it is checked when a job ends, with `notification.` facts when a notification arrives; otherwise when the condition turns true |
| `rules[].say` | required | The message. Filled in: `{address}`, fact names (`{node.battery}`) and, for job rules, the job fields without `job.` (`{title}`, `{command}`, `{error}`, `{state}`, `{lane}`, `{id}`) |
| `rules[].every` | `10m` | At most one message from this rule per interval |
| `rules[].sink` | `[proactive] sink` | Where this rule's messages go |

A message passes the gates in this order: muted, the rule's interval, quiet hours, the hourly
limit. A message held back is dropped, not queued.

Mute a rule by saying "stop telling me about battery low" (or typing `mute battery low`);
"tell me about battery low again" undoes it. The phone runs its own rules with its own facts.

### Autopilot

Standing goals that run a saved pipe on a trigger with nobody watching, within limits you
set. Off by default.

```toml
[autopilot]
enabled = true

[[autopilot.goals]]
name = "nightly-errors"
objective = "Collect build errors every night"
run = "errors"
trigger = { at = "02:00" }
allow = ["run_script", "filter", "save"]
budget = { jobs_per_day = 20, max_runtime = "10m" }
expires = "2026-12-31"
```

| Key | Default | What |
| --- | --- | --- |
| `enabled` | `false` | Autopilot as a whole |
| `goals[].name` | required | The goal's name |
| `goals[].objective` | `""` | What it is for, shown in the dashboard |
| `goals[].run` | | The saved pipe it runs; give this or `plan` |
| `goals[].plan` | `false` | The AI model plans the steps from `objective` each time (needs `[ai] enabled`); give this or `run` |
| `goals[].trigger` | required | One of `at`, `every` (with `missed`), `on`, `watch`, as for schedules and triggers |
| `goals[].allow` | required | The commands it may use; every stage of the pipe must be in it |
| `goals[].budget.jobs_per_day` | `50` | Jobs per local day |
| `goals[].budget.max_runtime` | `5m` | How long one run may take |
| `goals[].expires` | required | `YYYY-MM-DD`; the goal stops after this day |

Rules:

- Goals run with the `autopilot` trust level, as source `autopilot:<goal>`, so every step is
  audited and STOP ALL stops it.
- Every stage must be in `allow` and allowed without a confirmation. Named scripts count as
  allowed when `run_script` is in `allow`; raw shell never is. Otherwise the goal pauses and
  you get a notice.
- Config loading refuses a goal that allows a command needing `delete`, `send`, `net.scan`,
  `secrets.write`, `config.write`, `admin`, `record` or `memory.write`.
- A run past `max_runtime` is stopped and pauses the goal; going past `jobs_per_day` pauses
  it.
- A goal with `plan = true` asks the AI model for up to 5 steps toward its `objective`,
  using only commands in `allow`. Every step passes the same checks as a saved pipe's
  stages, or the goal pauses with the reason. Steps run one after another; each counts
  against `jobs_per_day`, and all of them together against `max_runtime`. See
  [AI](integrations.md#ai-optional).
  ```toml
  [[autopilot.goals]]
  name = "quiet-nights"
  objective = "At night, turn the volume down"
  plan = true
  trigger = { at = "23:00" }
  allow = ["set_volume"]
  expires = "2026-12-31"
  ```
- Controls: `assist autopilot [on|off|pause <goal>|resume <goal>]`, the dashboard's Autopilot
  tab, "stop autopilot" (anyone may say it), "start autopilot" (local only).

## Voice

assist listens, understands and answers on the device. No audio leaves it. This section covers
the computer; the phone is in [Android app](phone.md#voice).

### Listening

1. Start the daemon: `assist serve`.
2. In another terminal:
   ```sh
   assist listen
   ```
3. The first time, it lists the voice models it needs and asks before downloading them.
4. When it prints `Listening on <mic>. Say "hey Bee" first`, say the wake phrase, then the
   request: "hey Bee, open firefox".

```text
Listening on Headset Microphone. Say "hey bee" first or type; Enter alone pauses, Ctrl+C stops.
> open firefox  [voice 0.52]
Opening firefox.
> open code
Opening code.
>
```

| Key | What |
| --- | --- |
| A typed line, then Enter | Runs it as if typed in `assist run` (keyboard trust, not spoken) |
| Enter alone | Pause or resume the microphone |
| Ctrl+C | Stop listening |

A question asked by voice ("Call mom?") is answered by voice or in the dashboard, not at the
prompt.

`--device <text>` picks the microphone whose name contains the text. By default a connected
headset is used, else the system default.

### Wake phrase and awake window

- The wake phrase is "hey <name>", "okay <name>" or "ok <name>", with the name from
  `[persona] name` (default "Bee").
- Set `[persona] wake_word = "bumblebee"` for one longer phrase instead, if the short name
  wakes it by mistake.
- The wake phrase alone gets "Yes, Prime?"; then say the request.
- After an exchange, requests within `[voice] awake` (default 60 seconds) need no wake
  phrase. After that it waits for the wake phrase again.
- Saying the wake phrase while it speaks stops the reply (barge-in).

### Trust and confirmations by voice

Anyone in the room can speak, so voice requests get the `voice` trust level:

- The system shell is refused by voice.
- Calls, texts, file writes, recording and "remember" are confirmed.
- With a voiceprint, a spoken "yes" confirms only when the voice is yours. Without one, or
  when the voice does not match, it says "Sorry, I don't recognise your voice. Confirm on
  screen." and you confirm in the dashboard or the terminal.

The printed `[voice 0.52]` is how close the voice was to your voiceprint.

### Voiceprint

```sh
assist listen --enroll             # record it: read the sentences it shows
assist listen --enroll --forget    # delete it
```

The voiceprint is stored in the data directory (`voiceprint.txt`), readable by your user
only, and never sent anywhere. Tune `[voice] speaker_threshold` (default `0.35`): raise it if
other voices get through, lower it if yours is refused.

### Models

Downloaded once, with your consent, into `<data dir>/models`:

| Model | Size | Used for |
| --- | --- | --- |
| Silero VAD | 1 MB | Telling speech from silence |
| Kroko streaming zipformer (English) | 55 MB | Speech to text |
| Zipformer keyword spotter (gigaspeech) | 18 MB | The wake phrase |
| 3D-Speaker CAM++ | 30 MB | Your voiceprint |

They come from the sherpa-onnx releases on GitHub over HTTPS. Delete the folder to remove
them; `assist listen` asks again next time.

### Spoken replies

- Windows: the built-in Windows voice.
- Linux: speech-dispatcher (`spd-say`), run as a separate program. Install
  `speech-dispatcher` if replies are silent.

### Transcribing files

`transcribe <file>` turns the speech in an audio file into text with the same model (see
[Commands](#screen)). The text is data: it is never run as a command.

### Tips

- A headset beats a laptop microphone by a lot.
- Speak the request after a short pause following the wake phrase.
- Words it often mishears can be taught as phrases (see [Phrases and replies](reference.md#phrases-and-replies)).

## Dashboard

The dashboard is a local web page served by the daemon: a chat with the assistant and a
control panel for everything it does. It runs on this computer only.

### Opening it

```sh
assist serve --open
```

This starts the daemon if it is not running, and opens the default browser with a one-time
sign-in link; the browser then keeps a session. With a daemon already running it only opens
the dashboard. The daemon started at login (`assist install-autostart`) opens it too. When no
browser opens, the link is printed instead; it works once, within a minute. The address is
`http://127.0.0.1:7720` unless `[server] bind` says otherwise; opening it without the link
asks you to sign in with `assist serve --open`.

The **Stop all jobs** button at the top stops every job at once, from any tab.

### Tabs

#### Chat

Type what you would say: `open firefox`, `run build`, `$ ls`. Replies, questions and job
output appear here. Proactive messages with `sink = "speak"` are shown here too.

#### Jobs

Every active and recent job: id, state, lane, source (`cli`, `web`, `voice`, `node:<phone>`,
`autopilot:<goal>`, ...) and title. Per job: stop, pause, resume and its log. **Refresh**
reloads the list.

#### Waiting

Questions that clients are waiting on, such as "Call Mom?" asked to `assist listen` or the
phone. Answer with **Yes** or **No**; your answer counts as theirs, so you can confirm a voice
request on screen.

#### Memory

What the assistant remembers, with where it came from, when it was added and last used.
**Forget** single notes, or **Forget everything**. Notes stay on this computer.

#### Autopilot

The goals from `[[autopilot.goals]]`: state, jobs today, expiry and objective. Switch
autopilot on or off, and pause or resume each goal. See
[Pipes and automation](#autopilot-2).

#### Secrets

Secret names, their last 4 characters and when they were set. Add, replace or delete a
secret. Values can be written but never read back.

#### Commands

- **Explain:** type a sentence to see the command, slots, readback and policy decision, as
  `assist run --explain` does.
- **Not understood recently:** sentences that matched nothing, how often they were said, and
  a place to pick the command they meant and the phrase to learn (**Add phrase**), or
  **Dismiss** it. Adding writes to
  `phrases/user.toml` and applies at once (see [Phrases and replies](reference.md#learning-from-misses)).

#### Settings

- **Always ask before running:** the `risky` switch per command, applied at once.
- **Jobs:** lanes and job limits, applied after a restart.

Saving writes `config.toml` and keeps its comments and layout.

#### Audit

The audit log: time, event, job, source and action of everything that ran or was refused.
**Refresh** reloads it. The full log is in `audit/` in the data directory.

#### Nodes

Paired devices: state (connected, away, or away but can be woken by push), requests running
on them or waiting for them, what they can do, when they were paired and last seen.
**Remove** unpairs a device and drops its connection. See [Devices](phone.md#devices-computer-and-phone-together).

#### Clients

Connected clients: id, kind (`cli` for token clients such as `assist run` and
`assist listen`, `web` for browser sessions, `node` for paired devices, `telegram` for a
Telegram chat), program and since when. **Revoke** disconnects one; a revoked browser session must sign in again.

### Safety

- The page only works from this computer. The daemon checks the Host and Origin of every
  request, and pages are served with a strict Content Security Policy.
- Output is shown as plain text, never as HTML, so job output cannot inject anything.
- Admin actions (secrets, settings, revoking, Stop all) are for local clients only.
