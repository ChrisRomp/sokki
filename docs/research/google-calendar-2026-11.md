# Google Calendar as a direct calendar source (Nov 2026)

**Date:** 2026-11-30. **Task:** Robin (via the release manager): "Ich will eig gar nicht, dass das über apple kalender läuft – den nutze ich eigentlich nie. Geht das nicht direkt über Google?" Google Calendar becomes a calendar source of its own for the meeting reminder, the event match of a recording (guests, agenda); EventKit stays as a second source. First work out scope, verification, Workspace admins, auth and polling, then design (four versions) and build.

## First: why the reminder missed on 2026-11-30

Not Robin's setup. The event was in macOS Calendar (three Google CalDAV calendars hold it, with the Meet link in the notes and five guests). Sokki's own bug: `swift/calendar.swift` made a new `EKEventStore` on every call, on Rust threads without an autorelease pool. The startup pass over 43 older meetings plus the reminder's 5 s tick ran into EventKit's per-process connection limit two seconds after launch; from then on every fetch returned nothing. Only the system log said so:

- "Client tried to open too many connections to calaccessd. Refusing to open another"
- `EKCADErrorDomain` 1021, "All retries exhausted for CADDatabaseFetchCalendarItemsWithPredicate"

That was every 5 s from 2026-11-29 14:08:29 until the next restart. Fix: one shared store inside an `autoreleasepool`, an `{"error": …}` answer when the store sees no calendars, a warning in sokki.log, and log lines for the watcher's state (`meeting/reminder.rs`). Apple's guidance is one long-lived store per app (EKEventStore documentation).

So Robin's Google calendars reach Sokki through macOS already (his Google accounts are added to the Mac). The direct Google source is for people who don't use the Mac's accounts, and for Robin, who doesn't want to depend on them.

## Scope

| Scope | Gives | Class |
|---|---|---|
| `calendar.events.readonly` | events on all calendars the person can see | sensitive |
| `calendar.readonly` | the same plus calendar list, settings, free/busy | sensitive |
| `calendar.calendarlist.readonly` | the list of calendars only | sensitive (narrow) |

Sokki needs events (title, start, end, attendees with their answers, organizer, location, description, conference link). The Calendar API puts the Meet link in `hangoutLink` / `conferenceData`, so no parsing of the description is needed for Meet. **Pick `calendar.events.readonly`**, reading the `primary` calendar. Google asks for the narrowest scope and turns down broader ones in review. Choosing more calendars (design D) also needs `calendar.calendarlist.readonly`; add it only if Robin picks D.

## Verification (Google's review)

