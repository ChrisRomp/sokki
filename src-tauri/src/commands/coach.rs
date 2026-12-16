//! The Coach page: its two pages about the person ("Wer du bist", "Diese
//! Woche"), their settings and links. Nothing here waits for a model.

use serde::Serialize;
use specta::Type;
use tauri::AppHandle;

use serde::Deserialize;
use sokki_engine::profile::Kind;

/// Whether the coach is on, and who reads the transcripts for it.
#[derive(Debug, Clone, Serialize, Type)]
pub struct CoachState {
    pub enabled: bool,
    /// Who reads the transcripts when the model is a cloud API or a CLI
    /// ("Anthropic", "OpenAI", "OpenRouter"); null when it runs on this Mac.
    pub sends_to: Option<String>,
}

/// The company a provider sends transcripts to, if it leaves the Mac.
pub(crate) fn sends_to(provider: &str) -> Option<String> {
    let name = match provider.trim() {
        "anthropic" | "claude_cli" => "Anthropic",
        "openai" | "codex_cli" => "OpenAI",
        "copilot_cli" => "GitHub",
        "openrouter" => "OpenRouter",
        // Whichever provider the person signed in to in OpenCode.
        "opencode_cli" => "OpenCode",
        _ => return None,
    };
    Some(name.to_string())
}

/// Whether the coach is on, for the Coach page.
#[tauri::command]
#[specta::specta]
pub fn coach_state(app: AppHandle) -> CoachState {
    let settings = crate::settings::get_settings(&app);
    CoachState {
        enabled: settings.meetings.coach_enabled,
        sends_to: sends_to(&settings.meetings.llm_provider),
    }
}

/// The person's newest profile, as the page shows it.
#[derive(Debug, Clone, Serialize, Type)]
pub struct CoachProfileView {
    /// The fragment, cleaned when it was written; the page cleans it again
    /// and shows it without JavaScript.
    pub html: String,
    pub created_ms: f64,
    pub model: String,
    pub meetings: u32,
    /// The oldest and newest meeting it read (Unix ms).
    pub from_ms: Option<f64>,
    pub to_ms: Option<f64>,
    pub cites_kept: u32,
    /// Quotes the model gave that aren't in the transcript (shown struck).
    pub cites_unverified: u32,
}

/// Which of the coach's two pages about the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ProfileKind {
    /// "Wer du bist": every four weeks.
    Who,
    /// "Diese Woche": every Monday.
    Week,
}

impl From<ProfileKind> for Kind {
    fn from(k: ProfileKind) -> Kind {
        match k {
            ProfileKind::Who => Kind::Who,
            ProfileKind::Week => Kind::Week,
        }
    }
}

/// One of the pages on the Coach page.
#[derive(Debug, Clone, Serialize, Type)]
pub struct CoachProfilePage {
    pub profile: Option<CoachProfileView>,
    /// It waits or is being written now.
    pub running: bool,
    /// The coach is on and the language model ready, so one can be written.
    pub can_write: bool,
    /// Why the last one couldn't be written, until one is.
    pub error: Option<String>,
    /// When the next one is written on its own (Unix ms).
    pub next_ms: Option<f64>,
    /// Who reads the meetings for it, as on the page's privacy line.
    pub sends_to: Option<String>,
}

fn profile_page(app: &AppHandle, kind: Kind) -> CoachProfilePage {
    let latest =
        crate::coach::profile_dir(app, kind).and_then(|d| sokki_engine::profile::latest(&d));
    let settings = crate::settings::get_settings(app);
    CoachProfilePage {
        next_ms: latest.as_ref().map(|p| {
            // The old one-page profile is replaced as soon as it can be.
            if kind == Kind::Who && p.edition < sokki_engine::profile::EDITION && !p.own_prompt {
                chrono::Utc::now().timestamp_millis() as f64
            } else {
                kind.next_ms(p.created_ms) as f64
            }
        }),
        profile: latest.map(|p| CoachProfileView {
            html: p.html,
            created_ms: p.created_ms as f64,
            model: p.model,
            meetings: p.meeting_ids.len() as u32,
            from_ms: p.from_ms.map(|v| v as f64),
            to_ms: p.to_ms.map(|v| v as f64),
            cites_kept: (p.cites.kept + p.cites.moved) as u32,
            cites_unverified: p.cites.unverified as u32,
        }),
        running: crate::coach::profile_running(kind),
        can_write: crate::coach::can_read(app),
        error: crate::coach::profile_error(kind),
        sends_to: sends_to(&settings.meetings.llm_provider),
    }
}

/// One of the person's pages. Starts the pages that are due in the
/// background; never waits for them.
#[tauri::command]
#[specta::specta]
pub async fn coach_profile(app: AppHandle, kind: ProfileKind) -> Result<CoachProfilePage, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::coach::profile_start(&app, None);
        profile_page(&app, kind.into())
    })
    .await
    .map_err(|e| e.to_string())
}

