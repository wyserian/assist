//! [`crate::Rpc`] method names and their parameter and result types.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Active and recent jobs. Result: `Vec<JobSummary>`.
pub const JOBS_LIST: &str = "jobs.list";
/// Older jobs from the store. Params: [`History`]. Result: `Vec<JobSummary>`.
pub const JOBS_HISTORY: &str = "jobs.history";
/// A job's last output lines. Params: [`JobRef`]. Result: `Vec<String>`.
pub const JOBS_TAIL: &str = "jobs.tail";
/// Stops a job. Params: [`JobRef`]. Result: `bool` (false if it had already ended).
pub const JOBS_STOP: &str = "jobs.stop";
/// Pauses a job's pipe. Params: [`JobRef`]. Result: `bool` (true when paused). Errors say
/// why not (ended, runs no process).
pub const JOBS_PAUSE: &str = "jobs.pause";
/// Resumes a paused pipe. Params: [`JobRef`]. Result: `bool`.
pub const JOBS_RESUME: &str = "jobs.resume";
/// Stops every job. Result: `usize`, how many.
pub const JOBS_STOP_ALL: &str = "jobs.stop_all";
/// Secret metadata. Result: `Vec<SecretEntry>`.
pub const SECRETS_LIST: &str = "secrets.list";
/// Stores or replaces a secret. Params: [`SecretSet`].
pub const SECRETS_SET: &str = "secrets.set";
/// Deletes a secret. Params: [`SecretName`]. Result: `bool`.
pub const SECRETS_DELETE: &str = "secrets.delete";
/// What a sentence would do, without doing it. Params: [`Explain`]. Result:
/// `Option<Explanation>`.
pub const COMMANDS_EXPLAIN: &str = "commands.explain";
/// Connected clients. Result: `Vec<ClientEntry>`.
pub const CLIENTS_LIST: &str = "clients.list";
/// Disconnects a client and ends its browser session. Params: [`ClientRef`]. Result: `bool`.
pub const CLIENTS_REVOKE: &str = "clients.revoke";
/// A one-time code for signing a browser in (token clients only). Result: [`Otp`].
pub const AUTH_OTP: &str = "auth.otp";
/// The newest audit records. Params: [`AuditPage`]. Result: `Vec<AuditEntry>`, oldest first.
pub const AUDIT_TAIL: &str = "audit.tail";
/// Sentences that matched no command, most frequent first. Result: `Vec<Miss>`.
pub const MISSES_LIST: &str = "misses.list";
/// Forgets an unmatched sentence. Params: [`MissText`]. Result: `bool`.
pub const MISSES_DISMISS: &str = "misses.dismiss";
/// Adds a phrase to a command in the user phrase file and reloads phrases. Params:
/// [`PhraseAdd`]. Result: `bool`.
pub const PHRASES_ADD: &str = "phrases.add";
/// Every command with its slots. Result: `Vec<CommandEntry>`.
pub const COMMANDS_LIST: &str = "commands.list";

/// Starts pairing a device: answers a pairing code (`assist-pair:<hub key>:<secret>`), valid
/// for a few minutes and once. CLI only.
pub const PAIR_START: &str = "pair.start";

/// Telegram login step 1 (CLI only): [`TelegramLogin`]; Telegram sends the owner a code.
pub const TELEGRAM_LOGIN: &str = "telegram.login";
/// Step 2 (CLI only): [`TelegramCode`]; result [`TelegramStep`].
pub const TELEGRAM_CODE: &str = "telegram.code";
/// Step 3, when the account has a password (CLI only): [`TelegramPassword`]; result
/// [`TelegramStep`].
pub const TELEGRAM_PASSWORD: &str = "telegram.password";
/// Logs out and deletes the saved login (CLI only).
pub const TELEGRAM_LOGOUT: &str = "telegram.logout";
/// The logged-in name, or none.
pub const TELEGRAM_STATUS: &str = "telegram.status";

/// [`TELEGRAM_LOGIN`] params, from my.telegram.org and the owner.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramLogin {
    /// The API id.
    pub api_id: i32,
    /// The API hash.
    pub api_hash: String,
    /// The account's phone number with its country code.
    pub phone: String,
}

/// [`TELEGRAM_CODE`] params.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramCode {
    /// The code Telegram sent.
    pub code: String,
}

/// [`TELEGRAM_PASSWORD`] params.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramPassword {
    /// The two-step verification password.
    pub password: String,
}

/// Where a Telegram login stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramStep {
    /// Logged in as this name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The account's password is needed next.
    #[serde(default)]
    pub password: bool,
    /// The password's hint, if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// A sentence that matched no command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Miss {
    /// The sentence, normalized.
    pub text: String,
    /// How often it was said.
    pub count: u64,
    /// Last time, Unix ms.
    pub last: u64,
    /// The command it most likely meant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guess: Option<String>,
}

