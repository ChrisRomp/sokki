//! Google Calendar accounts as a calendar source (`meeting_mail::gcal`),
//! next to the Mac's calendar (EventKit, `calendar.rs`). Robin, 2026-11-30:
//! "Ich will eig gar nicht, dass das über apple kalender läuft … Geht das
//! nicht direkt über Google?"
//!
//! - Each connected account has its own refresh token in the macOS
//!   Keychain (service `org.sokki.gcal`, account = the address); the
//!   addresses are in `meetings.google_calendars`, to list them.
//! - A poller reads each account's primary calendar every 5 minutes (from
//!   6 h ago to 36 h ahead) into memory. The reminder and the event match
//!   read from there; a window outside it (an older meeting) is fetched
//!   live. One request per account and poll: far below Google's limits.
//! - Offered with the same switch as Gmail until Google has reviewed
//!   Sokki (`gmail_account::offered`).
//! - Test mode: `SOKKI_TEST_GCAL=<events.json>` is one account's
//!   `events.list` answer ("test@example.com"), read on each poll; nothing
//!   goes to Google.
//!
//! Research: `docs/research/google-calendar-2026-11.md`.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use meeting_mail::calendar::CalendarEvent;
use meeting_mail::gcal::{self, FetchError};
use meeting_mail::gmail::{self, Gmail, TokenStore};
use tauri::AppHandle;

use super::gmail_account;

const SERVICE: &str = "org.sokki.gcal";
const POLL: Duration = Duration::from_secs(300);
/// What the cache covers around now.
const BEHIND_S: f64 = 6.0 * 3600.0;
const AHEAD_S: f64 = 36.0 * 3600.0;
const TEST_ACCOUNT: &str = "test@example.com";

/// One account's refresh token in the Keychain.
#[derive(Debug, Clone)]
pub struct Keychain(pub String);

impl TokenStore for Keychain {
    fn get(&self) -> Option<String> {
        crate::secrets::get(SERVICE, &self.0).and_then(|b| String::from_utf8(b).ok())
    }

    fn set(&self, refresh_token: &str) -> Result<(), String> {
        crate::secrets::set(SERVICE, &self.0, refresh_token.as_bytes())
    }

    fn delete(&self) {
        crate::secrets::delete(SERVICE, &self.0);
    }
}

/// What the last poll of one account gave.
#[derive(Debug, Clone, Default)]
struct Read {
    events: Vec<CalendarEvent>,
    /// The window the events cover (unix seconds).
    from: f64,
    to: f64,
    at: Option<Instant>,
    /// Unix seconds of the last good read, for Settings.
    at_unix: Option<f64>,
    error: Option<String>,
}

static CACHE: Mutex<Option<HashMap<String, Read>>> = Mutex::new(None);
/// API clients by account, so access tokens are reused between polls.
static APIS: Mutex<Option<HashMap<String, std::sync::Arc<Gmail<Keychain>>>>> = Mutex::new(None);

fn with_cache<T>(f: impl FnOnce(&mut HashMap<String, Read>) -> T) -> T {
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

fn test_file() -> Option<std::path::PathBuf> {
    std::env::var_os("SOKKI_TEST_GCAL")
        .filter(|p| !p.is_empty())
        .map(Into::into)
}

/// The connected accounts (addresses).
pub fn accounts(app: &AppHandle) -> Vec<String> {
    if test_file().is_some() {
        return vec![TEST_ACCOUNT.to_string()];
    }
    crate::settings::get_settings(app)
        .meetings
        .google_calendars
        .into_iter()
        .filter(|a| Keychain(a.clone()).get().is_some())
        .collect()
}

/// Whether Google has reviewed the calendar scope (`gcal::SCOPES`). The
/// review of 2026-12-01 covered `gmail.send` only; Google approved
/// `calendar.events.owned.readonly` on 2026-12-15
/// (docs/research/google-calendar-2026-11.md), so everyone gets Google
/// Calendar without "Google hasn't verified this app".
pub const CALENDAR_VERIFIED: bool = true;

/// Whether to offer Google Calendar: this build has the client, and Google
/// has reviewed the calendar scope or this Mac is a test user's.
pub fn offered(app: &AppHandle) -> bool {
    test_file().is_some()
        || (gmail_account::client().is_some()
            && (CALENDAR_VERIFIED || crate::settings::get_settings(app).meetings.gmail_testing))
}

fn api(account: &str) -> Option<std::sync::Arc<Gmail<Keychain>>> {
    let client = gmail_account::client()?;
    let mut g = APIS.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    Some(
        map.entry(account.to_string())
            .or_insert_with(|| {
                std::sync::Arc::new(Gmail::new(
                    client,
                    Keychain(account.to_string()),
                    Some(account.to_string()),
                ))
            })
            .clone(),
    )
}

/// One account's events from `from` to `to`, straight from Google (or the
/// test file).
fn fetch(account: &str, from: f64, to: f64) -> Result<Vec<CalendarEvent>, FetchError> {
    if let Some(path) = test_file() {
        let text = std::fs::read_to_string(&path)
            .map_err(|e| FetchError::Failed(format!("{}: {e}", path.display())))?;
        if let Ok(serde_json::Value::Object(o)) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(e) = o.get("error").and_then(|e| e.as_str()) {
                return Err(if e == "sign_in" {
                    FetchError::SignInAgain
                } else {
                    FetchError::Failed(e.to_string())
                });
            }
        }
        let reply: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| FetchError::Failed(e.to_string()))?;
        return Ok(gcal::parse_events(&reply, account)
            .into_iter()
            .filter(|e| e.end > from && e.start < to)
            .collect());
    }
    let api = api(account).ok_or(FetchError::Failed("no Google client in this build".into()))?;
    gcal::fetch(&api, account, from, to)
}

