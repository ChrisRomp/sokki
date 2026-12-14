//! The connected Gmail account for sending notes (`meeting_mail::gmail`).
//!
//! - The OAuth client comes in at build time: `SOKKI_GOOGLE_CLIENT_ID` and
//!   `SOKKI_GOOGLE_CLIENT_SECRET` (card privacy-google keeps them). A build
//!   without them has no Gmail option.
//! - The refresh token lives in the macOS Keychain (service
//!   `org.sokki.gmail`), never in a file; the connected address is in
//!   `meetings.gmail_address`, to show it.
//! - Disconnecting revokes the token at Google and deletes it here.

use meeting_mail::gmail::{self, Client, Gmail, TokenStore};
use meeting_mail::MailSender;
use tauri::AppHandle;

const SERVICE: &str = "org.sokki.gmail";
const ACCOUNT: &str = "refresh_token";
/// The scopes the stored token has, space-separated, next to it.
const SCOPES_ACCOUNT: &str = "scopes";

/// Whether Google has reviewed Sokki's Gmail access. Google approved the
/// verification of project sokki-515722 (gmail.send) on 2026-12-01, so
/// Gmail is offered to everyone. `meetings.gmail_testing` only mattered
/// before that, when the project was in test mode.
pub const GOOGLE_VERIFIED: bool = true;

/// Whether to offer Gmail at all: this build has the client, and Google
/// has reviewed the app or this Mac is a test user's.
pub fn offered(app: &AppHandle) -> bool {
    if test::active() {
        return true;
    }
    client().is_some()
        && (GOOGLE_VERIFIED || crate::settings::get_settings(app).meetings.gmail_testing)
}

/// Sokki's OAuth client, if this build has one.
pub fn client() -> Option<Client> {
    let id = option_env!("SOKKI_GOOGLE_CLIENT_ID").filter(|s| !s.is_empty())?;
    let secret = option_env!("SOKKI_GOOGLE_CLIENT_SECRET").unwrap_or("");
    Some(Client {
        id: id.to_string(),
        secret: secret.to_string(),
    })
}

/// The refresh token in the login Keychain.
#[derive(Debug, Default, Clone, Copy)]
pub struct Keychain;

impl TokenStore for Keychain {
    fn get(&self) -> Option<String> {
        crate::secrets::get(SERVICE, ACCOUNT).and_then(|b| String::from_utf8(b).ok())
    }

    fn set(&self, refresh_token: &str) -> Result<(), String> {
        crate::secrets::set(SERVICE, ACCOUNT, refresh_token.as_bytes())
    }

    fn delete(&self) {
        crate::secrets::delete(SERVICE, ACCOUNT);
    }
}

/// Gmail as the sender, when connected.
pub fn sender(app: &AppHandle) -> Option<Box<dyn MailSender + Send + Sync>> {
    if let Some(fake) = test::sender() {
        return Some(Box::new(fake));
    }
    let client = client()?;
    let address = crate::settings::get_settings(app).meetings.gmail_address?;
    Keychain.get()?;
    Some(Box::new(Gmail::new(client, Keychain, Some(address))))
}

/// The connected address, if any.
pub fn connected(app: &AppHandle) -> Option<String> {
    if test::sender().is_some() {
        return Some(test::ADDRESS.to_string());
    }
    sender(app).and_then(|_| crate::settings::get_settings(app).meetings.gmail_address)
}

/// A made-up Gmail for test mode (`SOKKI_TEST_GMAIL`), so the whole path of
/// an expired sign-in can be run without Google or Robin's account
/// (`scripts/night/test-gmail-reconnect.sh`):
///
/// - `SOKKI_TEST_GMAIL=expired`: connected, but every send fails as an
///   expired sign-in does (`SendError::SignIn`), until [`connect`] runs.
/// - [`connect`] writes the consent page's address to the log and to
///   `$SOKKI_TEST_MAIL_DRY_OUT/opened-links.txt` instead of opening a
///   browser, waits `SOKKI_TEST_GMAIL_SIGNIN_S` seconds (default 2) as a
///   person at Google's page would, then counts as signed in.
/// - A send after that writes the mail to `$SOKKI_TEST_MAIL_DRY_OUT`
///   (`gmail-<subject>.txt`) and succeeds. Nothing leaves the Mac.
mod test {
    use meeting_mail::{Mail, MailSender, SendError};
    use std::sync::atomic::{AtomicBool, Ordering};

    pub const ADDRESS: &str = "mara.lind@example.org";
    static SIGNED_IN: AtomicBool = AtomicBool::new(false);

    pub fn active() -> bool {
        crate::test_mic::active() && std::env::var_os("SOKKI_TEST_GMAIL").is_some()
    }

    pub struct Fake;

    pub fn sender() -> Option<Fake> {
        active().then_some(Fake)
    }

