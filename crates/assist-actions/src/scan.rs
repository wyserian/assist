//! Network tools for networks you own or may test (PLAN.md section 9, Phase 8): `portscan`
//! (nmap), `fuzz` (ffuf) and `vulnscan` (nuclei), run as external programs. Every target
//! must be inside `[net] scan_scope`: an address or network inside a listed network, or a
//! host name listed as it is. They have the `net.scan` capability, so they always ask, and
//! voice, remote, untrusted and autopilot requests are refused. Results are parsed into
//! short lines and are untrusted.

use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;

use assist_core::action::{
    Action, ActionError, BoxFuture, Chunk, DataKind, Input, JobCtx, Lane, Manifest, Output,
    PipeShape,
};
use assist_core::policy::Capability;
use serde_json::Value;
use tokio::process::Command;
use tokio::sync::mpsc;

use crate::process;

/// Most lines read from a tool.
const MAX_LINES: usize = 20_000;
/// Most results given.
const MAX_RESULTS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Nmap,
    Ffuf,
    Nuclei,
}

const fn manifest(name: &'static str) -> Manifest {
    Manifest {
        name,
        capabilities: &[Capability::NetScan],
        owner_defined: false,
        lane: Lane::Background,
        pipe: PipeShape {
            input: DataKind::Empty,
            output: DataKind::Lines,
            arg: Some("target"),
            untrusted: true,
        },
    }
}

static PORTSCAN: Manifest = manifest("portscan");
static FUZZ: Manifest = manifest("fuzz");
static VULNSCAN: Manifest = manifest("vulnscan");

/// portscan, fuzz, vulnscan.
pub fn all() -> Vec<Arc<dyn Action>> {
    [Tool::Nmap, Tool::Ffuf, Tool::Nuclei]
        .into_iter()
        .map(|tool| Arc::new(Scan(tool)) as Arc<dyn Action>)
        .collect()
}

struct Scan(Tool);

impl Tool {
    fn program(self) -> &'static str {
        match self {
            Tool::Nmap => "nmap",
            Tool::Ffuf => "ffuf",
            Tool::Nuclei => "nuclei",
        }
    }
}

impl Action for Scan {
    fn manifest(&self) -> &Manifest {
        match self.0 {
            Tool::Nmap => &PORTSCAN,
            Tool::Ffuf => &FUZZ,
            Tool::Nuclei => &VULNSCAN,
        }
    }

    fn about(&self) -> Option<String> {
        Some(
            match self.0 {
                Tool::Nmap => "Scans the common ports of a host or network in your scan scope. Argument: an address, network (CIDR) or host name.",
                Tool::Ffuf => "Tries the word list's paths on a web address in your scan scope. Argument: a URL with FUZZ where the words go.",
                Tool::Nuclei => "Checks a web address in your scan scope for known weaknesses. Argument: a URL.",
            }
            .to_owned(),
        )
    }

    fn run(&self, ctx: JobCtx, _input: Input, out: Output) -> BoxFuture<Result<(), ActionError>> {
        let tool = self.0;
        Box::pin(async move {
            let target = ctx.plan.slots.get("target").cloned().unwrap_or_default();
            let target = target.trim().to_owned();
            let scope = &ctx.config.net.scan_scope;
            let host = match tool {
                Tool::Nmap => target.clone(),
                Tool::Ffuf | Tool::Nuclei => url_host(&target).map_err(ActionError::new)?,
            };
            in_scope(&host, scope).map_err(ActionError::new)?;
            let mut command = Command::new(tool.program());
            match tool {
                Tool::Nmap => {
                    command
                        .args(["-sV", "-T4", "--top-ports", "100", "-oX", "-", "--"])
                        .arg(&target);
                }
                Tool::Ffuf => {
                    let wordlist = &ctx.config.net.wordlist;
                    if wordlist.trim().is_empty() || !Path::new(wordlist).is_file() {
                        return Err(ActionError::new("set [net] wordlist to a word list file"));
                    }
                    if !target.contains("FUZZ") {
                        return Err(ActionError::new(
                            "put FUZZ in the address where the words go",
                        ));
                    }
                    command
                        .args(["-s", "-json", "-u"])
                        .arg(&target)
                        .arg("-w")
                        .arg(wordlist);
                }
                Tool::Nuclei => {
                    command.args(["-silent", "-jsonl", "-u"]).arg(&target);
                }
            }
            let _ = out
                .send(Chunk::Info(format!(
                    "Running {} on {target}.",
                    tool.program()
                )))
                .await;
            let lines = run_tool(tool, command, &ctx.cwd, &out).await?;
            let results = match tool {
                Tool::Nmap => nmap_results(&lines.join("\n")),
                Tool::Ffuf => lines.iter().filter_map(|l| ffuf_result(l)).collect(),
                Tool::Nuclei => lines.iter().filter_map(|l| nuclei_result(l)).collect(),
            };
            if results.is_empty() {
                let _ = out.send(Chunk::Line("Nothing found.".to_owned())).await;
            }
            for line in results.into_iter().take(MAX_RESULTS) {
                if out.send(Chunk::Line(line)).await.is_err() {
                    break;
                }
            }
            Ok(())
        })
    }
}