/// "Neu schreiben": writes the page anew in the background; returns at once.
#[tauri::command]
#[specta::specta]
pub async fn coach_profile_rewrite(
    app: AppHandle,
    kind: ProfileKind,
) -> Result<CoachProfilePage, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::coach::profile_start(&app, Some(kind.into()));
        profile_page(&app, kind.into())
    })
    .await
    .map_err(|e| e.to_string())
}

/// Sokki's own prompt for a page, shown in Einstellungen › Coach when the
/// person has none of their own.
#[tauri::command]
#[specta::specta]
pub fn coach_default_prompt(kind: ProfileKind) -> String {
    Kind::from(kind).default_prompt().to_string()
}

// ------------------------------------------------------------ links out

/// The sites a page may link to for reading more (the prompt names them).
/// Anything else stays shut: the page is written from meeting text, and a
/// link elsewhere could carry it out (KNOWN_ISSUES CO13).
const READ_MORE_HOSTS: [&str; 4] = [
    "gottman.com",
    "www.gottman.com",
    "principlesyou.com",
    "www.principlesyou.com",
];

/// The address a page's "read more" link may open, or None.
pub(crate) fn read_more_url(url: &str) -> Option<tauri::Url> {
    if url.len() > 500 {
        return None;
    }
    let u = tauri::Url::parse(url.trim()).ok()?;
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
    {
        return None;
    }
    let host = u.host_str()?.to_ascii_lowercase();
    let wiki = host == "wikipedia.org" || host.ends_with(".wikipedia.org");
    (wiki || READ_MORE_HOSTS.contains(&host.as_str())).then_some(u)
}

/// Percent-encodes everything but the unreserved characters (RFC 3986), so
/// a space is `%20` in every app that reads the link.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The longest question a chip may carry (Claude Desktop cuts at about
/// 14,000 characters; a card's question is a few hundred).
const ASK_MAX_CHARS: usize = 2_000;

/// The link that opens a new chat with `question` in its box: Claude
/// Desktop when it is installed (`claude://claude.ai/new?q=`, prefills and
/// waits, support.claude.com/en/articles/14729294), else claude.ai in the
/// browser; ChatGPT in the browser (`chatgpt.com/?q=`, prefills when signed
/// in; docs/research/coach-2026-11.md, "Links out").
pub(crate) fn ask_url(chat: &str, question: &str, claude_desktop: bool) -> Option<String> {
    let q = question.trim();
    if q.is_empty()
        || q.chars().count() > ASK_MAX_CHARS
        || q.chars().any(|c| c.is_control() && c != '\n')
    {
        return None;
    }
    let base = match chat {
        "claude" if claude_desktop => "claude://claude.ai/new?q=",
        "claude" => "https://claude.ai/new?q=",
        "chatgpt" => "https://chatgpt.com/?q=",
        _ => return None,
    };
    Some(format!("{base}{}", encode(q)))
}

fn claude_desktop_installed() -> bool {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    std::path::Path::new("/Applications/Claude.app").exists()
        || home.is_some_and(|h| h.join("Applications/Claude.app").exists())
}

/// The links and questions the person's pages offer, as stored: a script
/// in a page can only ask for one of these, never one it made up.
fn offered(app: &AppHandle) -> sokki_engine::profile::Offers {
    let mut all = sokki_engine::profile::Offers::default();
    for kind in Kind::ALL {
        if let Some(p) =
            crate::coach::profile_dir(app, kind).and_then(|d| sokki_engine::profile::latest(&d))
        {
            all.extend(sokki_engine::profile::offers(&p.html));
        }
    }
    all
}

/// The shortest time between two things a page opens: a click opens one, a
/// script in the page can't open a stream of them.
const OPEN_GAP: std::time::Duration = std::time::Duration::from_secs(2);

fn not_too_soon(last: &std::sync::Mutex<Option<std::time::Instant>>) -> bool {
    let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_some_and(|t| t.elapsed() < OPEN_GAP) {
        return false;
    }
    *last = Some(std::time::Instant::now());
    true
}

static LAST_OPEN: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// A page's "read more" link, clicked: opens it in the browser when the page
/// has it and it goes to Wikipedia or one of the official sites; refuses
/// anything else.
#[tauri::command]
#[specta::specta]
pub fn coach_open_link(app: AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let Some(u) = read_more_url(&url) else {
        log::warn!(
            "Coach: a page's link to {:?} refused (not a read-more site)",
            url.chars().take(80).collect::<String>()
        );
        return Err("not a read-more site".into());
    };
    if !offered(&app).has_link(&url) {
        log::warn!(
            "Coach: a link to {} refused (not on the page)",
            u.host_str().unwrap_or("")
        );
        return Err("not a link on the page".into());
    }
    if !not_too_soon(&LAST_OPEN) {
        return Err("one at a time".into());
    }
    log::info!(
        "Coach: opening a page's link to {}",
        u.host_str().unwrap_or("")
    );
    if crate::test_mic::active() {
        // Test mode opens nothing in front of the person at the Mac; the
        // log line is what scripts/test-coach.sh checks.
        return Ok(());
    }
    app.opener()
        .open_url(u.as_str(), None::<&str>)
        .map_err(|e| e.to_string())
}

