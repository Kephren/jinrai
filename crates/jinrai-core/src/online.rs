use anyhow::{Context, Result, anyhow};
use regex::Regex;
use serde_json::Value;
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

const JINRAI_USER_AGENT: &str = "jinrai/0.1 (https://jinr.ai; local desktop client)";
pub const WEB_FETCH_MAX_BYTES: usize = 512 * 1024;
pub const WEB_FETCH_MAX_CHARS: usize = 5_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebSearchResult {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WikimediaPhoto {
    pub title: String,
    pub thumb_url: String,
    pub full_url: String,
    pub page_url: String,
    pub source: String,
    /// Local cached thumbnail file downloaded from `thumb_url` (for inline Results rendering,
    /// Lightbox preview, and right-click Image Context Menu).
    pub local_path: Option<PathBuf>,
}

pub fn is_non_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_non_public_ipv4(v4),
        IpAddr::V6(v6) => is_non_public_ipv6(v6),
    }
}

fn is_non_public_ipv4(v4: Ipv4Addr) -> bool {
    let o = v4.octets();
    v4.is_private()
        || v4.is_loopback()
        || v4.is_link_local()
        || v4.is_broadcast()
        || v4.is_documentation()
        || v4.is_unspecified()
        || v4.is_multicast()
        // Carrier-grade NAT 100.64.0.0/10
        || (o[0] == 100 && (o[1] & 0b1100_0000) == 64)
        // Reserved / benchmarking / 0.0.0.0/8 / 240.0.0.0/4
        || o[0] == 0
        || o[0] >= 240
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
}

fn is_non_public_ipv6(v6: Ipv6Addr) -> bool {
    if let Some(v4) = v6.to_ipv4_mapped() {
        return is_non_public_ipv4(v4);
    }
    let seg0 = v6.segments()[0];
    v6.is_loopback()
        || v6.is_unspecified()
        || v6.is_multicast()
        // Unique local fc00::/7
        || (seg0 & 0xfe00) == 0xfc00
        // Link-local fe80::/10
        || (seg0 & 0xffc0) == 0xfe80
        // Documentation 2001:db8::/32
        || (seg0 == 0x2001 && v6.segments()[1] == 0x0db8)
}

/// Validates that a URL is a public `http://` or `https://` endpoint and blocks
/// localhost, `.local`/`.internal`, and private/LAN/loopback/link-local IPs (SSRF guard).
pub fn validate_public_http_url(raw_url: &str) -> Result<reqwest::Url> {
    let parsed = reqwest::Url::parse(raw_url.trim())
        .with_context(|| format!("Invalid URL: {}", raw_url.trim()))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(anyhow!("Only public http:// and https:// URLs are allowed"));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| anyhow!("URL is missing a hostname"))?
        .trim_end_matches('.')
        .to_lowercase();

    if host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return Err(anyhow!("Blocked local/internal host: {host}"));
    }

    // Direct IP literal check before DNS lookup
    let bare_host = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare_host.parse::<IpAddr>() {
        if is_non_public_ip(ip) {
            return Err(anyhow!("Blocked non-public IP address: {ip}"));
        }
        return Ok(parsed);
    }

    let port = parsed.port_or_known_default().unwrap_or(80);
    let addrs = (bare_host, port)
        .to_socket_addrs()
        .with_context(|| format!("Could not resolve host '{bare_host}'"))?;
    let mut saw_any = false;
    for addr in addrs {
        saw_any = true;
        if is_non_public_ip(addr.ip()) {
            return Err(anyhow!(
                "Blocked non-public IP address ({}) for host '{bare_host}'",
                addr.ip()
            ));
        }
    }
    if !saw_any {
        return Err(anyhow!("Host '{bare_host}' did not resolve to any IP"));
    }
    Ok(parsed)
}

