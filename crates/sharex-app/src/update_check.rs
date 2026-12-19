//! The update check (AS-11, #37): `GitHubUpdateChecker` and `UpdateMessageWindow` of the C# app, for the Rust app.
//!
//! The Rust app is a different program from the C# releases, so it checks the releases of `ShareX/ShareX-Rust`
//! (pre-releases too when the update channel is Pre-release) for a version newer than this build's and offers the
//! release page. It never downloads or installs anything (DIFFERENCES.md D024). "Install dev build" is not built.
//!
//! The version comparison, the release parsing and the choice of the newest release are pure and tested. The request
//! goes through the shared http layer of `sharex-uploaders` (so the proxy settings apply) on a background thread with
//! a timeout; the startup check is silent unless a newer version exists.

use sharex_ui::border::ScaledBorder;
use sharex_ui::fonts::TextFont as _;
use gpui::{
    div, prelude::FluentBuilder, px, size, App, AppContext, Context, FocusHandle, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window,
};
use sharex_core::UpdateChannel;
use sharex_icons::app as i;
use sharex_l10n::{helpers as h, main as m, tr};
use sharex_ui::scroll_bar::ScrollBarExt;
use sharex_ui::{content_text, hsla, icon, Theme};
use sharex_uploaders::http::{self, Body, Job, Method};
use std::cmp::Ordering;
use std::time::Duration;

use crate::migration_report::{close, dialog_button};
use crate::state::AppState;
use sharex_ui::size_to_content::{fit_window, measure, text_block, Fit, Placement};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The version of this build.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
/// File placed beside the executable by `Package-TranincPortable.ps1` pointing to a TRANINC `latest.json` feed.
pub const UPDATE_FEED_FILE: &str = "UpdateFeed.txt";
/// The GitHub API the releases come from.
pub const API_URL: &str = "https://api.github.com";
const REPOSITORY: &str = "ShareX/ShareX-Rust";
/// How long a request of the check may take before it counts as failed.
const TIMEOUT: Duration = Duration::from_secs(15);

/// A version number: `18.0.1`, `v1.2`, `0.2.0-rc.1`. Build metadata (`+...`) is ignored.
#[derive(Clone, Debug)]
pub struct Version {
    numbers: Vec<u64>,
    pre: Option<String>,
}

impl Version {
    /// Parses a tag or version; `None` when it is not up to four dot separated numbers with an optional
    /// `-pre-release` tag.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim();
        let text = text.strip_prefix('v').or_else(|| text.strip_prefix('V')).unwrap_or(text);
        let text = text.split('+').next()?;
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) if !pre.is_empty() && pre.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') => (core, Some(pre.to_string())),
            Some(_) => return None,
            None => (text, None),
        };
        let numbers: Vec<u64> = core.split('.').map(|p| if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) { None } else { p.parse().ok() }).collect::<Option<_>>()?;
        if numbers.is_empty() || numbers.len() > 4 {
            return None;
        }
        Some(Version { numbers, pre })
    }

    pub fn is_pre_release(&self) -> bool {
        self.pre.is_some()
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let numbers: Vec<String> = self.numbers.iter().map(u64::to_string).collect();
        write!(f, "{}", numbers.join("."))?;
        if let Some(pre) = &self.pre {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Version {}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        let len = self.numbers.len().max(other.numbers.len());
        for index in 0..len {
            let a = self.numbers.get(index).copied().unwrap_or(0);
            let b = other.numbers.get(index).copied().unwrap_or(0);
            match a.cmp(&b) {
                Ordering::Equal => {}
                other => return other,
            }
        }
        match (&self.pre, &other.pre) {
            (None, None) => Ordering::Equal,
            // A release is newer than its own pre-releases.
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => compare_pre(a, b),
        }
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Compares two pre-release tags identifier by identifier: numbers numerically and below text, text by letters, a
/// shorter tag below a longer one that starts the same.
fn compare_pre(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.split('.'), b.split('.'));
    loop {
        match (a.next(), b.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let ordering = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(x), Ok(y)) => x.cmp(&y),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
        }
    }
}

/// Which tags are Rust app releases. The Rust app is on the 0.x line (and will stay below the C# app's 8.x and later
/// tags), so only versions with a major number up to this are ever offered: a C# tag such as `v22.4.0` can never be
/// taken for an update. Documented in DIFFERENCES.md D024.
pub const MAX_RUST_MAJOR: u64 = 7;

/// The page of a release, built here from the tag and never taken from the response (`html_url` is not trusted).
pub fn release_page_url(tag: &str) -> String {
    let mut encoded = String::new();
    for b in tag.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    format!("https://github.com/{REPOSITORY}/releases/tag/{encoded}")
}

/// Drops control characters (other than newline and tab) and the invisible bidirectional and zero-width characters
/// that could make text read differently from what it is.
pub fn sanitize(text: &str) -> String {
    text.chars()
        .filter(|c| match c {
            '\n' | '\t' => true,
            '\r' => false,
            c if c.is_control() => false,
            '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206F}' | '\u{FEFF}' => false,
            _ => true,
        })
        .collect()
}

/// The most release notes characters the window shows.
pub const MAX_NOTES_CHARS: usize = 20_000;

/// The release notes as the window shows them: sanitized and cut at [`MAX_NOTES_CHARS`]. The second value is whether
/// they were cut.
pub fn display_notes(body: &str) -> (String, bool) {
    let clean = sanitize(body);
    let clean = clean.trim();
    match clean.char_indices().nth(MAX_NOTES_CHARS) {
        Some((end, _)) => (clean[..end].trim_end().to_string(), true),
        None => (clean.to_string(), false),
    }
}

/// One release of the GitHub API (`GitHubRelease`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub tag_name: String,
    pub html_url: String,
    pub body: String,
    pub prerelease: bool,
    pub draft: bool,
    pub published_at: String,
}

impl Release {
    pub fn version(&self) -> Option<Version> {
        Version::parse(&self.tag_name)
    }

    /// Where the Open release page button goes.
    pub fn page_url(&self) -> String {
        release_page_url(&self.tag_name)
    }
}

/// Parses the releases list of the GitHub API. Entries without a tag are dropped; `None` when the text is not a JSON
/// array.
pub fn parse_releases(json: &str) -> Option<Vec<Release>> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let text = |item: &serde_json::Value, key: &str| item.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let flag = |item: &serde_json::Value, key: &str| item.get(key).and_then(|v| v.as_bool()).unwrap_or(false);
    let releases = value
        .as_array()?
        .iter()
        .map(|item| Release {
            tag_name: text(item, "tag_name"),
            html_url: text(item, "html_url"),
            body: text(item, "body"),
            prerelease: flag(item, "prerelease"),
            draft: flag(item, "draft"),
            published_at: text(item, "published_at"),
        })
        .filter(|r| !r.tag_name.is_empty())
        .collect();
    Some(releases)
}

/// The newest release that is newer than `current`: drafts and tags that are not versions are skipped, and so are
/// pre-releases unless `include_pre_release`.
pub fn newest_update(releases: &[Release], current: &Version, include_pre_release: bool) -> Option<Release> {
    releases
        .iter()
        .filter(|r| !r.draft)
        .filter_map(|r| r.version().map(|v| (v, r)))
        .filter(|(v, _)| v.numbers[0] <= MAX_RUST_MAJOR)
        .filter(|(v, r)| include_pre_release || !(r.prerelease || v.is_pre_release()))
        .filter(|(v, _)| v > current)
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, r)| r.clone())
}

