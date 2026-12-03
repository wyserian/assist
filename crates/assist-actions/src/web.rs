//! Reading web pages (PLAN.md Phase 8): `read_page <url>` gives a page's title and text,
//! `page_links <url>` its links. Pages are fetched with reqwest and parsed with scraper; no
//! scripts run. What a page says is untrusted data: shown, never run. Addresses on this
//! machine are refused, so a page or a proposal cannot reach the daemon or other local
//! services through it.

use std::sync::Arc;
use std::time::Duration;

use assist_core::action::{
    Action, ActionError, BoxFuture, Chunk, DataKind, Input, JobCtx, Lane, Manifest, Output,
    PipeShape,
};
use assist_core::policy::Capability;
use reqwest::Url;
use scraper::{Html, Selector};

/// Longest page read.
const MAX_PAGE: usize = 2 * 1024 * 1024;
/// How long a page may take.
const TIMEOUT: Duration = Duration::from_secs(20);
/// Most lines of text and links given.
const MAX_LINES: usize = 200;
/// Longest line given.
const MAX_LINE: usize = 400;
/// Redirects followed.
const MAX_REDIRECTS: usize = 5;

const fn manifest(name: &'static str) -> Manifest {
    Manifest {
        name,
        capabilities: &[Capability::Read],
        owner_defined: false,
        lane: Lane::Interactive,
        pipe: PipeShape {
            input: DataKind::Empty,
            output: DataKind::Lines,
            arg: Some("url"),
            untrusted: true,
        },
    }
}

static READ: Manifest = manifest("read_page");
static LINKS: Manifest = manifest("page_links");

/// Read a page, list its links.
pub fn all() -> Vec<Arc<dyn Action>> {
    vec![
        Arc::new(Page { links: false }),
        Arc::new(Page { links: true }),
    ]
}

struct Page {
    links: bool,
}

impl Action for Page {
    fn manifest(&self) -> &Manifest {
        if self.links {
            &LINKS
        } else {
            &READ
        }
    }

    fn about(&self) -> Option<String> {
        Some(if self.links {
            "Lists the links on a web page. Argument: the page's full URL.".to_owned()
        } else {
            "Reads a web page's title and text. Argument: the page's full URL.".to_owned()
        })
    }

    fn run(&self, ctx: JobCtx, _input: Input, out: Output) -> BoxFuture<Result<(), ActionError>> {
        let links = self.links;
        let url = ctx.plan.slots.get("url").cloned().unwrap_or_default();
        Box::pin(async move {
            let url = address(&url).map_err(ActionError::new)?;
            let (base, html) = fetch(url).await.map_err(ActionError::new)?;
            let lines = if links {
                page_links(&html, &base)
            } else {
                page_text(&html)
            };
            for line in lines {
                if out.send(Chunk::Line(line)).await.is_err() {
                    break;
                }
            }
            Ok(())
        })
    }
}

/// A web address to fetch: http or https, and not on this machine.
fn address(text: &str) -> Result<Url, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("give the page's address, e.g. read_page https://example.com".to_owned());
    }
    let with_scheme = if text.contains("://") {
        text.to_owned()
    } else {
        format!("https://{text}")
    };
    let url =
        Url::parse(&with_scheme).map_err(|e| format!("{text:?} is not a web address: {e}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("only http and https pages".to_owned());
    }
    if local(&url) {
        return Err("pages on this machine are not read".to_owned());
    }
    Ok(url)
}

/// Whether `url` names this machine.
fn local(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return true;
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    match host.parse::<std::net::IpAddr>() {
        Ok(ip) => ip.is_loopback() || ip.is_unspecified(),
        Err(_) => {
            let name = host.trim_end_matches('.').to_ascii_lowercase();
            name == "localhost" || name.ends_with(".localhost")
        }
    }
}

