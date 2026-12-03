//! The optional AI model (PLAN.md sections 3.17 and 4, Phase 7): one client for any
//! OpenAI-compatible chat API, a local Ollama or a cloud service. It answers in JSON that
//! is checked before use, and only ever *proposes*: a proposed command goes back through
//! the dialog, which reads it back and asks. It never sees secrets, and gets at most the few
//! memory records that match the request.

use std::collections::BTreeMap;
use std::time::Duration;

use assist_core::dialog::AiCommand;
use serde::Deserialize;
use serde_json::{json, Value};

/// Longest request text sent.
const MAX_INPUT: usize = 2000;
/// Longest answer read from the service.
const MAX_ANSWER: usize = 64 * 1024;
/// Longest reply shown or spoken.
const MAX_SAY: usize = 600;
/// Most steps a goal's plan may have.
pub const MAX_STEPS: usize = 5;

/// Why the model gave no usable answer, for the owner.
pub type AiResult<T> = Result<T, String>;

/// Where the model runs.
#[derive(Clone)]
pub struct Ai {
    http: reqwest::Client,
    /// `<base>/chat/completions`.
    endpoint: String,
    model: String,
    key: Option<String>,
}

/// Who the assistant is, for the prompt.
#[derive(Debug, Clone, Default)]
pub struct Persona {
    /// Its name, e.g. `Bee`.
    pub name: String,
    /// How it addresses the owner, e.g. `Prime`; empty for not at all.
    pub address: String,
}

/// One earlier line of the conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    /// The owner said it (else the assistant).
    pub owner: bool,
    /// What was said.
    pub text: String,
}

/// The model's answer to something no command matched.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Answer {
    /// What to say.
    pub say: String,
    /// A command it proposes, with slots; the dialog asks before it runs.
    pub command: Option<(String, BTreeMap<String, String>)>,
    /// A fact it suggests remembering; the owner confirms.
    pub remember: Option<String>,
}

impl Ai {
    /// A client for the API at `base` (e.g. `http://localhost:11434/v1`), model `model`,
    /// with bearer `key` if the service needs one. Plain `http` only for this machine.
    pub fn new(base: &str, model: &str, key: Option<String>, timeout: Duration) -> AiResult<Self> {
        let base = base.trim().trim_end_matches('/');
        let local = ["http://localhost", "http://127.0.0.1", "http://[::1]"]
            .iter()
            .any(|prefix| base.starts_with(prefix));
        if !base.starts_with("https://") && !local {
            return Err("[ai] url must be https, or http on this machine (Ollama)".to_owned());
        }
        if model.trim().is_empty() {
            return Err("[ai] model is empty".to_owned());
        }
        // reqwest uses the process-wide TLS provider; ring is the one iroh brings.
        // shortcut: ring has no post-quantum key exchange (rustls deprecates it for that);
        // move to aws-lc-rs once it cross-builds for Android without trouble.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .map_err(|err| err.to_string())?;
        Ok(Self {
            http,
            endpoint: format!("{base}/chat/completions"),
            model: model.trim().to_owned(),
            key: key.filter(|k| !k.is_empty()),
        })
    }

    /// The service's host, for the audit log.
    pub fn host(&self) -> &str {
        self.endpoint
            .split("://")
            .nth(1)
            .and_then(|rest| rest.split('/').next())
            .unwrap_or_default()
    }

    /// Whether requests leave this machine.
    pub fn is_cloud(&self) -> bool {
        self.endpoint.starts_with("https://")
    }

    /// Asks the model about `text`, which no command matched.
    pub async fn converse(
        &self,
        persona: &Persona,
        menu: &[AiCommand],
        memory: &[String],
        history: &[Turn],
        text: &str,
    ) -> AiResult<Answer> {
        let mut messages =
            vec![json!({ "role": "system", "content": converse_prompt(persona, menu, memory) })];
        for turn in history {
            let role = if turn.owner { "user" } else { "assistant" };
            messages.push(json!({ "role": role, "content": turn.text }));
        }
        messages.push(json!({ "role": "user", "content": cut(text, MAX_INPUT) }));
        let reply = self.chat(messages).await?;
        parse_answer(&reply)
    }