/// The outcome of a check (`UpdateStatus`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    Checking,
    UpToDate,
    Failed,
    Available(Release),
}

/// Asks `base_url` (the GitHub API) for the releases and picks the update. Blocking, for at most about `timeout`: the
/// request carries its own deadline, so a server that never answers ends the call with `Failed` and the thread is free.
pub fn check(base_url: &str, job: &Job, current: &str, include_pre_release: bool, timeout: Duration) -> UpdateStatus {
    let Some(current) = Version::parse(current) else {
        log::warn!("update check: this build's version {current:?} is not a version");
        return UpdateStatus::Failed;
    };
    let url = format!("{}/repos/{REPOSITORY}/releases?per_page=30", base_url.trim_end_matches('/'));
    let headers = [("Accept".to_string(), "application/vnd.github+json".to_string())];
    let response = match http::send_with_timeout(job, Method::Get, &url, &headers, Body::None, Some(timeout)) {
        Ok(response) => response,
        Err(e) => {
            log::info!("update check failed: {e:#}");
            return UpdateStatus::Failed;
        }
    };
    if !response.is_success() {
        log::info!("update check failed: HTTP {}", response.status);
        return UpdateStatus::Failed;
    }
    match parse_releases(&response.text) {
        Some(releases) => match newest_update(&releases, &current, include_pre_release) {
            Some(release) => UpdateStatus::Available(release),
            None => UpdateStatus::UpToDate,
        },
        None => {
            log::info!("update check failed: the releases are not JSON");
            UpdateStatus::Failed
        }
    }
}

/// [`check`] on its own thread, awaitable: the caller waits on a channel, so no pool thread is blocked.
pub async fn check_on_thread(base_url: String, job: Job, current: String, include_pre_release: bool, timeout: Duration) -> UpdateStatus {
    let (sender, receiver) = async_channel::bounded(1);
    let spawned = std::thread::Builder::new().name("update-check".into()).spawn(move || {
        let _ = sender.send_blocking(check(&base_url, &job, &current, include_pre_release, timeout));
    });
    if spawned.is_err() {
        return UpdateStatus::Failed;
    }
    receiver.recv().await.unwrap_or(UpdateStatus::Failed)
}

fn include_pre_release(channel: UpdateChannel) -> bool {
    channel == UpdateChannel::PreRelease
}

/// Builds the proxy job and pre-release flag for an update check, or `None` when `SystemOptions.DisableUpdateCheck` is set.
fn check_request(config: &sharex_core::settings::ApplicationConfig) -> Option<(Job, bool)> {
    if config.disable_update_check() {
        return None;
    }
    Some((Job { proxy: crate::upload::job_proxy(config), ..Default::default() }, include_pre_release(config.update_channel)))
}

/// Reads `UpdateFeed.txt` from `dir`, returning the first non-empty, non-`#` line.
pub fn read_feed_location(dir: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(UPDATE_FEED_FILE)).ok()?;
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .map(ToString::to_string)
}

/// Returns the TRANINC update feed configured beside the running executable, if any.
pub fn configured_feed_location() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    read_feed_location(exe.parent()?)
}

fn is_web_address(location: &str) -> bool {
    let lower = location.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// `FeedUpdateChecker.IsAllowedWebAddress`: `https://`, plus `http://` only for loopback testing.
pub fn is_allowed_feed_url(location: &str) -> bool {
    let lower = location.to_ascii_lowercase();
    if lower.starts_with("https://") {
        return lower.len() > "https://".len();
    }
    if let Some(rest) = lower.strip_prefix("http://") {
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        let host = host.strip_prefix('[').and_then(|s| s.split(']').next()).unwrap_or_else(|| host.split(':').next().unwrap_or(""));
        return matches!(host, "localhost" | "127.0.0.1" | "::1");
    }
    false
}

/// Resolves the target URL or folder to open for a TRANINC `latest.json` entry.
fn resolve_feed_target(feed_location: &str, file: &str) -> String {
    let file = file.trim();
    if !file.is_empty() && is_web_address(file) {
        return if is_allowed_feed_url(file) { file.to_string() } else { String::new() };
    }
    if is_web_address(feed_location) {
        if !is_allowed_feed_url(feed_location) {
            return String::new();
        }
        let base = match feed_location.rfind('/') {
            Some(pos) => &feed_location[..=pos],
            None => feed_location,
        };
        return if file.is_empty() { base.to_string() } else { format!("{base}{file}") };
    }
    // Local or UNC path to `latest.json`: open its parent folder containing the release zip.
    let feed_path = std::path::Path::new(feed_location);
    feed_path
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| feed_location.to_string())
}

/// Parsed TRANINC `latest.json` package metadata for self-applying updates (`FeedUpdateChecker.cs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranincFeedPackage {
    pub version: String,
    pub zip_source: String,
    pub sha256: String,
    pub notes: String,
    pub date: String,
}

static LAST_TRANINC_PACKAGE: std::sync::Mutex<Option<TranincFeedPackage>> = std::sync::Mutex::new(None);

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Pure RFC 6234 SHA-256 returning lowercase 64-character hex (zero extra dependencies).
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(((data.len() + 9 + 63) / 64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.chunks_exact(64) {
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{word:08x}");
    }
    out
}

/// Resolves the zip file path/URL for a TRANINC `latest.json` entry.
fn resolve_feed_zip_source(feed_location: &str, file: &str) -> String {
    let file = file.trim();
    if file.is_empty() {
        return String::new();
    }
    if is_web_address(file) {
        return if is_allowed_feed_url(file) { file.to_string() } else { String::new() };
    }
    if is_web_address(feed_location) {
        if !is_allowed_feed_url(feed_location) {
            return String::new();
        }
        let base = match feed_location.rfind('/') {
            Some(pos) => &feed_location[..=pos],
            None => feed_location,
        };
        return format!("{base}{file}");
    }
    let feed_path = std::path::Path::new(feed_location);
    feed_path
        .parent()
        .map(|p| p.join(file).to_string_lossy().into_owned())
        .unwrap_or_else(|| file.to_string())
}

/// Parses a TRANINC `latest.json` feed into package metadata (`{ version, file, sha256, notes, date }`).
pub fn parse_traninc_feed_package(json: &str, feed_location: &str) -> Option<TranincFeedPackage> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let text = |key: &str| value.get(key).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let version = text("version");
    Version::parse(&version)?;
    let file = text("file");
    let sha256 = text("sha256").to_ascii_lowercase();
    let notes = text("notes");
    let date = text("date");
    let zip_source = resolve_feed_zip_source(feed_location, &file);
    Some(TranincFeedPackage { version, zip_source, sha256, notes, date })
}

/// Parses a TRANINC `latest.json` feed (`{ version, file, sha256, notes, date }`).
pub fn parse_traninc_feed(json: &str, feed_location: &str) -> Option<Release> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let text = |key: &str| value.get(key).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let version = text("version");
    Version::parse(&version)?;
    let file = text("file");
    let notes = text("notes");
    let date = text("date");
    let target = resolve_feed_target(feed_location, &file);
    Some(Release {
        tag_name: version,
        html_url: target,
        body: notes,
        prerelease: false,
        draft: false,
        published_at: date,
    })
}