/// An unmatched sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissText {
    /// The sentence as listed by `misses.list`.
    pub text: String,
}

/// A phrase to add.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhraseAdd {
    /// Command name.
    pub command: String,
    /// The phrase, e.g. `fire up .app.`.
    pub phrase: String,
    /// The unmatched sentence it came from; forgotten once the phrase is added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub miss: Option<String>,
}

/// A command and its slots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandEntry {
    /// Command name.
    pub name: String,
    /// Slot name -> type.
    pub slots: BTreeMap<String, String>,
    /// Whether this device can run it.
    pub available: bool,
}

/// The editable settings. Result: [`Settings`].
pub const SETTINGS_GET: &str = "settings.get";
/// Changes one setting in the config file. Params: [`SettingChange`]. Result:
/// [`SettingResult`].
pub const SETTINGS_SET: &str = "settings.set";

/// The settings the dashboard can change, as saved in the config file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Commands and whether each always asks for confirmation.
    pub commands: Vec<CommandSetting>,
    /// Concurrent quick jobs.
    pub lanes_interactive: usize,
    /// Concurrent long jobs.
    pub lanes_background: usize,
    /// Job timeout, e.g. `600s`.
    pub jobs_timeout: String,
    /// Output kept in memory per job, KB.
    pub output_tail_kb: usize,
    /// Days job history is kept.
    pub retention_days: u64,
    /// Size cap of all job logs, MB.
    pub log_cap_mb: u64,
    /// Search URL with `{query}`.
    pub search_url: String,
    /// A setting changed that needs a daemon restart.
    pub restart_pending: bool,
}

/// One command's confirmation setting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandSetting {
    /// Command name.
    pub name: String,
    /// `risky = true`: always read back and confirm.
    pub risky: bool,
}

/// One setting to change: `commands.<name>.risky`, `lanes.interactive`,
/// `lanes.background`, `jobs.timeout`, `jobs.output_tail_kb`, `jobs.retention_days`,
/// `jobs.log_cap_mb` or `search.url`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingChange {
    /// Dotted key.
    pub key: String,
    /// A boolean, whole number or string.
    pub value: serde_json::Value,
}

/// What a setting change did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingResult {
    /// Saved, but takes effect only after the daemon restarts.
    pub restart_needed: bool,
}

/// Questions clients are waiting on. Result: `Vec<Waiting>`.
pub const DIALOGS_PENDING: &str = "dialogs.pending";

/// Current facts (device state) for writing conditions. Result: `BTreeMap<String, String>`,
/// name to value as a condition writes it (`80`, `true`, `"Code.exe"`).
pub const FACTS_LIST: &str = "facts.list";
/// Answers another client's question as that client. Params: [`DialogAnswer`]. Result:
/// [`crate::Reply`]; the asking client gets the same reply and follows its jobs.
pub const DIALOGS_ANSWER: &str = "dialogs.answer";

/// A question a client is waiting on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Waiting {
    /// Client connection id.
    pub client: u64,
    /// `cli` or `web`.
    pub kind: String,
    /// Program name from its hello.
    pub program: String,
    /// The question.
    pub question: String,
    /// When it was asked, Unix ms.
    pub asked: u64,
}

/// An answer to another client's question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogAnswer {
    /// Client connection id.
    pub client: u64,
    /// The answer, e.g. `yes`.
    pub text: String,
}

/// How many audit records to return.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AuditPage {
    /// At most this many (default 100).
    #[serde(default)]
    pub limit: Option<usize>,
}

/// One audit record as clients see it (without the hash chain fields).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEntry {
    /// Unix ms.
    pub ts: u64,
    /// `submitted`, `running`, `done`, `failed`, ...
    pub event: String,
    /// Job id.
    pub job: u64,
    /// Command name.
    pub command: String,
    /// The resolved action, secrets redacted.
    pub title: String,
    /// Adapter, e.g. `cli`.
    pub source: String,
    /// Trust level.
    pub trust: String,
    /// Error message for failed jobs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// A job id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobRef {
    /// Job id.
    pub id: u64,
}

/// A page of job history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct History {
    /// At most this many jobs (default 50).
    #[serde(default)]
    pub limit: Option<usize>,
    /// Only jobs with a smaller id.
    #[serde(default)]
    pub before: Option<u64>,
}

/// A secret to store.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretSet {
    /// Name, `a-z 0-9 _ -`.
    pub name: String,
    /// The value; never sent back.
    pub value: String,
}

impl std::fmt::Debug for SecretSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecretSet")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Every long-term memory record, oldest first. Local clients only. Result:
/// `Vec<MemoryRecord>`.
pub const MEMORY_LIST: &str = "memory.list";
/// Deletes memory records. Local clients only. Params: [`MemoryForget`]. Result: `usize`.
pub const MEMORY_FORGET: &str = "memory.forget";