fn now_s() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// Reads every account into the cache; logs an account's error once per
/// change, and its recovery.
pub fn poll(app: &AppHandle) {
    let now = now_s();
    let (from, to) = (now - BEHIND_S, now + AHEAD_S);
    let accounts = accounts(app);
    with_cache(|c| c.retain(|a, _| accounts.contains(a)));
    for account in accounts {
        let result = fetch(&account, from, to);
        with_cache(|c| {
            let read = c.entry(account.clone()).or_default();
            match result {
                Ok(events) => {
                    if read.error.take().is_some() || read.at.is_none() {
                        log::info!(
                            "Google Calendar: {} event(s) read for one account",
                            events.len()
                        );
                    }
                    *read = Read {
                        events,
                        from,
                        to,
                        at: Some(Instant::now()),
                        at_unix: Some(now),
                        error: None,
                    };
                }
                Err(e) => {
                    let text = e.to_string();
                    if read.error.as_deref() != Some(&text) {
                        log::warn!("Google Calendar unreadable: {text}");
                    }
                    read.error = Some(text);
                }
            }
        });
    }
}

/// Starts the poller: every 5 minutes, and at once when an account is
/// connected ([`poll_now`]).
pub fn spawn(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let app = app.clone();
    std::thread::Builder::new()
        .name("google-calendar".into())
        .spawn(move || loop {
            poll(&app);
            let until = Instant::now() + POLL;
            while Instant::now() < until {
                if NOW.swap(false, std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        })
        .ok();
}

static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

/// The app, once the poller started (for callers without a handle).
pub fn app() -> Option<&'static AppHandle> {
    APP.get()
}

/// Whether any Google account is connected (for `calendar::access`).
pub fn any_connected() -> bool {
    APP.get().is_some_and(|app| !accounts(app).is_empty())
}

/// [`events`] for callers without an app handle (`calendar::fetch`);
/// `None` when no account is connected.
pub fn events_global(from: f64, to: f64) -> Option<Result<Vec<CalendarEvent>, String>> {
    let app = APP.get()?;
    if accounts(app).is_empty() {
        return None;
    }
    Some(events(app, from, to))
}

static NOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Polls on the poller's next second instead of in up to 5 minutes.
pub fn poll_now() {
    NOW.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The events of every connected account from `from` to `to`: from the
/// cache when it covers the window, else fetched live (an older meeting).
/// `Err` only when there are accounts and none could be read.
pub fn events(app: &AppHandle, from: f64, to: f64) -> Result<Vec<CalendarEvent>, String> {
    let accounts = accounts(app);
    let mut out = Vec::new();
    let mut errors = Vec::new();
    for account in &accounts {
        let cached = with_cache(|c| {
            c.get(account)
                .filter(|r| r.at.is_some() && r.from <= from && to <= r.to)
                .map(|r| r.events.clone())
        });
        match cached {
            Some(events) => out.extend(events.into_iter().filter(|e| e.end > from && e.start < to)),
            None => match fetch(account, from, to) {
                Ok(events) => out.extend(events),
                Err(e) => errors.push(e.to_string()),
            },
        }
    }
    if !accounts.is_empty() && errors.len() == accounts.len() {
        return Err(errors.join("; "));
    }
    Ok(out)
}

/// One account for Settings.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct AccountState {
    pub email: String,
    /// Unix seconds of the last good read.
    pub read_at: Option<f64>,
    /// Events today and tomorrow, from the last read.
    pub events: u32,
    /// The last error, if the last read failed.
    pub error: Option<String>,
    /// Google wants a new sign-in (in its test mode after 7 days).
    pub sign_in_again: bool,
    /// Unix seconds when the next timed event starts (setup's "next
    /// meeting 10:00"), from the last read.
    pub next_start: Option<f64>,
}

pub fn states(app: &AppHandle) -> Vec<AccountState> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64());
    accounts(app)
        .into_iter()
        .map(|email| {
            with_cache(|c| {
                let r = c.get(&email).cloned().unwrap_or_default();
                AccountState {
                    sign_in_again: r.error.as_deref() == Some(&FetchError::SignInAgain.to_string()),
                    email: email.clone(),
                    read_at: r.at_unix,
                    events: r.events.iter().filter(|e| !e.all_day).count() as u32,
                    next_start: r
                        .events
                        .iter()
                        .filter(|e| !e.all_day && e.start > now)
                        .map(|e| e.start)
                        .reduce(f64::min),
                    error: r.error,
                }
            })
        })
        .collect()
}