/// Runs the tool and collects its output lines; its errors and process go to `out`.
async fn run_tool(
    tool: Tool,
    command: Command,
    cwd: &Path,
    out: &Output,
) -> Result<Vec<String>, ActionError> {
    if !process::on_path(&format!(
        "{}{}",
        tool.program(),
        std::env::consts::EXE_SUFFIX
    )) {
        return Err(ActionError::new(format!(
            "{} is not installed",
            tool.program()
        )));
    }
    let (tx, mut rx) = mpsc::channel(256);
    let collect = async {
        let mut lines = Vec::new();
        while let Some(chunk) = rx.recv().await {
            match chunk {
                Chunk::Line(line) if lines.len() < MAX_LINES => lines.push(line),
                Chunk::Line(_) => {}
                other => {
                    let _ = out.send(other).await;
                }
            }
        }
        lines
    };
    let run = async {
        let result = process::run(command, cwd, &tx).await;
        drop(tx);
        result
    };
    let (result, lines) = tokio::join!(run, collect);
    result.map(|()| lines)
}

/// The host of a web address.
fn url_host(target: &str) -> Result<String, String> {
    let rest = target
        .strip_prefix("https://")
        .or_else(|| target.strip_prefix("http://"))
        .ok_or_else(|| "give a full http or https address".to_owned())?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    let host = if let Some(v6) = host.strip_prefix('[') {
        v6.split(']').next().unwrap_or_default()
    } else {
        host.split(':').next().unwrap_or_default()
    };
    if host.is_empty() {
        return Err("the address has no host".to_owned());
    }
    Ok(host.to_owned())
}

/// Whether `target` (an address, a network `a.b.c.d/n`, or a host name) is inside `scope`.
fn in_scope(target: &str, scope: &[String]) -> Result<(), String> {
    if scope.is_empty() {
        return Err("set [net] scan_scope to the networks and hosts you may scan".to_owned());
    }
    let inside = match parse_net(target) {
        Some((ip, bits)) => scope
            .iter()
            .filter_map(|s| parse_net(s))
            .any(|(net, net_bits)| bits >= net_bits && same_prefix(ip, net, net_bits)),
        None => {
            let name = target.trim_end_matches('.').to_ascii_lowercase();
            !name.is_empty() && scope.iter().any(|s| s.trim().eq_ignore_ascii_case(&name))
        }
    };
    if inside {
        Ok(())
    } else {
        Err(format!("{target} is not in [net] scan_scope"))
    }
}

/// `a.b.c.d`, `a.b.c.d/n` or an IPv6 address or network, as address and prefix length.
fn parse_net(text: &str) -> Option<(IpAddr, u8)> {
    let text = text.trim();
    let (addr, bits) = match text.split_once('/') {
        Some((addr, bits)) => (addr, Some(bits.parse::<u8>().ok()?)),
        None => (text, None),
    };
    let ip: IpAddr = addr.parse().ok()?;
    let max = if ip.is_ipv4() { 32 } else { 128 };
    let bits = bits.unwrap_or(max);
    (bits <= max).then_some((ip, bits))
}

/// Whether `a` and `b` share their first `bits` bits.
fn same_prefix(a: IpAddr, b: IpAddr, bits: u8) -> bool {
    match (a, b) {
        (IpAddr::V4(a), IpAddr::V4(b)) => {
            let mask = u32::MAX.checked_shl(32 - u32::from(bits)).unwrap_or(0);
            u32::from(a) & mask == u32::from(b) & mask
        }
        (IpAddr::V6(a), IpAddr::V6(b)) => {
            let mask = u128::MAX.checked_shl(128 - u32::from(bits)).unwrap_or(0);
            u128::from(a) & mask == u128::from(b) & mask
        }
        _ => false,
    }
}