/// Autopilot goals and their state. Local clients only. Result: `Vec<GoalStatus>`.
pub const AUTOPILOT_LIST: &str = "autopilot.list";
/// Turns autopilot or one goal on or off. Local clients only. Params: [`AutopilotSet`].
/// Result: `bool`.
pub const AUTOPILOT_SET: &str = "autopilot.set";

/// One autopilot goal as listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalStatus {
    /// Name.
    pub name: String,
    /// What it is for.
    pub objective: String,
    /// The saved pipe it runs.
    pub run: String,
    /// `on`, `paused`, `off` (autopilot stopped), `disabled` (`[autopilot] enabled = false`)
    /// or `expired`.
    pub state: String,
    /// Jobs started today.
    pub used_today: u32,
    /// Jobs allowed per day.
    pub jobs_per_day: u32,
    /// Last day it runs.
    pub expires: String,
}

/// Params of [`AUTOPILOT_SET`]: a goal, or every goal when `goal` is empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutopilotSet {
    /// The goal; `None` for autopilot as a whole.
    #[serde(default)]
    pub goal: Option<String>,
    /// On (resume) or off (pause).
    pub on: bool,
}

/// One remembered fact (PLAN.md section 3.17).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryRecord {
    /// Stable id, for forgetting.
    pub id: u64,
    /// What it is about ("Sam's number"); the whole sentence when it has no "is".
    pub subject: String,
    /// What is true about it ("1234"); empty when the subject is the whole sentence.
    pub fact: String,
    /// Who said it (`cli`, `voice`, `web`).
    pub source: String,
    /// When it was added, Unix ms.
    pub created: u64,
    /// When it was last recalled, Unix ms.
    pub last_used: u64,
}

impl MemoryRecord {
    /// The record as a sentence: "Sam's number is 1234."
    pub fn sentence(&self) -> String {
        let text = if self.fact.is_empty() {
            self.subject.clone()
        } else {
            format!("{} is {}", self.subject, self.fact)
        };
        let text = text.trim_end_matches('.');
        let mut chars = text.chars();
        // Spoken input arrives in lower case; a sentence starts with a capital.
        let first = chars.next().map(|c| c.to_uppercase().collect::<String>());
        format!("{}{}.", first.unwrap_or_default(), chars.as_str())
    }
}

/// Params of [`MEMORY_FORGET`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryForget {
    /// Record ids.
    pub ids: Vec<u64>,
}

/// A secret name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretName {
    /// Name.
    pub name: String,
}

/// One secret without its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretEntry {
    /// Name.
    pub name: String,
    /// When it was set, Unix ms.
    pub set: u64,
    /// The last 4 characters.
    pub last4: String,
}

/// A sentence to explain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Explain {
    /// The sentence.
    pub text: String,
}

/// What a sentence would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Explanation {
    /// Matched command.
    pub command: String,
    /// Resolved slots.
    pub slots: BTreeMap<String, String>,
    /// Slots with several equally good values.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ambiguous: BTreeMap<String, Vec<String>>,
    /// The action as it would be read back.
    pub readback: String,
    /// `allow`, `confirm` or `deny` for the asking client; `unavailable` if this device
    /// cannot run the command.
    pub decision: String,
}

/// [`NodeEntry`] list: the paired devices. Params: none.
pub const NODES_LIST: &str = "nodes.list";
/// Unpairs a device and drops its connection (local clients only). Params: [`NodeRef`];
/// result: whether it was paired.
pub const NODES_REMOVE: &str = "nodes.remove";

/// A paired device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeEntry {
    /// Its key.
    pub id: String,
    /// Its name, e.g. `Pixel 5`.
    pub name: String,
    /// Commands it runs for the hub.
    pub capabilities: Vec<String>,
    /// When it was paired, Unix ms.
    pub added: u64,
    /// Connected now.
    pub connected: bool,
    /// When it last connected or disconnected, Unix ms; none since the daemon started.
    pub seen: Option<u64>,
    /// It gave a push address, so the hub can wake it.
    pub push: bool,
    /// Requests waiting for it to connect.
    pub queued: usize,
    /// Requests it is running now.
    pub running: usize,
}

/// A paired device's key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeRef {
    /// Its key.
    pub id: String,
}

/// A connected client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientEntry {
    /// Connection id.
    pub id: u64,
    /// `cli` (token) or `web` (browser session).
    pub kind: String,
    /// Program name from its hello.
    pub client: String,
    /// When it connected, Unix ms.
    pub connected: u64,
}

/// A client id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientRef {
    /// Connection id.
    pub id: u64,
}

/// A one-time sign-in code.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Otp {
    /// The code; valid once, for a short time.
    pub code: String,
}

impl std::fmt::Debug for Otp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Otp(..)")
    }
}