/// Finds the folder containing `sharex.exe` inside an unpacked update staging directory (`FeedUpdateChecker.FindProgramRoot`).
pub fn find_staged_program_root(stage: &std::path::Path) -> Option<std::path::PathBuf> {
    let has_exe = |dir: &std::path::Path| {
        dir.join("sharex.exe").is_file() || dir.join("ShareX.exe").is_file()
    };
    if has_exe(stage) {
        return Some(stage.to_path_buf());
    }
    let entries = std::fs::read_dir(stage).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && has_exe(&path) {
            return Some(path);
        }
    }
    None
}

/// Windows batch script that waits for the current `sharex.exe` PID to exit, copies staged files over
/// the application directory without touching `ShareX\` settings/history, restarts `sharex.exe`, and
/// removes the staging directory (`FeedUpdateChecker.WriteApplyScript`).
pub fn build_apply_script() -> &'static str {
    concat!(
        "@echo off\r\n",
        "setlocal\r\n",
        "set \"LOG=%TEMP%\\TRANINC-update\\apply.log\"\r\n",
        "echo [%DATE% %TIME%] Waiting for PID %TRN_PID% >> \"%LOG%\"\r\n",
        "set /a TRIES=0\r\n",
        ":wait\r\n",
        "tasklist /FI \"PID eq %TRN_PID%\" 2>nul | find \"%TRN_PID%\" >nul\r\n",
        "if errorlevel 1 goto copy\r\n",
        "set /a TRIES+=1\r\n",
        "if %TRIES% GEQ 600 goto giveup\r\n",
        "timeout /t 1 /nobreak >nul\r\n",
        "goto wait\r\n",
        ":copy\r\n",
        "robocopy \"%TRN_SRC%\" \"%TRN_DST%\" /E /R:5 /W:1 /NFL /NDL /NJH /NJS /NC /NS >> \"%LOG%\" 2>&1\r\n",
        "set \"RC=%ERRORLEVEL%\"\r\n",
        "echo [%DATE% %TIME%] robocopy exit code %RC% >> \"%LOG%\"\r\n",
        "if %RC% GEQ 8 goto start\r\n",
        "rd /s /q \"%TRN_STAGE%\" >nul 2>&1\r\n",
        ":start\r\n",
        "start \"\" /D \"%TRN_DST%\" \"%TRN_DST%\\sharex.exe\" %TRN_ARGS%\r\n",
        "goto done\r\n",
        ":giveup\r\n",
        "echo [%DATE% %TIME%] sharex.exe did not exit in time, update dropped >> \"%LOG%\"\r\n",
        "rd /s /q \"%TRN_STAGE%\" >nul 2>&1\r\n",
        ":done\r\n",
        "(goto) 2>nul & del \"%~f0\"\r\n",
    )
}

#[cfg(windows)]
fn extract_zip_windows(zip_path: &std::path::Path, stage_dir: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let tar = std::process::Command::new("tar.exe")
        .arg("-xf")
        .arg(zip_path)
        .arg("-C")
        .arg(stage_dir)
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    if matches!(tar, Ok(s) if s.success()) {
        return Ok(());
    }
    let ps = std::process::Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command",
               "Add-Type -AssemblyName System.IO.Compression.FileSystem; [System.IO.Compression.ZipFile]::ExtractToDirectory($env:TRN_ZIP, $env:TRN_STAGE)"])
        .env("TRN_ZIP", zip_path)
        .env("TRN_STAGE", stage_dir)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("Failed to extract archive: {e}"))?;
    if !ps.success() {
        return Err(format!("Archive extraction exited with {ps}"));
    }
    Ok(())
}

/// Downloads or copies a TRANINC feed zip, verifies its SHA-256 digest, unpacks it into `update_dir/stage`,
/// and returns the staged folder containing `sharex.exe`.
#[cfg(windows)]
pub fn stage_traninc_update(
    pkg: &TranincFeedPackage,
    job: &Job,
    update_dir: &std::path::Path,
    timeout: Duration,
) -> Result<std::path::PathBuf, String> {
    if !is_sha256_hex(&pkg.sha256) {
        return Err("Update feed is missing a valid SHA-256 checksum.".into());
    }
    if pkg.zip_source.is_empty() {
        return Err("Update feed does not specify a release zip.".into());
    }
    let bytes = if is_web_address(&pkg.zip_source) {
        if !is_allowed_feed_url(&pkg.zip_source) {
            return Err(format!("Update package URL must be https: {}", pkg.zip_source));
        }
        let response = http::send_with_timeout(job, Method::Get, &pkg.zip_source, &[], Body::None, Some(timeout))
            .map_err(|e| format!("Download failed: {e:#}"))?;
        if !response.is_success() {
            return Err(format!("Download failed: HTTP {}", response.status));
        }
        response.bytes
    } else {
        std::fs::read(&pkg.zip_source).map_err(|e| format!("Reading {} failed: {e}", pkg.zip_source))?
    };

    let actual = sha256_hex(&bytes);
    if !actual.eq_ignore_ascii_case(&pkg.sha256) {
        return Err(format!("SHA-256 mismatch: expected {}, got {actual}", pkg.sha256));
    }

    let stage_dir = update_dir.join("stage");
    let _ = std::fs::remove_dir_all(&stage_dir);
    std::fs::create_dir_all(&stage_dir).map_err(|e| format!("Creating staging folder failed: {e}"))?;
    let zip_path = update_dir.join("update.zip");
    std::fs::write(&zip_path, &bytes).map_err(|e| format!("Writing staging zip failed: {e}"))?;
    let extract_res = extract_zip_windows(&zip_path, &stage_dir);
    let _ = std::fs::remove_file(&zip_path);
    extract_res?;

    find_staged_program_root(&stage_dir)
        .ok_or_else(|| "Staged update archive does not contain sharex.exe.".to_string())
}

#[cfg(windows)]
fn launch_apply_script(update_dir: &std::path::Path, staged_root: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let exe = std::env::current_exe().map_err(|e| format!("Cannot locate sharex.exe: {e}"))?;
    let app_dir = exe.parent().ok_or_else(|| "Cannot locate application directory.".to_string())?;
    let script_path = update_dir.join("apply-update.cmd");
    std::fs::write(&script_path, build_apply_script()).map_err(|e| format!("Writing apply script failed: {e}"))?;
    let restart_args = if app_dir.join("Portable").exists() { "-portable" } else { "" };
    let cmd = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".to_string());
    let arg_line = format!("/d /s /c \"\"{}\"", script_path.to_string_lossy());
    std::process::Command::new(cmd)
        .raw_arg(format!("{arg_line}\""))
        .current_dir(update_dir)
        .env("TRN_PID", std::process::id().to_string())
        .env("TRN_SRC", staged_root.to_string_lossy().trim_end_matches(['\\', '/']))
        .env("TRN_STAGE", update_dir.join("stage"))
        .env("TRN_DST", app_dir.to_string_lossy().trim_end_matches(['\\', '/']))
        .env("TRN_ARGS", restart_args)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Starting update script failed: {e}"))?;
    Ok(())
}

fn cached_self_update_package(version: &str) -> Option<TranincFeedPackage> {
    LAST_TRANINC_PACKAGE
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .filter(|p| p.version == version && is_sha256_hex(&p.sha256) && !p.zip_source.is_empty())
}

