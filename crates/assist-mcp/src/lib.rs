//! MCP plugins (PLAN.md sections 3.1 and 9): MCP servers run over stdio, each pinned by the
//! sha256 of its program, started with a clean environment plus only the secrets granted to
//! it. Each tool becomes a command `<plugin>_<tool>` with the capabilities granted in
//! config, never ones it claims itself. A tool takes one argument (JSON, or plain text for a
//! tool with one parameter); its output is untrusted. A plugin that crashes takes only its
//! own tools down.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use assist_core::action::{
    Action, ActionError, BoxFuture, Chunk, DataKind, Input, JobCtx, Lane, Manifest, Output,
    PipeShape,
};
use assist_core::config::{Config, PluginConfig};
use assist_core::policy::Capability;
use assist_core::secrets::Secrets;
use rmcp::model::{CallToolRequestParams, JsonObject};
use rmcp::service::{Peer, RunningService};
use rmcp::transport::TokioChildProcess;
use rmcp::{RoleClient, ServiceExt};
use serde_json::Value;

/// How long a plugin has to start and list its tools.
const START_WAIT: Duration = Duration::from_secs(20);
/// Most tools taken from one plugin.
const MAX_TOOLS: usize = 64;
/// Longest tool description kept for the AI menu.
const MAX_ABOUT: usize = 400;
/// Most output lines taken from one call.
const MAX_LINES: usize = 1000;
/// Environment variables a plugin keeps, so programs find their runtime and temp folder.
const KEPT_ENV: [&str; 12] = [
    "PATH",
    "PATHEXT",
    "SYSTEMROOT",
    "SystemRoot",
    "SYSTEMDRIVE",
    "WINDIR",
    "TEMP",
    "TMP",
    "HOME",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
];

/// The running plugins; dropping it stops them.
#[derive(Default)]
pub struct Plugins {
    _running: Vec<RunningService<RoleClient, ()>>,
}

/// Starts the plugins in `config`; returns their tools as actions. A plugin that cannot
/// start (changed program, missing secret, no answer) is left out with the reason printed.
pub async fn start(
    config: &Config,
    secrets: Option<Arc<Secrets>>,
) -> (Vec<Arc<dyn Action>>, Plugins) {
    let mut actions = Vec::new();
    let mut plugins = Plugins::default();
    for (name, plugin) in &config.plugins {
        match tokio::time::timeout(START_WAIT, start_one(name, plugin, secrets.clone())).await {
            Ok(Ok((service, tools))) => {
                println!("Plugin {name}: {} tool(s).", tools.len());
                actions.extend(tools);
                plugins._running.push(service);
            }
            Ok(Err(why)) => println!("Plugin {name} is off: {why}"),
            Err(_) => println!("Plugin {name} is off: it did not answer within {START_WAIT:?}"),
        }
    }
    (actions, plugins)
}

async fn start_one(
    name: &str,
    plugin: &PluginConfig,
    secrets: Option<Arc<Secrets>>,
) -> Result<(RunningService<RoleClient, ()>, Vec<Arc<dyn Action>>), String> {
    let program = plugin.command.first().ok_or("no command")?;
    let path = find(program).ok_or_else(|| format!("{program} was not found"))?;
    let (hashed, env) = {
        let (path, granted) = (path.clone(), plugin.secrets.clone());
        tokio::task::spawn_blocking(move || {
            let hash = assist_core::models::sha256(&path).map_err(|e| e.to_string())?;
            Ok::<_, String>((hash, secret_env(&granted, secrets.as_deref())?))
        })
        .await
        .map_err(|e| e.to_string())??
    };
    if !hashed.eq_ignore_ascii_case(plugin.sha256.trim()) {
        return Err(format!(
            "{} changed: its sha256 is {hashed}; check it and update [plugins.{name}] sha256",
            path.display()
        ));
    }
    let mut command = tokio::process::Command::new(&path);
    command
        .args(&plugin.command[1..])
        .env_clear()
        .envs(
            KEPT_ENV
                .iter()
                .filter_map(|k| Some((k, std::env::var_os(k)?))),
        )
        .envs(env)
        .stderr(Stdio::null());
    let transport = TokioChildProcess::new(command).map_err(|e| e.to_string())?;
    let service = ().serve(transport).await.map_err(|e| e.to_string())?;
    let tools = service.list_all_tools().await.map_err(|e| e.to_string())?;
    let capabilities: &'static [Capability] =
        Box::leak(plugin.capabilities.clone().into_boxed_slice());
    let actions = tools
        .into_iter()
        .filter(|tool| {
            plugin.tools.is_empty() || plugin.tools.iter().any(|t| t == tool.name.as_ref())
        })
        .take(MAX_TOOLS)
        .filter_map(|tool| {
            let command = command_name(name, &tool.name)?;
            Some(Arc::new(Tool {
                manifest: Manifest {
                    // Built once per tool at start; the names live as long as the daemon.
                    name: Box::leak(command.into_boxed_str()),
                    capabilities,
                    owner_defined: false,
                    lane: Lane::Interactive,
                    pipe: PipeShape {
                        input: DataKind::Empty,
                        output: DataKind::Lines,
                        arg: Some("args"),
                        untrusted: true,
                    },
                },
                peer: service.peer().clone(),
                tool: tool.name.to_string(),
                about: about(
                    tool.description.as_deref().unwrap_or_default(),
                    &tool.input_schema,
                ),
                single: single_parameter(&tool.input_schema),
            }) as Arc<dyn Action>)
        })
        .collect();
    Ok((service, actions))
}

