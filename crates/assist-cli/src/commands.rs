//! One-shot commands that talk to the running daemon.

use std::collections::{BTreeMap, HashSet};
use std::io::{self, BufRead, IsTerminal, Write};
use std::process::ExitCode;

use anyhow::{bail, Result};
use assist_proto::rpc::{
    self, AutopilotSet, Explain, Explanation, GoalStatus, JobRef, MemoryForget, MemoryRecord,
    NodeEntry, NodeRef, Otp, SecretEntry, SecretName, SecretSet, TelegramCode, TelegramLogin,
    TelegramPassword, TelegramStep,
};
use assist_proto::{JobState, JobSummary, JobUpdate, Stream};

use crate::client::Client;
use crate::display::{ended_line, job_row, output_line, printable};
use crate::setup::Paths;

/// Says `text`, answers any questions on the terminal, and follows the started jobs to
/// the end. Fails if a job did not finish successfully.
pub async fn run(paths: &Paths, text: &str) -> Result<ExitCode> {
    let mut client = Client::connect(paths.data(), false).await?;
    let mut reply = client.say(text).await?;
    let mut running = HashSet::new();
    loop {
        for line in &reply.say {
            println!("{}", printable(line));
        }
        for job in &reply.jobs {
            println!("[#{}] {}", job.id, printable(&job.title));
            running.insert(job.id);
        }
        if !reply.waiting {
            break;
        }
        if !io::stdin().is_terminal() {
            bail!("the assistant asked a question; run this in a terminal to answer it");
        }
        // shortcut: an answer given in the dashboard is seen here only after the next line
        // typed in the terminal; race stdin with pushed replies if that becomes common.
        let answer = read_line("> ").await?;
        reply = client
            .say(if answer.is_empty() { "cancel" } else { &answer })
            .await?;
    }

    let mut failed = false;
    while !running.is_empty() {
        match client.update().await? {
            JobUpdate::Output { id, stream, text } if running.contains(&id) => {
                println!("{}", output_line(id, stream == Stream::Err, &text));
            }
            JobUpdate::State { id, state, error } if running.contains(&id) => {
                if let Some(line) = ended_line(id, state, error.as_deref()) {
                    println!("{line}");
                    running.remove(&id);
                    failed |= state != JobState::Done;
                }
            }
            _ => {}
        }
    }
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// Lists active and recent jobs.
pub async fn jobs(paths: &Paths) -> Result<()> {
    let mut client = Client::connect(paths.data(), false).await?;
    let jobs: Vec<JobSummary> = client.call(rpc::JOBS_LIST, ()).await?;
    if jobs.is_empty() {
        println!("No jobs yet.");
    }
    for job in &jobs {
        println!("{}", job_row(job));
    }
    Ok(())
}

/// Prints the current facts, for writing `if` conditions.
pub async fn facts(paths: &Paths) -> Result<()> {
    let mut client = Client::connect(paths.data(), false).await?;
    let facts: BTreeMap<String, String> = client.call(rpc::FACTS_LIST, ()).await?;
    if facts.is_empty() {
        println!("No facts yet (they are read every 30 seconds).");
    }
    for (name, value) in &facts {
        println!("{} = {}", printable(name), printable(value));
    }
    Ok(())
}

/// Lists autopilot goals, or turns autopilot or one goal on or off.
pub async fn autopilot(paths: &Paths, action: Option<&str>, goal: Option<String>) -> Result<()> {
    let mut client = Client::connect(paths.data(), false).await?;
    let set = match (action.unwrap_or("list"), goal) {
        ("list", _) => None,
        ("on", None) => Some(AutopilotSet {
            goal: None,
            on: true,
        }),
        ("off", None) => Some(AutopilotSet {
            goal: None,
            on: false,
        }),
        ("resume", Some(goal)) => Some(AutopilotSet {
            goal: Some(goal),
            on: true,
        }),
        ("pause", Some(goal)) => Some(AutopilotSet {
            goal: Some(goal),
            on: false,
        }),
        _ => bail!("use: assist autopilot [list | on | off | pause <goal> | resume <goal>]"),
    };
    if let Some(set) = set {
        let _: bool = client.call(rpc::AUTOPILOT_SET, set).await?;
    }
    let goals: Vec<GoalStatus> = client.call(rpc::AUTOPILOT_LIST, ()).await?;
    if goals.is_empty() {
        println!("No goals in [[autopilot.goals]].");
    }
    for goal in &goals {
        println!(
            "{:<20} {:<9} {:>3}/{:<3} jobs today  until {}  {}",
            printable(&goal.name),
            goal.state,
            goal.used_today,
            goal.jobs_per_day,
            goal.expires,
            printable(&goal.objective)
        );
    }
    Ok(())
}

/// Lists memory records, or forgets one (`forget <id>`) or all (`forget all`).
/// `assist telegram [login|logout|status]`: the owner's Telegram account in the daemon. The
/// owner types every step; nothing typed here is kept by this program.
pub async fn telegram(paths: &Paths, action: Option<&str>) -> Result<()> {
    let mut client = Client::connect(paths.data(), false).await?;
    match action.unwrap_or("status") {
        "status" => {
            let name: Option<String> = client.call(rpc::TELEGRAM_STATUS, ()).await?;
            match name {
                Some(name) => println!("Telegram: logged in as {}.", printable(&name)),
                None => println!("Telegram: not logged in. Log in with: assist telegram login"),
            }
        }
        "login" => {
            println!("Get an API id and hash at https://my.telegram.org (API development tools).");
            let api_id = read_line("API id: ").await?;
            let Ok(api_id) = api_id.trim().parse::<i32>() else {
                bail!("the API id is a number");
            };
            let api_hash = read_line("API hash: ").await?;
            let phone = read_line("Phone number with country code (+91...): ").await?;
            let login = TelegramLogin {
                api_id,
                api_hash,
                phone,
            };
            let _: bool = client.call(rpc::TELEGRAM_LOGIN, login).await?;
            let mut step: TelegramStep = loop {
                let code = read_line("The code Telegram sent you: ").await?;
                match client.call(rpc::TELEGRAM_CODE, TelegramCode { code }).await {
                    Ok(step) => break step,
                    Err(err) if err.to_string().contains("wrong") => println!("{err}"),
                    Err(err) => return Err(err),
                }
            };
            while step.password {
                if let Some(hint) = &step.hint {
                    println!("Password hint: {}", printable(hint));
                }
                let password = read_line("Your Telegram password (shown while typing): ").await?;
                match client
                    .call(rpc::TELEGRAM_PASSWORD, TelegramPassword { password })
                    .await
                {
                    Ok(next) => step = next,
                    Err(err) if err.to_string().contains("wrong") => println!("{err}"),
                    Err(err) => return Err(err),
                }
            }
            let name = step.name.unwrap_or_default();
            println!(
                "Logged in as {}. The daemon connects within half a minute.",
                printable(&name)
            );
        }
        "logout" => {
            let _: bool = client.call(rpc::TELEGRAM_LOGOUT, ()).await?;
            println!("Logged out of Telegram; the saved login is deleted.");
        }
        _ => bail!("use: assist telegram [login|logout|status]"),
    }
    Ok(())
}

/// Lists the paired devices, or removes one by name or key (`remove <device>`).
pub async fn nodes(paths: &Paths, action: Option<&str>, target: Option<&str>) -> Result<()> {
    let mut client = Client::connect(paths.data(), false).await?;
    let nodes: Vec<NodeEntry> = client.call(rpc::NODES_LIST, ()).await?;
    match (action, target) {
        (None, _) => {
            if nodes.is_empty() {
                println!("No paired devices. Pair a phone with: assist pair");
            }
            for node in &nodes {
                println!("{}", node_line(node));
            }
        }
        (Some("remove"), Some(target)) => {
            let target = target.trim();
            let found: Vec<&NodeEntry> = nodes
                .iter()
                .filter(|n| n.id == target || n.name.eq_ignore_ascii_case(target))
                .collect();
            let node = match found.as_slice() {
                [node] => *node,
                [] => bail!("no paired device is called {}", printable(target)),
                _ => bail!(
                    "several devices are called {}; give its key",
                    printable(target)
                ),
            };
            let name = printable(&node.name);
            let answer = read_line(&format!(
                "Unpair {name}? It must pair again to connect. [y/N] "
            ))
            .await?;
            if !answer.trim().eq_ignore_ascii_case("y") {
                println!("Kept.");
                return Ok(());
            }
            let removed: bool = client
                .call(
                    rpc::NODES_REMOVE,
                    NodeRef {
                        id: node.id.clone(),
                    },
                )
                .await?;
            println!(
                "{}",
                if removed {
                    format!("Unpaired {name}.")
                } else {
                    format!("{name} was not paired.")
                }
            );
        }
        _ => bail!("use: assist nodes [remove <device>]"),
    }
    Ok(())
}

/// One paired device for `assist nodes`.
fn node_line(node: &NodeEntry) -> String {
    let state = if node.connected { "connected" } else { "away" };
    let mut line = format!("{:<20} {state}", printable(&node.name));
    if node.push {
        line.push_str(", can be woken");
    }
    if node.queued > 0 {
        line.push_str(&format!(", {} waiting", node.queued));
    }
    if node.running > 0 {
        line.push_str(&format!(", {} running", node.running));
    }
    line.push_str(&format!(
        "\n    does: {}",
        printable(&node.capabilities.join(", "))
    ));
    line.push_str(&format!("\n    key:  {}", node.id));
    line
}

pub async fn memory(paths: &Paths, action: Option<&str>, target: Option<&str>) -> Result<()> {
    let mut client = Client::connect(paths.data(), false).await?;
    let records: Vec<MemoryRecord> = client.call(rpc::MEMORY_LIST, ()).await?;
    match (action, target) {
        (None, _) => {
            if records.is_empty() {
                println!("Nothing remembered yet.");
            }
            for record in &records {
                println!(
                    "#{:<4} {}  ({})",
                    record.id,
                    printable(&record.sentence()),
                    record.source
                );
            }
        }
        (Some("forget"), Some(target)) => {
            let ids: Vec<u64> = if target == "all" {
                records.iter().map(|r| r.id).collect()
            } else {
                let Ok(id) = target.trim_start_matches('#').parse() else {
                    bail!("give a record id or all");
                };
                vec![id]
            };
            if target == "all" && !ids.is_empty() {
                let answer =
                    read_line(&format!("Forget all {} records? [y/N] ", ids.len())).await?;
                if !answer.trim().eq_ignore_ascii_case("y") {
                    println!("Kept.");
                    return Ok(());
                }
            }
            let gone: usize = client
                .call(rpc::MEMORY_FORGET, MemoryForget { ids })
                .await?;
            println!("Forgot {gone}.");
        }
        _ => bail!("use: assist memory [forget <id>|all]"),
    }
    Ok(())
}

/// Pauses (`pause`) or resumes a job's pipe.
pub async fn hold(paths: &Paths, target: &str, pause: bool) -> Result<()> {
    let Ok(id) = target.trim_start_matches('#').parse::<u64>() else {
        bail!("give a job id");
    };
    let mut client = Client::connect(paths.data(), false).await?;
    let method = if pause {
        rpc::JOBS_PAUSE
    } else {
        rpc::JOBS_RESUME
    };
    let _: bool = client.call(method, JobRef { id }).await?;
    println!("{} #{id}.", if pause { "Paused" } else { "Resumed" });
    Ok(())
}

/// Stops one job (`<id>`) or every job (`all`).
pub async fn stop(paths: &Paths, target: &str) -> Result<()> {
    let mut client = Client::connect(paths.data(), false).await?;
    if target == "all" {
        let stopped: usize = client.call(rpc::JOBS_STOP_ALL, ()).await?;
        println!("Stopping {stopped} job(s).");
        return Ok(());
    }
    let Ok(id) = target.trim_start_matches('#').parse::<u64>() else {
        bail!("give a job id or all");
    };
    let stopping: bool = client.call(rpc::JOBS_STOP, JobRef { id }).await?;
    if stopping {
        println!("Stopping #{id}.");
    } else {
        println!("No running job #{id}.");
    }
    Ok(())
}

/// Prints a job's last output.
pub async fn log(paths: &Paths, id: u64) -> Result<()> {
    let mut client = Client::connect(paths.data(), false).await?;
    let lines: Vec<String> = client.call(rpc::JOBS_TAIL, JobRef { id }).await?;
    for line in &lines {
        println!("{}", printable(line));
    }
    Ok(())
}

/// Shows what `text` would do, without doing it.
/// Asks the daemon for a pairing code and shows it as a QR code and as text.
pub async fn pair(paths: &Paths) -> Result<()> {
    let mut client = Client::connect(paths.data(), false).await?;
    let code: String = client.call(rpc::PAIR_START, ()).await?;
    let qr = qrcode::QrCode::new(code.as_bytes())?;
    // Light modules drawn as blocks, so the code reads right on a dark terminal.
    let picture = qr
        .render::<qrcode::render::unicode::Dense1x2>()
        .dark_color(qrcode::render::unicode::Dense1x2::Light)
        .light_color(qrcode::render::unicode::Dense1x2::Dark)
        .quiet_zone(true)
        .build();
    println!("{picture}");
    println!("In the Assist app: Link to computer, then scan this code or paste:");
    println!("{code}");
    println!("It works once, for 5 minutes.");
    Ok(())
}

pub async fn explain(paths: &Paths, text: &str) -> Result<()> {
    let mut client = Client::connect(paths.data(), false).await?;
    let explanation: Option<Explanation> = client
        .call(
            rpc::COMMANDS_EXPLAIN,
            Explain {
                text: text.to_owned(),
            },
        )
        .await?;
    let Some(explanation) = explanation else {
        println!("No command matches that.");
        return Ok(());
    };
    println!("command:  {}", explanation.command);
    for (slot, value) in &explanation.slots {
        println!("  {slot} = {}", printable(value));
    }
    for (slot, options) in &explanation.ambiguous {
        println!("  {slot} could be: {}", printable(&options.join(", ")));
    }
    println!("action:   {}", printable(&explanation.readback));
    println!("decision: {}", explanation.decision);
    Ok(())
}

/// Opens the dashboard in the default browser, signed in with a one-time code; with `print`,
/// prints the link instead.
pub async fn ui(paths: &Paths, print: bool) -> Result<()> {
    let mut client = Client::connect(paths.data(), false).await?;
    let otp: Otp = client.call(rpc::AUTH_OTP, ()).await?;
    let url = format!("http://{}/#otp={}", client.addr(), otp.code);
    if print {
        println!("{url}");
        return Ok(());
    }
    let opened =
        tokio::task::spawn_blocking(move || open::that_detached(&url).map_err(|_| url)).await?;
    match opened {
        Ok(()) => println!("Opened the dashboard in your browser."),
        // The code works once, for a minute.
        Err(url) => println!("Open this link within a minute: {url}"),
    }
    Ok(())
}

/// Lists secret names; values are never shown.
pub async fn secret_list(paths: &Paths) -> Result<()> {
    let mut client = Client::connect(paths.data(), false).await?;
    let secrets: Vec<SecretEntry> = client.call(rpc::SECRETS_LIST, ()).await?;
    if secrets.is_empty() {
        println!("No secrets.");
    }
    for secret in &secrets {
        println!("{:<24} ...{}", secret.name, printable(&secret.last4));
    }
    Ok(())
}

/// Stores a secret read from stdin (one line).
pub async fn secret_set(paths: &Paths, name: &str) -> Result<()> {
    let prompt = if io::stdin().is_terminal() {
        "Value (shown while typing; pipe it in or use the dashboard to keep it hidden): "
    } else {
        ""
    };
    let value = read_line(prompt).await?;
    if value.is_empty() {
        bail!("no value given");
    }
    let mut client = Client::connect(paths.data(), false).await?;
    let secret = SecretSet {
        name: name.to_owned(),
        value,
    };
    let _: bool = client.call(rpc::SECRETS_SET, secret).await?;
    println!("Stored {name}.");
    Ok(())
}

/// Deletes a secret.
pub async fn secret_delete(paths: &Paths, name: &str) -> Result<()> {
    let mut client = Client::connect(paths.data(), false).await?;
    let name = SecretName {
        name: name.to_owned(),
    };
    let deleted: bool = client.call(rpc::SECRETS_DELETE, &name).await?;
    if deleted {
        println!("Deleted {}.", name.name);
    } else {
        println!("No secret {}.", name.name);
    }
    Ok(())
}

/// Reads one line from stdin without blocking the runtime; empty at end of input.
pub(crate) async fn read_line(prompt: &str) -> Result<String> {
    print!("{prompt}");
    io::stdout().flush()?;
    let line = tokio::task::spawn_blocking(|| {
        let mut line = String::new();
        io::stdin().lock().read_line(&mut line).map(|_| line)
    })
    .await??;
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}