    impl MailSender for Fake {
        fn own_addresses(&self) -> Result<Vec<String>, SendError> {
            Ok(vec![ADDRESS.to_string()])
        }

        fn send(&self, mail: &Mail) -> Result<(), SendError> {
            if !SIGNED_IN.load(Ordering::SeqCst) {
                log::info!("Test mode: Gmail refused the send (sign-in expired)");
                return Err(SendError::SignIn);
            }
            if let Some(dir) = std::env::var_os("SOKKI_TEST_MAIL_DRY_OUT") {
                let name: String = mail
                    .subject
                    .chars()
                    .map(|c| if c.is_alphanumeric() { c } else { '-' })
                    .collect();
                let to: Vec<&str> = mail.to.iter().map(|r| r.email.as_str()).collect();
                let _ = std::fs::write(
                    std::path::Path::new(&dir).join(format!("gmail-{name}.txt")),
                    format!(
                        "To: {}\nSubject: {}\n\n{}",
                        to.join(", "),
                        mail.subject,
                        mail.body
                    ),
                );
            }
            log::info!("Test mode: Gmail sent the mail (made up)");
            Ok(())
        }
    }

    /// The made-up consent: the link goes to a file, the sign-in succeeds.
    pub fn connect() -> String {
        let url = "https://accounts.google.com/o/oauth2/v2/auth?scope=gmail.send&test=1";
        log::info!("Test mode: Gmail sign-in would open {url}");
        if let Some(dir) = std::env::var_os("SOKKI_TEST_MAIL_DRY_OUT") {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(std::path::Path::new(&dir).join("opened-links.txt"))
            {
                let _ = writeln!(f, "{url}");
            }
        }
        let wait = std::env::var("SOKKI_TEST_GMAIL_SIGNIN_S")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(2);
        std::thread::sleep(std::time::Duration::from_secs(wait));
        SIGNED_IN.store(true, Ordering::SeqCst);
        log::info!("Test mode: Gmail signed in again (made up)");
        ADDRESS.to_string()
    }
}

fn save_address(app: &AppHandle, address: Option<String>) {
    let mut settings = crate::settings::get_settings(app);
    settings.meetings.gmail_address = address;
    crate::settings::write_settings(app, settings);
}

/// The scopes the stored token was granted (empty when not connected, or
/// connected before Sokki kept them: then only `gmail.send openid email`).
pub fn granted_scopes() -> Vec<String> {
    Keychain.get().map_or_else(Vec::new, |_| {
        crate::secrets::get(SERVICE, SCOPES_ACCOUNT)
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_else(|| gmail::SCOPES.to_string())
            .split_whitespace()
            .map(str::to_string)
            .collect()
    })
}

/// Opens Google's consent page in the browser and waits (up to 5 min) for
/// the answer. Returns the connected address.
/// Asks for sending and the address only (`gmail::SCOPES`): the mail
/// before a meeting, which also wanted to see replies, was dropped (Robin,
/// 2026-11-25), so Google's review covers `gmail.send` alone.
pub fn connect(app: &AppHandle) -> Result<String, String> {
    connect_with(app, &[])
}

/// [`connect`] asking for `extra_scopes` too.
pub fn connect_with(app: &AppHandle, extra_scopes: &[&str]) -> Result<String, String> {
    if test::active() {
        return Ok(test::connect());
    }
    if !offered(app) {
        return Err("Gmail isn't available yet: Google is still reviewing Sokki.".into());
    }
    let client = client().ok_or("This build of Sokki has no Gmail connection.")?;
    let signed = gmail::sign_in_with(&client, extra_scopes, |url| {
        if let Err(e) = super::open_link(url) {
            log::warn!("Gmail: opening the browser failed: {e}");
        }
    })
    .map_err(|e| e.to_string())?;
    Keychain.set(&signed.refresh_token)?;
    crate::secrets::set(SERVICE, SCOPES_ACCOUNT, signed.scopes.join(" ").as_bytes())?;
    let address = signed.email.unwrap_or_else(|| "Gmail".to_string());
    save_address(app, Some(address.clone()));
    log::info!("Gmail connected");
    Ok(address)
}

/// Revokes the token at Google, deletes it from the Keychain, forgets the
/// address. Local cleanup happens even when Google can't be reached.
pub fn disconnect(app: &AppHandle) -> Result<(), String> {
    let revoked = match Keychain.get() {
        Some(token) => gmail::revoke(&token).map_err(|e| e.to_string()),
        None => Ok(()),
    };
    Keychain.delete();
    crate::secrets::delete(SERVICE, SCOPES_ACCOUNT);
    save_address(app, None);
    log::info!(
        "Gmail disconnected (revoked at Google: {})",
        revoked.is_ok()
    );
    revoked
}