/// Checks a TRANINC `latest.json` feed from an HTTPS URL (or loopback HTTP) or a local/UNC file path.
pub fn check_traninc_feed(feed_location: &str, job: &Job, current: &str, timeout: Duration) -> UpdateStatus {
    let Some(current) = Version::parse(current) else {
        log::warn!("update check: this build's version {current:?} is not a version");
        return UpdateStatus::Failed;
    };
    let text = if is_web_address(feed_location) {
        if !is_allowed_feed_url(feed_location) {
            log::warn!("update check rejected non-https feed: {feed_location}");
            return UpdateStatus::Failed;
        }
        let headers = [("Accept".to_string(), "application/json".to_string())];
        let response = match http::send_with_timeout(job, Method::Get, feed_location, &headers, Body::None, Some(timeout)) {
            Ok(response) => response,
            Err(e) => {
                log::info!("TRANINC update feed check failed: {e:#}");
                return UpdateStatus::Failed;
            }
        };
        if !response.is_success() {
            log::info!("TRANINC update feed check failed: HTTP {}", response.status);
            return UpdateStatus::Failed;
        }
        response.text
    } else {
        match std::fs::read_to_string(feed_location) {
            Ok(s) => s,
            Err(e) => {
                log::info!("TRANINC update feed file read failed ({feed_location}): {e}");
                return UpdateStatus::Failed;
            }
        }
    };
    let Some(release) = parse_traninc_feed(&text, feed_location) else {
        log::info!("TRANINC update feed is not valid JSON");
        return UpdateStatus::Failed;
    };
    if let Some(pkg) = parse_traninc_feed_package(&text, feed_location) {
        if let Ok(mut guard) = LAST_TRANINC_PACKAGE.lock() {
            *guard = Some(pkg);
        }
    }
    match release.version() {
        Some(v) if v > current => UpdateStatus::Available(release),
        Some(_) => UpdateStatus::UpToDate,
        None => UpdateStatus::Failed,
    }
}

async fn check_traninc_feed_on_thread(feed_location: String, job: Job, current: String, timeout: Duration) -> UpdateStatus {
    let (sender, receiver) = async_channel::bounded(1);
    let spawned = std::thread::Builder::new().name("traninc-update-check".into()).spawn(move || {
        let _ = sender.send_blocking(check_traninc_feed(&feed_location, &job, &current, timeout));
    });
    if spawned.is_err() {
        return UpdateStatus::Failed;
    }
    receiver.recv().await.unwrap_or(UpdateStatus::Failed)
}

/// Runs a check with the app's proxy and update channel off the UI thread and hands the status to `done` on it.
///
/// TRANINC: reads `UpdateFeed.txt` beside `sharex.exe` (`latest.json` on HTTPS or shared folder) so
/// upstream ShareX-Rust releases on GitHub are never offered over this fork. When no `UpdateFeed.txt`
/// is present, reports `UpToDate` without contacting the network.
pub fn check_in_background(cx: &mut App, done: impl FnOnce(UpdateStatus, &mut App) + 'static) {
    // `SystemOptions.DisableUpdateCheck`, read before every request: nothing is sent and `done` never runs.
    let Some((job, _pre)) = check_request(&AppState::get(cx).config) else {
        return;
    };
    let Some(feed_location) = configured_feed_location() else {
        done(UpdateStatus::UpToDate, cx);
        return;
    };
    cx.spawn(async move |cx| {
        let status = check_traninc_feed_on_thread(feed_location, job, CURRENT_VERSION.to_string(), TIMEOUT).await;
        cx.update(|cx| done(status, cx));
    })
    .detach();
}

/// `GitHubUpdateManager.UpdateCheckInterval`.
const AUTO_CHECK_INTERVAL: Duration = Duration::from_secs(60 * 60);

/// `AllowAutoUpdate = !SystemOptions.DisableUpdateCheck && AutoCheckUpdate`.
fn should_auto_check(config: &sharex_core::settings::ApplicationConfig) -> bool {
    !config.disable_update_check() && config.auto_check_update
}

/// `GitHubUpdateManager`'s timer and state for this run.
#[derive(Default)]
struct AutoUpdate {
    /// Which timer runs; a timer whose number is no longer this one stops at its next tick (`Dispose`).
    timer: u64,
    running: bool,
    /// `AutoUpdateEnabled = false`: an update window the timer opened was closed without opening the release page,
    /// so the timer opens no other one this run.
    declined: bool,
    /// `firstUpdateCheck` is over: later update windows open without taking the focus (`ShowActivated`).
    checked_once: bool,
}
impl gpui::Global for AutoUpdate {}

/// `ConfigureAutoUpdate` at startup, and again whenever the settings change (`ApplicationSettingsRuntime.Apply`):
/// with `AutoCheckUpdate` on, a check now and then every hour, in the background. Silent when up to date or offline;
/// a newer version opens the update window.
pub fn auto_check(cx: &mut App) {
    configure_auto_check(cx);
    let mut allowed = should_auto_check(&AppState::get(cx).config);
    cx.observe_global::<AppState>(move |cx| {
        let now = should_auto_check(&AppState::get(cx).config);
        if now != allowed {
            allowed = now;
            configure_auto_check(cx);
        }
    })
    .detach();
}

fn configure_auto_check(cx: &mut App) {
    let allowed = should_auto_check(&AppState::get(cx).config);
    let state = cx.default_global::<AutoUpdate>();
    if !allowed {
        state.running = false;
        state.timer += 1;
        return;
    }
    if state.running {
        return;
    }
    state.running = true;
    state.timer += 1;
    let timer = state.timer;
    cx.spawn(async move |cx| {
        loop {
            let current = cx.update(|cx| cx.try_global::<AutoUpdate>().is_some_and(|s| s.timer == timer));
            if !current {
                break;
            }
            cx.update(timer_tick);
            cx.background_executor().timer(AUTO_CHECK_INTERVAL).await;
        }
    })
    .detach();
}

/// `TimerCallback`: a check, unless the person declined an update this run or the update window is open.
fn timer_tick(cx: &mut App) {
    if cx.global::<AutoUpdate>().declined || update_window_open(cx) {
        return;
    }
    check_in_background(cx, |status, cx| {
        let activate = !cx.global::<AutoUpdate>().checked_once;
        cx.global_mut::<AutoUpdate>().checked_once = true;
        if let UpdateStatus::Available(release) = status
            && !cx.global::<AutoUpdate>().declined
        {
            open_window(release, Opener::Timer { activate }, cx);
        }
    });
}

/// Whether the update window is open (`UpdateMessageWindow.IsOpen`). A handle to a closed window fails to update.
fn update_window_open(cx: &mut App) -> bool {
    match cx.try_global::<OpenUpdateWindow>().and_then(|w| w.0) {
        Some(handle) => handle.update(cx, |_, _, _| ()).is_ok(),
        None => false,
    }
}

/// Who opens the update window.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Opener {
    /// The About window's link: activated, and closing it changes nothing.
    Person,
    /// The hourly check (`StartAsync(updateChecker, firstUpdateCheck)`): only the first one takes the focus, and closing
    /// it without opening the release page stops the checks for this run.
    Timer { activate: bool },
}

impl Opener {
    /// Whether the window takes the focus (`ShowActivated`).
    fn takes_focus(self) -> bool {
        self != Opener::Timer { activate: false }
    }
}