    /// `line` in the persona's voice. Falls back to `line` itself unless every number and
    /// quoted part survives, so facts are never rewritten.
    pub async fn rephrase(&self, persona: &Persona, line: &str) -> String {
        let prompt = format!(
            "Rewrite the assistant's line in the voice of {}, a brief, warm personal assistant{}. \
             Keep every number, name and quoted text exactly. One sentence. \
             Answer as JSON: {{\"say\": \"...\"}}",
            persona.name,
            address_note(persona),
        );
        let messages = vec![
            json!({ "role": "system", "content": prompt }),
            json!({ "role": "user", "content": line }),
        ];
        match self
            .chat(messages)
            .await
            .and_then(|reply| parse_answer(&reply))
        {
            Ok(answer) if keeps_facts(line, &answer.say) && !answer.say.is_empty() => answer.say,
            _ => line.to_owned(),
        }
    }

    /// Steps toward `objective`, each a command from `menu` with slots; at most
    /// [`MAX_STEPS`]. The caller checks each against the goal's allowed commands.
    pub async fn plan(
        &self,
        objective: &str,
        menu: &[AiCommand],
    ) -> AiResult<Vec<(String, BTreeMap<String, String>)>> {
        let prompt = format!(
            "You plan steps for a standing goal. Use only these commands:\n{}\n\
             Answer as JSON: {{\"steps\": [{{\"command\": \"name\", \"slots\": {{\"slot\": \"value\"}}}}]}} \
             with at most {MAX_STEPS} steps, or no steps if nothing fits.",
            menu_lines(menu)
        );
        let messages = vec![
            json!({ "role": "system", "content": prompt }),
            json!({ "role": "user", "content": cut(objective, MAX_INPUT) }),
        ];
        let reply = self.chat(messages).await?;
        let value = json_in(&reply)?;
        let steps = value
            .get("steps")
            .and_then(Value::as_array)
            .ok_or_else(|| "the model gave no steps".to_owned())?;
        Ok(steps
            .iter()
            .take(MAX_STEPS)
            .filter_map(command_of)
            .collect())
    }

