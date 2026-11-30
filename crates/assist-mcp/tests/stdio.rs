//! A real MCP server over stdio: a few lines of Python speaking JSON-RPC. Skipped where
//! Python is not installed.

// Test-only file: helpers fail the test on any error.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use assist_core::config::Config;

/// Answers initialize, tools/list (one tool, `echo`) and tools/call.
const SERVER: &str = r#"
import json, sys
for line in sys.stdin:
    msg = json.loads(line)
    if "id" not in msg:
        continue
    method, rid = msg["method"], msg["id"]
    if method == "initialize":
        result = {"protocolVersion": msg["params"]["protocolVersion"], "capabilities": {"tools": {}},
                  "serverInfo": {"name": "echo", "version": "1"}}
    elif method == "tools/list":
        result = {"tools": [{"name": "echo", "description": "Says it back.",
                   "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}}}]}
    elif method == "tools/call":
        text = msg["params"].get("arguments", {}).get("text", "")
        result = {"content": [{"type": "text", "text": "you said " + text}], "isError": False}
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": rid, "result": result}), flush=True)
"#;

fn python() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &["python.exe"]
    } else {
        &["python3"]
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|path| path.is_file() && !path.to_string_lossy().contains("WindowsApps"))
}

#[tokio::test]
async fn a_pinned_plugin_offers_its_tools_and_a_changed_one_is_refused() {
    let Some(python) = python() else {
        eprintln!("no python: skipped");
        return;
    };
    let dir = std::env::temp_dir().join(format!("assist-mcp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("server.py");
    std::fs::write(&script, SERVER).unwrap();
    let hash = assist_core::models::sha256(&python).unwrap();
    let toml = |sha: &str| {
        format!(
            "[plugins.echo]\ncommand = [{:?}, \"-u\", {:?}]\nsha256 = \"{sha}\"\ncapabilities = [\"read\"]\n",
            python.display().to_string(),
            script.display().to_string()
        )
    };

    let config = Config::from_toml(&toml(&hash)).unwrap();
    let (tools, plugins) = assist_mcp::start(&config, None).await;
    assert_eq!(tools.len(), 1, "the echo tool");
    let tool = &tools[0];
    assert_eq!(tool.manifest().name, "echo_echo");
    assert_eq!(
        tool.manifest().capabilities,
        [assist_core::policy::Capability::Read]
    );
    assert!(tool.about().unwrap().contains("text: string"));

    // Plain text fills the tool's one parameter; the answer comes back as lines.
    let ctx = assist_core::action::JobCtx {
        job: 1,
        plan: assist_core::dialog::Plan {
            command: "echo_echo".to_owned(),
            slots: [("args".to_owned(), "hello".to_owned())]
                .into_iter()
                .collect(),
            typed: true,
        },
        principal: assist_core::policy::Principal::local("test"),
        config: std::sync::Arc::new(config.clone()),
        cwd: dir.clone(),
        cancel: tokio_util::sync::CancellationToken::new(),
        data_dir: None,
    };
    let (_none, input) = tokio::sync::mpsc::channel(1);
    let (out, mut output) = tokio::sync::mpsc::channel(16);
    tool.run(ctx, input, out).await.unwrap();
    let line = output.try_recv().unwrap();
    assert!(
        matches!(line, assist_core::action::Chunk::Line(ref text) if text == "you said hello"),
        "{line:?}"
    );
    drop(plugins);

    let changed = Config::from_toml(&toml(&"0".repeat(64))).unwrap();
    let (tools, _plugins) = assist_mcp::start(&changed, None).await;
    assert!(
        tools.is_empty(),
        "a program whose sha256 differs never starts"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