/// The text of the Current/Latest version lines (`UpdateMessageWindow.BuildMessage`).
pub fn version_lines(current: &str, release: &Release) -> (String, String) {
    let latest = release.version().map(|v| v.to_string()).unwrap_or_else(|| sanitize(&release.tag_name));
    let mut latest_line = format!("{}: {latest}", tr(h::UpdateMessageBox_UpdateMessageBox_LatestVersion));
    if release.prerelease || release.version().is_some_and(|v| v.is_pre_release()) {
        latest_line.push_str(&format!(" ({})", tr(h::UpdateChannel_PreRelease)));
    }
    (format!("{}: {}", tr(h::UpdateMessageBox_UpdateMessageBox_CurrentVersion), sanitize(current)), latest_line)
}

/// Opens the update window for `release`: the versions, the release notes and a button that opens the release page
/// in the browser.
pub fn show(release: Release, cx: &mut App) {
    open_window(release, Opener::Person, cx);
}

fn open_window(release: Release, opener: Opener, cx: &mut App) {
    let activate = opener.takes_focus();
    // One update window at a time (`UpdateMessageWindow.IsOpen`): the startup check and the About link share it. A
    // handle to a closed window fails to update, which counts as closed.
    cx.default_global::<OpenUpdateWindow>();
    if let Some(handle) = cx.global::<OpenUpdateWindow>().0
        && handle.update(cx, |_, window, _| if activate { window.activate_window() }).is_ok()
    {
        return;
    }
    cx.global_mut::<OpenUpdateWindow>().0 = None;
    let Some(opening) = sharex_ui::single_window::begin_with("update window", cx, move |window: &gpui::WindowHandle<UpdateWindow>, cx| {
        if activate {
            sharex_ui::single_window::OpenedWindow::activate(window, cx);
        }
    }) else {
        return;
    };
    // `Width="400"`, `SizeToContent="Height"`, `CanResize="False"`, `CenterScreen`: it opens at a guess and fits
    // its height to the content on the first frame.
    let bounds = sharex_ui::window_place::centered(None, size(px(WIDTH), px(300.0)), cx);
    let title = SharedString::from(tr(h::UpdateMessageBox_UpdateMessageBox_update_is_available));
    let options = gpui::WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
        titlebar: Some(gpui::TitlebarOptions { title: Some(title.clone()), appears_transparent: false, traffic_light_position: None }),
        is_resizable: false,
        app_id: Some("ShareX".into()),
        focus: activate,
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        window.set_window_title(&title);
        if activate {
            window.activate_window();
        }
        // Kept as the window opens, so that a second request finds it.
        cx.global_mut::<OpenUpdateWindow>().0 = window.window_handle().downcast::<UpdateWindow>();
        cx.new(|cx| {
            if matches!(opener, Opener::Timer { .. }) {
                // `if (StartAsync(...) == DialogResult.No) AutoUpdateEnabled = false`: closed any way but Open release page.
                cx.on_release(|this: &mut UpdateWindow, cx| {
                    if !this.opened_release_page {
                        cx.default_global::<AutoUpdate>().declined = true;
                    }
                })
                .detach();
            }
            UpdateWindow {
                opened_release_page: false,
                updating: false,
                release,
                focus: sharex_ui::focus::initial_focus(window, cx),
                height: Rc::new(Cell::new(0.0)),
                fit: Rc::new(RefCell::new(Fit::default())),
            }
        })
    });
    opening.detached(opened, "update window", cx);
}

/// The open update window.
#[derive(Default)]
struct OpenUpdateWindow(Option<gpui::WindowHandle<UpdateWindow>>);
impl gpui::Global for OpenUpdateWindow {}

/// `UpdateMessageWindow`'s `Width`.
const WIDTH: f32 = 400.0;
/// The release notes (this app's own addition, D024) scroll past this height, so a long changelog doesn't make the
/// window as tall as the screen.
const NOTES_MAX_HEIGHT: f32 = 240.0;

struct UpdateWindow {
    /// Open release page was clicked (`DialogResult.Yes`).
    opened_release_page: bool,
    /// True while a TRANINC feed zip is downloading/verifying on Windows.
    updating: bool,
    release: Release,
    focus: FocusHandle,
    /// The content's natural height, measured each frame, and the window fitted to it.
    height: Rc<Cell<f32>>,
    fit: Rc<RefCell<Fit>>,
}