fn save_accounts(app: &AppHandle, f: impl FnOnce(&mut Vec<String>)) {
    let mut settings = crate::settings::get_settings(app);
    f(&mut settings.meetings.google_calendars);
    crate::settings::write_settings(app, settings);
}

/// Opens Google's consent page (calendar, read only) and waits up to
/// 5 min. Returns the connected address. Connecting an account again
/// replaces its token.
pub fn connect(app: &AppHandle) -> Result<String, String> {
    log::info!("Google Calendar: connecting, Google's page opens in the browser");
    let r = connect_inner(app);
    if let Err(e) = &r {
        log::warn!("Google Calendar: not connected ({e})");
    }
    r
}

fn connect_inner(app: &AppHandle) -> Result<String, String> {
    if !offered(app) {
        return Err("Google Calendar isn't available yet: Google is still reviewing Sokki.".into());
    }
    let client = gmail_account::client().ok_or("This build of Sokki has no Google connection.")?;
    let signed = gmail::sign_in_for(&client, gcal::SCOPES, |url| {
        // Test mode: an agent drives the consent in its own browser tab
        // (the demo video for Google's review), so hand it the URL.
        if crate::test_mic::active() {
            if let Some(file) = std::env::var_os("SOKKI_TEST_OAUTH_URL_FILE") {
                if let Err(e) = std::fs::write(&file, url) {
                    log::warn!("Google Calendar: writing the sign-in URL failed: {e}");
                }
                return;
            }
        }
        if let Err(e) = super::open_link(url) {
            log::warn!("Google Calendar: opening the browser failed: {e}");
        }
    })
    .map_err(|e| match e {
        // A Workspace admin's block shows on Google's page and never comes
        // back here; the sign-in just ends without an answer.
        gmail::GmailError::Cancelled(m) => format!("cancelled: {m}"),
        other => other.to_string(),
    })?;
    if !gcal::grants_calendar(&signed.scopes) {
        let _ = gmail::revoke(&signed.refresh_token);
        return Err("no_calendar_scope".into());
    }
    let email = signed
        .email
        .ok_or("Google didn't say which account this is.")?;
    Keychain(email.clone()).set(&signed.refresh_token)?;
    APIS.lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .remove(&email);
    save_accounts(app, |list| {
        if !list.contains(&email) {
            list.push(email.clone());
        }
    });
    log::info!("Google Calendar connected (one account)");
    poll_now();
    Ok(email)
}

/// Revokes the account's token at Google, deletes it, forgets the account.
pub fn disconnect(app: &AppHandle, email: &str) -> Result<(), String> {
    let store = Keychain(email.to_string());
    let revoked = match store.get() {
        Some(token) => gmail::revoke(&token).map_err(|e| e.to_string()),
        None => Ok(()),
    };
    store.delete();
    save_accounts(app, |list| list.retain(|a| a != email));
    with_cache(|c| {
        c.remove(email);
    });
    log::info!(
        "Google Calendar disconnected (revoked at Google: {})",
        revoked.is_ok()
    );
    revoked
}
