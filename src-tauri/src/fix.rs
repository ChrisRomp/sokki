//! One-click fixes: what a problem's button does, right where the problem
//! shows (docs/design/fix-in-place.md). Robin, 14 Dec 2026: "Never do such
//! a flow: The user needs to go manualy in settings and find the right
//! thing … It should right there be a one click that starts exactly the
//! resetup".
//!
//! A [`Fix`] travels with a notice (`notices::Notice::fix`), with a line on
//! a meeting's note (`MeetingRecord::warning_fixes`) and with the row top
//! right (`meeting::prompt::Kind::Fix`). The frontend draws one button for
//! it (`src/lib/fix.ts`); [`run_fix`] does the work. After a sign-in came
//! back, Sokki does what had failed by itself ([`after_fixed`]): the notes
//! that weren't sent go out, the huddle notes are posted.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::AppHandle;

/// A pane of the computer's own settings that Sokki opens exactly
/// (`x-apple.systempreferences:` on macOS, `ms-settings:` on Windows).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SystemPane {
    Calendars,
    /// macOS: control of other apps (Apple Mail).
    Automation,
    Microphone,
    ScreenRecording,
    Accessibility,
}

impl SystemPane {
    /// The address that opens the pane, or `None` where the computer has
    /// no such pane.
    pub fn url(self) -> Option<&'static str> {
        #[cfg(target_os = "macos")]
        {
            Some(match self {
                Self::Calendars => {
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_Calendars"
                }
                Self::Automation => {
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_Automation"
                }
                Self::Microphone => {
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"
                }
                Self::ScreenRecording => {
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
                }
                Self::Accessibility => {
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
                }
            })
        }
        #[cfg(target_os = "windows")]
        {
            match self {
                Self::Calendars => Some("ms-settings:privacy-calendar"),
                Self::Microphone => Some("ms-settings:privacy-microphone"),
                Self::Automation | Self::ScreenRecording | Self::Accessibility => None,
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = self;
            None
        }
    }
}

/// A page of Sokki's own window (the sidebar's sections, `Sidebar.tsx`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum AppSection {
    Models,
    /// The microphone and sounds.
    Sound,
    Settings,
}

impl AppSection {
    fn id(self) -> &'static str {
        match self {
            Self::Models => "models",
            Self::Sound => "sound",
            Self::Settings => "settings",
        }
    }
}

/// What one button does to end a problem.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Fix {
    /// Google's sign-in for sending through Gmail, at once; afterwards the
    /// notes that weren't sent go out.
    ReconnectGmail,
    /// Slack's sign-in; afterwards the huddle notes that weren't posted are.
    ReconnectSlack,
    /// Google's sign-in for one calendar account.
    ReconnectGoogleCalendar { email: String },
    /// The computer's settings, at the exact pane.
    SystemSettings { pane: SystemPane },
    /// Sokki's window at the page where the choice is (a model, a
    /// microphone): from the overlay or the tray too.
    OpenSection { section: AppSection },
}

impl Fix {
    /// Whether this computer can do it (a pane that exists, a build with
    /// the sign-in). A notice without a doable fix shows no button.
    pub fn available(&self, app: &AppHandle) -> bool {
        match self {
            Self::SystemSettings { pane } => pane.url().is_some(),
            Self::OpenSection { .. } => true,
            #[cfg(meetings)]
            Self::ReconnectGmail => crate::meeting::gmail_account::offered(app),
            #[cfg(meetings)]
            Self::ReconnectGoogleCalendar { .. } => crate::meeting::gcal_account::offered(app),
            #[cfg(not(meetings))]
            Self::ReconnectGmail | Self::ReconnectGoogleCalendar { .. } => {
                let _ = app;
                false
            }
            Self::ReconnectSlack => true,
        }
    }

    /// For the log: never an address.
    pub fn name(&self) -> &'static str {
        match self {
            Self::ReconnectGmail => "reconnect_gmail",
            Self::ReconnectSlack => "reconnect_slack",
            Self::ReconnectGoogleCalendar { .. } => "reconnect_google_calendar",
            Self::SystemSettings { .. } => "system_settings",
            Self::OpenSection { .. } => "open_section",
        }
    }
}