impl Render for UpdateWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        sharex_ui::border::set_scale(window);
        let notes_scroll = sharex_ui::focus::keyed_scroll("update-notes", window, cx);
        let theme = Theme::get(cx);
        let (p, font_family, lh) = (theme.palette.clone(), theme.font_family, theme.line_height);
        let (current, latest) = version_lines(CURRENT_VERSION, &self.release);
        let url = if configured_feed_location().is_some() && !self.release.html_url.is_empty() {
            self.release.html_url.clone()
        } else {
            self.release.page_url()
        };
        let (notes, cut) = display_notes(&self.release.body);
        // The heading row (`Grid ColumnDefinitions="Auto,*" ColumnSpacing="10"`): the download icon (21) in a 42x42
        // `Background.Panel` box with radius 6, and `HeaderText` at 20, SemiBold, in `Accent.Text`, wrapping.
        let header = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .size(px(42.0))
                    .flex_none()
                    .rounded(px(6.0))
                    .bg(hsla(p.background_panel))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(i::DOWNLOAD, 21.0, p.accent_icon)),
            )
            .child(text_block(20.0, lh).flex_1().min_w_0().text_color(hsla(p.accent_text)).child(sharex_ui::line_text::wrapping(tr(h::UpdateMessageWindow_Header))));
        // `Border.message-card` (`Background.Panel`, 1px border, radius 6, padding 14) with a `StackPanel Spacing="18"`:
        // the versions as the message (15, Normal), then this app's release notes, which scroll when long.
        let notes_part = (!notes.is_empty() || cut).then(|| {
            div()
                .id("update-notes")
                .max_h(px(NOTES_MAX_HEIGHT))
                .overflow_y_scroll()
                .track_scroll(&notes_scroll)
                .flex()
                .flex_col()
                .gap(px(6.0))
                .when(!notes.is_empty(), |d| {
                    d.child(content_text(div()).font_weight(FontWeight::NORMAL).text_color(hsla(p.text_secondary)).whitespace_normal().child(notes.clone()))
                })
                .when(cut, |d| d.child(content_text(div()).font_weight(FontWeight::NORMAL).text_color(hsla(p.text_secondary)).child(tr(m::UpdateMessageWindow_NotesCut))))
                .vertical_scroll_bar(&notes_scroll, cx)
        });
        let body = div()
            .p(px(14.0))
            .bg(hsla(p.background_panel))
            .scaled_border(1.0)
            .border_color(hsla(p.border))
            .rounded(px(6.0))
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(text_block(15.0, lh).font_weight(FontWeight::NORMAL).child(format!("{current}\n{latest}")))
            .children(notes_part);
        let self_pkg = if cfg!(windows) { cached_self_update_package(&self.release.tag_name) } else { None };
        let vi = sharex_l10n::language().starts_with("vi");
        let action_label: &str = if self.updating {
            if vi { "Đang cập nhật..." } else { "Updating..." }
        } else if self_pkg.is_some() {
            if vi { "Cập nhật" } else { "Update" }
        } else {
            tr(m::UpdateMessageWindow_OpenReleasePage)
        };
        let enabled = !self.updating;
        // `StackPanel Orientation="Horizontal" Spacing="7" HorizontalAlignment="Right"`.
        let footer = div()
            .flex()
            .justify_end()
            .gap(px(7.0))
            .child(
                content_text(dialog_button("open-release", action_label, 96.0, true, enabled, &p)).when(enabled, |d| {
                    d.on_click(cx.listener(move |this, _, window, cx| {
                        this.opened_release_page = true;
                        #[cfg(windows)]
                        if let Some(pkg) = self_pkg.clone() {
                            this.updating = true;
                            cx.notify();
                            let job = Job { proxy: crate::upload::job_proxy(&AppState::get(cx).config), ..Default::default() };
                            let update_dir = std::env::temp_dir().join("TRANINC-update");
                            let (tx, rx) = async_channel::bounded(1);
                            std::thread::Builder::new()
                                .name("traninc-self-update".into())
                                .spawn(move || {
                                    let res = stage_traninc_update(&pkg, &job, &update_dir, Duration::from_secs(120))
                                        .and_then(|root| launch_apply_script(&update_dir, &root));
                                    let _ = tx.send_blocking(res);
                                })
                                .ok();
                            cx.spawn_in(window, async move |view, cx| {
                                let res = rx.recv().await.unwrap_or_else(|e| Err(format!("Update worker ended: {e}")));
                                let _ = view.update_in(cx, |this, _, cx| match res {
                                    Ok(()) => cx.quit(),
                                    Err(err) => {
                                        this.updating = false;
                                        cx.notify();
                                        let vi = sharex_l10n::language().starts_with("vi");
                                        let title = if vi { "Cập nhật không thành công" } else { "Update failed" };
                                        let prefix = if vi {
                                            "Không cập nhật được. ShareX vẫn chạy bản hiện tại.\n\n"
                                        } else {
                                            "The update failed. ShareX keeps running the current version.\n\n"
                                        };
                                        let mb = crate::message_box::MessageBox::new(format!("{prefix}{err}"), title, crate::message_box::Buttons::Ok)
                                            .icon(crate::message_box::Icon::Warning);
                                        crate::message_box::show_over_active(mb, |_, _, _| {}, cx);
                                    }
                                });
                            })
                            .detach();
                            return;
                        }
                        crate::menus::open_url(&url);
                        close(window, cx);
                    }))
                }),
            )
            .child(content_text(dialog_button("close", tr(h::OutputBoxWindow_Close), 96.0, false, true, &p)).on_click(cx.listener(|_, _, window, cx| close(window, cx))));
        let height = self.height.clone();
        let fit = self.fit.clone();
        div()
            .id("update-dialog")
            .track_focus(&self.focus)
            .map(sharex_ui::focus::tab_navigation)
            .size_full()
            .text_font(font_family)
            .text_size(px(13.0))
            .line_height(gpui::relative(lh))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(hsla(p.text))
            .bg(hsla(p.background_main))
            .on_key_down(cx.listener(|_, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key.as_str() == "escape" {
                    close(window, cx);
                }
            }))
            // `Grid RowDefinitions="Auto,Auto,Auto" RowSpacing="14" Margin="18"`.
            .child(
                div()
                    .relative()
                    .p(px(18.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(measure(self.height.clone()))
                    .child(header)
                    .child(body)
                    .child(footer)
                    .child(
                        gpui::canvas(
                            move |_, window, _| {
                                let h = height.get();
                                let fit = fit.clone();
                                if h > 0.0 && fit.borrow().needs(h, window) {
                                    window.on_next_frame(move |window, cx| fit_window(&fit, h, Placement::CenterScreen, window, cx));
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .inset_0(),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn only_the_first_hourly_update_window_takes_the_focus() {
        assert!(Opener::Person.takes_focus());
        assert!(Opener::Timer { activate: true }.takes_focus());
        assert!(!Opener::Timer { activate: false }.takes_focus());
        assert_eq!(AUTO_CHECK_INTERVAL, Duration::from_secs(3600));
    }

    const T: Duration = Duration::from_secs(5);

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(v("18.0.1") < v("18.0.2"));
        assert!(v("18.0.10") > v("18.0.9"));
        assert!(v("1.2") == v("1.2.0"));
        assert!(v("2.0") > v("1.99.99"));
        assert!(v("0.1.0") < v("0.1.0.1"));
    }

    #[test]
    fn a_v_prefix_and_build_metadata_are_ignored() {
        assert_eq!(v("v1.2.3"), v("1.2.3"));
        assert_eq!(v("V1.2.3+abc"), v("1.2.3"));
        assert_eq!(v("v1.2.3").to_string(), "1.2.3");
    }

    #[test]
    fn pre_releases_sort_below_their_release() {
        assert!(v("1.0.0-rc.1") < v("1.0.0"));
        assert!(v("1.0.0-alpha") < v("1.0.0-beta"));
        assert!(v("1.0.0-rc.2") < v("1.0.0-rc.10"));
        assert!(v("1.0.0-rc") < v("1.0.0-rc.1"));
        assert!(v("1.0.0-rc.1") > v("0.9.9"));
        assert!(v("1.0.0-1") < v("1.0.0-alpha"));
        assert!(v("1.0.0-rc.1").is_pre_release());
        assert_eq!(v("1.0.0-rc.1").to_string(), "1.0.0-rc.1");
    }

    #[test]
    fn malformed_versions_are_refused() {
        for bad in ["", "v", "abc", "1..2", "1.2.x", "1.2.3.4.5", "-1", "1.0-", "nightly-2026", "1,2"] {
            assert_eq!(Version::parse(bad), None, "{bad:?}");
        }
    }

    const FIXTURE: &str = r#"[
        {"tag_name":"v0.3.0-rc.1","html_url":"https://github.com/ShareX/ShareX-Rust/releases/tag/v0.3.0-rc.1","body":"RC notes","prerelease":true,"draft":false,"published_at":"2026-12-03T10:00:00Z"},
        {"tag_name":"v0.9.0","html_url":"https://github.com/ShareX/ShareX-Rust/releases/tag/v0.9.0","body":"Draft","prerelease":false,"draft":true,"published_at":null},
        {"tag_name":"v0.2.0","html_url":"https://github.com/ShareX/ShareX-Rust/releases/tag/v0.2.0","body":"- Added things\n- Fixed things","prerelease":false,"draft":false,"published_at":"2026-12-01T10:00:00Z"},
        {"tag_name":"nightly","html_url":"https://github.com/ShareX/ShareX-Rust/releases/tag/nightly","body":null,"prerelease":false,"draft":false},
        {"tag_name":"v0.1.0","html_url":"https://github.com/ShareX/ShareX-Rust/releases/tag/v0.1.0","body":"","prerelease":false,"draft":false,"published_at":"2026-11-01T10:00:00Z"},
        {"html_url":"https://example.com/no-tag"}
    ]"#;

    #[test]
    fn releases_are_parsed_from_the_api() {
        let releases = parse_releases(FIXTURE).unwrap();
        assert_eq!(releases.len(), 5);
        assert_eq!(releases[0].tag_name, "v0.3.0-rc.1");
        assert!(releases[0].prerelease);
        assert!(releases[1].draft);
        assert_eq!(releases[1].published_at, "");
        assert_eq!(releases[2].body, "- Added things\n- Fixed things");
        assert_eq!(releases[3].body, "");
        assert_eq!(parse_releases("{}"), None);
        assert_eq!(parse_releases("not json"), None);
        assert_eq!(parse_releases("[]"), Some(vec![]));
    }

    #[test]
    fn the_release_page_is_built_from_the_tag_and_ignores_the_response() {
        assert_eq!(release_page_url("v0.2.0"), "https://github.com/ShareX/ShareX-Rust/releases/tag/v0.2.0");
        assert_eq!(release_page_url("v0.2.0-rc.1"), "https://github.com/ShareX/ShareX-Rust/releases/tag/v0.2.0-rc.1");
        assert_eq!(release_page_url("a/b?c#d@e"), "https://github.com/ShareX/ShareX-Rust/releases/tag/a%2Fb%3Fc%23d%40e");
        for html_url in [
            "https://github.com.evil.example/ShareX/ShareX-Rust/releases/tag/v0.2.0",
            "http://github.com/ShareX/ShareX-Rust/releases/tag/v0.2.0",
            "file:///etc/passwd",
            "https://user:pw@github.com/x",
            "https://github.com:444/x",
        ] {
            let json = format!(r#"[{{"tag_name":"v0.2.0","html_url":"{html_url}","body":"","prerelease":false,"draft":false}}]"#);
            let release = newest_update(&parse_releases(&json).unwrap(), &v("0.1.0"), false).unwrap();
            assert_eq!(release.page_url(), "https://github.com/ShareX/ShareX-Rust/releases/tag/v0.2.0");
        }
    }

    #[test]
    fn c_sharp_tags_are_never_offered() {
        let json = r#"[{"tag_name":"v22.4.0","html_url":"","prerelease":false,"draft":false},{"tag_name":"v8.0.0","html_url":"","prerelease":false,"draft":false},{"tag_name":"v0.2.0","html_url":"","prerelease":false,"draft":false}]"#;
        let releases = parse_releases(json).unwrap();
        assert_eq!(newest_update(&releases, &v("0.1.0"), true).unwrap().tag_name, "v0.2.0");
        assert_eq!(newest_update(&releases, &v("0.2.0"), true), None);
        assert_eq!(newest_update(&releases[..2], &v("0.1.0"), true), None);
    }

    #[test]
    fn control_and_bidi_characters_are_stripped() {
        assert_eq!(sanitize("a\u{202E}b\u{0007}c\r\nd\te\u{200B}f\u{2066}g\u{FEFF}"), "abc\nd\tefg");
        assert_eq!(Version::parse("1.0.0-rc\u{202E}1"), None);
        let release = Release { tag_name: "x\u{202E}y\u{0001}".into(), html_url: String::new(), body: String::new(), prerelease: false, draft: false, published_at: String::new() };
        assert_eq!(version_lines("0.1.0", &release).1, "Latest version: xy");
    }

    #[test]
    fn long_notes_are_cut() {
        let (notes, cut) = display_notes(" short \u{202E}notes ");
        assert_eq!((notes.as_str(), cut), ("short notes", false));
        let long = "é".repeat(MAX_NOTES_CHARS + 50);
        let (notes, cut) = display_notes(&long);
        assert!(cut);
        assert_eq!(notes.chars().count(), MAX_NOTES_CHARS);
        let exact = "x".repeat(MAX_NOTES_CHARS);
        assert!(!display_notes(&exact).1);
    }

    #[test]
    fn the_newest_release_wins_and_drafts_and_odd_tags_are_skipped() {
        let releases = parse_releases(FIXTURE).unwrap();
        let found = newest_update(&releases, &v("0.1.0"), false).unwrap();
        assert_eq!(found.tag_name, "v0.2.0");
        assert_eq!(newest_update(&releases, &v("0.2.0"), false), None);
        assert_eq!(newest_update(&releases, &v("0.2.0"), true).unwrap().tag_name, "v0.3.0-rc.1");
        assert_eq!(newest_update(&releases, &v("0.3.0"), true), None);
        assert_eq!(newest_update(&[], &v("0.1.0"), true), None);
    }

    /// Serves `responses` one per connection on a local port; the thread ends after the last.
    fn serve(responses: Vec<String>, delay: Duration) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for response in responses {
                let Ok((mut stream, _)) = listener.accept() else { break };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                requests.push(String::from_utf8_lossy(&buf[..n]).into_owned());
                std::thread::sleep(delay);
                let _ = stream.write_all(response.as_bytes());
            }
            requests
        });
        (base, handle)
    }

    fn ok(body: &str) -> String {
        format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    #[test]
    fn check_finds_an_update_on_a_fake_server() {
        let (base, server) = serve(vec![ok(FIXTURE)], Duration::ZERO);
        let status = check(&base, &Job::default(), "0.1.0", false, T);
        match status {
            UpdateStatus::Available(release) => assert_eq!(release.tag_name, "v0.2.0"),
            other => panic!("{other:?}"),
        }
        let requests = server.join().unwrap();
        assert!(requests[0].starts_with("GET /repos/ShareX/ShareX-Rust/releases"), "{}", requests[0]);
        assert!(requests[0].to_ascii_lowercase().contains("accept: application/vnd.github+json"));
    }

    #[test]
    fn disable_update_check_stops_the_startup_check() {
        let mut config = sharex_core::settings::ApplicationConfig::default();
        // A machine whose registry sets the `DisableUpdateCheck` policy never allows the check.
        if !sharex_core::sys::disable_update_check_policy() {
            assert!(should_auto_check(&config));
        }
        config.auto_check_update = false;
        assert!(!should_auto_check(&config));
        let disabled: sharex_core::settings::ApplicationConfig =
            serde_json::from_str(r#"{"AutoCheckUpdate":true,"DisableUpdateCheck":true}"#).unwrap();
        assert!(!should_auto_check(&disabled));
    }

    #[test]
    fn disable_update_check_stops_check_request() {
        let config = sharex_core::settings::ApplicationConfig::default();
        // A machine whose registry sets the `DisableUpdateCheck` policy never makes the request.
        if !sharex_core::sys::disable_update_check_policy() {
            assert!(check_request(&config).is_some());
        }
        let disabled: sharex_core::settings::ApplicationConfig =
            serde_json::from_str(r#"{"DisableUpdateCheck":true}"#).unwrap();
        assert!(check_request(&disabled).is_none());
    }

    #[test]
    fn check_reports_up_to_date_and_failures() {
        let (base, server) = serve(vec![ok(FIXTURE)], Duration::ZERO);
        assert_eq!(check(&base, &Job::default(), "0.2.0", false, T), UpdateStatus::UpToDate);
        server.join().unwrap();

        let rate_limited = "HTTP/1.1 403 Forbidden\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}".to_string();
        let (base, server) = serve(vec![rate_limited], Duration::ZERO);
        assert_eq!(check(&base, &Job::default(), "0.1.0", false, T), UpdateStatus::Failed);
        server.join().unwrap();

        let (base, server) = serve(vec![ok("<html>")], Duration::ZERO);
        assert_eq!(check(&base, &Job::default(), "0.1.0", false, T), UpdateStatus::Failed);
        server.join().unwrap();

        // Nothing listening: offline.
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", closed.local_addr().unwrap());
        drop(closed);
        assert_eq!(check(&base, &Job::default(), "0.1.0", false, T), UpdateStatus::Failed);
        assert_eq!(check(&base, &Job::default(), "not a version", false, T), UpdateStatus::Failed);
    }

    #[test]
    fn a_server_that_never_answers_fails_within_the_timeout_and_frees_the_thread() {
        // Accepts and holds the connection without a byte back.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let holder = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            std::thread::sleep(Duration::from_secs(3));
            drop(stream);
        });
        let (done, finished) = std::sync::mpsc::channel();
        let started = std::time::Instant::now();
        let worker = std::thread::spawn(move || {
            let status = check(&base, &Job::default(), "0.1.0", false, Duration::from_millis(300));
            let _ = done.send(status);
        });
        let status = finished.recv_timeout(Duration::from_secs(2)).expect("the check did not end");
        assert_eq!(status, UpdateStatus::Failed);
        assert!(started.elapsed() < Duration::from_millis(2000), "{:?}", started.elapsed());
        // The worker thread itself ends, not only the answer.
        worker.join().unwrap();
        holder.join().unwrap();
    }

    #[test]
    fn the_pre_release_channel_includes_pre_releases() {
        assert!(include_pre_release(UpdateChannel::PreRelease));
        assert!(!include_pre_release(UpdateChannel::Release));
    }

    #[test]
    fn the_version_lines_name_the_pre_release_channel() {
        let releases = parse_releases(FIXTURE).unwrap();
        let (current, latest) = version_lines("0.1.0", &releases[0]);
        assert_eq!(current, "Current version: 0.1.0");
        assert_eq!(latest, "Latest version: 0.3.0-rc.1 (Pre-release)");
        let (_, latest) = version_lines("0.1.0", &releases[2]);
        assert_eq!(latest, "Latest version: 0.2.0");
    }

    #[test]
    fn this_build_has_a_version() {
        assert!(Version::parse(CURRENT_VERSION).is_some());
    }

    #[test]
    fn traninc_update_feed_reads_comments_and_validates_urls() {
        let dir = std::env::temp_dir().join(format!("traninc-feed-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(
            dir.join(UPDATE_FEED_FILE),
            "# comment line\n\n  https://updates.example.com/traninc/latest.json  \n# trailing\n",
        )
        .unwrap();
        assert_eq!(
            read_feed_location(&dir).as_deref(),
            Some("https://updates.example.com/traninc/latest.json")
        );
        let _ = std::fs::remove_dir_all(&dir);

        assert!(is_allowed_feed_url("https://updates.example.com/latest.json"));
        assert!(is_allowed_feed_url("http://127.0.0.1:8080/latest.json"));
        assert!(is_allowed_feed_url("http://localhost/latest.json"));
        assert!(!is_allowed_feed_url("http://updates.example.com/latest.json"));
    }

    #[test]
    fn traninc_feed_checks_http_and_local_folder_feeds() {
        let feed_json = r#"{"version":"0.3.0","file":"TRANINC-P2-portable.zip","sha256":"abc","notes":"Scrolling capture P2","date":"2026-12-19"}"#;

        // Loopback HTTP feed
        let (base, server) = serve(vec![ok(feed_json)], Duration::ZERO);
        let feed_url = format!("{base}/traninc/latest.json");
        match check_traninc_feed(&feed_url, &Job::default(), "0.2.0", T) {
            UpdateStatus::Available(r) => {
                assert_eq!(r.tag_name, "0.3.0");
                assert_eq!(r.body, "Scrolling capture P2");
                assert_eq!(r.html_url, format!("{base}/traninc/TRANINC-P2-portable.zip"));
            }
            other => panic!("expected Available, got {other:?}"),
        }
        server.join().unwrap();

        // Local/shared folder feed
        let dir = std::env::temp_dir().join(format!("traninc-local-feed-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("latest.json");
        std::fs::write(&path, feed_json).unwrap();
        let path_str = path.to_string_lossy().into_owned();
        match check_traninc_feed(&path_str, &Job::default(), "0.2.0", T) {
            UpdateStatus::Available(r) => {
                assert_eq!(r.tag_name, "0.3.0");
                assert_eq!(r.html_url, dir.to_string_lossy());
            }
            other => panic!("expected Available from local feed, got {other:?}"),
        }
        assert_eq!(check_traninc_feed(&path_str, &Job::default(), "0.3.0", T), UpdateStatus::UpToDate);
        let _ = std::fs::remove_dir_all(&dir);

        // Plain remote HTTP is rejected
        assert_eq!(
            check_traninc_feed("http://example.com/latest.json", &Job::default(), "0.2.0", T),
            UpdateStatus::Failed
        );
    }

    #[test]
    fn sha256_hex_matches_rfc6234_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(&vec![b'a'; 1000]),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
    }

    #[test]
    fn apply_script_and_staged_root_detection_preserve_settings() {
        let script = build_apply_script();
        assert!(script.contains("robocopy \"%TRN_SRC%\" \"%TRN_DST%\" /E"));
        assert!(!script.contains("/PURGE") && !script.contains("/MIR"));
        assert!(script.contains("sharex.exe"));

        let root = std::env::temp_dir().join(format!("traninc-stage-test-{}", std::process::id()));
        let nested = root.join("TRANINC-P2-portable");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&nested).unwrap();
        assert!(find_staged_program_root(&root).is_none());
        std::fs::write(nested.join("sharex.exe"), b"stub").unwrap();
        assert_eq!(find_staged_program_root(&root).as_deref(), Some(nested.as_path()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn stage_traninc_update_verifies_sha256_and_unpacks_real_zip() {
        let base = std::env::temp_dir().join(format!("traninc-e2e-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let src_dir = base.join("pkg").join("TRANINC-Test-portable");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::write(src_dir.join("sharex.exe"), b"MZ-traninc-test-binary").unwrap();
        std::fs::write(src_dir.join("Portable"), b"").unwrap();

        let zip_path = base.join("TRANINC-Test-portable.zip");
        // Create a real zip archive using built-in Windows tar.exe -a -c -f.
        let status = std::process::Command::new("tar.exe")
            .args(["-a", "-c", "-f"])
            .arg(&zip_path)
            .arg("-C")
            .arg(base.join("pkg"))
            .arg("TRANINC-Test-portable")
            .status()
            .expect("tar.exe available on Windows 10/11");
        assert!(status.success(), "creating test zip failed");

        let zip_bytes = std::fs::read(&zip_path).unwrap();
        let good_sha = sha256_hex(&zip_bytes);
        let update_dir = base.join("work");
        std::fs::create_dir_all(&update_dir).unwrap();

        // 1. Tampered SHA-256 must be rejected before unpacking.
        let bad_pkg = TranincFeedPackage {
            version: "0.3.0".into(),
            zip_source: zip_path.to_string_lossy().into_owned(),
            sha256: "0".repeat(64),
            notes: String::new(),
            date: String::new(),
        };
        let err = stage_traninc_update(&bad_pkg, &Job::default(), &update_dir, T).unwrap_err();
        assert!(err.contains("SHA-256 mismatch"), "unexpected error: {err}");

        // 2. Valid local zip verifies SHA-256, extracts cleanly, and locates sharex.exe.
        let good_pkg = TranincFeedPackage { sha256: good_sha, ..bad_pkg };
        let staged_root = stage_traninc_update(&good_pkg, &Job::default(), &update_dir, T).unwrap();
        assert!(staged_root.join("sharex.exe").is_file());
        assert_eq!(std::fs::read(staged_root.join("sharex.exe")).unwrap(), b"MZ-traninc-test-binary");

        let _ = std::fs::remove_dir_all(&base);
    }
}
