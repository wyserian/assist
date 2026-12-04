# PLAN — Assist, a personal automation & voice assistant

> Project name `assist` (crates `assist-*`, binary `assist`). The assistant's name, wake word and how it
> addresses you are configuration (`[persona]`, defaults "Bee" / "Prime"); no persona name is hard-coded.
> Items marked **(default)** are recommended defaults still waiting for owner confirmation (§12).

Offline-first, automation-first, AI-optional personal assistant.
One Rust core runs on every device; each platform adds a thin native layer.
Primary: desktop (Linux + Windows). Secondary: Android. Later: Raspberry Pi, ESP32, Arduino.
Hardware target is **low-spec** (weak laptop, weak phone). Every decision optimises for low CPU,
low RAM, fast response and security.

---

## 1. Principles (non-negotiable)

1. **Text in, text out.** The core never touches mic, speaker, screen or network. Its only I/O is
   its own data directory. Voice, chat, CLI, Telegram, API are adapters.
2. **Automation first, AI optional.** Rules → semantic match → optional LLM. Everything works with
   no LLM and no internet.
3. **Dialog, not one-shot.** Missing details are asked for, ambiguity is asked about, risky actions
   are read back and need "yes", follow-ups and corrections work, "cancel" works in every state.
4. **Risk is data.** A policy table (capability × trust) plus per-command `risky` lives in config.
5. **Narrow recognition beats smart recognition.** Command mode uses a grammar built from the
   configured phrases, narrowed by context. Dictation only for free-text slots.
6. **Data is never a command.** Output of OCR, scraping, LLM, messages can only *propose* actions;
   it is never fed back into the matcher.
7. **Every control is a protocol call.** CLI, dashboard, Telegram and phone are equal clients.
8. **Secrets by name, write-only.** No API returns a secret value.
9. **Local by default, network by choice.** Localhost / mesh only, auth on every connection,
   Host + Origin check, audit log. Every online feature is opt-in per device.
10. **Logic in Rust, platform glue in Kotlin/OS code.**
11. **Extend without breaking.** Stable `Action` trait, versioned additive protocol.
12. **Interop over re-implementation.** Speak MCP, MQTT, Wyoming, webhooks instead of rebuilding
    what Home Assistant, n8n or KDE Connect already do.
13. **Small first.** Each crate, dependency and feature arrives in the phase that needs it.

---

## 2. Requirements (condensed)

- Do tasks: open apps, run shell/scripts, search, scrape, build/test projects, run tools.
- Transform & route: filter/transform input and **pipe** it to another action, app, API, file, chat.
- Phone: SMS, calls, contacts, media, lock, recording, OCR.
- Triggers: voice, CLI, chat UI, Telegram, web, MCP, timers, file watch, device context
  (battery, Wi-Fi, focused app). Every action reachable from every interactive trigger.
- Messaging: Telegram and WhatsApp.
- Realtime OCR, STT, TTS. Optional AI / MCP.
- **Control panel:** see every running, queued, paused and finished job; stop, pause, resume,
  re-run; manage API keys and settings.
- **Jarvis feel:** persona, long-term memory, proactive alerts, free conversation, barge-in,
  room microphones (§3.17).
- Secure encrypted device-to-device communication.
- Open source wherever possible.

---

## 3. Architecture

### 3.1 Shape

```
 Triggers (adapters)          assist daemon: one per device ("node")                    Actions
 ───────────────────          ──────────────────────────────────────────────────        ─────────────────
 CLI ───────────┐             ┌ Gateway: Host+Origin check, token/cookie → Principal ┐   built-in (Cargo features)
 Web chat/Dash ─┤             │                                                      │    shell, scripts, apps,
 Voice ─────────┤  Utterance  │ Normalize → Match → Dialog → Policy → Scheduler ─────┼──► search, scrape, files,
 Telegram ──────┼───────────► │  rules→semantic→LLM  (per conv)  (table)  lanes+locks│    ocr, screen, record,
 Timer/Watch ───┤             │                                                      │    messaging, net-tools
 MCP / webhook ─┘             │ Facts  Secrets(trait)  Store(SQLite)  Audit  Router  │   external: MCP servers
 Sinks ◄── Reply / JobUpdate ─└──────────────────────────────────────────────────────┘
 chat, speak, Telegram, file, webhook, notify, dashboard
```

- **Daemon + thin clients.** One daemon per device ("node").
- **Built-in actions** run in-process behind Cargo features.
- **External plugins are MCP servers over stdio.** Each MCP tool becomes an `Action`. A crashing
  plugin never takes the daemon down.

### 3.2 Request flow

1. Adapter sends text; the gateway attaches a **Principal** →
   `Utterance { text, principal, conv }`.
2. **Normalize** (case, punctuation, number words) → **Match**:
   1. rules (compiled phrases) →
   2. semantic match (small embedding model vs. all phrases, Phase 2) →
   3. optional LLM constrained to `{command, slots}` from the command list (Phase 7).
   Result: `Intent { command, slots, score }`, `Suggestions`, or shell (`$` prefix / accepted
   "run as shell?").
3. **Dialog** per conversation (§3.5).
4. **Policy** (§3.6) → allow / confirm / deny.
5. **Scheduler** creates a **Job**, replies `accepted #42` (< 50 ms).
6. Action runs with `JobCtx`; output streams to subscribers, next pipe stage, sinks.
7. Every transition is appended to the audit log.

### 3.3 Protocol

One protocol everywhere: **WebSocket**, **JSON text frames (default)**; audio/image chunks as
binary frames whose header references the message `id`. MessagePack may be negotiated later via
WS subprotocol — if so it must use named (map) encoding (`rmp_serde::to_vec_named`), otherwise
adding fields breaks old clients.

```rust
struct Envelope {
    v: u16,              // 1
    id: Uuid,            // this message
    re: Option<Uuid>,    // message this answers
    conv: Option<Uuid>,  // conversation; dialog state key
    kind: Kind,          // hello | utterance | reply | job_update | subscribe | event
                         // | rpc | rpc_result | sync | ping | pong
    from: NodeId,
    to: Dest,            // node id | "hub"
    ts: u64,             // unix ms; HLC only inside sync events
    body: serde_json::Value,
}
```

- Unknown fields and kinds are ignored (and logged). Changes are additive only.
- Admin operations use `rpc { method, params }`: `jobs.list`, `jobs.control`, `secrets.set`,
  `config.set`, `facts.get`, … — not new kinds.
- `subscribe { topics }` → snapshot, then deltas (dashboard, CLI `jobs --watch`).
- No gRPC/QUIC, no local IPC transport in v1: the CLI uses the localhost WebSocket.

### 3.4 Principals and trust

```rust
struct Principal { source: Source, user: String, node: NodeId, trust: Trust }
enum Trust { Local, OwnerRemote, Voice, Untrusted }
```

| Trust | Who |
|---|---|
| `Local` | CLI with token, dashboard cookie, on this machine |
| `OwnerRemote` | paired device over mesh, allowed Telegram user IDs |
| `Voice` | mic on any device (anyone in the room, a TV included); raised to `VoiceOwner`-level confirm rights only with speaker verification (Phase 2) |
| `Untrusted` | LLM proposals, MCP clients, OCR/scraped/message content, webhooks |

Timers, file watch and context triggers are **unattended**: they run only commands marked
`unattended = true` and can never confirm. Autopilot goals (§3.18) are unattended too and use
their own `autopilot` policy column.

### 3.5 Dialog

States: `Idle → Asking(slot) | Disambiguating(candidates) → Confirming(frozen plan) → Submitted`.

- `cancel` valid in every state; pending questions expire.
- **Disambiguation:** fuzzy slot matches with several candidates → "Sam Lee or Sam Roy?".
- **Follow-ups:** last command + slots kept per conversation ("open firefox" … "close it").
- **Corrections:** "no, I meant dad" re-fills the last slot and re-confirms.
- **Multi-intent:** split on "and"/"then" only when every part matches a command.
- **Confirmation binding:** a "yes" counts only from the same principal + conversation (or a
  `Local` principal on the dashboard), within the timeout. The readback shows the fully resolved
  action (exact shell string, number, file list). Arguments are frozen once confirmed.

### 3.6 Policy

Default table (overridable in config). Decisions: `allow | confirm | deny`.

| Capability | local | owner_remote | voice | untrusted | autopilot |
|---|---|---|---|---|---|
| `read` (search, fs.read, ocr, screen) | allow | allow | allow | confirm | allow |
| `apps`, `media` | allow | allow | allow | confirm | allow |
| `shell` | allow if typed `$`, else confirm | confirm (Telegram off by default) | deny | confirm | deny (named scripts granted by the goal only) |
| `fs.write`, `delete`, `rename.bulk` | confirm | confirm | confirm on screen | confirm | allow inside the goal's `paths`, else confirm; `delete` always confirm |
| `send` (sms, call, telegram, post) | confirm | confirm | confirm by voice | confirm | only to the owner (`notify`, `telegram me`), else confirm |
| `net.scan` | confirm + scope allowlist | deny | deny | deny | deny |
| `secrets.write`, `config.write`, `admin` | allow (dashboard) | deny | deny | deny | deny |
| `record` (microphone, screen) | allow | confirm | confirm | deny | deny |
| `memory.write` (remember) | allow | confirm | confirm | deny | deny |

"confirm" for autopilot means the step waits in the dashboard **Waiting** tab (or Telegram) until
you answer; the goal pauses meanwhile.

- Per-command `risky = true` forces confirm.
- **Taint rule:** output of an action with `untrusted_output` stays tainted through all later
  pipe stages; tainted data reaching a `send` sink always needs confirmation.
- Policy may read facts (§3.10), e.g. "deny `send` when `screen.locked` and source is voice".
- Capabilities are policy labels, not isolation, until sandboxing (later: landlock).

### 3.7 Matcher and phrases

Phrase files are **TOML** (no YAML dependency).

```toml
# config/phrases/en/messaging.toml
[send_sms]
slots   = { contact = "list:contacts", text = "text" }
phrases = ["(send (a)? message|text) (to)? .contact. (saying .text.)?"]
```

Syntax: `a|b` alternatives, `( )` grouping, `?` optional, `.name.` slot.

Slot types:
- `list:<table>` — closed values from config (apps, contacts, scripts, pipes); fuzzy via `strsim`.
- `number`, `duration`, `time` — built-in parsers.
- `text` — free text (dictation in voice mode).

Implementation: a small hand-written parser (no library) → compiled to `regex`; a `RegexSet` finds candidates,
captures fill slots. Tie-break: most literal words wins. Default phrases are embedded in the
binary; user files override per command. The matcher sits behind a `Matcher` trait so the
semantic and LLM stages plug in without changing callers.

- **Context-aware grammars:** each command may declare `when = "app.focused == 'code'"`; only
  active commands go into the voice grammar (smaller grammar → fewer errors).
- **Filler words:** when the input as said matches nothing, the rule stage tries again without
  leading and trailing filler words ("okay so can you ... please"); the English lists live in
  the matcher.
- **Semantic stage (deferred from Phase 2):** small sentence-embedding model (bge-small / MiniLM
  class, ONNX, ~30 MB, measure) compares input with all phrases; above threshold → Intent, else
  suggestions. Built when recorded misses show paraphrases the rules and filler words cannot
  catch.
- **Learn from misses:** unmatched input is logged; the dashboard suggests "add 'fire up chrome'
  as a phrase for `open_app`?".
- Evaluate compatibility with Home Assistant `hassil` sentence templates (shared phrase data and
  test format for many languages) before the syntax grows.

### 3.8 Jobs and scheduler

```rust
struct Job { id: JobId /* node:seq, e.g. laptop:42 */, command, slots, principal, conv, node,
             lane: Lane, state: JobState, group: Option<JobId> /* pipe */, created, started,
             finished, exit: Option<i32>, output: OutputRef }
enum JobState { Queued, Running, Paused, Done, Failed, Cancelled, TimedOut, Interrupted }
```