/// `<plugin>_<tool>` in a-z, 0-9 and `_`, or `None` for a name that has none of them.
fn command_name(plugin: &str, tool: &str) -> Option<String> {
    let tool: String = tool
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let tool = tool.trim_matches('_');
    (!tool.is_empty()).then(|| format!("{plugin}_{tool}"))
}

/// `program` as a file: a path as given, else the first match on `PATH` (with the
/// Windows program extensions).
fn find(program: &str) -> Option<PathBuf> {
    let given = Path::new(program);
    if given.components().count() > 1 {
        return given.is_file().then(|| given.to_owned());
    }
    let exts: &[&str] = if cfg!(windows) {
        &["", ".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .flat_map(|dir| {
            exts.iter()
                .map(move |ext| dir.join(format!("{program}{ext}")))
        })
        .find(|path| path.is_file())
}

/// The granted secrets as environment variables; a missing one stops the plugin.
fn secret_env(
    granted: &BTreeMap<String, String>,
    secrets: Option<&Secrets>,
) -> Result<Vec<(String, String)>, String> {
    granted
        .iter()
        .map(|(var, secret)| {
            let value = secrets
                .and_then(|s| s.get(secret).ok().flatten())
                .ok_or_else(|| format!("set the secret {secret}: assist secret set {secret}"))?;
            Ok((var.clone(), value))
        })
        .collect()
}

/// The tool's description and parameters, for the AI menu.
fn about(description: &str, schema: &JsonObject) -> String {
    let params: Vec<String> = schema
        .get("properties")
        .and_then(Value::as_object)
        .map(|props| {
            props
                .iter()
                .map(|(name, spec)| {
                    let kind = spec.get("type").and_then(Value::as_str).unwrap_or("any");
                    format!("{name}: {kind}")
                })
                .collect()
        })
        .unwrap_or_default();
    let text = format!(
        "{} Argument: JSON object with {}.",
        description.trim(),
        params.join(", ")
    );
    text.chars().take(MAX_ABOUT).collect()
}

/// The tool's only parameter, if it has exactly one, so plain text can fill it.
fn single_parameter(schema: &JsonObject) -> Option<String> {
    let props = schema.get("properties")?.as_object()?;
    match props.keys().collect::<Vec<_>>().as_slice() {
        [only] => Some((*only).clone()),
        _ => None,
    }
}

/// One plugin tool as a command.
struct Tool {
    manifest: Manifest,
    peer: Peer<RoleClient>,
    tool: String,
    about: String,
    single: Option<String>,
}

impl Tool {
    /// The arguments from the command's text: a JSON object, or plain text for a tool with
    /// one parameter, or none.
    fn arguments(&self, text: &str) -> Result<Option<JsonObject>, String> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        if text.starts_with('{') {
            return match serde_json::from_str::<Value>(text) {
                Ok(Value::Object(object)) => Ok(Some(object)),
                _ => Err("the arguments are not a JSON object".to_owned()),
            };
        }
        match &self.single {
            Some(param) => Ok(Some(JsonObject::from_iter([(
                param.clone(),
                Value::String(text.to_owned()),
            )]))),
            None => Err(format!("give the arguments as JSON: {}", self.about)),
        }
    }
}

impl Action for Tool {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn about(&self) -> Option<String> {
        Some(self.about.clone())
    }

    fn run(&self, ctx: JobCtx, _input: Input, out: Output) -> BoxFuture<Result<(), ActionError>> {
        let text = ctx.plan.slots.get("args").cloned().unwrap_or_default();
        let arguments = self.arguments(&text);
        let (peer, tool) = (self.peer.clone(), self.tool.clone());
        Box::pin(async move {
            let mut params = CallToolRequestParams::new(tool);
            params.arguments = arguments.map_err(ActionError::new)?;
            let result = peer
                .call_tool(params)
                .await
                .map_err(|e| ActionError::new(format!("the plugin failed: {e}")))?;
            let lines: Vec<String> = result
                .content
                .iter()
                .filter_map(|block| block.as_text().map(|t| t.text.clone()))
                .flat_map(|text| text.lines().map(str::to_owned).collect::<Vec<_>>())
                .take(MAX_LINES)
                .collect();
            if result.is_error == Some(true) {
                return Err(ActionError::new(
                    lines
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "the tool failed".to_owned()),
                ));
            }
            for line in lines {
                if out.send(Chunk::Line(line)).await.is_err() {
                    break;
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_names_and_arguments() {
        assert_eq!(
            command_name("github", "search-issues").as_deref(),
            Some("github_search_issues")
        );
        assert_eq!(command_name("x", "--"), None);
        let schema: JsonObject =
            serde_json::from_str(r#"{"type":"object","properties":{"query":{"type":"string"}}}"#)
                .unwrap();
        assert_eq!(single_parameter(&schema).as_deref(), Some("query"));
        assert!(about("Find issues.", &schema).contains("query: string"));
        let two: JsonObject = serde_json::from_str(r#"{"properties":{"a":{},"b":{}}}"#).unwrap();
        assert_eq!(single_parameter(&two), None);
    }

    #[test]
    fn missing_programs_and_secrets_are_reported() {
        assert!(find("assist-no-such-program-here").is_none());
        let granted = BTreeMap::from([("TOKEN".to_owned(), "gh".to_owned())]);
        assert!(secret_env(&granted, None)
            .unwrap_err()
            .contains("assist secret set gh"));
        assert!(secret_env(&BTreeMap::new(), None).unwrap().is_empty());
    }
}