pub fn build_search_query(prompt: &str, max_len: usize) -> String {
    static FENCE_RE: OnceLock<Regex> = OnceLock::new();
    let fence_re = FENCE_RE.get_or_init(|| Regex::new(r"(?s)```.*?```").unwrap());
    let stripped = fence_re.replace_all(prompt, " ");
    let base = if stripped.trim().is_empty() {
        prompt
    } else {
        stripped.as_ref()
    };
    let one_line = base.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.len() <= max_len {
        return one_line;
    }
    let mut end = max_len.min(one_line.len());
    while end > 0 && !one_line.is_char_boundary(end) {
        end -= 1;
    }
    let slice = &one_line[..end];
    slice
        .rsplit_once(' ')
        .map(|(head, _)| head.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| slice.to_string())
}

pub fn html_unescape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        if let Some(semi) = rest.find(';') {
            let entity = &rest[1..semi];
            let decoded = match entity {
                "amp" => Some("&".to_string()),
                "lt" => Some("<".to_string()),
                "gt" => Some(">".to_string()),
                "quot" => Some("\"".to_string()),
                "apos" | "#39" | "#x27" => Some("'".to_string()),
                "nbsp" => Some(" ".to_string()),
                "mdash" => Some("—".to_string()),
                "ndash" => Some("–".to_string()),
                "hellip" => Some("…".to_string()),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string())
                }
                _ if entity.starts_with('#') => entity[1..]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string()),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push_str(&ch);
                rest = &rest[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

pub fn strip_html_tags(input: &str) -> String {
    static TAG_RE: OnceLock<Regex> = OnceLock::new();
    let tag_re = TAG_RE.get_or_init(|| Regex::new(r"(?s)<[^>]*>").unwrap());
    let without = tag_re.replace_all(input, " ");
    html_unescape(&without)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn extract_readable_html_text(html: &str, max_chars: usize) -> String {
    static SKIP_RES: OnceLock<Vec<Regex>> = OnceLock::new();
    static BLOCK_RE: OnceLock<Regex> = OnceLock::new();
    static TAG_RE: OnceLock<Regex> = OnceLock::new();

    let skip_res = SKIP_RES.get_or_init(|| {
        [
            "script", "style", "noscript", "svg", "head", "nav", "footer", "aside", "iframe",
            "form", "button",
        ]
        .iter()
        .map(|tag| Regex::new(&format!(r"(?is)<{tag}\b[^>]*>.*?</{tag}>")).unwrap())
        .collect()
    });
    let block_re = BLOCK_RE.get_or_init(|| {
        Regex::new(r"(?i)</?(p|div|br|li|tr|h[1-6]|article|section|pre|blockquote)\b[^>]*>").unwrap()
    });
    let tag_re = TAG_RE.get_or_init(|| Regex::new(r"(?s)<[^>]*>").unwrap());

    let mut no_skip = html.to_string();
    for re in skip_res {
        no_skip = re.replace_all(&no_skip, " ").into_owned();
    }
    let with_breaks = block_re.replace_all(&no_skip, "\n");
    let plain = html_unescape(&tag_re.replace_all(&with_breaks, " "));

    let cleaned = plain
        .lines()
        .map(|ln| ln.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|ln| !ln.is_empty())
        .collect::<Vec<_>>()
        .join("\n");

    if cleaned.chars().count() <= max_chars {
        return cleaned;
    }
    let truncated: String = cleaned.chars().take(max_chars).collect();
    truncated
        .rsplit_once(' ')
        .map(|(head, _)| format!("{}…", head.trim_end()))
        .unwrap_or_else(|| format!("{truncated}…"))
}

pub fn normalize_ddg_link(href: &str) -> String {
    let trimmed = href.trim();
    if trimmed.contains("duckduckgo.com/l/?") {
        let with_scheme = if trimmed.starts_with("//") {
            format!("https:{trimmed}")
        } else {
            trimmed.to_string()
        };
        if let Ok(parsed) = reqwest::Url::parse(&with_scheme) {
            for (k, v) in parsed.query_pairs() {
                if k == "uddg" && !v.is_empty() {
                    return v.into_owned();
                }
            }
        }
    }
    if trimmed.starts_with("//") {
        return format!("https:{trimmed}");
    }
    trimmed.to_string()
}

pub fn parse_ddg_lite_html(html: &str) -> Vec<WebSearchResult> {
    static ANCHOR_RE: OnceLock<Regex> = OnceLock::new();
    static HREF_RE: OnceLock<Regex> = OnceLock::new();
    static SNIP_RE: OnceLock<Regex> = OnceLock::new();

    let anchor_re = ANCHOR_RE.get_or_init(|| {
        Regex::new(r#"(?is)<a\b[^>]*class=["'][^"']*result-link[^"']*["'][^>]*>.*?</a>"#).unwrap()
    });
    let href_re = HREF_RE.get_or_init(|| Regex::new(r#"(?i)href=["']([^"']+)["']"#).unwrap());
    let snip_re = SNIP_RE.get_or_init(|| {
        Regex::new(r#"(?is)<td\b[^>]*class=["'][^"']*result-snippet[^"']*["'][^>]*>(.*?)</td>"#)
            .unwrap()
    });

    let snippets: Vec<String> = snip_re
        .captures_iter(html)
        .map(|c| strip_html_tags(&c[1]))
        .collect();

    let mut items = Vec::new();
    for (idx, m) in anchor_re.find_iter(html).enumerate() {
        let anchor = m.as_str();
        let Some(hc) = href_re.captures(anchor) else {
            continue;
        };
        let raw_href = html_unescape(&hc[1]);
        if raw_href.contains("duckduckgo.com/y.js") {
            continue; // skip sponsored ads
        }
        let title = strip_html_tags(anchor);
        if title.is_empty() {
            continue;
        }
        let url = normalize_ddg_link(&raw_href);
        if !url.starts_with("http://") && !url.starts_with("https://") {
            continue;
        }
        let snippet = snippets.get(idx).cloned().unwrap_or_default();
        items.push(WebSearchResult {
            title,
            url,
            snippet,
        });
        if items.len() >= 8 {
            break;
        }
    }
    items
}

pub fn wikimedia_basename_key(title_or_url: &str) -> String {
    static THUMB_PREFIX_RE: OnceLock<Regex> = OnceLock::new();
    static WS_RE: OnceLock<Regex> = OnceLock::new();
    let thumb_re = THUMB_PREFIX_RE.get_or_init(|| Regex::new(r"^\d+px-").unwrap());
    let ws_re = WS_RE.get_or_init(|| Regex::new(r"[\s_]+").unwrap());

    let mut s = title_or_url.trim().to_string();
    if let Some((_, tail)) = s.rsplit_once('/') {
        s = tail.to_string();
    }
    if let Some((head, _)) = s.split_once('?') {
        s = head.to_string();
    }
    if let Some(rest) = s.strip_prefix("File:").or_else(|| s.strip_prefix("file:")) {
        s = rest.to_string();
    }
    let no_px = thumb_re.replace(&s, "");
    ws_re.replace_all(&no_px, "_").to_lowercase()
}

pub fn clean_wikimedia_title(raw_title: &str) -> String {
    static EXT_RE: OnceLock<Regex> = OnceLock::new();
    let ext_re = EXT_RE.get_or_init(|| Regex::new(r"(?i)\.(?:jpe?g|png|webp|gif)$").unwrap());
    let trimmed = raw_title.trim();
    let no_prefix = trimmed
        .strip_prefix("File:")
        .or_else(|| trimmed.strip_prefix("file:"))
        .unwrap_or(trimmed);
    let no_ext = ext_re.replace(no_prefix, "");
    no_ext
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_tracking_params(url: &str) -> String {
    let Ok(mut parsed) = reqwest::Url::parse(url) else {
        return url.to_string();
    };
    let pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(k, _)| !k.to_lowercase().starts_with("utm_"))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if pairs.is_empty() {
        parsed.set_query(None);
    } else {
        parsed.query_pairs_mut().clear().extend_pairs(pairs);
    }
    parsed.to_string()
}

pub fn parse_wikipedia_pageimages_json(
    wp_data: &Value,
    fallback_title: &str,
    seen_keys: &mut HashSet<String>,
) -> Option<WikimediaPhoto> {
    let pages = wp_data
        .get("query")
        .and_then(|q| q.get("pages"))
        .and_then(Value::as_object)?;
    let mut sorted: Vec<&Value> = pages.values().collect();
    sorted.sort_by_key(|p| p.get("index").and_then(Value::as_i64).unwrap_or(999));

    for page in sorted {
        let thumb_url = page
            .get("thumbnail")
            .and_then(|t| t.get("source"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if !thumb_url.starts_with("http://") && !thumb_url.starts_with("https://") {
            continue;
        }
        let orig_url = page
            .get("original")
            .and_then(|o| o.get("source"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(thumb_url);
        let low = orig_url.to_lowercase();
        if low.contains(".svg") || low.contains(".pdf") {
            continue;
        }
        let thumb_clean = strip_tracking_params(thumb_url);
        let orig_clean = strip_tracking_params(orig_url);
        let dedup = wikimedia_basename_key(&orig_clean);
        if !seen_keys.insert(dedup) {
            continue;
        }
        let title = page
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback_title)
            .to_string();
        let page_url = page
            .get("fullurl")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&orig_clean)
            .to_string();
        return Some(WikimediaPhoto {
            title,
            thumb_url: thumb_clean,
            full_url: orig_clean,
            page_url,
            source: "Wikipedia".to_string(),
            local_path: None,
        });
    }
    None
}

pub fn parse_commons_imageinfo_json(
    cm_data: &Value,
    fallback_title: &str,
    limit: usize,
    seen_keys: &mut HashSet<String>,
) -> Vec<WikimediaPhoto> {
    let mut out = Vec::new();
    let Some(pages) = cm_data
        .get("query")
        .and_then(|q| q.get("pages"))
        .and_then(Value::as_object)
    else {
        return out;
    };
    let mut sorted: Vec<&Value> = pages.values().collect();
    sorted.sort_by_key(|p| p.get("index").and_then(Value::as_i64).unwrap_or(999));

    for page in sorted {
        if out.len() >= limit {
            break;
        }
        let Some(info) = page
            .get("imageinfo")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_object)
        else {
            continue;
        };
        let mime = info
            .get("mime")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_lowercase();
        if !matches!(mime.as_str(), "image/jpeg" | "image/png" | "image/webp") {
            continue;
        }
        let w = info.get("width").and_then(Value::as_u64).unwrap_or(0);
        let h = info.get("height").and_then(Value::as_u64).unwrap_or(0);
        if w < 150 || h < 150 {
            continue;
        }
        let raw_thumb = info
            .get("thumburl")
            .or_else(|| info.get("url"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if !raw_thumb.starts_with("http://") && !raw_thumb.starts_with("https://") {
            continue;
        }
        let raw_full = info
            .get("url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(raw_thumb);
        let thumb_url = strip_tracking_params(raw_thumb);
        let full_url = strip_tracking_params(raw_full);
        let page_url = info
            .get("descriptionurl")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&full_url)
            .to_string();
        let raw_title = page.get("title").and_then(Value::as_str).unwrap_or("");
        let dedup = wikimedia_basename_key(if raw_title.is_empty() {
            &full_url
        } else {
            raw_title
        });
        if !seen_keys.insert(dedup) {
            continue;
        }
        let clean = clean_wikimedia_title(raw_title);
        out.push(WikimediaPhoto {
            title: if clean.is_empty() {
                fallback_title.to_string()
            } else {
                clean
            },
            thumb_url,
            full_url,
            page_url,
            source: "Wikimedia Commons".to_string(),
            local_path: None,
        });
    }
    out
}

pub fn format_wikimedia_photos_markdown(query: &str, photos: &[WikimediaPhoto]) -> String {
    if photos.is_empty() {
        return format!(
            "No free-license raster photos found on Wikipedia or Wikimedia Commons for **\"{query}\"**."
        );
    }
    let mut out = format!("Real photos for **\"{query}\"** (Wikipedia / Wikimedia Commons):\n\n");
    let thumb_links: Vec<String> = photos
        .iter()
        .filter_map(|p| {
            let local = p.local_path.as_ref()?;
            let uri = crate::thumbs::path_to_file_uri(local);
            let alt = p
                .title
                .replace('[', "(")
                .replace(']', ")")
                .replace('\n', " ");
            Some(format!("[![{alt}]({uri})]({uri})"))
        })
        .collect();
    if !thumb_links.is_empty() {
        out.push_str(&thumb_links.join(" "));
        out.push_str("\n\n");
    }
    for (idx, p) in photos.iter().enumerate() {
        out.push_str(&format!(
            "{}. **{}** — [Open photo]({}) • [{}]({})\n",
            idx + 1,
            p.title,
            p.full_url,
            p.source,
            p.page_url
        ));
    }
    out
}

pub fn format_web_search_context_for_llm(
    query: &str,
    results: &[WebSearchResult],
    page_extract: Option<(&str, &str)>,
) -> String {
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut ctx = format!(
        "Live Web Search Results (Date: {today}, Query: \"{query}\").\n\
         Answer the user naturally and concisely using ONLY these verified web snippets/pages when citing facts, \
         and include clickable Markdown links `[Source Title](URL)` using ONLY URLs listed below (never invent URLs).\n\n"
    );
    for (idx, r) in results.iter().enumerate() {
        ctx.push_str(&format!(
            "[{}] {}\nURL: {}\nSnippet: {}\n\n",
            idx + 1,
            r.title,
            r.url,
            r.snippet
        ));
    }
    if let Some((url, text)) = page_extract
        && !text.trim().is_empty()
    {
        ctx.push_str(&format!(
            "Extracted text from top source ({url}):\n{text}\n"
        ));
    }
    ctx
}

#[derive(Debug, Clone)]
pub struct OnlineClient {
    http: reqwest::Client,
}

impl OnlineClient {
    pub fn new() -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(JINRAI_USER_AGENT)
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(15))
            .build()
            .context("failed to build Online HTTP client")?;
        Ok(Self { http })
    }

    pub async fn search_duckduckgo_lite(&self, query: &str) -> Result<Vec<WebSearchResult>> {
        let clean_q = build_search_query(query, 200);
        if clean_q.is_empty() {
            return Ok(Vec::new());
        }
        let mut url = reqwest::Url::parse("https://lite.duckduckgo.com/lite/")?;
        url.query_pairs_mut().append_pair("q", &clean_q);

        let resp = self
            .http
            .get(url)
            .header("Accept", "text/html,application/xhtml+xml;q=0.9,*/*;q=0.5")
            .send()
            .await
            .context("DuckDuckGo Lite request failed")?;
        let status = resp.status().as_u16();
        let html = resp.text().await.unwrap_or_default();
        if matches!(status, 202 | 403 | 429) {
            return Err(anyhow!(
                "Web search rate-limited/blocked by DuckDuckGo (HTTP {status})"
            ));
        }
        if status >= 400 {
            return Err(anyhow!("DuckDuckGo Lite returned HTTP {status}"));
        }
        let results = parse_ddg_lite_html(&html);
        if results.is_empty() {
            let low = html.to_lowercase();
            if ["anomaly", "captcha", "bot-check", "challenge", "too many requests"]
                .iter()
                .any(|tok| low.contains(tok))
            {
                return Err(anyhow!(
                    "Web search rate-limited or gated by an anti-bot challenge"
                ));
            }
        }
        Ok(results)
    }

    pub async fn fetch_public_webpage_text(&self, raw_url: &str, max_chars: usize) -> Result<String> {
        let safe_url = validate_public_http_url(raw_url)?;
        let resp = self
            .http
            .get(safe_url)
            .header(
                "Accept",
                "text/html,text/plain,application/json;q=0.9,*/*;q=0.5",
            )
            .timeout(Duration::from_secs(12))
            .send()
            .await
            .with_context(|| format!("failed to fetch {raw_url}"))?;

        let status = resp.status().as_u16();
        if matches!(status, 403 | 429) {
            return Err(anyhow!("Page blocked/rate-limited (HTTP {status})"));
        }
        if status >= 400 {
            return Err(anyhow!("Page returned HTTP {status}"));
        }
        // Validate post-redirect final URL as well to prevent redirect-based SSRF
        let _ = validate_public_http_url(resp.url().as_str())?;

        let ctype = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_lowercase();
        let bytes = resp.bytes().await.context("failed to read webpage body")?;
        let capped = &bytes[..bytes.len().min(WEB_FETCH_MAX_BYTES)];
        let text = String::from_utf8_lossy(capped);
        let head_low: String = text.chars().take(512).collect::<String>().to_lowercase();
        let extracted = if ctype.contains("html") || head_low.contains("<html") {
            extract_readable_html_text(&text, max_chars)
        } else {
            text.trim().chars().take(max_chars).collect()
        };
        if extracted.is_empty() {
            Ok("(Page returned no readable text — may require JavaScript.)".to_string())
        } else {
            Ok(extracted)
        }
    }

    pub async fn fetch_wikimedia_photos(
        &self,
        query: &str,
        max_images: usize,
    ) -> Result<Vec<WikimediaPhoto>> {
        let clean_q = build_search_query(query, 120);
        if clean_q.is_empty() {
            return Ok(Vec::new());
        }
        let limit = max_images.clamp(1, 4);
        let mut results = Vec::new();
        let mut seen_keys = HashSet::new();

        // 1. Wikipedia lead infobox image
        let mut wp_url = reqwest::Url::parse("https://en.wikipedia.org/w/api.php")?;
        wp_url
            .query_pairs_mut()
            .append_pair("action", "query")
            .append_pair("generator", "search")
            .append_pair("gsrsearch", &clean_q)
            .append_pair("gsrlimit", "3")
            .append_pair("prop", "pageimages|info")
            .append_pair("piprop", "thumbnail|original")
            .append_pair("pithumbsize", "500")
            .append_pair("inprop", "url")
            .append_pair("format", "json");

        if let Ok(resp) = self
            .http
            .get(wp_url)
            .header("Accept", "application/json")
            .timeout(Duration::from_secs(10))
            .send()
            .await
            && let Ok(wp_json) = resp.json::<Value>().await
            && let Some(lead) =
                parse_wikipedia_pageimages_json(&wp_json, &clean_q, &mut seen_keys)
        {
            results.push(lead);
        }

        // 2. Wikimedia Commons free-license photos
        if results.len() < limit {
            let mut cm_url = reqwest::Url::parse("https://commons.wikimedia.org/w/api.php")?;
            cm_url
                .query_pairs_mut()
                .append_pair("action", "query")
                .append_pair("generator", "search")
                .append_pair("gsrsearch", &clean_q)
                .append_pair("gsrnamespace", "6")
                .append_pair("gsrlimit", "10")
                .append_pair("prop", "imageinfo")
                .append_pair("iiprop", "url|mime|size")
                .append_pair("iiurlwidth", "500")
                .append_pair("format", "json");

            if let Ok(resp) = self
                .http
                .get(cm_url)
                .header("Accept", "application/json")
                .timeout(Duration::from_secs(10))
                .send()
                .await
                && let Ok(cm_json) = resp.json::<Value>().await
            {
                let more = parse_commons_imageinfo_json(
                    &cm_json,
                    &clean_q,
                    limit - results.len(),
                    &mut seen_keys,
                );
                results.extend(more);
            }
        }

        results.truncate(limit);
        Ok(results)
    }

    /// Downloads Wikimedia `thumb_url` images into `<thumbs_cache_dir>/wikimedia/` (SSRF-guarded,
    /// capped at 4 MiB, validated & pre-thumbnailed) so `/search-picture` renders side-by-side
    /// inline thumbnails in Results with zero UI-thread stall.
    pub async fn download_wikimedia_thumbnails(
        &self,
        photos: &mut [WikimediaPhoto],
        thumbs_cache_dir: &Path,
        thumb_px: u32,
    ) {
        const MAX_THUMB_BYTES: usize = 4 * 1024 * 1024;
        let wiki_dir = thumbs_cache_dir.join("wikimedia");
        if std::fs::create_dir_all(&wiki_dir).is_err() {
            return;
        }
        for photo in photos.iter_mut() {
            let Ok(parsed) = validate_public_http_url(&photo.thumb_url) else {
                continue;
            };
            // Deterministic FNV-1a cache filename per thumb URL
            let mut h: u64 = 0xcbf29ce484222325;
            for b in photo.thumb_url.as_bytes() {
                h ^= *b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
            let url_low = parsed.path().to_ascii_lowercase();
            let ext = if url_low.ends_with(".png") {
                "png"
            } else if url_low.ends_with(".webp") {
                "webp"
            } else {
                "jpg"
            };
            let dest = wiki_dir.join(format!("wiki_{h:016x}.{ext}"));
            if dest.is_file()
                && crate::thumbs::ensure_thumbnail(&dest, thumbs_cache_dir, thumb_px).is_ok()
            {
                photo.local_path = Some(dest);
                continue;
            }
            let Ok(resp) = self
                .http
                .get(parsed)
                .header("Accept", "image/webp,image/png,image/jpeg,image/*;q=0.8")
                .timeout(Duration::from_secs(10))
                .send()
                .await
            else {
                continue;
            };
            if !resp.status().is_success() {
                continue;
            }
            let is_image_ct = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|ct| ct.to_ascii_lowercase().starts_with("image/"))
                .unwrap_or(true);
            if !is_image_ct {
                continue;
            }
            let Ok(bytes) = resp.bytes().await else {
                continue;
            };
            if bytes.is_empty() || bytes.len() > MAX_THUMB_BYTES {
                continue;
            }
            let tmp = wiki_dir.join(format!("wiki_{h:016x}.tmp"));
            if std::fs::write(&tmp, &bytes).is_err() {
                continue;
            }
            if std::fs::rename(&tmp, &dest).is_err() {
                let _ = std::fs::remove_file(&tmp);
                continue;
            }
            // Validate image decodes cleanly & pre-generate resized cache thumbnail
            if crate::thumbs::ensure_thumbnail(&dest, thumbs_cache_dir, thumb_px).is_ok() {
                photo.local_path = Some(dest);
            } else {
                let _ = std::fs::remove_file(&dest);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ssrf_guard_blocks_private_loopback_and_non_http_urls() {
        assert!(validate_public_http_url("http://127.0.0.1:8188/system_stats").is_err());
        assert!(validate_public_http_url("http://localhost:11434/api/tags").is_err());
        assert!(validate_public_http_url("http://192.168.1.50/secret").is_err());
        assert!(validate_public_http_url("http://10.0.0.1/internal").is_err());
        assert!(validate_public_http_url("http://172.16.5.4/admin").is_err());
        assert!(validate_public_http_url("http://169.254.169.254/latest/meta-data").is_err());
        assert!(validate_public_http_url("http://[::1]:8080/").is_err());
        assert!(validate_public_http_url("http://[fc00::1]/").is_err());
        assert!(validate_public_http_url("http://printer.local/").is_err());
        assert!(validate_public_http_url("file:///etc/passwd").is_err());

        // Public IP literal is allowed
        assert!(validate_public_http_url("https://1.1.1.1/").is_ok());
    }

    #[test]
    fn parses_duckduckgo_lite_html_and_skips_ads() {
        let html = r#"
            <table>
              <tr><td><a class="result-link" href="https://duckduckgo.com/y.js?ad=1">Sponsored Ad</a></td></tr>
              <tr><td class="result-snippet">Buy now!</td></tr>
              <tr><td><a class="result-link" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Frust-lang.org%2F&amp;rut=abc">Rust &amp; Friends</a></td></tr>
              <tr><td class="result-snippet">Blazingly <b>fast</b> systems language.</td></tr>
              <tr><td><a class="result-link" href="https://en.wikipedia.org/wiki/Jinrai">Jinrai</a></td></tr>
              <tr><td class="result-snippet">Thunderclap speed.</td></tr>
            </table>
        "#;
        let results = parse_ddg_lite_html(html);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].title, "Rust & Friends");
        assert_eq!(results[0].url, "https://rust-lang.org/");
        assert_eq!(results[0].snippet, "Blazingly fast systems language.");
        assert_eq!(results[1].title, "Jinrai");
        assert_eq!(results[1].url, "https://en.wikipedia.org/wiki/Jinrai");
    }

    #[test]
    fn extracts_readable_text_stripping_scripts_and_nav() {
        let html = "<html><head><title>Ignored</title><script>var x=1;</script></head>\
                    <body><nav>Home | About</nav><article><h1>Hello &amp; World</h1>\
                    <p>First paragraph.</p><p>Second paragraph.</p></article></body></html>";
        let text = extract_readable_html_text(html, 500);
        assert!(text.contains("Hello & World"));
        assert!(text.contains("First paragraph."));
        assert!(!text.contains("var x=1"));
        assert!(!text.contains("Home | About"));
    }

    #[test]
    fn parses_and_deduplicates_wikipedia_and_commons_photos() {
        let wp = json!({
            "query": {
                "pages": {
                    "10": {
                        "index": 1,
                        "title": "Snow leopard",
                        "fullurl": "https://en.wikipedia.org/wiki/Snow_leopard",
                        "thumbnail": { "source": "https://upload.wikimedia.org/wikipedia/commons/thumb/a/500px-Snow_leopard.jpg" },
                        "original": { "source": "https://upload.wikimedia.org/wikipedia/commons/a/Snow_leopard.jpg" }
                    }
                }
            }
        });
        let cm = json!({
            "query": {
                "pages": {
                    "20": {
                        "index": 1,
                        "title": "File:Snow_leopard.jpg",
                        "imageinfo": [{
                            "mime": "image/jpeg",
                            "width": 1200,
                            "height": 800,
                            "url": "https://upload.wikimedia.org/wikipedia/commons/a/Snow_leopard.jpg",
                            "thumburl": "https://upload.wikimedia.org/wikipedia/commons/thumb/a/500px-Snow_leopard.jpg",
                            "descriptionurl": "https://commons.wikimedia.org/wiki/File:Snow_leopard.jpg"
                        }]
                    },
                    "21": {
                        "index": 2,
                        "title": "File:Snow_leopard_cub.jpg",
                        "imageinfo": [{
                            "mime": "image/jpeg",
                            "width": 1000,
                            "height": 700,
                            "url": "https://upload.wikimedia.org/wikipedia/commons/b/Snow_leopard_cub.jpg",
                            "thumburl": "https://upload.wikimedia.org/wikipedia/commons/thumb/b/500px-Snow_leopard_cub.jpg",
                            "descriptionurl": "https://commons.wikimedia.org/wiki/File:Snow_leopard_cub.jpg"
                        }]
                    }
                }
            }
        });
        let mut seen = HashSet::new();
        let lead = parse_wikipedia_pageimages_json(&wp, "Snow leopard", &mut seen).unwrap();
        assert_eq!(lead.source, "Wikipedia");
        let more = parse_commons_imageinfo_json(&cm, "Snow leopard", 3, &mut seen);
        assert_eq!(more.len(), 1);
        assert_eq!(more[0].title, "Snow leopard cub");
        assert_eq!(more[0].source, "Wikimedia Commons");

        // Formatting with local_path emits side-by-side inline thumbnail links above the numbered list
        let mut with_local = vec![lead.clone(), more[0].clone()];
        with_local[0].local_path = Some(PathBuf::from("/tmp/wiki_snow_1.jpg"));
        with_local[1].local_path = Some(PathBuf::from("/tmp/wiki_snow_2.jpg"));
        let md = format_wikimedia_photos_markdown("Snow leopard", &with_local);
        assert!(
            md.contains("[![Snow leopard](file:///tmp/wiki_snow_1.jpg)](file:///tmp/wiki_snow_1.jpg) [![Snow leopard cub](file:///tmp/wiki_snow_2.jpg)](file:///tmp/wiki_snow_2.jpg)\n\n1. **Snow leopard**"),
            "Expected side-by-side inline thumbnails above numbered list, got:\n{md}"
        );
    }
}