- **Lanes:** `interactive` (default 2 concurrent), `background` (default 3). Background processes
  run at low OS priority (`nice` / `BELOW_NORMAL_PRIORITY_CLASS`).
- **Exclusive resources:** `mic`, `camera`, `screen_record`, `speaker` — a second job queues.
- **Controls:** stop, pause, resume, re-run, raise priority, **STOP ALL** (kill switch: cancels
  everything and disables remote sources until re-enabled; also a hotkey).
- **Stop** kills the whole process tree (Job Objects on Windows, process groups on Linux).
- **Pause:** queued → held; external process → SIGSTOP/SIGCONT (Linux), `NtSuspendProcess`
  (Windows, best effort); built-in → cooperative checkpoint. Actions declare `pausable`.
  Built (Phase 3): `assist job pause|resume <id>`, rpc `jobs.pause|resume`, dashboard buttons.
  Actions that start processes report them (`Chunk::Process`); pausing suspends every
  process in the job's tree (sysinfo walks it) and holds the whole pipe; the timeout clock
  stops while paused; a job that runs no process cannot be paused (no cooperative
  checkpoint yet). `jobs.list` adds CPU (whole percent of the machine) and memory per
  running job, sampled only when asked. The OS side is the `Processes` trait in core,
  implemented in `assist-actions` (`processes.rs`, audited `processes_win32.rs`).
- **Durability:** after a daemon restart, `Running` jobs become `Interrupted` with a re-run
  button. Schedules missed while asleep follow `missed = "run" | "skip"`.
- Per-job timeout, output cap; last 64 KB in SQLite, full log in `jobs/<id>.log` with retention.
- Pending dialogs (waiting for an answer / "yes") are listed separately, not as a job state.

### 3.9 Actions (plugin contract)

```rust
pub trait Action: Send + Sync {
    fn manifest(&self) -> &Manifest;
    fn run(&self, ctx: JobCtx, input: Input, out: Output) -> BoxFuture<'static, Result<(), ActionError>>;
}
pub struct Manifest {
    name: &'static str, version: &'static str,
    input: DataKind, output: DataKind,   // Text | Lines | Json | File | Image | Audio | Empty
    capabilities: &'static [Capability],
    pausable: bool, untrusted_output: bool, undo: bool,
    exclusive: &'static [Resource], platforms: &'static [Os],
}
pub struct JobCtx { job: JobId, principal: Principal, cancel: CancellationToken,
                    pause: PauseGate, secrets: SecretGrant, facts: FactsRead,
                    limits: Limits, cwd: PathBuf }
// Input/Output = bounded tokio mpsc of Chunk → backpressure.
```