- Sensitive scopes need Google's review before accounts outside the test list can grant them. Restricted scopes (Gmail read) also need a paid security assessment (CASA); sensitive ones don't.
- What the review asks for: a verified domain (sokki.org), homepage and privacy policy on it, a justification per scope with why a narrower one isn't enough, and a demo video showing the consent screen and the feature. Google says about 3–5 business days for sensitive scopes.
- Sokki's Google project (sokki-515722) is already in **Testing** for `gmail.send` (`gmail_account.rs`, `GOOGLE_VERIFIED = false`), with Robin as test user. The calendar scope joins the same review: one submission covers both.
- **Before the review:** up to 100 test users. They see "Google hasn't verified this app" and can go on. In Testing, a refresh token expires after **7 days**, so a test user signs in again weekly (Sokki's project is "In Produktion", unverified: no 7-day limit, see Live test). Sokki must show that plainly ("Google-Zugang abgelaufen, neu verbinden"), not fail silently.
- **Shipping to others before the review:** ~~no~~ corrected 2026-12-10: the project is "In Produktion", so anyone can grant the unreviewed scope after the unverified-app screen, up to 100 users over the project's lifetime (see "Early access" below). The option stays hidden behind `meetings.gmail_testing` until `CALENDAR_VERIFIED` is true.

## Google Workspace accounts (Robin's work account)

- A Workspace admin decides which third-party apps may use the company's Google data (Admin console › Security › API controls). Apps the admin hasn't configured count as "unconfigured", and the admin can block them, or block all sensitive scopes for untrusted apps.
- What the person sees then: Google's error page ("Access blocked: <company> has not approved this app" or similar), and in current Workspace often a button to **ask the admin**; the request lands in the admin's list in the console (Google, "Review & manage third-party app access requests").
- Sokki gets `access_denied` / `admin_policy_enforced` back on the loopback. It shows "Deine Firma lässt Sokki noch nicht zu" with the way out: another account, or the Mac calendar (designs: fourth state).
- For Robin: whether his company allows unconfigured apps is unknown until he signs in once. If it is blocked, his admin has to trust Sokki's client ID; then nothing more is needed on his side.

## One Google connection or two

The Gmail connection (`gmail.send`) belongs to whichever account sends the notes. Robin's connected sender is a private address, but his meetings are in his **work** calendar. So the calendar can't simply add a scope to the Gmail connection: it is a **connection of its own, per account**, with its own refresh token (Keychain service `org.sokki.gcal`, one entry per account). When the calendar account is the Gmail account, incremental auth (`include_granted_scopes=true`) still lets Google show only the new scope.

## Polling and quota

- `events.list` on `primary` with `singleEvents=true`, `orderBy=startTime`, `timeMin = now − 6 h`, `timeMax = end of tomorrow`. That is one request per poll and account.
- Every 5 min, plus right away on wake and when the reminder window opens. Before a due event, the reminder works from the last answer: an event fetched 5 min ago still fires at T−60 s. Robin's per-user limit is 600 requests/min, and the project's is 10,000/min. One request per 5 min per person is nothing.
- A `syncToken` (incremental sync) saves little at this size. A full window each time is simpler and survives token expiry (410 Gone). It isn't used.
- Offline: the last good list stays in memory, and the reminder runs on it. Errors are logged once per change, like EventKit's now.
- Push notifications (`events.watch`) need a public HTTPS endpoint, so a server of ours. They are not used.

## Privacy

- The browser goes to Google, Google redirects to `127.0.0.1` on the Mac (loopback + PKCE, as for Gmail), and the token goes into the macOS Keychain.
- Event data comes straight from `www.googleapis.com` to the Mac, stays in memory, and the meeting's matched event is kept in its folder (`event.json`), as with EventKit. Nothing goes to a server of ours.
- Disconnecting revokes the token at Google (`oauth2.googleapis.com/revoke`) and deletes it from the Keychain.

## Robin-only steps

1. Google Cloud console, project sokki-515722: enable the **Google Calendar API**, and add `calendar.events.readonly` to the consent screen's data access. An agent can do this in the preview browser only if it has Robin's Google login there; otherwise Robin does it (two clicks each).
2. Sign in once in Sokki with his work account ("Verbinden …"), and answer Google's screens. If his company blocks the app, press "request access".
3. Later, for everyone: the review submission (demo video, justification). An agent drafts it; Robin submits, because it runs under his Google account.

## Live test (2026-11-30, evening)

Task (Robin): "Bitte teste alles für mich … wo auch immer möglich im Hintergrund." Done with `crates/meeting-mail/examples/gcal_live.rs`, the app's own sign-in (`gmail::sign_in_for` + `gcal::SCOPES`) and read (`gcal::fetch`) without its window, the consent clicked in Chrome.

- **Robin's Workspace account is not blocked.** Google shows "Google hat diese App nicht überprüft" → "Erweitert" → "Sokki öffnen (unsicher)", then the consent.
- **Google's consent shows the calendar as an unticked checkbox** ("Termine in allen Kalendern abrufen"). Whoever just clicks "Weiter" grants no calendar; Sokki then says so (`no_calendar_scope`, "Neu verbinden und den Kalender anhaken").
- Result: sign-in OK, calendar scope granted, today and tomorrow read: 4 events, 3 with a call link, 3 with guests. Only counts were printed.
- **Project state (Cloud Console, sokki-515722, Robin's second Google account):** the Calendar API was already on. The app is "In Produktion", external, not verified, and 1 of the 100 users counts toward the cap. In production, refresh tokens don't expire after 7 days; that limit only applies to apps in "Testing". The data-access review for `gmail.send` is in progress.
- **Not done:** adding `calendar.events.readonly` on the Data access page. Saving it "updates your verification request", which would put the running Gmail review into a new state. Robin decides when. Requesting the scope works without it, with the unverified warning.
- **Not tested here:** the "Verbinden" button in the installed app. Its window was closed, and opening it would bring it to the front. The app's path after the sign-in (Keychain, a read every 5 min, reminder) is covered headless (`scripts/test-meeting-reminder.sh google`).

## Designs (2026-11-30)

Four versions each on the canvas, Robin picked:

- **Settings: "Kalender A"**, its own group "Kalender" under Settings › Meetings, a row per Google account and one for the Mac. Dropped: B (inside the reminder's group: mixes the source with the reminder switch), C (pick one source: Robin may want both), D (accounts and single calendars: needs the broader `calendar.calendarlist.readonly` scope).
- **Setup: "Einrichtung 4"**, its own step after Permissions that shows the reminder first, then asks (Robin: "dann weiß man was einen erwartet"). Dropped: 1 (a row in Permissions: the screen already holds five rows), 2 (one Google row for Gmail and calendar: breaks when the calendar is a work account and Gmail private), 3 (own step with two source cards: says less about what you get).
- A Workspace block can't be told apart from a cancelled sign-in (Google's page never redirects back), so after any failed Google sign-in setup makes the Mac calendar the main button.

Screenshots: `docs/assets/meeting-reminder/setup-calendar-*.png`.

## Sources

- Sensitive scope verification: https://developers.google.com/identity/protocols/oauth2/production-readiness/sensitive-scope-verification
- Verification requirements: https://support.google.com/cloud/answer/13464321
- App audience, test users, Testing vs. production: https://support.google.com/cloud/answer/15549945
- 7-day refresh tokens in Testing (Google staff, forum): https://groups.google.com/g/adwords-api/c/Z_kihrf6VCE
- Workspace admins, unconfigured apps: https://support.google.com/a/answer/60757 and access requests: https://support.google.com/a/answer/16484119
- Calendar API quota: https://developers.google.com/calendar/api/guides/quota and usage limits https://developers.google.com/calendar/pricing
- Incremental sync: https://developers.google.com/calendar/api/guides/sync
- Sokki: `crates/meeting-mail/src/gmail.rs` (OAuth), `src-tauri/src/meeting/gmail_account.rs` (Keychain, `GOOGLE_VERIFIED`), `src-tauri/swift/calendar.swift` (EventKit).

## Review preparation (2026-12-09)

Task (Robin via the release manager): get `calendar.events.readonly` through Google's review so Google Calendar can ship to everyone (`CALENDAR_VERIFIED`).

- **Console state, 9.12.:** branding verified; data access verified for `gmail.send` (review of 1.12. done, `GOOGLE_VERIFIED = true` since 455937fbf). No calendar scope on the Data access page yet. App "In Produktion", external, 2 of 100 users toward the unverified cap. One OAuth client, "Sokki Mac" (desktop).
- **Saving a new sensitive scope on Data access is the submission:** the page wants the justification (max 1000 characters) and a YouTube link in the same save.
- **A narrower scope exists:** `calendar.events.owned.readonly` ("see the events on Google calendars you own"), marked sensitive like `calendar.events.readonly`, so the review is the same. Sokki reads only `primary`, which the user owns. Not yet tested: whether invitations organized by others (on the user's primary calendar) come with attendees and `hangoutLink`. Google's docs don't define "owned". Test with one live sign-in before switching `gcal::SCOPES` (accept both scopes for already-connected accounts).
- **Demo video rules:** consent flow end to end, consent screen in English, the browser's address bar with the client ID, the unverified-app screen shown, then the feature; YouTube, unlisted. Needs a real screen recording (extension screenshots have no address bar), so a night run.
- **Privacy page:** the calendar section was one sentence; rewritten like the Gmail section (what is read, what it's for, where kept, never, disconnect). Waits for Robin's OK.
- Review time: "up to 10 days" for sensitive scopes.

Sources: https://developers.google.com/identity/protocols/oauth2/production-readiness/sensitive-scope-verification, https://support.google.com/cloud/answer/13464321, https://support.google.com/cloud/answer/13804565, https://developers.google.com/workspace/calendar/api/auth

## Spontaneous meetings into Google Calendar (2026-12-09, design)

Robin: "wenn es ein spontanes meeting gab, dann könnten wir das im Kalender vermerken, und einen Link zu den notes … By default active, aber kann man ausschalten."

- Console (9.12.): `calendar.app.created` ("create secondary calendars and see, create, change and delete events on them") and `calendar.calendarlist.readonly` carry **no** sensitive mark; `calendar.events`, `calendar.events.owned`, `calendar.readonly`, `calendar.events.readonly`, `calendar.events.owned.readonly` do. So a Sokki-owned calendar needs no Google review; writing into the main calendar would.
- Event without guests (guests would get an invitation), names in the description. Notes link via `sokki.org/m#<id>` (id after `#`, never sent to a server), which opens Sokki on the Mac; needs a `sokki://` scheme for the Mac app (only the phone app has one).
- Four versions on the canvas, page "Offen": A own calendar "Sokki" with link and names (recommended), B plus summary and tasks (meeting content at Google), C main calendar (sensitive write scope, review), D every recording, planned ones too.
- **Dropped (Robin, 2026-12-09):** "Scheiß da mal drauf. Wir machen nur die reads". Sokki only reads the calendar; the four boards left the canvas. If it comes back: start from version A (own calendar via the non-sensitive `calendar.app.created`, no guests, link via `sokki.org/m#<id>`).

## Submitted for review (2026-12-09)

- Task: get `calendar.events.owned.readonly` through Google's OAuth review, so Sokki can drop `CALENDAR_VERIFIED=false`.
- Scope: `calendar.events.owned.readonly`. Live test with a Workspace account: sign-in OK, scope granted, events read, an invitation organized by someone else came through with its guests. Consent text (EN): "See the events on Google calendars you own."
- Demo video (1:50, unlisted): https://youtu.be/g8LVSo5yxmA. Made with the test app "Sokki Test Gcal" (`SOKKI_TEST_SHOW_MAIN`, `SOKKI_TEST_OAUTH_URL_FILE`), a made-up event "Weekly sync" with made-up guests, filmed window by window (`screencapture -l<window id>`, never the full screen), cards rendered locally. Shows: Connect, Google's unverified warning, consent with client_id in the address bar, connected account, the reminder, guests offered as speaker names.
- Submitted 2026-12-09 (Data access → Verification center → "Zur Prüfung einreichen"). Saving the Data access page alone does not submit; the Verification center's "Prepare for verification" does. Status after: "Der Datenzugriff Ihrer Anwendung wird überprüft." Google: up to 10 days, answers go to the project's contact address.
- Open at submission: sokki.org/privacy still named `calendar.events.readonly`; the new text (Robin's OK 2026-12-09) goes live with the next release. The reviewers were told so in "Additional information".
- After approval: `CALENDAR_VERIFIED=true` in `src-tauri/src/meeting/gcal_account.rs`, remove the "soon" badge on sokki.org (needs a website OK).

## Early access before the review (2026-12-10)

- Task (release manager, from user feedback): a user on Google Calendar can only connect the Mac calendar. Check the review, find the simplest way to give him Google Calendar now, test it end to end.
- **Review status (Verification center, 10.12.):** homepage and branding checked (9.12.); the privacy policy is being checked; app functions, appropriate data access and minimum scopes are still open. The panel now says the review "can take 4 to 6 weeks", first mail from Trust and Safety within 3–5 days. The developer page still says "up to 10 days". sokki.org/privacy already names `calendar.events.owned.readonly`.
- **Simplest way, no console step:** the app is in production, so no test-user list is needed (test users only exist in "Testing"). The user runs `sokki config meetings.gmail_testing true` (or, without `~/.local/bin/sokki`, `/Applications/Sokki.app/Contents/Resources/resources/bin/sokki config meetings.gmail_testing true`), then Settings › Meetings › Kalender › Google Kalender › "Verbinden …", and on Google's page "Erweitert" → "Sokki öffnen (unsicher)" and ticks the calendar box. No 7-day token expiry (that is Testing only).
- **User cap:** 2 of 100, lifetime, cannot be reset; each early user takes one slot. After approval the cap no longer applies.
- **Test (PASS, 10.12., build of meetings 9b05757b4):** `scripts/night/test-gcal-testing.sh` (background, off-screen test app "Sokki Test Gcal" with Google's real client): switch off → no row; the user's command while the app runs → row within 15 s, no restart; "Verbinden" → Google's sign-in URL with `calendar.events.owned.readonly`, Sokki's client and the loopback. Opened in Chrome, Google shows its account chooser "Weiter zu Sokki" (no block); not clicked further. The rest (unverified screen → consent → events read) was shown live with this scope on 9.12. (demo video).

Sources: https://support.google.com/cloud/answer/15549945 (production vs. testing, user cap, 7-day expiry under Testing), https://support.google.com/cloud/answer/7454865 (unverified app screen, 100 new users), https://developers.google.com/identity/protocols/oauth2/production-readiness/sensitive-scope-verification (up to 10 days).

## Google's answer and the second video (2026-12-11)

- Task: Google's Trust and Safety answered on 11.12. (Verification center: homepage, branding and minimum scopes pass; privacy policy and app functionality open). They asked for (1) a live, uncut video that shows the scope's full use, the consent screen with every scope readable, and scopes matching the console, (2) test credentials or why none are needed, plus step-by-step instructions, (3) data protection mechanisms in the privacy policy. Fix all three and reply.
- Why the first video failed: it was stitched from window captures and cards, not one take.
- Privacy policy: sokki.org/privacy got "How your Google data is protected" (transport, Keychain, memory-only events, storage on the Mac, logs, who can see it, deleting) and the full list of calendar uses (website commit 4992c2e34, merged as 24adcc8f5).
- Second video (8:06, one take, unlisted): https://youtu.be/KWIezd1MVyw. Recorded with `backstage` (private repo github.com/feynnon/backstage): a hidden virtual display, the test app "Sokki Test Gcal" and a separate Chrome profile on it, clicks through Accessibility and the DevTools protocol with a drawn pointer; the person at the Mac kept working. Only blur: the test account's other calendar entries in the first 16 s. Shows: the event "Weekly sync" (Meet link, one guest, agenda), Connect, account chooser, unverified screen, consent with "See access details" opened, connected row ("today and tomorrow: 6"), the reminder 3 min before with title and time, Join starts the recording, Disconnect.
- The Data Access page does not save a new video link while the review is open (Save looks fine, a reload shows the old link). The Verification center says to reply to the mail thread; the reply with the new link, test steps and the policy link went out 2026-12-11 from the project owner account.
- Found while recording (not fixed): Join on the reminder 3 min before the event's start recorded "Google Meet, 12:10", not "Weekly sync", and offered no guest names as speakers. The video therefore doesn't show the guests-as-speakers use. Worth a look: the event is probably only matched once it has started.

## Approved (2026-12-15)

- Google's Third Party Data Safety Team approved the OAuth verification for `calendar.events.owned.readonly` (project sokki-515722) on 2026-12-15, six days after the 9.12. submission.
- `CALENDAR_VERIFIED` is now `true` (`src-tauri/src/meeting/gcal_account.rs`): Google Calendar shows in setup and Settings › Meetings › Calendar for everyone, without the unverified-app screen. `meetings.gmail_testing` no longer gates anything.
- A new scope or a change to the consent screen needs a new review (Google's approval mail).