    /// One chat completion; the model's text.
    async fn chat(&self, messages: Vec<Value>) -> AiResult<String> {
        let body = json!({
            "model": self.model,
            "messages": messages,
            "temperature": 0.2,
            "response_format": { "type": "json_object" },
        });
        let mut request = self.http.post(&self.endpoint).json(&body);
        if let Some(key) = &self.key {
            request = request.bearer_auth(key);
        }
        let response = request
            .send()
            .await
            .map_err(|err| format!("the AI service did not answer: {}", err.without_url()))?;
        let status = response.status();
        let bytes = response
            .bytes()
            .await
            .map_err(|err| format!("the AI service's answer broke off: {}", err.without_url()))?;
        if bytes.len() > MAX_ANSWER {
            return Err("the AI service's answer was too long".to_owned());
        }
        if !status.is_success() {
            let why = serde_json::from_slice::<Value>(&bytes)
                .ok()
                .and_then(|v| {
                    v.pointer("/error/message")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .unwrap_or_else(|| status.to_string());
            return Err(format!("the AI service refused: {}", cut(&why, 200)));
        }
        let completion: Completion =
            serde_json::from_slice(&bytes).map_err(|err| format!("unexpected AI answer: {err}"))?;
        completion
            .choices
            .into_iter()
            .next()
            .map(|choice| choice.message.content)
            .ok_or_else(|| "the AI service gave no answer".to_owned())
    }
}

#[derive(Deserialize)]
struct Completion {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    #[serde(default)]
    content: String,
}

fn address_note(persona: &Persona) -> String {
    if persona.address.is_empty() {
        String::new()
    } else {
        format!(" who calls the owner {}", persona.address)
    }
}

fn converse_prompt(persona: &Persona, menu: &[AiCommand], memory: &[String]) -> String {
    let mut prompt = format!(
        "You are {}, a personal assistant on the owner's own devices{}. Be brief: one or two \
         sentences.\n\
         When the owner wants something done that one of these commands does, propose it; it \
         is read back and runs only if the owner says yes:\n{}\n\
         Otherwise just answer. Never claim you did something.\n\
         If the owner states a lasting personal fact (a preference, a person, a routine), you \
         may suggest remembering it as one short sentence; never suggest passwords, codes or \
         numbers of accounts or cards.\n\
         Answer only as JSON: {{\"say\": \"...\", \"command\": \"name or null\", \"slots\": \
         {{}}, \"remember\": \"fact or null\"}}",
        persona.name,
        address_note(persona),
        menu_lines(menu),
    );
    if !memory.is_empty() {
        prompt.push_str("\nWhat the owner asked you to remember:\n");
        for record in memory {
            prompt.push_str("- ");
            prompt.push_str(record);
            prompt.push('\n');
        }
    }
    prompt
}

fn menu_lines(menu: &[AiCommand]) -> String {
    menu.iter()
        .map(|command| {
            let slots: Vec<String> = command
                .slots
                .iter()
                .map(|(slot, kind)| format!("{slot}: {kind}"))
                .collect();
            format!(
                "- {} ({}) e.g. \"{}\"",
                command.name,
                slots.join(", "),
                command.example
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first JSON object in `text` (models sometimes wrap it in prose or code fences).
fn json_in(text: &str) -> AiResult<Value> {
    let start = text
        .find('{')
        .ok_or_else(|| "the AI answer had no JSON".to_owned())?;
    let end = text
        .rfind('}')
        .ok_or_else(|| "the AI answer had no JSON".to_owned())?;
    if end < start {
        return Err("the AI answer had no JSON".to_owned());
    }
    serde_json::from_str(&text[start..=end])
        .map_err(|err| format!("the AI answer was not JSON: {err}"))
}

fn parse_answer(text: &str) -> AiResult<Answer> {
    let value = json_in(text)?;
    let string = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "null")
            .map(str::to_owned)
    };
    Ok(Answer {
        say: cut(&string("say").unwrap_or_default(), MAX_SAY),
        command: command_of(&value),
        remember: string("remember").map(|fact| cut(&fact, MAX_SAY)),
    })
}

/// `{"command": ..., "slots": {...}}` with only string slot values.
fn command_of(value: &Value) -> Option<(String, BTreeMap<String, String>)> {
    let command = value.get("command")?.as_str()?.trim().to_owned();
    if command.is_empty() || command == "null" {
        return None;
    }
    let slots = value
        .get("slots")
        .and_then(Value::as_object)
        .map(|slots| {
            slots
                .iter()
                .filter_map(|(slot, value)| {
                    let value = match value {
                        Value::String(s) => s.clone(),
                        Value::Number(n) => n.to_string(),
                        _ => return None,
                    };
                    Some((slot.clone(), value))
                })
                .collect()
        })
        .unwrap_or_default();
    Some((command, slots))
}

/// Whether `rewritten` keeps every digit run and double-quoted part of `original`.
fn keeps_facts(original: &str, rewritten: &str) -> bool {
    let numbers = original
        .split(|c: char| !c.is_ascii_digit())
        .filter(|run| !run.is_empty());
    let quoted = original.split('"').skip(1).step_by(2);
    numbers.chain(quoted).all(|part| rewritten.contains(part))
}

/// `text` cut to `max` characters.
fn cut(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_read_from_json_even_with_prose_around() {
        let answer = parse_answer(
            "Sure! ```json\n{\"say\": \"Texting Mom.\", \"command\": \"send_sms\", \
             \"slots\": {\"contact\": \"mom\", \"text\": \"late\", \"n\": 3, \"x\": [1]}, \
             \"remember\": null}\n```",
        )
        .unwrap();
        assert_eq!(answer.say, "Texting Mom.");
        let (command, slots) = answer.command.unwrap();
        assert_eq!(command, "send_sms");
        assert_eq!(slots.get("n").map(String::as_str), Some("3"));
        assert!(!slots.contains_key("x"));
        assert_eq!(answer.remember, None);
        assert!(parse_answer("no json here").is_err());
        let chat = parse_answer("{\"say\": \"Hi.\", \"command\": \"null\"}").unwrap();
        assert_eq!(chat.command, None);
    }

    #[test]
    fn rephrasing_must_keep_numbers_and_quotes() {
        assert!(keeps_facts("Volume 40.", "Volume is now at 40, Prime."));
        assert!(!keeps_facts("Volume 40.", "Volume is up."));
        assert!(keeps_facts(
            "Text \"on my way\"?",
            "Shall I text \"on my way\"?"
        ));
        assert!(!keeps_facts("Text \"on my way\"?", "Shall I text it?"));
    }

    #[test]
    fn only_https_or_this_machine() {
        let t = Duration::from_secs(5);
        assert!(Ai::new("http://localhost:11434/v1", "m", None, t).is_ok());
        assert!(Ai::new("https://api.example.com/v1/", "m", None, t).is_ok());
        assert!(Ai::new("http://example.com/v1", "m", None, t).is_err());
        assert!(Ai::new("http://localhost:11434/v1", " ", None, t).is_err());
        let ai = Ai::new("https://api.example.com/v1", "m", None, t).unwrap();
        assert_eq!((ai.host(), ai.is_cloud()), ("api.example.com", true));
    }
}