- Unsupported on this device → "not available here" or route to a node that has it (§3.13).
- `undo = true` actions write an undo record (bulk rename first).
- **Preview** (built with bulk rename): an action may implement `preview(plan)`, returning
  one line per change. Before deciding, the dialog calls it through the scheduler, shows the
  lines before the confirmation question and freezes them into the plan's `preview` slot;
  `run` recomputes and refuses when the changes differ ("the files changed since you
  confirmed"). This is how a confirmation shows the exact file list (§3.5).
- **Typed commands:** a command whose manifest names an `arg` slot and reads no input can be
  typed `<name> <rest>`, with the rest kept as typed (`rename IMG_ to trip_ in ~/Pictures`,
  `undo`, `undo 12`).

### 3.10 Facts (device state)

A small key/value store of current state, updated by adapters, read by triggers, policy, context
grammars and pipe conditions: `node.battery`, `node.charging`, `net.ssid`, `screen.locked`,
`app.focused`, `location.zone` (phone), `user.away`. Facts are not synced by default; a node can
publish selected facts to the hub. (Built in Phase 3 together with its first consumers.)

- Store: `Facts` in core, values number / bool / text, bounded (256 facts, 256-byte text),
  not stored on disk. Sources live in `assist-actions` (feature `facts`); the daemon samples
  them every 30 s off the async runtime. `assist fact` (rpc `facts.list`) shows them.
- Desktop sources so far: `node.battery`, `node.charging` (plugged in) from WinRT
  `PowerManager` on Windows and `/sys/class/power_supply` on Linux; on Windows also
  `app.focused` (foreground app's file name, e.g. `Code.exe`) and `user.idle` (seconds since
  the last input) from Win32. On Linux those two need X11 or Wayland libraries (later).
- Conditions (`if` on saved pipes now; fact triggers and proactive rules later): `and`, `or`,
  `not`, `== != < <= > >=`, parentheses, numbers, `'text'` (compared ignoring case),
  `true`/`false`. A fact that is not set makes its comparison false. The dialog checks a
  saved pipe's `if` when it is run, so every trigger gets the same check.

### 3.11 Pipes

`ocr screen | filter error | telegram me`

- Each stage is a job; the pipe is one job group that takes one lane slot. Data kinds
  (`Empty`, `Lines`) are type-checked at parse time. Stopping any stage stops the pipe; a failed
  stage cancels the later ones; a stage that stops reading (`head`) ends the earlier ones.
  Lines between stages are not logged, only the last stage's output.
- `|` splits any input that does not start with `$` (`$ a | b` stays a system-shell pipe). A
  transform is written `<name> <arg>` with the argument kept as typed; other stages are matched
  like any command and must need no question.
- Built-in transforms: `filter`, `grep`, `count`, `sort`, `uniq`, `head`, `save <path>`
  (`fs.write`). Later: `map` and `json` (need an expression syntax), `post <url>` (`send`,
  with the first HTTP action).
- Control: `on_error = "<pipe>"`, `retry = N`, `if <fact condition>`. No visual editor.
- Saved pipes are named commands in config: `[pipes] name = { run, retry, on_error }`, run with
  "run <name>". `on_error` is a pipe or another saved pipe's name. Retries (2 s apart) and the
  `on_error` pipe run as new jobs in the same lane slot. One confirmation covers everything
  that may run, so the readback lists the retry count and the `on_error` stages. A saved pipe
  that cannot work fails config loading; a stage this device lacks does not.

### 3.12 Triggers

Adapters that emit Utterances, so the core never changes: CLI, web, voice, Telegram, MCP client,
webhook (`Untrusted`), timer (`[[schedules]]`), file watch (`notify`), fact change
(`on = "node.battery < 20"`). Unattended rules from §3.4 apply.

- Built (Phase 3): `[[schedules]] { run, at = "07:30 mon-fri" | every = "1h", missed }` and
  `[[triggers]] { run, on = "<condition>" | watch = "<folder>" }`. `run` names a saved pipe
  marked `unattended = true` (checked at config load); the run is refused when anything in it
  would need a confirmation. Fact triggers fire when the condition turns true (once per
  change); folder triggers fire 2 s after changes settle, then ignore the folder for 10 s.
  Schedules use the local time zone (`jiff`), checked every 15 s; more than 2 min late counts
  as missed while asleep. The daemon prints what each trigger did; the jobs it starts are
  audited as usual with source `schedule` or `trigger`.

### 3.13 Nodes, remote, sync (Phase 5)

```mermaid
sequenceDiagram
    participant T as Telegram
    participant H as Hub (laptop / Pi)
    participant P as Push server
    participant Ph as Phone node
    T->>H: "text mom saying hi" (hub polls, outbound only)
    H->>T: Send "hi" to Mom (+91…)? yes/no
    T->>H: yes
    Note over H: router: sms capability on phone, phone offline → queue job
    H->>P: wake phone
    P-->>Ph: wake-up signal
    Ph->>H: connect over mesh, signed hello, pull queue
    Ph->>Ph: send SMS
    Ph->>H: job done
    H->>T: sent
```

- **Topology:** hub-and-spoke over `iroh` (QUIC, built into assist on every node, no separate
  VPN app). Peers dial each other by node key; n0's free public relays only help them find
  each other and carry encrypted traffic when no direct path exists (self-hostable). The hub
  accepts only paired keys; Telegram and push are outbound.
- **Pairing:** QR code exchanges ed25519 keys (the iroh node key is the device identity);
  `hello` announces capabilities. No own PKI (`rcgen` dropped).
- **Router** sends a job to a node with the needed capability. **Store-and-forward** queue for
  offline nodes; queued jobs expire (10 min, then the job fails with a reply).
- **Single owner:** the node running a job owns its state.
- **Phone:** no long-lived connection (Android 15 caps `dataSync` foreground services); UnifiedPush
  wake → short connection.
- **Sync:** each node has its own SQLite + event log; config = last-writer-wins per key with HLC.
  Secrets and facts are not synced by default. Files: Syncthing.
- Later cheap features on the same plumbing: clipboard sync, notification mirroring, send file,
  ring my phone.
- **Interop:** publish nodes via MQTT discovery so Home Assistant can see/trigger them; accept
  webhooks; MCP server for LLM clients.

### 3.14 Secrets

- `SecretStore` trait in the core. Desktop: `keyring` (Windows Credential Manager, Secret
  Service), fallback `age`-encrypted file. Android: Keystore via UniFFI callback.
- Config refers to secrets by name only. API: add, replace, delete, list metadata — never read.
- Per-secret allowlist of actions/plugins; MCP plugins get secrets as env vars only if granted.
  The LLM never sees secrets.
- Known secret values are scrubbed from job output and logs. Changes are local-only and audited
  without the value.

### 3.15 Dashboard (control panel)

Same embedded web UI as the chat, as tabs:

- **Jobs:** live list (running, queued, paused, finished), filters, live log, controls (§3.8),
  header with daemon CPU/RAM and lane usage, per-job CPU/RAM (Phase 3).
- **Waiting:** pending questions and confirmations from every source; approve/deny here.
- **Secrets:** name, last 4 chars, used by, set/last used; add, replace, delete.
- **Settings:** sources, `risky`, lanes, timeouts; written with `toml_edit` (comments kept);
  live reload with validation errors.
- **Commands:** all commands and phrases, a test box (match, slots, policy decision — "explain"
  mode, also `assist run --explain "<text>"`), and suggested phrases from misses.
- **Audit:** filterable audit log.
- **Memory:** every remembered record with its source; edit, delete, export, forget all.
- **Proactive:** active rules, last fired, mute / quiet hours.
- **Autopilot:** goals, status, budget used, step history; pause / stop / edit per goal.
- **Clients:** connected CLI/browser/phone sessions with revoke.
- **Nodes** (Phase 5): devices, capabilities, last seen, queued jobs.

Rules: output rendered with `textContent` only; strict CSP (`default-src 'self'`, no inline
scripts); admin tabs local-only; remote dashboard (phone over mesh) is read-only + stop.
The phone uses this dashboard over the mesh instead of a separate Compose screen.

### 3.16 Storage (per-node data dir via `directories`)

```
config.toml  phrases/  token
assist.db             # SQLite WAL: jobs, output tails, schedules, facts, (later) event log, node queue
audit/YYYY-MM.jsonl   # hash-chained, secrets redacted
jobs/<id>.log         # full job output, retention 7 days / 500 MB
logs/                 # rolling tracing logs
```

Memory (§3.17) lives in `assist.db` in its own tables.

### 3.17 Jarvis layer

Six features that make the assistant feel conversational and aware. All are adapters, actions or
reply post-processing — the core flow (§3.2) does not change, and policy still decides every
action.

| Feature | What it does | Works without LLM? | Phase |
|---|---|---|---|
| **Persona** | Reply templates with a configurable style ("Done, Prime."); per-language strings in `phrases/<lang>/replies.toml`. With an LLM enabled, replies may be rephrased in the persona's voice (facts and numbers are never rewritten) | Yes (templates) | 2 (templates), 7 (LLM rephrase) |
| **Long-term memory** | Remembers preferences, people, routines ("usually leaves at 8"). Stored locally in SQLite as typed records `{subject, fact, source, created, last_used}`; added only by explicit "remember …" or by confirming a suggestion. Used to fill slots and personalise replies | Yes (explicit facts) | 3 (explicit), 7 (LLM recall/suggestions) |
| **Proactive engine** | Rules over events and facts that speak up unasked: build failed, meeting in 10 min, battery low, unknown device on Wi-Fi. Respects quiet hours, per-rule rate limits, presence (`user.away`) and output sink (speak / notify / Telegram) | Yes | 3 |
| **Conversation mode** | Input that matches no command (and isn't `$`) goes to the LLM as chat, with recent conversation + relevant memory as context. The LLM may *propose* actions as `{command, slots}`; they go through dialog + policy as `Untrusted` | No | 7 |
| **Barge-in** | Interrupt while it speaks: wake word or "stop" cuts TTS immediately; full barge-in ("no, the other one") needs acoustic echo cancellation | Yes | 2 (stop on wake word), 7 (full AEC) |
| **Room microphones** | ESP32-S3 satellites per room stream audio to the hub over Wyoming; the reply plays in the room that asked | Yes | 9 |

Rules:
- **Memory is transparent:** dashboard **Memory** tab lists every record with source; edit,
  delete, export, "forget everything". `assist memory list|forget`.
- Built (Phase 3): "remember (that) X is Y" stores `{subject, fact, source, created,
  last_used}` in `<data>/memory.json` (user-only, at most 1000 records; saying a subject again
  replaces it). "what's X" / "where did I X" / "do you remember X" are answered at once
  through the action `answer` hook (no job, so voice speaks the answer). "forget X" /
  "forget everything" preview the exact records and confirm (`delete`). Refused: passwords,
  codes, keys, tokens, card numbers (13-19 digits passing the checksum). `assist memory`
  lists, `assist memory forget <id>|all` deletes, dashboard Memory tab (local clients only).
  Not yet: memory filling slots, editing a record, export beyond the JSON file itself.
- **Never stored as memory:** secrets, passwords, card numbers, one-time codes, message bodies,
  OCR/scraped text (unless you explicitly say "remember this").
- **Memory never leaves the device** except the minimal relevant records sent with an opt-in cloud
  LLM request; each such request is audited.
- **Proactive output is rate-limited and quiet-hours aware;** every rule can be muted from the
  dashboard or by saying "stop telling me about X".
- Built (Phase 3): `[proactive]` with `quiet_hours`, `max_per_hour`, `sink` and
  `[[proactive.rules]] { name, on, say, every (default 10m), sink }`. A rule naming `job.*`
  is checked when a job ends (`job.failed`, `job.state`, `job.command`, `job.title`,
  `job.lane`, `job.source`, `job.error`); others fire when their fact condition turns true.
  Gates: muted, the rule's `every`, quiet hours, `max_per_hour`; held messages are dropped.
  `speak` sends a `notice` message to clients subscribed to `notices` (`assist listen` says
  it, the dashboard shows it); `notify` shows a desktop notification (`notify-rust`; on
  Windows it shows as from PowerShell until assist has its own app id). Muting: "stop
  telling me about X" / "tell me about X again" or `mute X` / `unmute X`, saved in
  `<data>/muted.json`. Not yet: presence (`user.away`), dashboard mute toggles, Telegram.
- **The LLM never runs actions directly** and never sees secrets.

### 3.18 Autopilot mode

Standing **goals** instead of one-off commands ("keep Downloads sorted", "every morning check the
build, summarise failures and send them to me"). The project name stays `assist`: by default it
helps; autopilot is opt-in autonomy with limits you set. It is a trigger adapter plus a policy
column — the core flow (§3.2) does not change.

- **Goal** = `{name, objective, trigger, allowed commands, paths, budget, expires}` in config or
  created by voice/chat ("take over the Downloads folder") and confirmed once.
- **Planner:** rules/saved pipes first; with the LLM enabled, it plans steps constrained to the
  goal's allowed commands (`{command, slots}` only). Each step is submitted as a normal job with
  principal source `autopilot`, so policy, taint, audit and STOP ALL apply unchanged.
- **Budgets:** max jobs per run and per day, max runtime, max cloud-LLM spend; exceeding any
  budget pauses the goal and notifies you.
- **Guardrails:** goals can only use commands listed in `allow`; `delete`, `send` to others,
  `net.scan`, secrets and config changes are never autonomous; no goal can create or widen
  another goal; goals expire unless renewed.
- **Visibility:** dashboard **Autopilot** tab, `assist autopilot list|on|off|pause <goal>`,
  "Bee, stop autopilot" (persona name from config). Every step is audited with its goal.

Phases: rule-based goals (saved pipes + triggers + budgets) in Phase 3; LLM planning in Phase 7.

Built (Phase 3): `[autopilot] enabled` and `[[autopilot.goals]] { name, objective, run (saved
pipe), trigger { at | every | on | watch, missed }, allow, budget { jobs_per_day (50),
max_runtime (5m) }, expires (YYYY-MM-DD) }`. Goals run from the triggers runner with trust
`autopilot` and source `autopilot:<goal>`. Every stage must be in `allow` and allowed without a
confirmation (named scripts count as granted when `run_script` is allowed; raw shell never);
otherwise the goal pauses and the owner gets a notice. Config loading rejects a goal that
allows a command needing `delete`, `send`, `net.scan`, `secrets.write`, `config.write`,
`admin`, `record` or `memory.write`. A run past `max_runtime` is stopped and pauses the goal;
past `jobs_per_day` it pauses. Controls: `assist autopilot [on|off|pause X|resume X]`, the
dashboard Autopilot tab, "stop autopilot" (anyone), "start autopilot" (local only); state in
`<data>/autopilot.json`. Not yet: `paths` (writing only inside the goal's folders needs
actions to declare the paths they touch), retries and `on_error` counted against the budget,
goals created by voice.

---

## 4. Tech stack (final)

⊕ = not in the original plan; approved with this revision (defaults, see §12).

### Core

| Concern | Choice |
|---|---|
| Async runtime | `tokio`; ⊕ `tokio-util` (`CancellationToken`) |
| Serialization | `serde`, `serde_json` (MessagePack deferred) |
| Config | `toml`, ⊕ `toml_edit`, `directories` |
| Phrases / matching | hand-written phrase parser → ⊕ `regex`; `strsim` |
| Semantic match (Phase 2) | sentence-embedding ONNX model via the voice runtime (sherpa-onnx / `ort`) |
| Storage | `rusqlite` (bundled, WAL) from Phase 1b |
| IDs, audit chain | ⊕ `uuid`, ⊕ `sha2` |
| Logging | `tracing`, `tracing-subscriber`, ⊕ `tracing-appender` |
| Errors | `thiserror` (libraries), `anyhow` (binaries) |
| Allocator (optional) | `mimalloc`, only if measured |

### Server / CLI

| Concern | Choice |
|---|---|
| HTTP + WebSocket | `axum` (ws), `tokio-tungstenite` (client) |
| Embedded UI | `include_str!` of `web/` (no build step, no extra crate); plain HTML/CSS/JS |
| CLI | `clap` |
| MCP | `rmcp`: server, and client for plugins (Phase 7) |

### OS / desktop

| Concern | Choice |
|---|---|
| Process trees | ⊕ `process-wrap` |
| Metrics (Phase 3) | ⊕ `sysinfo` (sampled only when jobs are listed; also walks process trees for pause) |
| Secrets | `keyring`, fallback `age` |
| Automation | `open`, `enigo`, `arboard`, `notify-rust` (proactive notifications, Phase 3), `xcap`, `global-hotkey` |
| File watch | `notify` |
| Local time | ⊕ `jiff` (schedules in the local time zone) |
| Windows APIs | ⊕ `windows` / `windows-sys` (OCR, priority, suspend) |

### Voice (Phase 2)

| Concern | Choice |
|---|---|
| Audio | `cpal`; resampling by sherpa-onnx's `LinearResampler` (`rubato` not needed) |
| VAD, wake word, STT, speaker verification | official `sherpa-onnx` crate (**decided** by the Phase 2 spike, `spikes/voice`): Silero VAD, open-vocabulary keyword spotting, streaming Zipformer; Moonshine/Parakeet for dictation and files. Vosk dropped. Capture keeps a 1 s pre-roll; streaming models get 2 s of zero padding after the endpoint to flush the last word |
| TTS | OS TTS **(default)** (SAPI/WinRT, speech-dispatcher, Android TextToSpeech); Piper/Kokoro as an **external process** (Piper is now GPL-3.0 via espeak-ng) |
| Interop | Wyoming protocol adapter (reuse external wake/STT/TTS servers, remote STT); deferred from Phase 2 until a Wyoming server or the Phase 9 room microphones use it |
| Recording | `ffmpeg` (external; `record` action built in Phase 3) |

### Vision / web

| Concern | Choice |
|---|---|
| OCR | trait: Windows built-in OCR on Windows (built), `ocrs` elsewhere, Tesseract external fallback |
| Web | `reqwest` (rustls), `scraper`; `chromiumoxide` later |

### Messaging

| Concern | Choice |
|---|---|
| Telegram bot | **Decided:** thin `reqwest` client (already in the tree through iroh, with its ring TLS) |
| Telegram as you | **Decided:** `grammers` 0.12 (MTProto, pure Rust, MIT OR Apache-2.0) instead of TDLib |
| WhatsApp | `wa.me` intent + accessibility tap (Phase 6) |
| Phone wake-up | UnifiedPush / ntfy |
| Optional E2E | `matrix-rust-sdk` (later) |

### Security / network

| Concern | Choice |
|---|---|
| TLS | `rustls` |
| Device identity | `ed25519-dalek`, QR pairing |
| Mesh | **Decided:** `iroh` built in (owner's choice; the PC's Tailscale belongs to the employer) |
| SSH / sandbox (later) | `russh`, `landlock` / bubblewrap |
| Supply chain | `cargo-deny` (licenses, advisories, bans) |
| MCP plugins | version + hash pinned in config, never auto-updated |

### LLM (Phase 7, optional)

Local llama.cpp / Ollama (3–4B class) or a cloud API, opt-in. Output constrained by grammar /
JSON schema to `{command, slots}` from the command list. The same backend serves conversation
mode, persona rephrasing and memory suggestions (§3.17). Good local conversation needs stronger
hardware (used mini PC / GPU) than the low-spec target; on weak hardware use cloud or stay
command-only.

Echo cancellation for full barge-in (Phase 7): WebRTC audio processing (evaluate a binding crate
and its license), or OS-level AEC where available (Android `AcousticEchoCanceler`).

### Android (Phase 4)

Kotlin, Jetpack Compose, Coroutines/Flow, DataStore, no Hilt. Core via **UniFFI**, built with
**cargo-ndk** (`arm64-v8a`, `x86_64` for the emulator); the Kotlin bindings call it through JNA. Same sherpa-onnx voice engine through the core. Android Keystore for
secrets. Details §7.2.

### Hardware (Phase 9)

`cross` (Pi), `rppal` (GPIO), `rumqttd` + `rumqttc` (MQTT, TLS), `esp-idf-hal` or `embassy`
(ESP32, including a **voice-satellite** role over Wyoming), `serialport` (Arduino).

### Tooling

`just` (`windows-shell` = pwsh), `cargo-nextest`, `insta`, `criterion`, `cargo-deny`,
`cargo-dist`, GitHub Actions **(default)** matrix Ubuntu + Windows, fuzzing of the envelope
decoder in Linux CI. Windows dev: rustup MSVC + VS Build Tools, WSL2 for Linux.

### Dropped

`serde_yaml`, `cargo-audit` (covered by `cargo-deny`), `cedar-policy`, `jsonrpsee` + own Python
SDK (MCP instead), `rcgen`, `interprocess` (deferred), `rmp-serde` (deferred). `wasmtime` stays
"maybe".

---

## 5. Repo layout

```
Cargo.toml  justfile  deny.toml  rust-toolchain.toml  .cargo/config.toml
CLAUDE.md  PLAN.md  LICENSE-MIT  LICENSE-APACHE
.github/workflows/ci.yml
config/
  config.example.toml
  phrases/en/*.toml       # embedded defaults; user phrases/ overrides
  cases.toml              # [[case]] text / command / slots
crates/
  assist-proto/    Envelope, Kind, Principal, Chunk, DataKind (serde only)       Phase 1b
  assist-core/     config, normalize, matcher, dialog, policy, scheduler, jobs,
                   pipes, facts, SecretStore trait, store, audit, router         Phase 0
  assist-actions/  one module + feature per action; *_windows/_linux/_android.rs;
                   MCP plugin host                                               Phase 1a
  assist-voice/    audio, VAD, wake, STT, TTS, semantic model (feature `voice`)  Phase 2
  assist-server/   axum: WebSocket, rpc, auth, dashboard, MCP server             Phase 1b
  assist-cli/      `assist`: serve | run | shell | jobs | stop | pause | explain | ui |
                   listen | secret | install-autostart; desktop SecretStore      Phase 1a
  assist-ffi/      UniFFI bindings                                               Phase 4
web/             chat + dashboard (index.html, app.js, style.css)                 Phase 1b
android/         Kotlin app                                                       Phase 4
plugins/         example MCP plugin configs                                       Phase 7
firmware/        esp32, arduino                                                   Phase 9
```

Crates are created only when their phase starts. Never name a crate `core` or `std`.

```mermaid
flowchart TD
    cli[assist-cli] --> server[assist-server]
    server --> actions[assist-actions]
    ffi[assist-ffi] --> actions
    ffi --> voice[assist-voice]
    actions --> core[assist-core]
    voice --> core
    core --> proto[assist-proto]
```

### Build targets (monorepo)

One repo, one Cargo workspace, one version. Every build compiles the same `assist-core` +
`assist-proto`; Cargo features decide what else goes in.

| Build | Contents | Command (just recipe) | From phase |
|---|---|---|---|
| **Core** | `assist-core` + `assist-proto`, no OS deps | `cargo test -p assist-core` (`just test`) | 0 |
| **Desktop full** | `assist` binary: server, UI, all desktop actions, voice | `cargo build -p assist-cli --release` (`just desktop`) | 1a |
| **Headless** | Hub / home server: server + non-screen actions, no voice/UI automation | `cargo build -p assist-cli --release --no-default-features --features headless` (`just headless`) | 1b |
| **Pi** | Headless + GPIO, `aarch64` | `cross build -p assist-cli --release --target aarch64-unknown-linux-gnu --no-default-features --features headless,gpio` (`just pi`) | 9 (try earlier as hub) |
| **Android** | `assist-ffi` cdylib inside the Kotlin app | `cargo ndk -t arm64-v8a build -p assist-ffi --profile android` + Gradle in `android/` (`just android`) | 4 |
| **Firmware** | ESP32 / Arduino | own toolchain in `firmware/`, **outside** the Cargo workspace (`just firmware`) | 9 |

Rules:
- **Feature sets** live in `assist-cli/Cargo.toml`: `default = ["desktop"]`,
  `desktop = ["server", "voice", "ui-actions", …]`, `headless = ["server", "shell", "scripts", …]`.
  Each action keeps its own feature (CLAUDE.md); bundles only group them.
- **One version** for all crates via `[workspace.package] version`; the Android `versionName`
  follows it. One tag (`vX.Y.Z`) releases everything.
- **Releases:** `cargo-dist` builds desktop (Windows, Linux) and headless (Linux x86_64,
  aarch64) binaries; Gradle builds a signed APK; all attached to the same release.
- **CI path filters:** Android job runs only on changes to `android/`, `assist-ffi`, core or
  proto; firmware only on `firmware/`; everything else runs core + desktop on Ubuntu and Windows.
- Split a part into its own repo only if it gets its own contributors or release cadence
  (firmware is the likely first, and is already outside the workspace).

---

## 6. Config

### Example

```toml
config_version = 1

[node]
id = "laptop"
role = "hub"                     # hub | node

[server]
bind = "127.0.0.1:7720"          # never 0.0.0.0; mesh interface only when remote is enabled

[lanes]
interactive = 2
background = 3

[jobs]
timeout = "10m"
output_tail_kb = 64
retention_days = 7
log_cap_mb = 500

[policy]                         # overrides of the default table (§3.6)
shell = { owner_remote = "deny" }

[net]
scan_scope = ["192.168.1.0/24"]

[sources.telegram]
enabled = false
allowed_user_ids = []

[commands.send_sms]
ask.text = "What's the message?"
risky = true

[apps]
firefox = { windows = "firefox.exe", linux = "firefox", android = "org.mozilla.firefox" }

[scripts]
backup = { windows = "C:/scripts/backup.ps1", linux = "~/scripts/backup.sh" }
build  = { run = "cargo build", lane = "background" }

[pipes]
morning = { run = "search weather today | head 3 | speak", unattended = true }

[[schedules]]                    # Phase 3
at = "07:30 mon-fri"
run = "morning"
missed = "skip"

[contacts]
mom = "+910000000000"

[secrets]                        # names + grants only; values live in the OS keystore
openai = { used_by = ["ai"] }

[plugins.github]                 # Phase 7: an MCP server as a plugin
command = ["github-mcp-server", "stdio"]
version = "x.y.z"
sha256 = "…"
capabilities = ["net", "send"]
secrets = { GITHUB_TOKEN = "github" }

[voice]
enabled = false

[persona]
name = "Bee"                     # assistant name; wake word = "hey <name>" (or set wake_word)
wake_word = ""                   # optional override, e.g. "bumblebee" if "hey bee" false-triggers
style = "formal"                 # formal | casual | terse
address = "Prime"                # how the assistant addresses you; "" for none

[proactive]
quiet_hours = "23:00-07:00"
max_per_hour = 4
sink = "notify"                  # notify | speak | telegram

[[proactive.rules]]              # Phase 3
on = "job.failed and job.lane == 'background'"
say = "Your {command} failed."

[memory]
enabled = true
cloud_share = false              # send relevant records with cloud LLM requests

[ai]
enabled = false                  # LLM fallback + conversation mode
mode = "local"                   # local | cloud

[autopilot]
enabled = false

[[autopilot.goals]]              # Phase 3 (rules), Phase 7 (LLM planning)
name = "tidy-downloads"
objective = "Sort Downloads into folders by file type"
trigger = { every = "1h" }
allow = ["move_file", "make_folder", "notify"]
paths = ["~/Downloads"]
budget = { jobs_per_day = 50, max_runtime = "5m", llm_spend_per_day = 0.0 }
expires = "30d"
```

### Test cases

```toml
# config/cases.toml
[[case]]
text = "text mom"
command = "send_sms"
slots = { contact = "mom" }
```

---

## 7. Platforms

### 7.1 Desktop (Linux X11 + Windows)

- `assist serve`: loads config + models once; starts WebSocket server, chat UI, dashboard, voice,
  MCP.
- `assist run "open firefox"`: one utterance, stream reply, exit. `assist shell`: REPL.
- `assist job [log|stop|pause|resume] | fact | node [pair|remove] | memory | autopilot | secret |`
  `telegram | listen [--enroll]`; `serve --open` opens the dashboard. Command names are singular.
- Chat = shell: `$` input runs in bash / `pwsh -NoProfile -NonInteractive`; cwd persists per
  conversation; output streams live. Unmatched input → "run as shell command?".
- v1 runs non-interactive commands only; PTY + xterm.js later.
- OS-specific code behind `#[cfg(target_os = ...)]` in separate modules. Linux v1 = X11.

### 7.2 Android (own app)

| Need | Implementation |
|---|---|
| UI | Chat screen (Listen + text + history), settings; dashboard = hub web UI over mesh |
| Assistant trigger | `ACTION_ASSIST` activity (assistant role, chosen in Default apps); `VoiceInteractionService` if a session overlay is wanted |
| Wake word | Foreground service type `microphone`, toggle (battery) |
| After reboot | Notification / tile, one tap to start mic service |
| Quick access | Home-screen widget, Quick Settings tile |
| Open apps | `PackageManager` + launch intents |
| Calls / SMS / contacts | `ACTION_CALL`, `SmsManager`, `ContactsContract` (fuzzy match in core) |
| Media | `AudioManager.dispatchMediaKeyEvent`, `MediaStore` |
| Lock / screenshot | AccessibilityService `GLOBAL_ACTION_LOCK_SCREEN`, `takeScreenshot` |
| Record | `MediaRecorder` / `MediaProjection` (consent every session) |
| Files / bulk rename | All-files access; dry run + confirm + undo |
| Notifications | `NotificationListenerService` |
| Facts | battery, charging, screen locked → fact store (built); Wi-Fi SSID and location zone later, both need the location permission |
| Hub connection | UnifiedPush wake + short connection (no long-lived FGS) |
| Secrets | Android Keystore |
| Telegram as you / WhatsApp | TDLib / `wa.me` + accessibility tap |
| TTS | Android `TextToSpeech` |

Android 13+ sideloaded apps need "Allow restricted settings" before enabling Accessibility. No app
can bypass the PIN.

### 7.3 Raspberry Pi / ESP32 (later)

- Pi: same daemon as always-on hub or GPIO node.
- ESP32/Arduino: leaf devices via MQTT over TLS / serial; ESP32-S3 can be a voice satellite.

---

## 8. Performance budget & rules

| Path | Budget (low-spec hardware) |
|---|---|
| Text command: match + dispatch | < 10 ms |
| Semantic match (when rules miss) | < 30 ms (measure) |
| Command acknowledged to client | < 50 ms |
| Local action (open app, script start) | < 300 ms |
| Voice: end of speech → recognised command | < 700 ms |
| TTS first audio | < 500 ms |
| Barge-in: wake word / "stop" → TTS silent | < 200 ms |
| Conversation mode: first spoken word (LLM) | < 3 s (measure; hardware-dependent) |
| Daemon idle RAM (no models) | < 50 MB |

Rules:
- Never block the async runtime. tokio multi-thread, `worker_threads = 2` (configurable). Audio
  on its own thread; STT/OCR/TTS/embeddings on dedicated threads.
- VAD gates STT. Models load once and stay warm.
- Stream all output. Background lane at low OS priority. Metrics only while subscribed.
- SQLite WAL, prepared statements, batched writes. Rolling log files.
- `tracing` spans on every stage; measure on the real devices.

Build profiles:

```toml
[profile.release]            # panic stays "unwind": an action panic never kills the daemon,
strip = true                 # and UniFFI needs unwinding to turn panics into errors

[profile.dist]               # shipped builds only (cargo-dist)
inherits = "release"
lto = "fat"
codegen-units = 1

[profile.android]
inherits = "dist"
opt-level = "s"

[profile.dev]
debug = "line-tables-only"

[profile.dev.package."*"]
opt-level = 2
```

`panic = "abort"` only for ESP32 firmware.

---

## 9. Security rules

- Bind to `127.0.0.1` or the mesh interface only. Never a public interface.
- Check `Host` (DNS rebinding) and `Origin` on every HTTP/WS request.
- Auth: CLI sends the token in `Authorization`; the browser gets it via `assist serve --open` → `/#otp=…`
  (one-time code in the fragment) exchanged for an `HttpOnly`, `SameSite=Strict` cookie. Tokens
  are random, stored user-only, compared in constant time; failed attempts are rate-limited.
- Policy table + confirmation binding (§3.5, §3.6) are mandatory. Shell by voice is off; shell
  over Telegram is off by default.
- LLM / scraped / OCR / messages / webhooks / MCP clients are untrusted: they only propose; taint
  rule applies to sends.
- Cancel / timeout kill the whole process tree.
- Network tools only against `net.scan_scope`, always confirmed.
- Secrets write-only, by name, scrubbed from output and logs, never synced by default.
- Dashboard: `textContent` only, strict CSP, admin tabs local-only, clients revocable, STOP ALL.
- Audit log of every job and admin change: hash-chained JSONL, secrets redacted, rotated.
- MCP plugins pinned by version + hash; capabilities granted in config, not self-declared.
- Memory: local only, transparent and deletable; never stores secrets, codes, message bodies or
  untrusted content; cloud sharing opt-in and audited (§3.17).
- LLM conversation output is `Untrusted`: it can only propose actions.
- `cargo-deny` in CI.

---

## 10. Roadmap (each phase ends with something usable)

**Phase 0 — Skeleton**
Workspace (`assist-core` only), `justfile`, CI matrix, `deny.toml`, build profiles, config loader
with validation, phrase parser → regex matcher behind `Matcher` trait, normalizer, slot types,
`cases.toml` + `insta`. *Done when:* `just test` passes on Windows and Linux with ~20 cases.

**Phase 1a — CLI MVP (no daemon)**
`assist shell` REPL with the core in-process: dialog (slots, disambiguation, follow-ups,
corrections, confirm, cancel), policy table, scheduler (lanes, cancel, timeouts, tree kill),
audit log. Actions: shell (`$`), scripts, open app, search.
*Done when:* `$ ls`, "run build", "open firefox", "search rust tokio" work, risky commands are
confirmed, two jobs run in parallel and one can be stopped.

**Phase 1b — Daemon + UI**
`assist-proto`, `assist-server` (WS, JSON, rpc, subscribe, auth), `serve` / `run` / `jobs` / `stop` /
`explain` / `ui`, SQLite job store + logs, secrets store, chat UI + dashboard (Jobs, Waiting,
Secrets, Settings, Commands with miss suggestions, Audit, Clients, STOP ALL).
*Done when:* everything from 1a works from browser and CLI against the daemon.

**Phase 2 — Desktop voice**
Spike sherpa-onnx vs Vosk on the real laptop and decide; capture, VAD, grammar/hotword commands
with context-aware grammars, dictation slots, OS TTS, `listen` (Enter pauses; a global hotkey comes with the tray app), optional wake word,
speaker verification for voice confirms, filler words (semantic match stage and Wyoming adapter
deferred, see section 13), persona reply templates, stop-on-wake-word barge-in.
*Done when:* "open firefox" by voice works within budget on the real laptop.

**Phase 3 — Desktop features + pipes**
OCR, screenshot, recording, bulk rename (dry run, confirm, undo), STT from file, pipes with
transforms, `on_error` / `retry` / `if`, taint rule, saved pipes, schedules (missed policy), file
watch and fact triggers, pause of running processes, per-job CPU/RAM, auto-start, proactive
engine (rules, quiet hours, rate limits), fact store (§3.10), explicit memory ("remember …") + Memory tab,
rule-based autopilot goals (saved pipes + triggers + budgets) + Autopilot tab.

**Phase 4 — Android app**
UniFFI core, chat screen, voice, assistant trigger, apps, calls, SMS, contacts, media, lock, OCR,
recording, facts (battery, Wi-Fi, location).

**Phase 5 — Remote & multi-device**
QR pairing, signed hello + capabilities, routing, store-and-forward with expiry, Telegram bot,
mesh, UnifiedPush, Nodes tab, webhooks in. (MQTT discovery for Home Assistant moved to Phase 9.)

**Phase 6 — Messaging as you**
TDLib (Telegram), WhatsApp via intent + accessibility, notification listener / mirroring.

**Phase 7 — Extensibility & AI (Jarvis layer)**
MCP plugins (pinned), MCP server, optional constrained LLM fallback, conversation mode, persona
rephrasing, memory recall and suggestions, full barge-in with echo cancellation, autopilot LLM
planning within goal limits.
*Done when:* you can chat freely, it remembers what you told it, every action it proposes still
goes through policy, and an autopilot goal runs within its budget and allowed commands.

**Phase 8 — Dev & security tooling**
Build/test helpers per project, nmap/ffuf/nuclei wrappers with parsed output and scope
allowlist, scraping with `scraper` / `chromiumoxide`.

**Phase 9 — Hardware**
Pi build + GPIO, MQTT broker/client, MQTT discovery for Home Assistant (saved pipes marked
unattended as buttons; each device's battery, charging and online state as sensors; no
free-text commands), ESP32 firmware (sensors, relays, voice satellite / room
microphones with reply in the room that asked), Arduino serial.

**Later / maybe:** PTY web shell, SSH server, Tauri tray app, WASM plugins, CRDT sync, Wayland,
clipboard sync / send file, more languages + offline translation.

---

## 11. Risks & platform limits

- Always-on wake word costs CPU/battery: toggleable; button/hotkey/power long-press always work.
- Offline STT is less accurate than cloud: grammar + context + semantic match; type shell commands.
- Semantic match can pick a wrong but plausible command: it only proposes; policy and
  confirmation still apply, and its threshold is tuned on `cases.toml`.
- Windows process pause relies on undocumented `NtSuspendProcess`; pausing network jobs may cause
  timeouts.
- WhatsApp automation is unofficial and breaks with app updates.
- Screen recording on Android needs a consent tap every session.
- Remote control needs the device on, online and the app running.
- Shell + API is remote code execution if done wrong: §9 is mandatory.
- Proactive alerts can become nagging: rate limits, quiet hours, per-rule mute from day one.
- Memory is sensitive personal data: local, transparent, deletable; wrong memories can mislead
  replies, so every record shows its source.
- LLMs make confident mistakes: conversation output only proposes; local LLM quality on the
  low-spec target is limited.
- Autopilot can repeat a mistake many times unattended: allowlisted commands, path scopes,
  budgets, expiry, no autonomous delete/send-to-others, and STOP ALL bound the damage.
- Scope creep is the biggest risk (Mycroft's lesson): finish a phase before starting the next.

## 12. Open decisions (defaults in use until confirmed)

| Decision | Default |
|---|---|
| Project name | **Decided:** `assist`. Persona (assistant name, wake word, how it addresses you) is config, defaults "Bee" / "Prime" |
| License | `MIT OR Apache-2.0` |
| Wire format | JSON (MessagePack later, named encoding) |
| Voice engine | **Decided:** sherpa-onnx (spike vs Vosk, 2026-11-24) |
| English STT model | **Decided:** Kroko streaming (`sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06`), the most accurate in the spike. Its licence is unclear (non-commercial or CC-BY-SA), so the model is downloaded on first use from the sherpa-onnx release page, never bundled or redistributed, and the model path is config so another model can replace it. Untested permissive fallbacks: NeMo streaming fast-conformer 480 ms (CC-BY-4.0), Parakeet TDT 110M (CC-BY-4.0) |
| sherpa-onnx linking on Windows | **Decided:** static library plus `+crt-static` for the whole workspace (`.cargo/config.toml`), so `assist.exe` needs no runtime DLLs and `cargo install` works. The build script downloads the library from the sherpa-onnx release without a checksum; set `SHERPA_ONNX_ARCHIVE_DIR` to a verified copy to avoid that. CI fetches the archive itself with a pinned sha256, unpacks it outside `target/` and sets `SHERPA_ONNX_LIB_DIR` (the cache pruned the build script's copy, which broke linking on cache hits) |
| TTS | OS TTS + Piper/Kokoro as external process (no GPL in the binary) |
| External plugins | MCP over stdio |
| Time / file / fact triggers | Yes, Phase 3 |
| New crates (⊕ in §4) | `tokio-util`, `toml_edit`, `regex`, `uuid`, `sha2`, `tracing-appender`, `process-wrap`, `sysinfo`, `windows` |
| CI host | GitHub Actions |
| Phrase syntax | Own; evaluate `hassil` compatibility before extending |
| Hub hardware | Laptop now; Pi for always-on later |
| Mesh | **Decided:** `iroh` built in, free n0 relays, self-hosted relay later if needed |

## 13. Decision log

| Date | Decision |
|---|---|
| 2026-11-22 | Core in Rust; Android app own Kotlin app with Rust core via UniFFI (no Dicio fork) |
| 2026-11-22 | Automation-first, AI optional and off by default |
| 2026-11-22 | One protocol: WebSocket; no gRPC in v1 |
| 2026-11-22 | Desktop UI v1: embedded web page in browser app-mode; Tauri later |
| 2026-11-22 | Linux v1 targets X11 |
| 2026-11-23 | Wire format JSON by default; MessagePack deferred, named encoding if added |
| 2026-11-23 | Envelope gains `re`, `conv`; `ts` = unix ms; admin via `rpc` + `subscribe` |
| 2026-11-23 | Principals with trust levels + policy table replace scattered flags; confirmation binding; taint rule |
| 2026-11-23 | Action trait streams via bounded channels, carries cancel token and pause gate |
| 2026-11-23 | Phrases in TOML with typed slots; compiled to `regex`; `Matcher` trait for semantic/LLM stages |
| 2026-11-23 | Matching order: rules → semantic embeddings → optional constrained LLM |
| 2026-11-23 | Dialog adds disambiguation, follow-ups, corrections, multi-intent |
| 2026-11-23 | Fact store for device state; context triggers and context-aware grammars |
| 2026-11-23 | Dashboard/control panel with job control and write-only secrets; STOP ALL kill switch |
| 2026-11-23 | Jobs: `Paused`, `Interrupted` states; lanes, exclusive resources, process-tree kill |
| 2026-11-23 | SQLite from Phase 1b (job history); audit as hash-chained JSONL |
| 2026-11-23 | External plugins = MCP servers (pinned); own JSON-RPC + Python SDK dropped |
| 2026-11-23 | Voice: sherpa-onnx default (spike vs Vosk), OS TTS, Piper external (GPL), Wyoming adapter, speaker verification (supersedes 2026-11-22 Vosk/Piper entry) |
| 2026-11-23 | OCR behind a trait; Windows built-in OCR on Windows |
| 2026-11-23 | Remote: QR pairing + signed hello, no own PKI; push wake for phone; queued jobs expire |
| 2026-11-23 | `panic = "unwind"` everywhere except firmware; fat LTO only in `dist` profile |
| 2026-11-23 | Phase 1 split into 1a (CLI) and 1b (daemon + UI) |
| 2026-11-23 | Interop: MQTT discovery, webhooks, MCP server; evaluate hassil phrase compatibility |
| 2026-11-23 | `cargo-audit`, `cedar-policy`, `rcgen`, `serde_yaml`, `interprocess` dropped or deferred |
| 2026-11-23 | Phrase parser hand-written (~100 lines, grammar is tiny); `winnow` dropped |
| 2026-11-24 | Fact store moved from Phase 1a to Phase 3 (its first consumers); policy confirm variants for voice ("on screen") and the taint rule land with voice (Phase 2) and pipes (Phase 3) |
| 2026-11-24 | Quality bar in CLAUDE.md: reusable, bounded, extensible, current-state comments, plain ASCII output (no AI-style typography), user-only data files, pinned CI actions, dependency re-audit before each push |
| 2026-11-24 | Search engine configurable via `[search] url` (http/https with {query}); default DuckDuckGo |
| 2026-11-24 | Secrets: OS keystore via `keyring` 4 (no age fallback until a machine needs it); metadata in `secrets.json`; values of 8+ bytes redacted from titles, output and audit; per-action grants arrive with the first action that uses a secret |
| 2026-11-24 | Web UI files embedded with include_str! (three files; rust-embed not needed). Daemon address published in daemon.addr so [server] bind can use port 0. Waiting tab moved to the settings commit (needs dialogs shared across connections) |
| 2026-11-24 | Learn from misses: unmatched sentences counted in the job store (max 200), command guessed from shared phrase words (list values count double); phrases.add writes <config dir>/phrases/user.toml (built-in command copied first, comments kept via toml_edit) and swaps the engine live |
| 2026-11-24 | Settings tab edits an allow-list of keys via toml_edit (comments kept): commands.<name>.risky applies live through LiveEngine; lanes, jobs.* and search.url are saved and apply after a restart. New config is fully validated and the engine rebuilt before the file is written |
| 2026-11-24 | Voice engine spike (`spikes/voice`, 21 of the owner's own clips on the laptop mic, 2 threads): word error rate / latency after end of speech incl. 300 ms endpoint wait / peak RAM. sherpa Kroko streaming 27-30% / 400-490 ms / 180 MB; sherpa Moonshine tiny 88% (60% without one clip where it loops) / 350-620 ms / 155 MB; sherpa zipformer 20M 79-86% (drops first words) / 370-400 ms / 92 MB; Vosk small 77% / 340-470 ms / 289 MB; Vosk grammar 87% (only command words, rest `[unk]`) / 310 ms. All streaming engines fit the 700 ms budget. sherpa-onnx chosen; Vosk dropped (accuracy, RAM, MinGW DLL, no release since 2024). Hotwords gave at most 3 points. English model: Kroko, downloaded on first use and not redistributed because of its unclear licence (section 12) |
| 2026-11-24 | `assist-voice` crate: `Mic` reads on its own thread and hands out 16 kHz mono chunks through bounded queues (drops and counts when the reader lags); `Segmenter` turns them into Start / Audio / End events with a 1 s pre-roll behind a `Detector` trait (Silero via sherpa-onnx, fakes in tests). Static CRT on Windows; ALSA headers in Linux CI; sherpa-onnx build-script licences (bzip2, CC0/MIT-0, CDLA-Permissive) allowed per crate in deny.toml |
| 2026-11-24 | Speech to text: `Recognizer` (Kroko streaming, greedy, 2 threads) decodes while audio arrives; `Transcript::finish` feeds 2 s of static zeros and returns the text. Models live in a models directory (`silero_vad.onnx`, Kroko directory); fetching them (download, sha256 check, unpack) lands with `assist listen`, where `assist` gets its models directory |
| 2026-11-24 | Spoken replies: `Speaker` with `say` / `is_speaking` / `stop`. Windows uses WinRT `SpeechSynthesizer` + `MediaPlayer` through the `windows` crate (safe calls, no `unsafe`); playback starts 44 ms after `say` on the laptop (budget 500 ms). Linux runs `spd-say -w` as a process (speech-dispatcher stays unlinked); stop kills it and cancels the queue with `spd-say -C`. The `tts` crate was not used: it pins `windows` 0.58 and links speech-dispatcher |
| 2026-11-24 | `assist listen` (feature `voice`, default on): hello `voice: true` lowers the connection to voice trust (only lowering is possible; shell denied, local-only rpcs refused). Half duplex: audio is ignored while paused (Enter) or while the reply is spoken. Models go to `<data dir>/models`, downloaded on first use after a terminal prompt, with curl (https only), checked against the published sha256 and unpacked with tar (both ship with Windows 10+ and Linux, so no new crate). Global push-to-talk hotkey deferred to the tray app: it needs a Windows message loop, i.e. unsafe code. RAM while listening: 214 MB (Kroko + VAD) |
| 2026-11-24 | Recognition accuracy: modified beam search (4 paths) instead of greedy cut Kroko's word errors on the owner's 22 clips from 30% to 22% at the same latency (p50 390 ms incl. endpoint wait). Hotwords from the command vocabulary, tokenized by sherpa's own BPE tokenizer, gave nothing at score 1.5 and hurt at 3, so none are used. `listen` prefers a connected headset mic (name contains headset / hands-free / bluetooth), else the system default |
| 2026-11-24 | Persona replies (templates part of section 3.17): every dialog line comes from `config/phrases/en/replies.toml`, overridable in config `[replies]` (unknown keys are config errors), filled with `[persona]` `name` / `address` (defaults "Bee" / "Prime"; an empty address drops its separator). Commands get their own `reply` ("Opening {app}.") and `confirm` ("Call {contact}?") lines in their phrase files; confirmations keep the readback values (quoted text, contact with number) so confirmation binding stays visible. `assist listen` greets on start. `style` and wake word are not implemented yet |
| 2026-11-25 | Wake word and barge-in: sherpa keyword spotter with the gigaspeech 3.3M model (Apache-2.0, 18 MB, downloaded on first use with the others; the release publishes no digest, so the sha256 is pinned from the first download). Kroko alone was rejected for the wake word: it writes "Bee" as B, be, Haybe or OKB. Wake phrases come from `[persona]` (`hey/okay/ok <name>`, or `wake_word`); assist-voice spells them in the model's BPE pieces itself, with the variants the model actually hears for a short name (HEY BEE, HEY BE, HEYBE, HEY B). Boost 2.0 / threshold 0.15: on the OS voice every "hey/okay Bee" phrase was found, "Bee" alone is not, and the owner's 22 clips (74 s) gave no false alarm; about 5% of one core. `listen` sends speech only after the wake word or within 8 s of the last exchange; recognition restarts after the wake word so the text is the command; the wake word or "stop" stops a reply (keywords are the only thing heard while it speaks). Not yet measured: the user's own voice and barge-in latency against the 200 ms budget |
| 2026-11-25 | Speaker verification: 3D-Speaker CAM++ (Apache-2.0, 30 MB, 43 ms per utterance; sha256 pinned from the first download) over WeSpeaker ResNet34, whose owner and other-voice scores overlapped. Spike (5 owner clips enrolled, 17 tested, 5 OS voices x 26 sentences): owner whole utterances 0.49-0.86, owner last 1 s 0.26-0.71, other voices -0.15-0.12; default `[voice] speaker_threshold = 0.35`. `assist enroll` reads 5 sentences and saves the averaged voiceprint to `<data>/voiceprint.txt` (user-only, atomic write; `--forget` deletes it). `listen` scores every utterance and sends `Utterance.speaker_verified`; a client sending it already holds the token, so it grants nothing new. Dialog: on a `Voice` conversation a "yes" confirms only when vouched for (verified voice, or a local dashboard answer); otherwise "I don't recognise your voice. Confirm on screen." and the question stays open. Without a voiceprint, voice can no longer confirm. Not yet measured: other people's real voices, which will score higher than the OS voices |
| 2026-11-25 | Semantic stage deferred, filler words instead. The 32 recorded misses from real `listen` use were filler words before a valid command ("can you open ...", "okay so i'm gonna ...", "okay open firebox"), apps missing from `[apps]` (chrome, explorer, visual studio), recognition garbage and chatter; none was a paraphrase an embedding model would fix better. An embedding model also needs ONNX Runtime (`ort`, whose static build would clash with the onnxruntime inside sherpa's static library) and a tokenizer. The rule matcher now retries without leading/trailing filler words (as-said first, so fillers inside a text slot stay). Revisit with the miss log |
| 2026-11-25 | Wyoming adapter deferred: Phase 2's done-when ("open firefox" by voice within budget) is met, the owner runs no Wyoming server, and a Piper voice through it would also need PCM playback. Built when a Wyoming server is wanted or with the Phase 9 room microphones. Phase 2 closes with release 0.3.0 |
| 2026-11-25 | Pipes (Phase 3 step 1): `PipeShape { input, output, arg }` on every action manifest; transforms are actions in `assist-actions` (feature `transforms`) with a raw `<name> <arg>` syntax, because phrase matching normalizes text (paths, regexes). The scheduler runs a pipe as one task holding one lane slot (per-stage slots could deadlock a pipe longer than the lane), stages joined by bounded channels; a single job is a one-stage pipe. `JobSummary.group` marks stages (not persisted yet). `map`, `json` and `post` wait for an expression syntax and an HTTP action |
| 2026-11-25 | Saved pipes and pipe control (Phase 3 step 2): `[pipes]`, `run_pipe` phrase-only command expanded by the dialog, `retry` (max 10) and `on_error` in the scheduler (`Submission`), policy over every stage that may run. Taint rule: `PipeShape.untrusted`; a `send` stage after an untrusted one always asks. No action declares untrusted output yet (OCR and web actions will). `if <fact>` comes with facts in step 3 |
| 2026-11-25 | Facts (Phase 3 step 3): core `Facts` store and `Condition` language; `if` on saved pipes checked by the dialog (a skipped pipe makes no jobs). Battery facts through safe APIs only (WinRT `PowerManager`, Linux sysfs); focused app and idle time wait for a decision on an audited `unsafe` exception, since `unsafe_code` is forbidden workspace-wide |
| 2026-11-25 | `unsafe_code` lowered from `forbid` to `deny` so exactly one audited module may opt out: `assist-actions/src/facts_win32.rs` (read-only Win32: foreground window, process image name, last input time), each call with a SAFETY comment. Approved by the owner; any other `unsafe` still fails the build |
| 2026-11-25 | Triggers (Phase 3 step 4): rules in core (`trigger.rs`: schedule parsing and next time, fact edges; `Engine::unattended`), clock and folder watching in `assist-cli` (no OS I/O in core). New crates, approved: `jiff` 1.0 (local time zone, DST; MIT OR Unlicense) and `notify` 9.0 (CC0-1.0, deny exception; brings `xxhash-rust`, BSL-1.0, deny exception) |
| 2026-11-25 | Bulk rename (Phase 3 step 5a): `rename <find> [to] <replace> in <folder>` (files in one folder, at most 1000, no clashes or swaps) and `undo [job]`, both `rename.bulk` (confirm). Action `preview` hook plus frozen `preview` slot gives the exact file list in the confirmation; undo records in `<data>/undo/<job>.json`. `Engine::new(config, phrases, Device)` bundles commands, shell offer, facts and the previewer |
| 2026-11-25 | Screenshot and OCR (Phase 3 step 5b): `screenshot [file]` (xcap, primary monitor, PNG, default `Pictures/assist-<job>.png`) and `ocr [screen | image]` (Windows built-in OCR through WinRT, safe calls; output untrusted so the taint rule applies). Windows only for now: xcap on Linux needs PipeWire, XCB and libclang at build time, and Linux has no OCR engine yet (`ocrs` or Tesseract later). Typed commands also work as pipe stages (`ocr scan.png \| filter error`) |
| 2026-11-25 | Recording (Phase 3 step 5c): `record screen|audio [for 30s] [to file]` runs ffmpeg as an external process (owner chose ffmpeg for both; not installed yet, so the action says how to install it). Matroska output stays playable when stopped. Windows: gdigrab and DirectShow (first microphone ffmpeg lists); Linux: x11grab and Pulse. New capability `record`: allow local, confirm remote and voice, deny untrusted and autopilot. Ends at `[jobs] timeout`. Not yet run for real (no ffmpeg on the laptop) |
| 2026-11-25 | Speech to text from a file (Phase 3 step 5d): `transcribe <file>` reuses Kroko with the VAD splitting sentences (one line each, untrusted output). WAV read directly (at most 15 minutes, bounds memory near 60 MB); other formats, such as `record audio` files, converted by ffmpeg when installed. Feature `transcribe` in assist-actions, enabled by assist-cli `voice`, so a build without voice links no speech models |
| 2026-11-25 | Job control (Phase 3 step 6): pause, resume and per-job CPU and memory, as approved by the owner: `sysinfo` 0.40 (MIT; workspace `rust-version` raised from 1.85 to 1.95 for it, the toolchain is stable) and a second audited `unsafe` module, `processes_win32.rs` (ntdll `NtSuspendProcess` / `NtResumeProcess`). New job state `paused` (wire name `paused`; a paused job at shutdown becomes `interrupted`) |
| 2026-11-25 | Autostart (Phase 3 step 6): `assist install-autostart [--remove]` starts the daemon at login with the absolute config and data paths of the install. Windows (owner chose hidden): Startup-folder shortcut to `conhost.exe --headless "<assist.exe>" ... serve`, written by PowerShell COM with paths passed as environment variables. Linux: systemd user service, enabled with `systemctl --user enable --now`. Limit: no console, so daemon prints are not seen until a log file exists |
| 2026-11-25 | Proactive engine (Phase 3 step 7): rules in core (`proactive.rs`, pure; `Condition::names` tells job rules from fact rules), runner in the daemon. Delivery chosen by the owner: connected clients (new protocol kind `notice`, topic `notices`) and desktop notifications through `notify-rust` 4.19 (MIT OR Apache-2.0). Mute is an action with `read` capability: it only changes what the assistant tells you |
| 2026-11-25 | Memory (Phase 3 step 8): JSON file in the data directory rather than a SQLite table (at most 1000 small records, easy to read and export); record type in assist-proto so core, rpc and clients share it. Action `answer` hook beside `preview` so questions are answered in the reply. New capability `memory.write` (allow local, confirm remote and voice, deny untrusted and autopilot), so nobody in the room can plant memories |
| 2026-11-25 | Autopilot goals, rule-based (Phase 3 step 9, Phase 3 complete): goals reuse saved pipes, the triggers runner and the policy column `autopilot`; budgets and pauses live in the daemon, owner switches in `<data>/autopilot.json`. Stopping is open to everyone as a safety switch, starting needs `config.write`. `paths` deferred until actions declare the paths they touch |
| 2026-11-25 | Core on Android (Phase 4 step 1): `assistant::assemble` builds the engine, scheduler, audit and store for every device; `assist-ffi` exposes `Assistant` (`say`, `output`) through UniFFI 0.32 (MPL-2.0, per-crate deny exceptions, approved by the owner), with its own tokio runtime and only the phone-safe actions (`transforms`, `memory`, `mute`; the workspace turns `assist-actions` defaults off, the desktop opts in). App in `android/`: Gradle 9.9 wrapper with pinned checksum, AGP 9.5, Kotlin 2.4, Compose, minSdk 26, compileSdk 37.2. Libraries and bindings are build output (`just android`), not committed |
| 2026-11-25 | Phone actions (Phase 4 step 2): `open_app`, `call`, `send_sms`, `set_volume` are Rust actions in `assist-ffi` (capabilities `apps`, `send`, `media`; policy and confirmation in the core) that call the UniFFI foreign trait `Phone`, implemented in Kotlin. The app passes the phone's contacts and launcher apps at start; they join `[contacts]` and `[apps]` (config.toml entries win, at most 5000 each), so the matcher and readback work unchanged. Android permissions are asked when first needed (contacts at first start); a missing one fails the job with a line saying what to allow. Lists refresh when the app restarts |
| 2026-11-25 | Push-to-talk on Android (Phase 4 step 3a): the app records with `AudioRecord` (16 kHz float) and pushes audio to `assist-ffi`'s `Listener` (Silero VAD and the desktop's Kroko model, shared through `assist-voice`; cpal and the OS speaker are left out of Android builds). A tap on the owner's own phone counts as typed input; the voice trust level is for the hands-free wake word (3b). Replies to spoken requests use Android `TextToSpeech`. Models are downloaded in the app after a consent dialog (INTERNET permission for this only); the pinned list, sha256 check and unpacking (`tar`, `bzip2`, both MIT/Apache, approved) live in `assist-voice` and the desktop uses them too. sherpa-onnx's Android libraries come from its v2.0.3 archive, fetched by `just android` with a pinned sha256 and handed over through `SHERPA_ONNX_ARCHIVE_DIR`; only the C API and onnxruntime are packed. The emulator's microphone is 8 kHz, too poor to judge accuracy; that needs a real phone |
| 2026-11-25 | Wake word on Android (Phase 4 step 3b): `assist_voice::Attention` holds the wake word, awake window and barge-in for both `assist listen` and the app. The app's `HandsFreeService` (foreground, type microphone, notification with Stop, never restarted on its own) feeds it; requests go to a second dialog with voice trust, and a spoken "yes" to a call or message still needs Yes on screen (no voiceprint on the phone yet). The core lives in the Application so the service and the chat share it. Assistant trigger: an `ACTION_ASSIST` activity instead of a `VoiceInteractionService` (smaller, enough for the assistant role; the owner picks Assist under Default apps, apps cannot request that role); it opens push-to-talk |
| 2026-11-25 | Lock, screenshot and OCR on Android (Phase 4 step 4a): an Accessibility service (no events, no window content) locks the screen (`lock`, new phrase, `media` capability: it changes nothing lasting) and takes screenshots (Android 11+), saved to Pictures/Assist through MediaStore. OCR runs in the core with ocrs (owner chose it over Google ML Kit; `ocrs`, `rten`, `image`, all MIT/Apache, feature `ocr` in assist-actions; about 4 MB more per ABI), so Linux can use it too; its 13 MB of models are downloaded after consent and pinned by sha256 as first downloaded. Model checking and unpacking moved to `assist_core::models`, shared by voice, wake word and OCR on the phone and the desktop |
| 2026-11-25 | Recording on Android (Phase 4 step 4b, step 4 complete): `record screen|audio [for 30s] [to file]` reads its request with `assist_actions::record_spec`, shared with the desktop's ffmpeg action. The core keeps the length and the stop (a guard stops the app's recorder when the job ends any way); the app's `RecordService` records into the gallery (Movies/Assist as MP4 H.264 at most 720 wide, no sound; Music/Assist as AAC) with a notification whose Stop stops the job (`Assistant::stop`). The screen asks Android's capture prompt every time; Android 10+. Limit: a recording ended by Stop prints no "Saved" line, only where it was going |
| 2026-11-25 | Facts and proactive rules on Android (Phase 4 step 5): the app reports `node.battery`, `node.charging` and `screen.locked` (battery broadcast, keyguard) through `Assistant::set_fact`, which accepts only those names. The proactive runner moved from assist-cli into `assist_core::proactive::spawn` with delivery as a callback, so the phone runs the same rules: `speak` shows and speaks, `notify` posts a notification. Rules come from `config.toml` in the app's files (same format as the desktop; no editor yet). Owner deferred `location.zone`; `net.ssid` waits with it because Android shows the Wi-Fi name only with the location permission. Fact triggers (unattended pipes) stay desktop-only for now |
| 2026-11-25 | Found apps on the desktop (owner asked): at start the shell and daemon ask Windows for the Start menu's apps (`Get-StartApps` through PowerShell, at most 10 s, off the async runtime), desktop and Store alike, launched as `shell:AppsFolder\<id>`; uninstallers, help files and web links are left out. They join `[apps]` through `Config::add_found_apps`, shared with the phone: config.toml entries win, also over a name that differs only in case. Linux finds nothing yet (`.desktop` launch lines take arguments) |
| 2026-11-25 | Open and close on the desktop (owner chose): "open X" switches to X's window when it is open, else launches; "close X" asks its windows to close as their close button does (unsaved work still asks). Windows finds the window through PowerShell (process name from the launch value, program description or window title), values passed as environment variables; no new `unsafe`. Linux still always launches and cannot close yet |
| 2026-11-25 | Awake time is config: `[voice] awake` (5 s to 1 h, default 1 minute, owner's choice; was 8 s), for `assist listen` and the phone's wake word |
| 2026-11-25 | "shut down" (owner chose: everyone, stops everything): stops the daemon, and so `assist listen`, or the shell, after 2 s so the reply is spoken. Capability `read`, like "stop autopilot". The matcher also skips the assistant's name in front of a request ("bee, open firefox") |
| 2026-11-25 | Phase 5 network: `iroh` 1.5 (MIT OR Apache-2.0) built into assist instead of a WireGuard mesh app. The owner's PC runs the employer's Tailscale, and a second mesh would clash or need another account; iroh needs neither, works across Wi-Fi and mobile data, and its ed25519 node key is the device identity for pairing. Relays: n0's free public ones (they see only encrypted traffic) |
| 2026-11-25 | Pairing (Phase 5 step 1): new crate `assist-net` (device key `node.key`, paired devices `peers.json` / `hub.json`, length-framed envelopes, one-time codes `assist-pair:<hub key>:<secret>` valid 5 min). `assist pair` (CLI token only) shows the code as a terminal QR (`qrcode`, MIT/Apache); the app scans it with CameraX and ZXing core (Apache-2.0; `zxing-android-embedded` is unmaintained) or takes it pasted. The daemon accepts paired keys through the same connection code as the CLI with `OwnerRemote` trust (`Principal::remote`); an unknown key may only pair. Additive protocol kinds `pair`, `paired`. The phone's "Send to <computer>" switch sends typed and push-to-talk input there. deny: CA list licence exception, graph limited to shipped targets |
| 2026-11-25 | A declared slot without its own question is asked plainly (`missing_slot` = "Which {slot}?"): a learned phrase that left the slot out had run a command with it empty |
| 2026-11-25 | Routing (Phase 5 step 2): the phone commands live in `assist_net::commands`; a hub that lacks one (call, send_sms, set_volume, lock) offers it as a proxy action that sends the confirmed plan (`run`) to a connected paired device announcing that command and reports its `ran` as the job's result. The phone keeps its link open while the app runs, sends its contact names in `hello` (numbers stay on the phone; the hub shows "Call Mom?"), runs only its own phone commands, without asking again (the owner confirmed on the hub), and shows each in the chat. A device that is not connected fails the job for now (queue and wake: step 3) |
| 2026-11-26 | Store-and-forward and wake (Phase 5 step 3): a request for a paired device that is away waits up to 10 minutes for it to connect (the hub knows every paired device from `peers.json`, not only connected ones). The phone registers with UnifiedPush (connector 3.3.6, Apache-2.0; the ntfy app as distributor, ntfy.sh's public server) and sends its push address in `hello` (additive field `push`, kept in `peers.json`); the hub POSTs an empty wake to it at most once a minute while a request waits. The push carries nothing, the request comes over the authenticated link. The POST uses the system `curl` (https only) like the model downloads, not `reqwest`: the tree has it only without a TLS provider. A push starts a short foreground service (`shortService`, 2.5 min) so the request runs with the app closed; starting the dialer from the background is up to Android, texts work |
| 2026-11-26 | Nodes tab (Phase 5 step 4): rpc `nodes.list` (every paired device: connected, last connected or disconnected since the daemon started, push address given, requests waiting and running) and `nodes.remove` (local clients only: unpairs, drops the connection, fails its requests). `assist nodes [remove <device>]` and the dashboard's Nodes tab use them. Last seen is kept in memory only |
| 2026-11-26 | Telegram bot (Phase 5 step 5): `[sources.telegram] { enabled, allowed_user_ids, shell }`, token in the secret `telegram_bot_token` (read by the daemon only, through `Secrets::get`). The daemon long-polls the Bot API with `reqwest` (owner's choice over `teloxide`: no new crates, `rustls-no-provider` plus the process-wide ring provider) and gives each allowed user's private chat its own connection through `conn::run` (`Credential::Telegram`, source `telegram:<id>`, `owner_remote`), so dialogs, Waiting, audit and Clients work unchanged. Questions get Yes/No buttons; job output is batched (0.8 s) and cut at 4000 characters. Shell commands and scripts are denied to Telegram unless `shell = true` (`Policy::deny_from`, a source-level deny over the trust table). Request errors drop their URL, which holds the token. Others and groups are ignored; the daemon prints a stranger's id once, to add to the list. Revoking a Telegram client ends its connection; the next message opens a new one |
| 2026-11-26 | Webhooks in (Phase 5 step 6): `[webhooks] <name> = { run }` and `POST /hook/<name>` on the daemon's loopback address, with the hook's own token (secret `webhook_<name>`, constant-time compare), one call per second per hook (counted before the token check). A hook is a trigger like a schedule (the caller picks when, never what): the body is not read, the pipe must be `unattended` and run without confirmation, source `webhook:<name>` with the triggers' local principal (an untrusted principal would make nearly every pipe need a confirmation nobody can give). Callers run on this machine only |
| 2026-11-26 | MQTT discovery for Home Assistant moves from Phase 5 to Phase 9 with the MQTT broker and client work (owner's choice: no Home Assistant to test against now). Scope when built: saved pipes marked unattended as buttons, each device's battery, charging and online state as sensors, no free-text commands. Phase 5 closes with release 0.7.0 |
| 2026-11-30 | WhatsApp (Phase 6 step 1): phone command `send_whatsapp` (capability `send`, so it asks first; offered on the computer through the paired phone like `send_sms`) opens WhatsApp, else WhatsApp Business, on `https://wa.me/<digits>?text=...` with the message typed in; the owner taps Send. Owner's choice over an accessibility tap on Send, which is unofficial and breaks with WhatsApp updates. Numbers need their country code |
| 2026-11-30 | Phase 6 scope (owner's choices): WhatsApp opens the chat (no auto-send); Telegram as the owner through TDLib (full account access); phone notifications are read on request, mirrored to the computer and usable in proactive rules, only from apps listed in config |
| 2026-11-30 | Notifications (Phase 6 step 2): `assist_core::notifications::Inbox` keeps the newest 50 (memory only) and feeds them to the proactive engine, whose rules may name `notification.app`, `.title`, `.text` (event rules like `job.`). The phone's `NotificationListenerService` passes everything; the core keeps only packages in `[notifications] apps` (default none: codes and bank messages stay out) and skips ongoing ones, group summaries and repeats. `read_notifications` (capability `read`, untrusted output) reads the newest 10. With `mirror` (default true) the phone sends each to the connected computer as the additive kind `notification`; the computer keeps it in its own inbox and announces it to clients subscribed to notices outside quiet hours. The text is never matched as a command |
| 2026-11-30 | Telegram as the owner (Phase 6 step 3): new crate `assist-telegram` with `grammers` 0.12 (owner's choice over TDLib, whose binding downloads a 127 MB prebuilt Windows library made by its maintainer; grammers is pure Rust and builds like the rest). Its own session storage (libsql) would bring a second bundled SQLite next to `rusqlite`, so `FileSession` implements grammers' `Session` over `<data>/telegram.session` (user-only, saved on login and update-position changes; peers capped at 5000). The daemon owns the login; the CLI drives it with token-only rpc steps `telegram.login` (API id and hash, stored as secrets; phone), `telegram.code`, `telegram.password`, plus `telegram.logout` and `telegram.status`. Codes and passwords are passed on, never kept. Once logged in the daemon lists private chats (their names join `[contacts]`, the same helper as a paired phone's names), streams updates and pushes new incoming private messages into the notification inbox. One task in the server announces everything that reaches the inbox (mirrored phone notifications and Telegram messages) outside quiet hours. Commands `send_telegram` (`send`) and `read_telegram` (`read`, untrusted output, unread private chats without marking them read). A login while logged in is refused, so one connection owns the session file |
| 2026-11-30 | Phase 6 closes with release 0.8.0. Mirroring notifications to the computer is part of step 2; the accessibility tap on WhatsApp's Send stays out by the owner's choice |
| 2026-11-30 | Phase 7 scope (owner's choices): one OpenAI-compatible client for local Ollama or a cloud API; build the AI fallback with conversation, persona rephrasing, memory suggestions, autopilot planning and MCP plugins. The MCP server and echo cancellation for full barge-in are deferred ("stop" and the wake word already interrupt replies) |
| 2026-11-30 | AI fallback (Phase 7 step 1): new crate `assist-ai` (reqwest, `/chat/completions`, `response_format` json_object, the JSON read leniently and checked). `[ai] { enabled, url (https, or http on this machine), model, key (secret name), timeout, rephrase, memory }`, off by default. A sentence the dialog misses goes to the model with the last 10 lines and at most 5 matching memory records; it answers `{say, command, slots, remember}`. `Engine::ai_menu` offers only commands with phrases, without `shell`, and not denied to `untrusted`; `Engine::ai_proposal` checks the command, the declared slots and list values; `Dialog::suggest` always reads it back and asks (even an allowed command). A memory suggestion is a `remember` proposal. Rephrasing keeps a line only if its digits and quoted text survive, and never rewords a question. Cloud requests are audited without their text. Not in `assist shell` (no daemon) or on the phone itself |
| 2026-11-30 | Autopilot planning (Phase 7 step 2): a goal has `run` (saved pipe) or `plan = true` (needs `[ai] enabled` and an objective). When it fires, `Ai::plan` gets the objective and `Engine::goal_menu` (the AI menu within `allow`) and returns at most 5 steps; `Engine::goal_steps` checks each like a saved pipe's stage (`goal_allows`: in `allow`, and `allow` for autopilot trust, named scripts granted), else the goal pauses. Steps run one after another, each counted in `jobs_per_day` (a plan needing more than is left pauses the goal), all inside `max_runtime`. Memory suggestions are part of step 1 (a `remember` proposal the owner confirms) |
| 2026-11-30 | MCP plugins (Phase 7 step 3): new crate `assist-mcp` with `rmcp` 3.12 (Apache-2.0; client and child-process transport only). `[plugins.<name>] { command, sha256 (required), version, capabilities (required, at least one), secrets (env var -> secret), tools }`. The program (a path, or found on PATH) is hashed before every start and refused on a mismatch; it runs with a cleared environment plus a short allowlist (PATH, temp and home folders) and the mapped secrets. Each tool becomes `<plugin>_<tool>` with the granted capabilities, one argument `args` (a JSON object, or plain text for a one-parameter tool) and untrusted line output; `Action::about` and `CommandInfo::about` carry its description and parameters, so `Engine::ai_menu` offers phrase-less tools to the AI model. Bounds: 64 tools per plugin, 1000 lines per call, 20 s to start. Restart the daemon to restart a crashed plugin |
| 2026-11-30 | Phase 7 closes with release 0.9.0. Deferred: the MCP server for AI clients, and echo cancellation for full barge-in |
| 2026-12-01 | Phase 8 scope (owner's choices): project build/test/lint helpers, nmap/ffuf/nuclei wrappers inside `[net] scan_scope` (built and tested with recorded sample output; the tools are not installed here), and reading web pages with `scraper` (no headless browser) |
| 2026-12-01 | Project helpers (Phase 8 step 1): `build_project`, `test_project`, `lint_project` (feature `project`, capability `shell`, background lane) find the project in the job's folder and run its own command: a justfile recipe (`build`, `test`, `lint`/`check`), then Cargo, npm scripts, Go, Make targets, Python (pytest, ruff). The first output line names the command and folder; the readback cannot, because a preview does not know the job's folder |
| 2026-12-01 | Web pages (Phase 8 step 2): feature `web` with `reqwest` and `scraper` 0.29 (ISC): `read_page <url>` (title and the text of headings, paragraphs, list items, cells) and `page_links <url>` (absolute http(s) links, no repeats), capability `read`, untrusted output, typed form only (phrases normalize the URL away), described for the AI menu. 2 MB, 20 s, 5 redirects, 200 lines of 400 characters at most; text types only. Loopback and `localhost` addresses are refused, redirects included, so neither a page nor a proposal reaches local services; the owner's own network is allowed. No headless browser (`chromiumoxide` stays later). scraper brings Servo's `cssparser`, `cssparser-macros`, `dtoa-short` and `selectors` (MPL-2.0, file-level copyleft), allowed by name in `deny.toml` like `uniffi` |
| 2026-12-01 | Network tools (Phase 8 step 3): feature `scan`: `portscan` (nmap `-sV -T4 --top-ports 100 -oX -`, XML parsed for open ports), `fuzz` (ffuf `-s -json` with `[net] wordlist`, a URL with FUZZ), `vulnscan` (nuclei `-silent -jsonl`), external programs through the shared runner (tree kill, bounded lines). `[net] scan_scope` holds networks (IPv4/IPv6 CIDR), addresses and host names; a target passes only if its address or network lies inside a listed network or its host name is listed exactly; empty refuses all. Capability `net.scan`: confirm locally, deny elsewhere (also excluded from the AI menu and autopilot). Targets follow `--` (nmap) or `-u` with a required http(s) scheme, so they cannot become options. Tested with recorded output; the tools are not installed on the development machine |
| 2026-12-01 | Phase 8 closes with release 0.10.0. `chromiumoxide` (pages that need scripts) stays later |
| 2026-12-01 | Phase 9 scope (owner has no boards yet): MQTT with Home Assistant discovery and topics as facts now; the Pi build and GPIO, Arduino serial, ESP32 firmware and the room microphones (Wyoming) wait for hardware |
| 2026-12-01 | MQTT (Phase 9 step 1): new crate `assist-mqtt` with `rumqttc` 0.25 (Apache-2.0) as a client of the owner's broker; no embedded broker (`rumqttd` pulls clap, metrics and Prometheus). `[mqtt] { enabled, host, port, user, password (secret), node, discovery_prefix, facts }`. Retained `assist/<node>/status` online/offline (last will); discovery: a button per saved pipe marked `unattended` (command topic `assist/<node>/run/<pipe>`, run through the triggers' `fire_pipe`, payload never read), battery and charging sensors for this computer, a connectivity sensor per paired device (a phone's battery is not known on the hub), all from one JSON state topic every 30 s. Subscribed fact topics set `mqtt.<topic>` (number, bool for true/false/on/off, else text up to 200 characters). Plain TCP only: rumqttc's TLS feature pins rustls-webpki 0.102 with open advisories; TLS waits for a rumqttc release on 0.103. The event loop is only interrupted by shutdown (a cancelled `poll` can lose a message) and publishing runs in separate tasks (the request queue holds 64). Tested against a fake broker built from rumqttc's packet types |
| 2026-12-01 | Release 0.11.0 ships Phase 9 step 1 (MQTT and Home Assistant); Phase 9 stays open for the hardware parts |
| 2026-12-04 | "Send to <computer>" on the phone sends every request there, wake-word requests and their Yes/No included; nothing runs on the phone while it is on (owner's choice). Android application id `com.wyserian.assist` |
| 2026-12-04 | `assist ui` removed: `assist serve --open` opens the dashboard signed in (only that when a daemon already runs), and the login entry from `install-autostart` runs `serve --open` (owner's choice) |
| 2026-12-04 | Release 0.12.0: polish between phases (serve --open, prompts in listen and shell, plain program output, the phone's single send-or-mic button, app icon and id, signed release APK, docs one file per topic, unused code removed); patch updates incl. iroh 1.6 and jiff 1.1; CI pin taiki-e/install-action v2.90.12. rustls 0.23.48 deprecates its ring provider (no post-quantum key exchange); ring stays, as iroh's and for Android builds, until aws-lc-rs cross-builds cleanly. Phase 9 hardware still waits for boards |
| 2026-12-05 | CLI merged by object, names singular: `assist job` (list, `log`, `stop`, `pause`, `resume`), `assist node` (list, `pair`, `remove`), `assist fact`, `run --explain` replaces `explain`, `listen --enroll` replaces `enroll`. 18 commands become 12; the old names are gone (breaking) |
| 2026-12-05 | Release 0.13.0: CLI merged by object with singular names (breaking for scripts), `assist listen` shows job output, a bare open/close/call/text/search asks for the rest, `stop recording` on computer and phone with a graceful ffmpeg quit so stopped recordings stay playable, the map pages (mindmap.md, mindmap.html). Patch updates (cc 1.13 and others); CI pin taiki-e/install-action v2.90.14 |
| 2026-11-23 | Jarvis layer (§3.17): persona, local memory, proactive engine, conversation mode, barge-in, room mics; spread over Phases 2, 3, 7, 9 |
| 2026-11-23 | Name: project `assist` (crates `assist-*`, binary `assist`). Persona name, wake word and owner address are config only (`[persona]`, defaults "Bee" / "Prime", wake fallback "bumblebee"); nothing persona-specific in code |
| 2026-11-23 | Autopilot mode (§3.18): opt-in standing goals with allowlists, path scopes, budgets, expiry and an `autopilot` policy column; rules in Phase 3, LLM planning in Phase 7 |
| 2026-11-23 | Monorepo with build targets (§5): core, desktop, headless, Pi, Android, firmware (outside workspace); one version, one tag, CI path filters |