/// `Some(fix)` when the computer can do it.
pub fn doable(app: &AppHandle, fix: Fix) -> Option<Fix> {
    fix.available(app).then_some(fix)
}

/// Opens a settings pane (no frame of Sokki's own in between).
fn open_pane(pane: SystemPane) -> Result<(), String> {
    let url = pane
        .url()
        .ok_or_else(|| "This computer has no such setting.".to_string())?;
    if crate::test_mic::active() {
        // Never Robin's System Settings from a test: the address goes to the
        // log, for the test to read.
        log::info!("Test mode: would open {url}");
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| e.to_string())
    }
}

/// Does `fix` and, when it ends the problem, what had failed: waits for a
/// sign-in up to 5 minutes. Blocks: call it off the main thread.
pub fn run(app: &AppHandle, fix: &Fix) -> Result<(), String> {
    let started = std::time::Instant::now();
    log::info!("Fix {}: started", fix.name());
    let result = match fix {
        Fix::SystemSettings { pane } => open_pane(*pane),
        Fix::OpenSection { section } => {
            use tauri::Emitter;
            crate::show_main_window(app);
            // App.tsx turns it into the sidebar's section.
            app.emit("open-section", section.id())
                .map_err(|e| e.to_string())
        }
        #[cfg(meetings)]
        Fix::ReconnectGmail => crate::meeting::gmail_account::connect(app).map(|_| ()),
        #[cfg(meetings)]
        Fix::ReconnectGoogleCalendar { .. } => {
            crate::meeting::gcal_account::connect(app).map(|_| ())
        }
        #[cfg(not(meetings))]
        Fix::ReconnectGmail | Fix::ReconnectGoogleCalendar { .. } => {
            Err("Not available on this computer.".into())
        }
        Fix::ReconnectSlack => crate::meeting::slack::connect(app)
            .map(|_| ())
            .map_err(|e| format!("{e:#}")),
    };
    match &result {
        Ok(()) => {
            log::info!(
                "Fix {}: done in {:.1} s",
                fix.name(),
                started.elapsed().as_secs_f32()
            );
            after_fixed(app, fix);
        }
        Err(e) => log::warn!("Fix {}: failed: {e}", fix.name()),
    }
    result
}

/// The sign-in is back: the notices it ends go, the meeting lines that
/// waited for it go, and what failed is done again, in the background.
/// A settings pane or a page proves nothing yet: its notice stays until
/// the next try succeeds.
pub fn after_fixed(app: &AppHandle, fix: &Fix) {
    if matches!(fix, Fix::SystemSettings { .. } | Fix::OpenSection { .. }) {
        return;
    }
    crate::notices::clear_fixed(app, fix);
    crate::meeting::prompt::withdraw_fix();
    match fix {
        #[cfg(meetings)]
        Fix::ReconnectGmail => crate::meeting::mail::retry_after_fix(app, fix),
        Fix::ReconnectSlack => crate::meeting::slack::retry_after_fix(app, fix),
        _ => {}
    }
}

/// The button of a notice, of a line on a note, or of the row top right.
/// Waits for the sign-in, up to 5 minutes.
#[tauri::command]
#[specta::specta]
pub async fn run_fix(app: AppHandle, fix: Fix) -> Result<(), String> {
    tokio::task::spawn_blocking(move || run(&app, &fix))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fix_says_what_it_is_for_the_frontend() {
        let json = serde_json::to_string(&Fix::ReconnectGmail).unwrap();
        assert_eq!(json, r#"{"kind":"reconnect_gmail"}"#);
        let json = serde_json::to_string(&Fix::SystemSettings {
            pane: SystemPane::Calendars,
        })
        .unwrap();
        assert_eq!(json, r#"{"kind":"system_settings","pane":"calendars"}"#);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn every_pane_opens_on_the_mac() {
        for pane in [
            SystemPane::Calendars,
            SystemPane::Automation,
            SystemPane::Microphone,
            SystemPane::ScreenRecording,
            SystemPane::Accessibility,
        ] {
            assert!(pane
                .url()
                .unwrap()
                .starts_with("x-apple.systempreferences:"));
        }
    }
}