/// `host port/proto service version` for each open port in nmap's XML.
fn nmap_results(xml: &str) -> Vec<String> {
    let mut results = Vec::new();
    for host in xml.split("<host").skip(1) {
        let address = attr(host, "<address ", "addr").unwrap_or_default();
        for port in host.split("<port ").skip(1) {
            let state = attr(port, "<state ", "state").unwrap_or_default();
            if state != "open" {
                continue;
            }
            let number = attr_in(port, "portid").unwrap_or_default();
            let protocol = attr_in(port, "protocol").unwrap_or_default();
            let service = attr(port, "<service ", "name").unwrap_or_default();
            let product = [
                attr(port, "<service ", "product"),
                attr(port, "<service ", "version"),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
            let line = format!("{address} {number}/{protocol} {service} {product}");
            results.push(line.trim_end().to_owned());
        }
    }
    results
}

/// The value of `name="..."` in the first element starting with `element` in `text`.
fn attr(text: &str, element: &str, name: &str) -> Option<String> {
    let start = text.find(element)?;
    let end = text[start..].find('>').map_or(text.len(), |e| start + e);
    attr_in(&text[start..end], name)
}

/// The value of `name="..."` in `text`, XML entities for quotes and ampersands decoded.
fn attr_in(text: &str, name: &str) -> Option<String> {
    let key = format!("{name}=\"");
    let start = text.find(&key)? + key.len();
    let value = &text[start..start + text[start..].find('"')?];
    Some(
        value
            .replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"),
    )
}

/// `status url (size bytes)` for one ffuf JSON result line.
fn ffuf_result(line: &str) -> Option<String> {
    let value: Value = serde_json::from_str(line).ok()?;
    let url = value.get("url")?.as_str()?;
    let status = value.get("status")?.as_u64()?;
    let length = value.get("length").and_then(Value::as_u64).unwrap_or(0);
    Some(format!("{status} {url} ({length} bytes)"))
}

/// `severity: name at where` for one nuclei JSON line.
fn nuclei_result(line: &str) -> Option<String> {
    let value: Value = serde_json::from_str(line).ok()?;
    let info = value.get("info")?;
    let name = info.get("name")?.as_str()?;
    let severity = info
        .get("severity")
        .and_then(Value::as_str)
        .unwrap_or("info");
    let at = value
        .get("matched-at")
        .or_else(|| value.get("host"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    Some(format!("{severity}: {name} at {at}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scope(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn only_targets_inside_the_scope_pass() {
        let scope = scope(&["192.168.1.0/24", "10.0.0.5", "test.lan", "fd00::/8"]);
        for inside in [
            "192.168.1.20",
            "192.168.1.0/25",
            "10.0.0.5",
            "TEST.lan.",
            "fd12::1",
        ] {
            assert!(in_scope(inside, &scope).is_ok(), "{inside}");
        }
        for outside in [
            "192.168.2.1",
            "192.168.0.0/16",
            "10.0.0.6",
            "other.lan",
            "8.8.8.8",
            "",
            "2001:db8::1",
        ] {
            assert!(in_scope(outside, &scope).is_err(), "{outside}");
        }
        assert!(in_scope("192.168.1.1", &[])
            .unwrap_err()
            .contains("scan_scope"));
        assert_eq!(
            url_host("https://user@test.lan:8443/FUZZ?x").unwrap(),
            "test.lan"
        );
        assert_eq!(url_host("http://[fd00::1]:80/").unwrap(), "fd00::1");
        assert!(url_host("test.lan/x").is_err());
    }

    #[test]
    fn tool_output_becomes_short_lines() {
        let xml = r#"<?xml version="1.0"?><nmaprun><host><status state="up"/>
            <address addr="192.168.1.20" addrtype="ipv4"/><ports>
            <port protocol="tcp" portid="22"><state state="open"/><service name="ssh" product="OpenSSH" version="9.6"/></port>
            <port protocol="tcp" portid="23"><state state="closed"/><service name="telnet"/></port>
            <port protocol="tcp" portid="80"><state state="open"/><service name="http"/></port>
            </ports></host></nmaprun>"#;
        assert_eq!(
            nmap_results(xml),
            [
                "192.168.1.20 22/tcp ssh OpenSSH 9.6",
                "192.168.1.20 80/tcp http"
            ]
        );
        let ffuf =
            r#"{"input":{"FUZZ":"admin"},"status":301,"length":169,"url":"http://test.lan/admin"}"#;
        assert_eq!(
            ffuf_result(ffuf).unwrap(),
            "301 http://test.lan/admin (169 bytes)"
        );
        let nuclei = r#"{"template-id":"x","info":{"name":"Git config exposed","severity":"medium"},"matched-at":"http://test.lan/.git/config"}"#;
        assert_eq!(
            nuclei_result(nuclei).unwrap(),
            "medium: Git config exposed at http://test.lan/.git/config"
        );
        assert_eq!(nuclei_result("not json"), None);
    }
}