/// A page's "Claude" or "ChatGPT" chip, clicked: a new chat with the
/// card's question in its box, when the page has that chip.
#[tauri::command]
#[specta::specta]
pub fn coach_ask(app: AppHandle, chat: String, question: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let Some(url) = ask_url(&chat, &question, claude_desktop_installed()) else {
        log::warn!("Coach: a page's question for {chat:?} refused");
        return Err("not a question Sokki opens".into());
    };
    if !offered(&app).has_ask(&chat, &question) {
        log::warn!("Coach: a question for {chat} refused (not on the page)");
        return Err("not a question on the page".into());
    }
    if !not_too_soon(&LAST_OPEN) {
        return Err("one at a time".into());
    }
    log::info!(
        "Coach: asking {chat} ({} characters) in a new chat",
        question.chars().count()
    );
    if crate::test_mic::active() {
        return Ok(());
    }
    app.opener()
        .open_url(&url, None::<&str>)
        .map_err(|e| e.to_string())
}

/// Sokki's own prompt for meeting notes, shown in the settings when the
/// person has none of their own (`meetings.summary_prompt` empty).
#[tauri::command]
#[specta::specta]
pub fn summary_default_prompt() -> String {
    meeting_core::summary::DEFAULT_PROMPT.to_string()
}

#[cfg(test)]
mod tests {
    use super::{ask_url, not_too_soon, read_more_url, sends_to};

    #[test]
    fn a_page_opens_one_thing_at_a_time() {
        let last = std::sync::Mutex::new(None);
        assert!(not_too_soon(&last));
        assert!(!not_too_soon(&last));
        *last.lock().unwrap() = Some(std::time::Instant::now() - super::OPEN_GAP);
        assert!(not_too_soon(&last));
    }

    #[test]
    fn a_page_links_only_to_wikipedia_and_the_official_sites() {
        for ok in [
            "https://de.wikipedia.org/wiki/Big_Five_(Psychologie)",
            "https://en.wikipedia.org/wiki/Language_style_matching",
            "https://www.gottman.com/blog/the-four-horsemen-recognizing-criticism-contempt-defensiveness-and-stonewalling/",
            "https://principlesyou.com/",
        ] {
            assert!(read_more_url(ok).is_some(), "{ok}");
        }
        for no in [
            "http://de.wikipedia.org/wiki/OARS",
            "https://evil.example/?d=Jonas+sagte",
            "https://de.wikipedia.org.evil.example/wiki/x",
            "https://user@de.wikipedia.org/wiki/x",
            "https://de.wikipedia.org:8443/wiki/x",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "claude://claude.ai/new?q=x",
            "",
        ] {
            assert!(read_more_url(no).is_none(), "{no}");
        }
    }

    #[test]
    fn a_question_opens_a_new_chat_with_it_in_the_box() {
        let q = "Eine Schätzung sagt: ENTP & Strategist. Was heißt das?";
        assert_eq!(
            ask_url("claude", q, true).unwrap(),
            "claude://claude.ai/new?q=Eine%20Sch%C3%A4tzung%20sagt%3A%20ENTP%20%26%20Strategist.%20Was%20hei%C3%9Ft%20das%3F"
        );
        assert!(ask_url("claude", q, false)
            .unwrap()
            .starts_with("https://claude.ai/new?q=Eine%20Sch%C3%A4tzung"));
        assert!(ask_url("chatgpt", q, true)
            .unwrap()
            .starts_with("https://chatgpt.com/?q=Eine%20"));
        assert!(ask_url("gemini", q, false).is_none());
        assert!(ask_url("claude", "  ", false).is_none());
        assert!(ask_url("claude", &"x".repeat(2_001), false).is_none());
        assert!(ask_url("claude", "a\u{0}b", false).is_none());
    }

    #[test]
    fn sends_to_names_the_company_only_off_the_mac() {
        assert_eq!(sends_to("claude_cli").as_deref(), Some("Anthropic"));
        assert_eq!(sends_to("anthropic").as_deref(), Some("Anthropic"));
        assert_eq!(sends_to("codex_cli").as_deref(), Some("OpenAI"));
        assert_eq!(sends_to("copilot_cli").as_deref(), Some("GitHub"));
        assert_eq!(sends_to("openrouter").as_deref(), Some("OpenRouter"));
        assert_eq!(sends_to("builtin"), None);
        assert_eq!(sends_to("local"), None);
    }
}