/// The page at `url` (following a few redirects, none to this machine): its final address
/// and HTML.
async fn fetch(url: Url) -> Result<(Url, String), String> {
    // reqwest uses the process-wide TLS provider; ring is the one iroh brings.
    // shortcut: ring has no post-quantum key exchange (rustls deprecates it for that);
    // move to aws-lc-rs once it cross-builds for Android without trouble.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let redirects = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_REDIRECTS {
            attempt.error("too many redirects")
        } else if local(attempt.url()) {
            attempt.error("a redirect to this machine")
        } else {
            attempt.follow()
        }
    });
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .redirect(redirects)
        .user_agent("assist")
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("the page did not load: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("the page answered {}", response.status()));
    }
    let kind = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("text/html")
        .to_ascii_lowercase();
    if !(kind.starts_with("text/") || kind.contains("html") || kind.contains("xml")) {
        return Err(format!("not a text page ({kind})"));
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_PAGE as u64)
    {
        return Err("the page is too large".to_owned());
    }
    let base = response.url().clone();
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    let bytes = &bytes[..bytes.len().min(MAX_PAGE)];
    Ok((base, String::from_utf8_lossy(bytes).into_owned()))
}

/// The title, then the text of headings, paragraphs and list items, one line each.
fn page_text(html: &str) -> Vec<String> {
    let (Ok(title), Ok(blocks)) = (
        Selector::parse("title"),
        Selector::parse("h1, h2, h3, h4, p, li, pre, blockquote, td"),
    ) else {
        return Vec::new();
    };
    let page = Html::parse_document(html);
    let title = page
        .select(&title)
        .next()
        .map(|t| clean(&t.text().collect::<String>()));
    let blocks = page
        .select(&blocks)
        .map(|block| clean(&block.text().collect::<Vec<_>>().join(" ")))
        .filter(|line| !line.is_empty());
    title
        .filter(|t| !t.is_empty())
        .into_iter()
        .chain(blocks)
        .take(MAX_LINES)
        .collect()
}

/// `text - address` for each link, made absolute against `base`, without repeats.
fn page_links(html: &str, base: &Url) -> Vec<String> {
    let Ok(anchors) = Selector::parse("a[href]") else {
        return Vec::new();
    };
    let page = Html::parse_document(html);
    let mut seen = std::collections::HashSet::new();
    page.select(&anchors)
        .filter_map(|link| {
            let href = base.join(link.value().attr("href")?).ok()?;
            if !matches!(href.scheme(), "http" | "https") || !seen.insert(href.to_string()) {
                return None;
            }
            let text = clean(&link.text().collect::<Vec<_>>().join(" "));
            Some(if text.is_empty() {
                href.to_string()
            } else {
                format!("{text} - {href}")
            })
        })
        .take(MAX_LINES)
        .collect()
}

/// Whitespace collapsed, cut to [`MAX_LINE`].
fn clean(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_LINE)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<html><head><title>  Rust  News </title><script>run()</script></head>
        <body><h1>Release</h1><p>Rust 2.0 is   out.</p><ul><li>Faster</li></ul>
        <a href="/blog">Blog</a><a href="https://x.org/a">X</a><a href="/blog">Again</a>
        <a href="javascript:alert(1)">bad</a></body></html>"#;

    #[test]
    fn text_and_links_come_from_the_page_only() {
        assert_eq!(
            page_text(PAGE),
            ["Rust News", "Release", "Rust 2.0 is out.", "Faster"]
        );
        let base = Url::parse("https://example.com/news/").unwrap();
        assert_eq!(
            page_links(PAGE, &base),
            ["Blog - https://example.com/blog", "X - https://x.org/a"]
        );
    }

    #[test]
    fn addresses_on_this_machine_are_refused() {
        assert_eq!(
            address("example.com/a?b=1").unwrap().as_str(),
            "https://example.com/a?b=1"
        );
        assert!(address("http://localhost:7720/").is_err());
        assert!(address("http://127.0.0.1:11434/v1").is_err());
        assert!(address("http://[::1]/").is_err());
        assert!(address("http://app.localhost/").is_err());
        assert!(address("file:///etc/passwd").is_err());
        assert!(address("").is_err());
        assert!(
            address("http://192.168.1.1/").is_ok(),
            "your own network is fine"
        );
    }
}
