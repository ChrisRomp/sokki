//! Language-model settings, status, the built-in model, Ollama, and
//! downloading a model.
//!
//! The model itself is called by `meeting_core::summary`; this module
//! turns the person's settings into that config, answers "is it ready?",
//! and runs the built-in model ([`open`]).
//!
//! The built-in model ("builtin") is one GGUF file from [`BUILTIN_MODEL`],
//! run by llama.cpp's `llama-server` on the GPU (Metal) in its own process:
//! a crash or hang there can't take the app down. It runs only while a
//! summary is written and quits right after, which frees its memory.

use anyhow::{bail, Context, Result};
use meeting_core::cli_llm::CliKind;
use meeting_core::summary::{Backend, LlmConfig};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

/// Which language model to use, as the person set it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LlmSettings {
    /// "builtin" (llama.cpp inside Sokki), "local" (Ollama or another
    /// server at `base_url`), or a cloud provider from [`CLOUD_PROVIDERS`].
    pub provider: String,
    /// Cloud model; empty means [`default_cloud_model`].
    pub cloud_model: String,
    /// Local server: Ollama's address, or an OpenAI-style base ending in `/v1`.
    pub base_url: String,
    /// Local model name.
    pub model: String,
    /// API keys per cloud provider.
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub keys: HashMap<String, String>,
    /// Model for a CLI provider ("opus", "sonnet", a Codex model name);
    /// empty means [`default_cli_model`].
    pub cli_model: String,
    /// The CLI binary, when it isn't where [`find_cli`] looks. Empty: found.
    pub cli_path: String,
    /// More Claude Code logins: config folders (`CLAUDE_CONFIG_DIR`) of
    /// other subscriptions, besides those Sokki finds ([`claude_dirs`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub claude_config_dirs: Vec<String>,
}

impl Default for LlmSettings {
    fn default() -> Self {
        LlmSettings {
            provider: DEFAULT_PROVIDER.into(),
            cloud_model: String::new(),
            base_url: "http://localhost:11434".into(),
            model: "qwen3.5:9b".into(),
            keys: HashMap::new(),
            cli_model: String::new(),
            cli_path: String::new(),
            claude_config_dirs: Vec::new(),
        }
    }
}

/// The built-in model on Macs and Windows; Ollama elsewhere. Intel Macs ship no
/// llama-server (Gemma is too slow on their CPUs, and Metal on their AMD
/// GPUs is broken in llama.cpp; docs/research/intel-mac-2026-12.md), so
/// there summaries start off and run only through a coding CLI the person
/// picks (Robin, 4.12.2026: "nur über die Claude Code subs oder Codex");
/// "builtin" is just the value that sends nothing anywhere until then.
pub const DEFAULT_PROVIDER: &str = if cfg!(any(target_os = "macos", windows)) {
    BUILTIN
} else {
    "local"
};

/// Provider id of the built-in model.
pub const BUILTIN: &str = "builtin";

/// A model file the built-in engine can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinModel {
    /// Model name in requests and logs.
    pub id: &'static str,
    /// File name under the models directory's `llm/` folder.
    pub file: &'static str,
    /// Pinned to one revision, so the checksum stays valid.
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
    /// The model's own sampling defaults, as its publisher gives them, for
    /// llama-server. Needed because the GGUF carries none and llama.cpp's
    /// fallback (temperature 0.8, top-k 40, min-p 0.05) is not the model's.
    /// Requests still send no sampling values.
    pub sampling: &'static [&'static str],
    /// Context the server runs with, in tokens.
    pub context: usize,
    /// A small draft model from the same publisher for speculative
    /// decoding (llama.cpp's `--spec-type draft-mtp`): it guesses the next
    /// tokens and the model checks them in one pass, which makes writing
    /// faster without changing what is written.
    pub draft: Option<ModelFile>,
}

/// One downloadable model file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelFile {
    /// File name under the models directory's `llm/` folder.
    pub file: &'static str,
    /// Pinned to one revision, so the checksum stays valid.
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
}

impl BuiltinModel {
    /// The model's files: its weights, then its draft model if it has one.
    pub fn files(&self) -> Vec<ModelFile> {
        let weights = ModelFile {
            file: self.file,
            url: self.url,
            sha256: self.sha256,
            size: self.size,
        };
        std::iter::once(weights).chain(self.draft).collect()
    }

    /// Bytes to download for all of [`files`](Self::files).
    pub fn download_size(&self) -> u64 {
        self.files().iter().map(|f| f.size).sum()
    }
}

/// Gemma 4 E4B (Google, Apache-2.0), Q4_K_M as quantized by Unsloth, pinned
/// to one revision.
const GEMMA_WEIGHTS: ModelFile = ModelFile {
    file: "gemma-4-E4B-it-Q4_K_M.gguf",
    url: "https://huggingface.co/unsloth/gemma-4-E4B-it-GGUF/resolve/bfc15c382204943c3a8fff0c750b94ae2364d7a3/gemma-4-E4B-it-Q4_K_M.gguf",
    sha256: "85a896a047553e842f25297ee5b031d64ff30147d9c4af17b1e4b394cd1fab87",
    size: 4_977_171_584,
};

/// Gemma 4 E4B's MTP draft model, from the same repository.
const GEMMA_DRAFT: ModelFile = ModelFile {
    file: "mtp-gemma-4-E4B-it.gguf",
    url: "https://huggingface.co/unsloth/gemma-4-E4B-it-GGUF/resolve/bfc15c382204943c3a8fff0c750b94ae2364d7a3/mtp-gemma-4-E4B-it.gguf",
    sha256: "b6a723115efa510d3b3215db1e26790dae84cd08c2134a764f3d194f1f0c3376",
    size: 98_653_248,
};

/// The built-in model for meeting summaries and titles: Gemma 4 E4B, the
/// same files as [`CLEANUP_MODEL`] (one download for both). It replaced
/// Qwen 3.5 9B on 25.11.2026 (Robin: "Yes, replace it"). In two fully blind
/// ratings of 8 summaries per model on 4 real meetings, through this summary
/// code and llama-server, it scored 3.25 of 5 for both raters against 2.38
/// and 2.25, with about half the wrong facts (7/12 vs 12/24) and mix-ups
/// (3/3 vs 9/6), better in every meeting; 22 s instead of 42 s per summary.
/// 5.6 GB resident with the draft model at 16k context (sample meeting,
/// 25.11.), against 6.2–6.4 GB; 5.2–5.8 GB at 32k on 45–65-minute calls.
pub const BUILTIN_MODEL: BuiltinModel = BuiltinModel {
    id: "gemma-4-e4b-it-q4_k_m",
    file: GEMMA_WEIGHTS.file,
    url: GEMMA_WEIGHTS.url,
    sha256: GEMMA_WEIGHTS.sha256,
    size: GEMMA_WEIGHTS.size,
    // Gemma 4's model card: temperature 1.0, top-p 0.95, top-k 64. The card
    // names no min-p, and llama-server's own default is 0.05, so 0 as in the
    // summary test; no presence or repeat penalty.
    sampling: &[
        "--temp",
        "1.0",
        "--top-p",
        "0.95",
        "--top-k",
        "64",
        "--min-p",
        "0",
        "--repeat-penalty",
        "1.0",
    ],
    // A meeting up to about this size goes in one request, a longer one
    // (about 100 minutes and more) in parts. 32k instead of 16k since
    // 10.12.2026: 45–65-minute calls in one request instead of 4–6 parts
    // are 30–40 % faster with notes as good (blind judges, 3 calls × 3),
    // for ~0.2 GB more at peak (5.8 GB); Gemma 4 shares its key/value cache
    // across layers (`docs/research/summary-quality-2026-12.md`).
    context: 32_768,
    // Writes faster (53 instead of 33 tokens/s in the dictation tests);
    // llama.cpp checks each drafted token against the model's own sample.
    draft: Some(GEMMA_DRAFT),
};

/// Gemma 4 E4B with its MTP draft model, set up to clean up dictations
/// (`crate::cleanup`). Chosen on 24.11.2026 from blind ratings against 15
/// of Robin's own ideal corrections (3.0 of 5, the fewest meaning errors of
/// the models that really clean up; Qwen 3.5 4B/9B scored lower). On an M1
/// Pro it writes 53 tokens/s with the draft model (82 % of drafted tokens
/// accepted; 33 tokens/s without) and holds 4.5–5 GB.
pub const CLEANUP_MODEL: BuiltinModel = BuiltinModel {
    id: "gemma-4-e4b-it-q4_k_m",
    file: GEMMA_WEIGHTS.file,
    url: GEMMA_WEIGHTS.url,
    sha256: GEMMA_WEIGHTS.sha256,
    size: GEMMA_WEIGHTS.size,
    // Gemma 4's model card, with llama-server's other defaults, as in the
    // dictation tests.
    sampling: &["--temp", "1.0", "--top-p", "0.95", "--top-k", "64"],
    // A dictation step is the prompt (~650 tokens), up to 800 characters
    // of context and about 60 words in and out: 8192 is plenty.
    context: 8_192,
    draft: Some(GEMMA_DRAFT),
};

/// Files of the built-in model Gemma replaced (Qwen 3.5 9B, 5.7 GB). They
/// are deleted once Gemma is downloaded ([`remove_replaced_models`]).
const REPLACED_FILES: &[&str] = &["Qwen3.5-9B-Q4_K_M.gguf", "Qwen3.5-9B-Q4_K_M.gguf.part"];

/// Where the built-in engine and its model live; set once by the host.
#[derive(Debug, Clone, Default)]
pub struct BuiltinPaths {
    /// The `llama-server` executable.
    pub server: Option<PathBuf>,
    /// Directory for model files (the model goes into its `llm/` folder).
    pub models_dir: Option<PathBuf>,
}

static BUILTIN_PATHS: std::sync::OnceLock<BuiltinPaths> = std::sync::OnceLock::new();

/// Tells the engine where the built-in model's server and files are. Call
/// once at startup; later calls are ignored. `SOKKI_LLAMA_SERVER` overrides
/// the server path (for tests and measurements).
pub fn set_builtin_paths(paths: BuiltinPaths) {
    let _ = BUILTIN_PATHS.set(paths);
}

pub(crate) fn builtin_server() -> Option<PathBuf> {
    std::env::var_os("SOKKI_LLAMA_SERVER")
        .map(PathBuf::from)
        .or_else(|| BUILTIN_PATHS.get().and_then(|p| p.server.clone()))
}

/// Where the built-in model file belongs, whether or not it is there yet.
pub fn builtin_model_path() -> Option<PathBuf> {
    file_path(BUILTIN_MODEL.file)
}

/// Where a model file belongs, whether or not it is there yet.
pub(crate) fn file_path(file: &str) -> Option<PathBuf> {
    BUILTIN_PATHS
        .get()
        .and_then(|p| p.models_dir.as_ref())
        .map(|d| d.join("llm").join(file))
}

fn builtin_model_present() -> bool {
    model_present(&BUILTIN_MODEL)
}

/// Whether all of a model's files are downloaded.
pub fn model_present(m: &BuiltinModel) -> bool {
    m.files().iter().all(|f| {
        file_path(f.file)
            .and_then(|p| std::fs::metadata(p).ok())
            .is_some_and(|d| d.len() == f.size)
    })
}

/// Deletes the files of the built-in model Gemma replaced (Qwen 3.5 9B,
/// 5.7 GB), but only once Gemma is downloaded, so summaries always have a
/// model. Returns the bytes freed.
pub fn remove_replaced_models() -> u64 {
    if !model_present(&BUILTIN_MODEL) {
        return 0;
    }
    let mut freed = 0;
    for name in REPLACED_FILES {
        let Some(path) = file_path(name) else {
            continue;
        };
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        match std::fs::remove_file(&path) {
            Ok(()) => {
                log::info!(
                    "Deleted the replaced language model {} ({} MB)",
                    path.display(),
                    meta.len() / 1_000_000
                );
                freed += meta.len();
            }
            Err(e) => log::warn!("Could not delete {}: {e}", path.display()),
        }
    }
    freed
}

/// Whether the model Gemma replaced is on disk and Gemma is not: the person
/// chose the built-in model before, so Gemma is downloaded for them.
pub fn replaced_model_waiting() -> bool {
    !model_present(&BUILTIN_MODEL) && file_path(REPLACED_FILES[0]).is_some_and(|p| p.exists())
}

/// Whether this build ships llama-server, which runs the built-in models.
/// Never on Intel Macs, even if a stray arm64 server sits in the bundle:
/// they run only the person's CLI (docs/research/intel-mac-2026-12.md).
pub fn builtin_server_available() -> bool {
    !cfg!(all(target_os = "macos", target_arch = "x86_64"))
        && builtin_server().is_some_and(|p| p.exists())
}

/// Downloads all of a model's files, resuming partial downloads; progress
/// counts all files together.
pub fn download_model(m: &BuiltinModel, mut progress: impl FnMut(PullProgress)) -> Result<()> {
    let total = m.download_size();
    let mut before = 0;
    for f in m.files() {
        let dest = file_path(f.file).context("No folder for the model")?;
        download_file(&f, &dest, &mut |p: PullProgress| {
            // Each file's "success" only ends that file.
            if p.status == "success" {
                return;
            }
            progress(PullProgress {
                status: p.status,
                completed: before + p.completed,
                total,
            })
        })?;
        before += f.size;
    }
    progress(PullProgress {
        status: "success".into(),
        completed: total,
        total,
    });
    Ok(())
}

/// Starts llama-server with `m` for one job; dropping the server stops it.
/// `background`: macOS's background band (see [`open_with`]).
pub fn start_server(m: &BuiltinModel, background: bool) -> Result<Server> {
    let band = if background {
        Band::Background
    } else {
        Band::Normal
    };
    start_server_in(m, band)
}

/// How llama-server runs next to other work (macOS; on Windows the
/// background band runs below normal priority, the rest as normal).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Band {
    Normal,
    /// macOS's background band: efficiency cores, low GPU priority,
    /// throttled disk reads. It cannot be lifted later from outside (on
    /// 26.11.2026 neither `taskpolicy -B -p` nor `setpriority` sped up a
    /// process started this way), so only for work that stays in it.
    Background,
    /// Normal priority with throttled disk reads: loading the model during a
    /// meeting reads its 5 GB behind the recording's own disk access, and
    /// the summary afterwards runs at full speed.
    ThrottledReads,
}

fn start_server_in(m: &BuiltinModel, band: Band) -> Result<Server> {
    let bin = builtin_server().context("This build of Sokki has no built-in language model")?;
    if !model_present(m) {
        bail!("The language model is not downloaded");
    }
    Server::start(&bin, m, band)
}

/// The built-in model loaded ahead of a summary, while a meeting records
/// ([`preload`]): the next job that opens the built-in model takes it
/// instead of loading the model again.
static PRELOADED: std::sync::Mutex<Option<Server>> = std::sync::Mutex::new(None);

fn preloaded_slot() -> std::sync::MutexGuard<'static, Option<Server>> {
    PRELOADED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Loads the built-in summary model now and keeps it running for the next
/// summary, with throttled disk reads ([`Band::ThrottledReads`]). Returns
/// the server's pid; does nothing when one is loaded already.
pub fn preload() -> Result<u32> {
    {
        let mut slot = preloaded_slot();
        if let Some(s) = slot.as_mut() {
            if s.running() {
                return Ok(s.pid());
            }
        }
    }
    let server = start_server_in(&BUILTIN_MODEL, Band::ThrottledReads)?;
    let pid = server.pid();
    // Two preloads at once: the second one's server is dropped.
    let mut slot = preloaded_slot();
    if slot.as_mut().is_some_and(|s| s.running()) {
        return Ok(pid);
    }
    *slot = Some(server);
    Ok(pid)
}

/// Whether a preloaded model is waiting.
pub fn preloaded() -> bool {
    preloaded_slot().as_mut().is_some_and(|s| s.running())
}

/// Stops a preloaded model that no summary took, freeing its memory.
/// Returns whether one was there. The server quits on its own thread.
pub fn drop_preloaded() -> bool {
    let Some(server) = preloaded_slot().take() else {
        return false;
    };
    let _ = std::thread::Builder::new()
        .name("llm-preload-stop".into())
        .spawn(move || drop(server));
    true
}

/// Takes the preloaded model, if it still runs.
fn take_preloaded() -> Option<Server> {
    let mut server = preloaded_slot().take()?;
    server.running().then_some(server)
}

/// Provider ids that can summarise in the cloud, as in Sokki's provider list.
pub const CLOUD_PROVIDERS: [&str; 3] = ["anthropic", "openai", "openrouter"];

/// Provider ids of the coding CLIs Sokki can use as its language model: the
/// person's own `claude`, `codex` or `copilot`, signed in to their
/// subscription (`meeting_core::cli_llm`). The transcript goes to Anthropic,
/// OpenAI or GitHub. `opencode_cli` (the person's `opencode`, with whatever
/// provider they signed in to there) has no row in the settings yet; set it
/// with `sokki config`.
pub const CLI_PROVIDERS: [&str; 4] = ["claude_cli", "codex_cli", "copilot_cli", "opencode_cli"];

/// The CLI behind a provider id, if it is one.
pub fn cli_kind(provider: &str) -> Option<CliKind> {
    match provider.trim() {
        "claude_cli" => Some(CliKind::Claude),
        "codex_cli" => Some(CliKind::Codex),
        "copilot_cli" => Some(CliKind::Copilot),
        "opencode_cli" => Some(CliKind::OpenCode),
        _ => None,
    }
}

/// The provider id of a CLI.
pub fn cli_provider(kind: CliKind) -> &'static str {
    match kind {
        CliKind::Claude => "claude_cli",
        CliKind::Codex => "codex_cli",
        CliKind::Copilot => "copilot_cli",
        CliKind::OpenCode => "opencode_cli",
    }
}

/// Whether this provider sends the transcript off the computer (a cloud
/// API or a CLI): notes say so in their Sokki line.
pub fn leaves_device(provider: &str) -> bool {
    CLOUD_PROVIDERS.contains(&provider.trim()) || cli_kind(provider).is_some()
}

/// Model used when `cli_model` is empty. Measured in
/// `docs/research/cli-llm-provider-2026-11.md`.
/// The model these settings write with, as "provider|model" (as the
/// settings window names it: "builtin|gemma-4-e4b", "claude_cli|sonnet",
/// "codex_cli|", "anthropic|claude-opus-5-5", "local|qwen3.5:9b").
pub fn model_key(s: &LlmSettings) -> String {
    let provider = s.provider.trim();
    if provider == BUILTIN {
        return format!("{BUILTIN}|{}", BUILTIN_MODEL.id);
    }
    if let Some(kind) = cli_kind(provider) {
        let m = match s.cli_model.trim() {
            "" => default_cli_model(kind),
            m => m,
        };
        return format!("{provider}|{m}");
    }
    if CLOUD_PROVIDERS.contains(&provider) {
        let m = match s.cloud_model.trim() {
            "" => default_cloud_model(provider),
            m => m,
        };
        return format!("{provider}|{m}");
    }
    format!("local|{}", s.model.trim())
}

pub fn default_cli_model(kind: CliKind) -> &'static str {
    match kind {
        // Sonnet: notes as good as Opus's (4.9 of 5 both, R16 set) and
        // faster (Robin, 3 Dec 2026: "opus ist ja eh nicht besser").
        CliKind::Claude => "sonnet",
        // Empty: Codex's own default (Sokki ignores the person's
        // config.toml, so this is Codex's built-in choice).
        CliKind::Codex => "",
        // Empty: Copilot Fusion (Auto) — GitHub Copilot selects the best model.
        CliKind::Copilot => "",
        // Empty: the model in the person's own OpenCode config.
        CliKind::OpenCode => "",
    }
}

/// Where the CLI is: `explicit` if it is a file, else, in this order, the
/// first match on Sokki's PATH, in the folders CLIs are usually installed
/// to (an app started from Finder has none of the shell's PATH), what the
/// person's login shell finds (`$SHELL -lic 'command -v claude'`: nvm,
/// asdf, custom PATHs), and the CLI the Claude or ChatGPT desktop app ships
/// with. A found path is remembered until it disappears.
pub fn find_cli(kind: CliKind, explicit: &str) -> Option<PathBuf> {
    let explicit = explicit.trim();
    if !explicit.is_empty() {
        let p = PathBuf::from(explicit);
        return p.is_file().then_some(p);
    }
    let mut cache = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = cache.get(&kind).filter(|p| is_executable(p)) {
        return Some(p.clone());
    }
    let found = search_cli(kind);
    match &found {
        Some(p) => {
            log::info!("{} found: {}", kind.label(), p.display());
            cache.insert(kind, p.clone());
        }
        None => {
            cache.remove(&kind);
        }
    }
    found
}

static FOUND: std::sync::LazyLock<std::sync::Mutex<HashMap<CliKind, PathBuf>>> =
    std::sync::LazyLock::new(Default::default);

/// Forgets where the CLI was, so the next [`find_cli`] looks again (after
/// Sokki installed it).
pub fn forget_found(kind: CliKind) {
    FOUND
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&kind);
    if kind == CliKind::Copilot {
        forget_copilot_models();
    }
}

fn search_cli(kind: CliKind) -> Option<PathBuf> {
    // Tests: only these folders, so the CLIs on this Mac stay out of it.
    let names = kind.file_names();
    let in_dirs = |dirs: Vec<PathBuf>| {
        dirs.into_iter()
            .flat_map(|d| names.iter().map(move |n| d.join(n)))
            .find(|p| is_executable(p))
    };
    if let Some(dirs) = std::env::var_os("SOKKI_CLI_DIRS").filter(|d| !d.is_empty()) {
        return in_dirs(std::env::split_paths(&dirs).collect());
    }
    let home = meeting_core::cli_llm::home_dir();
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.extend(meeting_core::cli_llm::extra_dirs(&home));
    in_dirs(dirs)
        .or_else(|| login_shell_finds(kind.binary()))
        .or_else(|| app_bundled_cli(kind, &home))
}

/// What the person's login shell finds for `name`, asked with a 5-second
/// limit (a slow shell profile must not hang Sokki).
fn login_shell_finds(name: &str) -> Option<PathBuf> {
    // Windows has no login shell; PATH and the usual folders were it.
    if cfg!(windows) {
        return None;
    }
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/bin/zsh".into());
    let mut child = std::process::Command::new(shell)
        .args(["-lic", &format!("command -v {name}")])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(30))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut out = String::new();
    use std::io::Read;
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    out.lines()
        .map(str::trim)
        .filter(|l| l.starts_with('/'))
        .map(PathBuf::from)
        .find(|p| is_executable(p))
}

/// The CLI a desktop app brings along: the Claude app keeps Claude Code
/// under Application Support (one folder per version, the newest wins), the
/// ChatGPT app ships `codex` in its bundle.
fn app_bundled_cli(kind: CliKind, home: &std::path::Path) -> Option<PathBuf> {
    match kind {
        CliKind::Claude => {
            let root = home.join("Library/Application Support/Claude/claude-code");
            let mut versions: Vec<PathBuf> = std::fs::read_dir(root)
                .ok()?
                .flatten()
                .map(|e| e.path())
                .collect();
            // "2.1.10" after "2.1.9": compare the numbers, not the text.
            let key = |p: &PathBuf| -> Vec<u64> {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .split('.')
                    .map(|x| x.parse().unwrap_or(0))
                    .collect()
            };
            versions.sort_by_key(key);
            versions.into_iter().rev().find_map(|v| {
                std::fs::read_dir(v)
                    .ok()?
                    .flatten()
                    .map(|e| e.path().join("claude.app/Contents/MacOS/claude"))
                    .find(|p| is_executable(p))
            })
        }
        CliKind::Codex => [
            "/Applications/ChatGPT.app/Contents/Resources/codex-cli/bin/codex",
            "/Applications/Codex.app/Contents/Resources/codex",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| is_executable(p)),
        CliKind::Copilot | CliKind::OpenCode => None,
    }
}

fn is_executable(p: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}

/// A CLI found on this computer, for the hint and the settings screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundCli {
    /// "claude_cli", "codex_cli" or "copilot_cli".
    pub provider: String,
    pub path: String,
    /// Signed in, asked without spending tokens; `None`: couldn't ask.
    pub logged_in: Option<bool>,
}

/// Looks for the CLIs once in the background at startup, so the first job
/// and the settings page find them at once; logs what it found.
pub fn find_clis_in_background() {
    std::thread::spawn(|| {
        let found = found_clis();
        if found.is_empty() {
            log::info!("No Claude Code, Codex or GitHub Copilot CLI found");
        }
        for c in found {
            log::info!(
                "CLI {} at {} ({})",
                c.provider,
                c.path,
                match c.logged_in {
                    Some(true) => "signed in",
                    Some(false) => "signed out",
                    None => "login state unknown",
                }
            );
        }
    });
}

/// Returns `cli_path` as an explicit binary hint for `kind` only when it
/// belongs to `kind` (either `llm_provider` selects `kind`, or the binary
/// filename mentions `kind.binary()`). Prevents passing one CLI's custom path
/// to a different provider's discovery.
pub fn cli_path_hint<'a>(kind: CliKind, llm_provider: &str, cli_path: &'a str) -> &'a str {
    let p = cli_path.trim();
    if p.is_empty() {
        return "";
    }
    if cli_kind(llm_provider) == Some(kind) {
        return p;
    }
    let name = std::path::Path::new(p)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name.contains(kind.binary()) {
        p
    } else {
        ""
    }
}

/// The CLIs installed here, each with its login state. Takes about a
/// second per CLI (it asks the CLI); call it off the main thread.
pub fn found_clis() -> Vec<FoundCli> {
    found_clis_with_hint("", "")
}

/// Same as [`found_clis`], also honoring a user-configured `meetings.cli_path`
/// for its matching provider (`llm_provider` or filename match) so UI
/// discovery matches runtime provider resolution.
pub fn found_clis_with_hint(llm_provider: &str, cli_path: &str) -> Vec<FoundCli> {
    [CliKind::Claude, CliKind::Codex, CliKind::Copilot]
        .into_iter()
        .filter_map(|k| {
            let path = find_cli(k, cli_path_hint(k, llm_provider, cli_path))?;
            Some(FoundCli {
                provider: cli_provider(k).into(),
                logged_in: meeting_core::cli_llm::logged_in(k, &path),
                path: path.to_string_lossy().into_owned(),
            })
        })
        .collect()
}

/// Cached Copilot model catalog (5-minute TTL, keyed by binary path) so
/// Settings re-renders do not spawn `copilot --server` repeatedly, with
/// singleflight coalescing so concurrent cold-cache requests spawn at most one
/// server.
struct CopilotModelsCache {
    binary: PathBuf,
    fetched_at: std::time::Instant,
    models: Vec<meeting_core::cli_llm::CopilotModel>,
}

struct CopilotCatalogState {
    entry: Option<CopilotModelsCache>,
    in_flight: Option<PathBuf>,
    generation: u64,
    forget_gen: u64,
    #[cfg(test)]
    coalescing_waiters: usize,
    last_outcome: Option<(
        u64,
        u64,
        PathBuf,
        std::result::Result<Vec<meeting_core::cli_llm::CopilotModel>, String>,
    )>,
}

struct CopilotCatalogCache {
    state: std::sync::Mutex<CopilotCatalogState>,
    cvar: std::sync::Condvar,
}

impl CopilotCatalogCache {
    fn new() -> Self {
        Self {
            state: std::sync::Mutex::new(CopilotCatalogState {
                entry: None,
                in_flight: None,
                generation: 0,
                forget_gen: 0,
                #[cfg(test)]
                coalescing_waiters: 0,
                last_outcome: None,
            }),
            cvar: std::sync::Condvar::new(),
        }
    }

    #[cfg(test)]
    fn wait_for_coalescing_waiters(&self, target: usize) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        while st.coalescing_waiters < target {
            st = self.cvar.wait(st).unwrap_or_else(|e| e.into_inner());
        }
    }

    fn forget(&self) {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.entry = None;
        st.last_outcome = None;
        st.forget_gen = st.forget_gen.wrapping_add(1);
        self.cvar.notify_all();
    }

    fn get_or_fetch<F, C>(
        &self,
        path: &std::path::Path,
        force: bool,
        ttl: Duration,
        now: C,
        fetch: F,
    ) -> Result<Vec<meeting_core::cli_llm::CopilotModel>>
    where
        F: Fn(&std::path::Path) -> Result<Vec<meeting_core::cli_llm::CopilotModel>>,
        C: Fn() -> std::time::Instant,
    {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let seen_forget = loop {
            if !force {
                if let Some(entry) = st.entry.as_ref() {
                    if entry.binary == path
                        && now().saturating_duration_since(entry.fetched_at) < ttl
                    {
                        return Ok(entry.models.clone());
                    }
                }
            }
            if st.in_flight.as_deref() == Some(path) {
                let observed_gen = st.generation;
                #[cfg(test)]
                {
                    st.coalescing_waiters += 1;
                    self.cvar.notify_all();
                }
                while st.in_flight.as_deref() == Some(path) && st.generation == observed_gen {
                    st = self.cvar.wait(st).unwrap_or_else(|e| e.into_inner());
                }
                #[cfg(test)]
                {
                    st.coalescing_waiters -= 1;
                }
                if let Some((gen, outcome_forget, ref bin, ref outcome)) = st.last_outcome {
                    if gen > observed_gen && outcome_forget == st.forget_gen && bin == path {
                        return match outcome {
                            Ok(models) => Ok(models.clone()),
                            Err(msg) => Err(anyhow::anyhow!("{msg}")),
                        };
                    }
                }
                continue;
            }
            if st.in_flight.is_some() {
                st = self.cvar.wait(st).unwrap_or_else(|e| e.into_inner());
                continue;
            }
            st.in_flight = Some(path.to_path_buf());
            break st.forget_gen;
        };
        drop(st);

        struct InFlightGuard<'a> {
            cache: &'a CopilotCatalogCache,
            armed: bool,
        }
        impl Drop for InFlightGuard<'_> {
            fn drop(&mut self) {
                if self.armed {
                    let mut st = self.cache.state.lock().unwrap_or_else(|e| e.into_inner());
                    st.in_flight = None;
                    st.generation = st.generation.wrapping_add(1);
                    self.cache.cvar.notify_all();
                }
            }
        }

        let mut guard = InFlightGuard {
            cache: self,
            armed: true,
        };
        let res = fetch(path);

        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.armed = false;
        st.in_flight = None;
        st.generation = st.generation.wrapping_add(1);
        let gen = st.generation;
        if st.forget_gen == seen_forget {
            match &res {
                Ok(models) => {
                    st.entry = Some(CopilotModelsCache {
                        binary: path.to_path_buf(),
                        fetched_at: now(),
                        models: models.clone(),
                    });
                    st.last_outcome =
                        Some((gen, seen_forget, path.to_path_buf(), Ok(models.clone())));
                }
                Err(e) => {
                    st.last_outcome =
                        Some((gen, seen_forget, path.to_path_buf(), Err(format!("{e:#}"))));
                }
            }
        }
        self.cvar.notify_all();
        res
    }
}

const COPILOT_MODELS_TTL: Duration = Duration::from_secs(300);

static COPILOT_MODELS: std::sync::LazyLock<CopilotCatalogCache> =
    std::sync::LazyLock::new(CopilotCatalogCache::new);

/// Clears the cached GitHub Copilot model list (e.g. after sign-in or CLI install).
pub fn forget_copilot_models() {
    COPILOT_MODELS.forget();
}

/// Lists available GitHub Copilot models from the local `copilot` CLI via
/// JSON-RPC without spending tokens. Results are cached for 5 minutes per
/// binary path unless `force` is true, and concurrent cold-cache requests are
/// coalesced so at most one `copilot` server is spawned.
pub fn copilot_models(
    s: &LlmSettings,
    force: bool,
) -> Result<Vec<meeting_core::cli_llm::CopilotModel>> {
    let explicit = if s.provider.trim() == "copilot_cli" {
        s.cli_path.as_str()
    } else {
        ""
    };
    let path = find_cli(CliKind::Copilot, explicit)
        .ok_or_else(|| anyhow::anyhow!("GitHub Copilot CLI not found"))?;
    COPILOT_MODELS.get_or_fetch(
        &path,
        force,
        COPILOT_MODELS_TTL,
        std::time::Instant::now,
        meeting_core::cli_llm::copilot_models,
    )
}

// ------------------------------------------------------- Claude Code logins

/// Config folders known to be signed out ([`claude_accounts`]): left out
/// of the logins asked, so a job doesn't start Claude Code for nothing.
static SIGNED_OUT: std::sync::LazyLock<std::sync::Mutex<Vec<PathBuf>>> =
    std::sync::LazyLock::new(Default::default);

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn expand(path: &str, home: &std::path::Path) -> Option<PathBuf> {
    let p = path.trim();
    if p.is_empty() {
        return None;
    }
    let p = match p.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None if p == "~" => home.to_path_buf(),
        None => PathBuf::from(p),
    };
    Some(p.components().collect())
}

/// Where a Claude Code login came from, for the settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeDirSource {
    /// `~/.claude`, the default.
    Default,
    /// A Claude provider instance of T3 Code (its `homePath`).
    T3,
    /// `CLAUDE_CONFIG_DIR` in Sokki's environment.
    Env,
    /// `meetings.cli_claude_config_dirs`.
    Settings,
}

/// Claude Code's logins besides the default one, in the order they are
/// asked, each with where it came from:
/// 1. T3 Code's Claude provider instances with a `homePath` (T3 runs them
///    with `CLAUDE_CONFIG_DIR=<homePath>`),
/// 2. `CLAUDE_CONFIG_DIR`, when Sokki was started with one,
/// 3. the folders in `s.claude_config_dirs`.
///
/// Only folders that exist, each once, never `~/.claude` itself (that is
/// the default login). Reads files only; whether a folder is signed in is
/// asked in [`claude_accounts`].
/// Tests: `SOKKI_T3_SETTINGS` names T3's settings file; with
/// `SOKKI_CLI_DIRS` set and it unset, T3 and the environment are left out.
pub fn claude_dirs(s: &LlmSettings) -> Vec<(PathBuf, ClaudeDirSource)> {
    let home = home();
    let isolated = std::env::var_os("SOKKI_CLI_DIRS").is_some_and(|d| !d.is_empty());
    let mut found: Vec<(PathBuf, ClaudeDirSource)> = Vec::new();
    let t3 = std::env::var_os("SOKKI_T3_SETTINGS")
        .map(PathBuf::from)
        .or_else(|| (!isolated).then(|| home.join(".t3/userdata/settings.json")));
    if let Some(v) = t3
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    {
        if let Some(instances) = v["providerInstances"].as_object() {
            for inst in instances.values() {
                if inst["driver"] != "claudeAgent" || inst["enabled"] == false {
                    continue;
                }
                if let Some(p) = inst["config"]["homePath"]
                    .as_str()
                    .and_then(|p| expand(p, &home))
                {
                    found.push((p, ClaudeDirSource::T3));
                }
            }
        }
    }
    if !isolated {
        if let Some(p) = std::env::var("CLAUDE_CONFIG_DIR")
            .ok()
            .and_then(|p| expand(&p, &home))
        {
            found.push((p, ClaudeDirSource::Env));
        }
    }
    for d in &s.claude_config_dirs {
        if let Some(p) = expand(d, &home) {
            found.push((p, ClaudeDirSource::Settings));
        }
    }
    let default = home.join(".claude");
    let mut seen = std::collections::HashSet::new();
    found.retain(|(p, _)| *p != default && p.is_dir() && seen.insert(p.clone()));
    found
}

/// Hands Claude Code's other logins ([`claude_dirs`], minus those found
/// signed out) to the CLI backend. Reads a file or two; every job does it,
/// so a changed setting or a new T3 instance counts at once.
pub fn sync_claude_dirs(s: &LlmSettings) {
    let out = SIGNED_OUT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    meeting_core::cli_llm::set_claude_dirs(
        claude_dirs(s)
            .into_iter()
            .map(|(p, _)| p)
            .filter(|p| !out.contains(p))
            .collect(),
    );
}

/// One Claude Code login, for the settings page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaudeAccount {
    /// Its config folder; `None`: the default (`~/.claude`).
    pub dir: Option<String>,
    pub source: ClaudeDirSource,
    /// Signed in; `None`: couldn't ask.
    pub logged_in: Option<bool>,
    pub email: Option<String>,
    /// "max", "pro", …
    pub plan: Option<String>,
    /// At its usage limit until then (Unix seconds).
    pub limited_until: Option<i64>,
    /// The next request runs under it.
    pub writing: bool,
}

/// Claude Code's logins on this Mac, each with its state: the default one
/// first, then [`claude_dirs`]. Asks each (about a second per login, no
/// tokens); call it off the main thread. Remembers the signed-out ones, so
/// jobs leave them out until they are signed in again.
pub fn claude_accounts(s: &LlmSettings) -> Vec<ClaudeAccount> {
    use meeting_core::cli_llm;
    let Some(path) = find_cli(CliKind::Claude, &s.cli_path) else {
        return Vec::new();
    };
    let mut all: Vec<(Option<PathBuf>, ClaudeDirSource)> = vec![(None, ClaudeDirSource::Default)];
    all.extend(claude_dirs(s).into_iter().map(|(p, src)| (Some(p), src)));
    let states: Vec<Option<cli_llm::AuthStatus>> = std::thread::scope(|sc| {
        let handles: Vec<_> = all
            .iter()
            .map(|(dir, _)| {
                let path = &path;
                sc.spawn(move || cli_llm::auth_status(CliKind::Claude, path, dir.as_deref()))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().ok().flatten())
            .collect()
    });
    {
        let mut out = SIGNED_OUT.lock().unwrap_or_else(|e| e.into_inner());
        out.clear();
        for ((dir, _), st) in all.iter().zip(&states) {
            if let (Some(d), Some(st)) = (dir, st) {
                if !st.logged_in {
                    out.push(d.clone());
                }
            }
        }
    }
    sync_claude_dirs(s);
    // The next request runs under the first login signed in and not at its
    // limit (a signed-out one hands it on, `cli_llm::run`).
    let mut writing_found = false;
    all.into_iter()
        .zip(states)
        .map(|((dir, source), st)| {
            let st_in = st.as_ref().map(|a| a.logged_in);
            let limited = cli_llm::account_limited_until(&path, dir.as_deref());
            let writing = !writing_found && st_in != Some(false) && limited.is_none();
            writing_found |= writing;
            ClaudeAccount {
                writing,
                dir: dir.map(|d| d.to_string_lossy().into_owned()),
                source,
                logged_in: st_in,
                email: st.as_ref().and_then(|a| a.email.clone()),
                plan: st.and_then(|a| a.plan),
                limited_until: limited,
            }
        })
        .collect()
}

/// The built-in model's settings, when `s` uses a CLI and the built-in
/// model is there to take over if the CLI fails.
pub fn builtin_fallback(s: &LlmSettings) -> Option<LlmSettings> {
    if cli_kind(&s.provider).is_none() || !builtin_model_present() {
        return None;
    }
    Some(LlmSettings {
        provider: BUILTIN.into(),
        ..s.clone()
    })
}

/// Until when (Unix seconds) the CLI these settings use rests after a
/// used-up usage limit; `None` when it may be asked (or isn't a CLI).
pub fn cli_limited_until(s: &LlmSettings) -> Option<i64> {
    let kind = cli_kind(&s.provider)?;
    sync_claude_dirs(s);
    meeting_core::cli_llm::limited_until(kind, &find_cli(kind, &s.cli_path)?)
}

/// Forgets the CLI's usage limit, so the next job asks it again (the
/// person's "Try now"). Returns whether a limit was held.
pub fn retry_cli_now(s: &LlmSettings) -> bool {
    cli_kind(&s.provider)
        .and_then(|kind| find_cli(kind, &s.cli_path))
        .is_some_and(|path| meeting_core::cli_llm::clear_limit(&path))
}

/// Model used when `cloud_model` is empty.
pub fn default_cloud_model(provider: &str) -> &'static str {
    match provider {
        "anthropic" => "claude-opus-5-5",
        "openai" => "gpt-6.2-sol",
        "openrouter" => "anthropic/claude-opus-5.5",
        _ => "",
    }
}

/// The request config for these settings. `user_name` lets the model say
/// "you" for the person whose notes these are.
pub fn config(s: &LlmSettings, user_name: &str) -> LlmConfig {
    let provider = s.provider.trim();
    if let Some(kind) = cli_kind(provider) {
        let model = match s.cli_model.trim() {
            "" => default_cli_model(kind).to_string(),
            m => m.to_string(),
        };
        let path = find_cli(kind, &s.cli_path)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| kind.binary().to_string());
        let mut cfg = LlmConfig::cli(kind, path, model);
        cfg.user_name = Some(user_name.to_string());
        return cfg;
    }
    if CLOUD_PROVIDERS.contains(&provider) {
        let model = match s.cloud_model.trim() {
            "" => default_cloud_model(provider).to_string(),
            m => m.to_string(),
        };
        let key = s
            .keys
            .get(provider)
            .filter(|k| !k.trim().is_empty())
            .map(|k| k.trim().to_string());
        let mut cfg = match provider {
            "anthropic" => LlmConfig::anthropic(model, key),
            "openai" => LlmConfig::openai_compatible("https://api.openai.com/v1", model, key),
            _ => LlmConfig::openai_compatible("https://openrouter.ai/api/v1", model, key),
        };
        if provider != "anthropic" {
            // Cloud models have large contexts: one request per meeting.
            cfg.context_tokens = 128_000;
            cfg.max_output_tokens = 16_000;
        }
        cfg.timeout = Duration::from_secs(600);
        cfg.user_name = Some(user_name.to_string());
        return cfg;
    }
    if provider == BUILTIN {
        // The address and key are filled in by [`open`] once the server runs.
        let mut cfg = LlmConfig::openai_compatible("", BUILTIN_MODEL.id, None);
        cfg.context_tokens = BUILTIN_MODEL.context;
        cfg.keep_alive = None;
        cfg.user_name = Some(user_name.to_string());
        // Halves Gemma's mix-ups of topics and owners (R16).
        cfg.speaker_turns = true;
        return cfg;
    }
    let base = s.base_url.trim().trim_end_matches('/').to_string();
    let mut cfg = if is_ollama(&base) {
        LlmConfig {
            base_url: base,
            ..LlmConfig::ollama(s.model.trim())
        }
    } else {
        LlmConfig::openai_compatible(base, s.model.trim(), None)
    };
    cfg.user_name = Some(user_name.to_string());
    cfg
}

/// Ollama's native API, unless the URL looks like an OpenAI-style `/v1` base.
pub fn is_ollama(base: &str) -> bool {
    !base.ends_with("/v1")
}

/// What a settings screen shows about the language model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    /// "ready", "no_key", "no_ollama", "not_running", "model_missing" or
    /// "error". The built-in model is "ready", "model_missing" or "error".
    /// A CLI is "ready", "no_cli" (not found), "logged_out" or "limited"
    /// (its usage limit is used up; `detail`: until when, Unix seconds).
    pub state: String,
    /// Model name, or the error text for "error".
    pub detail: String,
}

fn status(state: &str, detail: impl Into<String>) -> Status {
    Status {
        state: state.into(),
        detail: detail.into(),
    }
}

/// Where an Ollama install can be found on this platform.
fn ollama_binaries() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "macos") {
        out.push("/Applications/Ollama.app".into());
        out.push("/opt/homebrew/bin/ollama".into());
        out.push("/usr/local/bin/ollama".into());
    }
    if let Some(path) = std::env::var_os("PATH") {
        out.extend(std::env::split_paths(&path).map(|d| d.join("ollama")));
    }
    out
}

fn ollama_installed() -> bool {
    ollama_binaries().iter().any(|b| b.exists())
}

pub(crate) fn quick_agent(secs: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(secs)))
        .build()
        .into()
}

/// Model names Ollama has, or `None` when no server answers.
pub fn ollama_models(base: &str) -> Option<Vec<String>> {
    let body: serde_json::Value = quick_agent(3)
        .get(&format!("{base}/api/tags"))
        .call()
        .ok()?
        .body_mut()
        .read_json()
        .ok()?;
    Some(
        body["models"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|m| m["name"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
    )
}

/// Whether something accepts connections at the server's address. Tells
/// "not running" (refused) apart from "running but slow": on 20.11.2026
/// Ollama took 3–5 s for `/api/tags` while the Mac was swapping, the 3 s
/// check gave up, and Sokki "started" an Ollama that was running already.
pub fn listening(base: &str) -> bool {
    use std::net::{TcpStream, ToSocketAddrs};
    let rest = base.split("://").nth(1).unwrap_or(base);
    let host = rest.split('/').next().unwrap_or(rest);
    let host = if host
        .rsplit_once(':')
        .is_some_and(|(_, p)| p.parse::<u16>().is_ok())
    {
        host.to_string()
    } else if base.starts_with("https://") {
        format!("{host}:443")
    } else {
        format!("{host}:80")
    };
    let Ok(addrs) = host.to_socket_addrs() else {
        return false;
    };
    addrs
        .into_iter()
        .any(|a| TcpStream::connect_timeout(&a, Duration::from_secs(1)).is_ok())
}

/// How long a check waits for a running Ollama that answers slowly.
const BUSY_PATIENCE: Duration = Duration::from_secs(30);

/// Model names from a running Ollama that may be slow to answer: tries
/// every few seconds for up to `patience`.
fn ollama_models_patiently(base: &str, patience: Duration) -> Option<Vec<String>> {
    let start = std::time::Instant::now();
    loop {
        if let Some(names) = ollama_models(base) {
            return Some(names);
        }
        if start.elapsed() >= patience || !listening(base) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// The language model's state. `probe` sends a tiny real request to a cloud
/// provider (checks key, model name and network); without it only the
/// presence of a key is checked.
pub fn check(s: &LlmSettings, user_name: &str, probe: bool) -> Status {
    check_with(s, user_name, probe, BUSY_PATIENCE)
}

fn check_with(s: &LlmSettings, user_name: &str, probe: bool, patience: Duration) -> Status {
    let cfg = config(s, user_name);
    let provider = s.provider.trim();
    if let Some(kind) = cli_kind(provider) {
        let label = if cfg.model.is_empty() {
            kind.label().to_string()
        } else {
            cfg.model.clone()
        };
        let Some(path) = find_cli(kind, &s.cli_path) else {
            return status("no_cli", kind.binary());
        };
        sync_claude_dirs(s);
        if let Some(until) = meeting_core::cli_llm::limited_until(kind, &path) {
            return status("limited", until.to_string());
        }
        // Signed out only when no login is signed in.
        let signed_in = meeting_core::cli_llm::accounts(kind)
            .iter()
            .map(|a| meeting_core::cli_llm::auth_status(kind, &path, a.as_deref()))
            .map(|a| a.map(|a| a.logged_in))
            .reduce(|a, b| match (a, b) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            })
            .flatten();
        return match signed_in {
            Some(false) => status("logged_out", label),
            _ if !probe => status("ready", label),
            _ => {
                let llm = meeting_core::summary::LlmSummarizer::new(LlmConfig {
                    timeout: Duration::from_secs(90),
                    ..cfg.clone()
                });
                match llm.chat_plain("Answer with the single word OK.", "Ping") {
                    Ok(_) => status("ready", label),
                    Err(e) => status("error", format!("{e:#}")),
                }
            }
        };
    }
    if CLOUD_PROVIDERS.contains(&provider) {
        if cfg.api_key.is_none() {
            return status("no_key", &cfg.model);
        }
        if !probe {
            return status("ready", &cfg.model);
        }
        let llm = meeting_core::summary::LlmSummarizer::new(LlmConfig {
            max_output_tokens: 300,
            timeout: Duration::from_secs(60),
            ..cfg.clone()
        });
        return match llm.chat_plain("Answer with the single word OK.", "Ping") {
            Ok(_) => status("ready", &cfg.model),
            Err(e) => status("error", format!("{e:#}")),
        };
    }
    if provider == BUILTIN {
        return match builtin_server() {
            Some(server) if server.exists() => {
                if builtin_model_present() {
                    status("ready", BUILTIN_MODEL.id)
                } else {
                    status("model_missing", BUILTIN_MODEL.id)
                }
            }
            _ => status(
                "error",
                "This build of Sokki has no built-in language model.",
            ),
        };
    }
    let base = cfg.base_url.trim_end_matches('/').to_string();
    if cfg.backend != Backend::Ollama {
        // A custom OpenAI-compatible local server (set in the config file).
        return match quick_agent(3).get(&format!("{base}/models")).call() {
            Ok(_) => status("ready", &cfg.model),
            Err(e) => status("error", format!("{base}: {e}")),
        };
    }
    let models = ollama_models(&base).or_else(|| {
        listening(&base)
            .then(|| ollama_models_patiently(&base, patience))
            .flatten()
    });
    match models {
        None if listening(&base) => status("error", format!("{base} is not answering")),
        None if !ollama_installed() => status("no_ollama", &cfg.model),
        None => status("not_running", &cfg.model),
        Some(names) => {
            let m = cfg.model.as_str();
            let found = names
                .iter()
                .any(|n| n == m || (!m.contains(':') && n.split(':').next() == Some(m)));
            if found {
                status("ready", m)
            } else {
                status("model_missing", m)
            }
        }
    }
}

/// Starts Ollama (the macOS app, else `ollama serve`) and waits up to 15 s
/// for it to answer.
pub fn start_ollama(s: &LlmSettings) -> Result<()> {
    let base = s.base_url.trim().trim_end_matches('/').to_string();
    if ollama_models(&base).is_some() {
        return Ok(());
    }
    if listening(&base) {
        // Running, only slow: a second `ollama serve` couldn't bind the port.
        return match ollama_models_patiently(&base, BUSY_PATIENCE) {
            Some(_) => Ok(()),
            None => bail!("Ollama is running but not answering"),
        };
    }
    let found = ollama_binaries().into_iter().find(|b| b.exists());
    match found {
        Some(app) if app.extension().is_some_and(|e| e == "app") => {
            std::process::Command::new("open")
                .args(["-g", "-a", "Ollama"])
                .status()
                .context("starting the Ollama app")?;
        }
        Some(bin) => {
            std::process::Command::new(bin)
                .arg("serve")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .context("starting ollama serve")?;
        }
        None => bail!("Ollama is not installed"),
    }
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(500));
        if ollama_models(&base).is_some() {
            return Ok(());
        }
    }
    bail!("Ollama did not start within 15 seconds")
}

/// Progress of a model download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullProgress {
    pub status: String,
    pub completed: u64,
    pub total: u64,
}

/// Downloads the local model (the built-in one, or through Ollama),
/// reporting progress.
pub fn pull_model(s: &LlmSettings, mut progress: impl FnMut(PullProgress)) -> Result<()> {
    if s.provider.trim() == BUILTIN {
        return download_model(&BUILTIN_MODEL, progress);
    }
    let base = s.base_url.trim().trim_end_matches('/');
    let model = s.model.trim();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(4 * 3600)))
        .build()
        .into();
    let mut resp = agent
        .post(&format!("{base}/api/pull"))
        .send_json(serde_json::json!({ "model": model, "stream": true }))
        .with_context(|| format!("No model server at {base}"))?;
    let reader = std::io::BufReader::new(resp.body_mut().as_reader());
    use std::io::BufRead;
    for line in reader.lines() {
        let line = line.context("reading download progress")?;
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if let Some(e) = v["error"].as_str() {
            bail!("{e}");
        }
        let st = v["status"].as_str().unwrap_or_default().to_string();
        progress(PullProgress {
            status: st.clone(),
            completed: v["completed"].as_u64().unwrap_or(0),
            total: v["total"].as_u64().unwrap_or(0),
        });
        if st == "success" {
            return Ok(());
        }
    }
    bail!("The download ended early")
}

/// Where Ollama runs the model: loads it briefly, then asks Ollama how much
/// of it sits in GPU memory. `Some(true)` on the GPU (at least partly),
/// `Some(false)` all on the CPU, `None` when that can't be told (not Ollama,
/// not running, model missing).
pub fn ollama_on_gpu(s: &LlmSettings) -> Option<bool> {
    let base = s.base_url.trim().trim_end_matches('/');
    if !is_ollama(base) || CLOUD_PROVIDERS.contains(&s.provider.trim()) {
        return None;
    }
    let model = s.model.trim();
    // An empty prompt only loads the model.
    let loaded = quick_agent(180)
        .post(&format!("{base}/api/generate"))
        .send_json(serde_json::json!({ "model": model, "prompt": "", "keep_alive": "2m" }))
        .ok()?;
    drop(loaded);
    let ps: serde_json::Value = quick_agent(5)
        .get(&format!("{base}/api/ps"))
        .call()
        .ok()?
        .body_mut()
        .read_json()
        .ok()?;
    let entry = ps["models"].as_array()?.iter().find(|m| {
        let name = m["name"].as_str().unwrap_or_default();
        name == model || (!model.contains(':') && name.split(':').next() == Some(model))
    })?;
    Some(entry["size_vram"].as_u64().unwrap_or(0) > 0)
}

/// Gets the language model going for a meeting, in the background: loads
/// Ollama's model when Ollama runs. It never starts Ollama (only the person
/// does, in Settings), and the built-in model loads only for the summary
/// ([`open`]). Join the handle before asking whether the model is ready.
pub fn prepare(s: &LlmSettings, user_name: &str) -> std::thread::JoinHandle<()> {
    let (s, user_name) = (s.clone(), user_name.to_string());
    std::thread::spawn(move || {
        if s.provider.trim() != BUILTIN {
            warm_up(&s, &user_name);
        }
    })
}

/// Whether the language model can be used now (no request is sent to a
/// cloud provider). Logs why not.
pub fn is_ready(s: &LlmSettings, user_name: &str) -> bool {
    let st = check(s, user_name, false);
    if st.state != "ready" && builtin_fallback(s).is_some() {
        // A CLI that is missing or signed out: the job runs anyway, fails
        // fast, tells the person and the built-in model writes it.
        log::warn!(
            "Language model: {} ({}); the built-in model takes over",
            st.state,
            st.detail
        );
        return true;
    }
    if st.state != "ready" {
        log::warn!("Language model not ready: {} ({})", st.state, st.detail);
    }
    st.state == "ready"
}

/// Asks Ollama to load the model in the background, with the same context
/// size the requests use (a different `num_ctx` would load it again).
pub fn warm_up(s: &LlmSettings, user_name: &str) {
    let cfg = config(s, user_name);
    if cfg.backend != Backend::Ollama {
        return;
    }
    let url = format!("{}/api/generate", cfg.base_url.trim_end_matches('/'));
    let body = serde_json::json!({
        "model": cfg.model,
        "keep_alive": cfg.keep_alive.clone().unwrap_or_else(|| "1m".into()),
        "options": { "num_ctx": cfg.context_tokens },
    });
    std::thread::spawn(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .build()
            .into();
        match agent.post(&url).send_json(&body) {
            Ok(_) => log::info!("Language model loaded in advance"),
            Err(e) => log::warn!("Loading the language model in advance failed: {e}"),
        }
    });
}

/// The language model for one job (a summary): its request config, and for
/// the built-in model the running server. Dropping it stops the server,
/// which frees the model's memory.
pub struct Llm {
    cfg: LlmConfig,
    _server: Option<Server>,
    _job: Option<LocalJob>,
}

impl Llm {
    /// The request config, pointing at the running server.
    pub fn config(&self) -> LlmConfig {
        self.cfg.clone()
    }
}

/// Counts one job in [`LOCAL_JOBS`] while it lives.
struct LocalJob;

impl LocalJob {
    fn new() -> Self {
        LOCAL_JOBS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        LocalJob
    }
}

impl Drop for LocalJob {
    fn drop(&mut self) {
        LOCAL_JOBS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Jobs (summaries, titles) with a local language model open now.
static LOCAL_JOBS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Called before a job opens a local language model, so the host can free
/// memory first (it stops the dictation cleanup model).
static BEFORE_LOCAL_JOB: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// Sets what runs before a job opens a local language model. Once; later
/// calls are ignored.
pub fn set_before_local_job(f: fn()) {
    let _ = BEFORE_LOCAL_JOB.set(f);
}

/// Whether a summary or title is being written with a local model now (the
/// built-in one or Ollama): its memory is in use.
pub fn local_job_running() -> bool {
    LOCAL_JOBS.load(std::sync::atomic::Ordering::SeqCst) > 0
}

/// Gets the language model ready for one job. The built-in model starts its
/// server and loads (a few seconds); every other provider is used as set.
pub fn open(s: &LlmSettings, user_name: &str) -> Result<Llm> {
    open_with(s, user_name, false)
}

/// Like [`open`]; `background`: the built-in model runs in macOS's
/// background band (efficiency cores, low GPU priority), for work done
/// while a meeting records.
pub fn open_with(s: &LlmSettings, user_name: &str, background: bool) -> Result<Llm> {
    let mut cfg = config(s, user_name);
    let local = !leaves_device(&s.provider);
    // A CLI started while a meeting records runs in the background band.
    cfg.background = background;
    if local {
        if let Some(f) = BEFORE_LOCAL_JOB.get() {
            f();
        }
    }
    // Counted from here, so nothing local starts while this one loads.
    let job = local.then(LocalJob::new);
    if s.provider.trim() != BUILTIN {
        return Ok(Llm {
            cfg,
            _server: None,
            _job: job,
        });
    }
    // A model loaded during the meeting is taken, unless this job belongs
    // in the background band (a title while a meeting records).
    let server = match take_preloaded().filter(|_| !background) {
        Some(server) => {
            log::info!("Built-in language model: the one loaded during the meeting");
            server
        }
        None => start_server(&BUILTIN_MODEL, background)?,
    };
    cfg.base_url = server.base_url();
    cfg.api_key = Some(server.key.clone());
    Ok(Llm {
        cfg,
        _server: Some(server),
        _job: job,
    })
}

/// What the host does when a CLI job fails or works: raise and clear its
/// notice (the Mac app: `notices::raise`). Set once at startup.
pub struct CliEvents {
    /// The CLI failed; `fell_back`: the built-in model does the job instead.
    pub failed: fn(&meeting_core::cli_llm::CliError, bool),
    /// A CLI job worked: a notice about an earlier failure can go.
    pub succeeded: fn(CliKind),
}

static CLI_EVENTS: std::sync::OnceLock<CliEvents> = std::sync::OnceLock::new();

/// Sets what happens when a CLI job fails or works. Once; later calls are
/// ignored.
pub fn set_cli_events(events: CliEvents) {
    let _ = CLI_EVENTS.set(events);
}

/// Runs one job (a summary, a title, an answer) with the person's language
/// model. When that is a CLI and the job fails, the host hears why
/// ([`set_cli_events`]) and the built-in model does the job instead, if it
/// is downloaded. Every other provider runs as [`open_with`] does.
/// Returns the job's result and whether the built-in model did it instead.
pub fn run_job<T>(
    s: &LlmSettings,
    user_name: &str,
    background: bool,
    job: impl Fn(&Llm) -> Result<T>,
) -> Result<(T, bool)> {
    let Some(kind) = cli_kind(&s.provider) else {
        return Ok((job(&open_with(s, user_name, background)?)?, false));
    };
    sync_claude_dirs(s);
    let started = std::time::Instant::now();
    let result = open_with(s, user_name, background).and_then(|m| job(&m));
    let e = match result {
        Ok(v) => {
            if let Some(ev) = CLI_EVENTS.get() {
                (ev.succeeded)(kind);
            }
            return Ok((v, false));
        }
        Err(e) => e,
    };
    let cli_err = e
        .chain()
        .find_map(|c| c.downcast_ref::<meeting_core::cli_llm::CliError>())
        .cloned()
        .unwrap_or_else(|| meeting_core::cli_llm::CliError {
            kind,
            failure: meeting_core::cli_llm::CliFailure::Failed,
            detail: format!("{e:#}"),
            resets_at: None,
            held: false,
        });
    let fallback = builtin_fallback(s);
    if cli_err.held {
        // The limit was reported when it was hit; the CLI rests until it
        // resets and this job goes straight to the built-in model.
        log::info!(
            "Language model: {} rests after its usage limit; {}",
            kind.label(),
            if fallback.is_some() {
                "the built-in model does the job"
            } else {
                "no built-in model to do the job"
            }
        );
    } else {
        log::warn!(
            "Language model: {} job failed after {:.1} s ({}): {cli_err}; {}",
            kind.label(),
            started.elapsed().as_secs_f64(),
            cli_err.failure.code(),
            if fallback.is_some() {
                "the built-in model takes over"
            } else {
                "no built-in model to take over"
            }
        );
        if let Some(ev) = CLI_EVENTS.get() {
            (ev.failed)(&cli_err, fallback.is_some());
        }
    }
    let Some(fb) = fallback else {
        return Err(e);
    };
    let started = std::time::Instant::now();
    let out = open_with(&fb, user_name, background).and_then(|m| job(&m));
    log::info!(
        "Language model: built-in fallback {} in {:.1} s",
        if out.is_ok() { "worked" } else { "failed too" },
        started.elapsed().as_secs_f64()
    );
    out.map(|v| (v, true))
}

/// How long loading the built-in model may take.
const SERVER_START_TIMEOUT: Duration = Duration::from_secs(180);

/// Starts the server and stops it with the parent: when Sokki's end of
/// stdin closes (Sokki exits, crashes, or drops [`Server`]), the shell
/// stops llama-server, so no model is left holding memory. (Windows: a job
/// object does it, [`end_with_sokki`].)
#[cfg(unix)]
const WATCHDOG: &str = r#"exec 3<&0
"$@" </dev/null 3<&- &
pid=$!
(read _ <&3; kill $pid 2>/dev/null) &
w=$!
wait $pid
s=$?
kill $w 2>/dev/null
exit $s"#;

/// A running llama-server with a built-in model. Dropping it stops the
/// server, which frees the model's memory.
pub struct Server {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    port: u16,
    key: String,
}

impl Server {
    /// The OpenAI-style base URL, ending in `/v1`.
    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port)
    }

    /// The key requests need (`Authorization: Bearer …`).
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The server process's id.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Whether the server process is still running.
    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn start(bin: &std::path::Path, m: &BuiltinModel, band: Band) -> Result<Server> {
        use std::ffi::OsString;
        let model = file_path(m.file).context("No folder for the model")?;
        let mut args: Vec<OsString> = vec!["--model".into(), model.into()];
        // One request at a time, with the model's context.
        args.extend([
            "--ctx-size".into(),
            m.context.to_string().into(),
            "--parallel".into(),
            "1".into(),
        ]);
        // The summary asks for JSON directly and a dictation is cleaned
        // as it is spoken; both models would think first otherwise.
        args.extend(["--jinja", "--reasoning", "off"].map(OsString::from));
        // The model's own sampling defaults (see `BuiltinModel::sampling`).
        args.extend(m.sampling.iter().map(OsString::from));
        // No prompt cache in RAM (default 8 GB), no chat page.
        args.extend(["--cache-ram", "0", "--no-ui"].map(OsString::from));
        if let Some(draft) = m.draft {
            let path = file_path(draft.file).context("No folder for the model")?;
            args.extend([
                "--spec-type".into(),
                "draft-mtp".into(),
                "--model-draft".into(),
                path.into(),
            ]);
        }
        Server::spawn(bin, m.id, args, band)
    }

    /// Starts llama-server with `args` (a model and its options) behind the
    /// watchdog, on a free port with a fresh key, and waits until it
    /// answers.
    pub(crate) fn spawn(
        bin: &std::path::Path,
        label: &str,
        args: Vec<std::ffi::OsString>,
        band: Band,
    ) -> Result<Server> {
        use std::process::{Command, Stdio};
        let port = std::net::TcpListener::bind("127.0.0.1:0")?
            .local_addr()?
            .port();
        let key = random_key();
        let t0 = std::time::Instant::now();
        #[cfg(unix)]
        let mut cmd = {
            let mut cmd = Command::new("/bin/sh");
            cmd.arg("-c").arg(WATCHDOG).arg("sokki-llm");
            if cfg!(target_os = "macos") {
                match band {
                    Band::Normal => {}
                    Band::Background => {
                        cmd.args(["/usr/sbin/taskpolicy", "-b"]);
                    }
                    Band::ThrottledReads => {
                        cmd.args(["/usr/sbin/taskpolicy", "-d", "throttle"]);
                    }
                }
            }
            cmd.arg(bin);
            cmd
        };
        // Windows: the server itself, without a console window, below
        // normal priority in the background band.
        #[cfg(windows)]
        let mut cmd = {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
            let mut cmd = Command::new(bin);
            let priority = match band {
                Band::Background => BELOW_NORMAL_PRIORITY_CLASS,
                Band::Normal | Band::ThrottledReads => 0,
            };
            cmd.creation_flags(CREATE_NO_WINDOW | priority);
            cmd
        };
        cmd.args(&args)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args(["--api-key", &key]);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        let mut child = cmd
            .spawn()
            .with_context(|| format!("starting {}", bin.display()))?;
        #[cfg(windows)]
        end_with_sokki(&child);
        let stdin = child.stdin.take();
        let tail = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new()));
        if let Some(err) = child.stderr.take() {
            let tail = tail.clone();
            std::thread::spawn(move || {
                use std::io::BufRead;
                for line in std::io::BufReader::new(err).lines().map_while(|l| l.ok()) {
                    log::debug!("llama-server: {line}");
                    let mut t = tail.lock().unwrap_or_else(|e| e.into_inner());
                    if t.len() == 20 {
                        t.pop_front();
                    }
                    t.push_back(line);
                }
            });
        }
        let mut server = Server {
            child,
            stdin,
            port,
            key,
        };
        let health = format!("http://127.0.0.1:{port}/health");
        let agent = quick_agent(2);
        loop {
            if let Ok(Some(st)) = server.child.try_wait() {
                std::thread::sleep(Duration::from_millis(200));
                let t = tail.lock().unwrap_or_else(|e| e.into_inner());
                let log = t.iter().cloned().collect::<Vec<_>>().join("\n");
                bail!("The language model stopped while loading ({st}):\n{log}");
            }
            if let Ok(r) = agent.get(&health).call() {
                if r.status().as_u16() == 200 {
                    break;
                }
            }
            if t0.elapsed() > SERVER_START_TIMEOUT {
                bail!(
                    "The language model did not load within {} s",
                    SERVER_START_TIMEOUT.as_secs()
                );
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        log::info!(
            "Built-in model {label} loaded in {:.1} s",
            t0.elapsed().as_secs_f64()
        );
        Ok(server)
    }
}

/// Windows: puts `child` into a job that ends every process in it when
/// Sokki ends (the job's last handle closes with Sokki's process, crash
/// included), so no model is left holding memory.
#[cfg(windows)]
pub fn end_with_sokki(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    static JOB: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    let job = JOB.get_or_init(|| {
        // SAFETY: plain Win32 calls; the job handle lives as long as Sokki.
        unsafe {
            let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .ok()?;
            Some(job.0 as usize)
        }
    });
    let Some(job) = job else {
        log::warn!("No job object: a process Sokki started may outlive it");
        return;
    };
    // SAFETY: the job handle above and the child's own process handle.
    let assigned = unsafe {
        AssignProcessToJobObject(
            HANDLE(*job as *mut std::ffi::c_void),
            HANDLE(child.as_raw_handle()),
        )
    };
    if let Err(e) = assigned {
        log::warn!("A process Sokki started may outlive it: {e}");
    }
}

#[cfg(windows)]
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        log::info!("Built-in language model stopped");
    }
}

#[cfg(unix)]
impl Drop for Server {
    fn drop(&mut self) {
        // Closing stdin makes the watchdog stop llama-server.
        drop(self.stdin.take());
        for _ in 0..50 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                log::info!("Built-in language model stopped");
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        // Still there after 5 s: kill the whole group.
        let _ = std::process::Command::new("/bin/kill")
            .args(["-KILL", "--", &format!("-{}", self.child.id())])
            .status();
        let _ = self.child.wait();
        log::warn!("Built-in language model killed after it did not stop");
    }
}

/// A key only Sokki knows, so no other program on this computer can use
/// the server while it runs.
fn random_key() -> String {
    use std::hash::{BuildHasher, Hasher};
    (0..2)
        .map(|i| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(i);
            h.write_u128(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos(),
            );
            format!("{:016x}", h.finish())
        })
        .collect()
}

/// Downloads one model file to `dest`, resuming a partial download and
/// checking its SHA-256 before it is used.
pub(crate) fn download_file(
    m: &ModelFile,
    dest: &std::path::Path,
    progress: &mut dyn FnMut(PullProgress),
) -> Result<()> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    if std::fs::metadata(dest).is_ok_and(|d| d.len() == m.size) {
        return Ok(());
    }
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let part = dest.with_extension("gguf.part");
    let have = std::fs::metadata(&part).map(|d| d.len()).unwrap_or(0);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .build()
        .into();
    // The sokki.org link gets a short timeout, so a sokki.org that is down
    // costs seconds, not the 30 s a model host may need. It only answers with
    // the redirect: following it under the same 5 s cut every download of
    // the built-in model and the search model off 5 s in ("timeout: receive
    // response", 6 of 6 tries, 4.12.2026), so the file itself comes through
    // the ordinary agent.
    let via_agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(crate::download_link::VIA_TIMEOUT))
        .timeout_recv_response(Some(crate::download_link::VIA_TIMEOUT))
        .max_redirects(0)
        .build()
        .into();
    let call_with = |agent: &ureq::Agent, url: &str| {
        let mut req = agent.get(url);
        if have > 0 && have < m.size {
            req = req.header("Range", &format!("bytes={have}-"));
        }
        req.call()
    };
    let call = |url: &str| call_with(&agent, url);
    // Through sokki.org, which counts the download; straight from the host
    // when that fails (crate::download_link).
    let via = crate::download_link::via_sokki(m.url).map(|v| {
        let answer = via_agent.get(&v).call()?;
        let to = answer
            .headers()
            .get("location")
            .and_then(|l| l.to_str().ok())
            .filter(|_| answer.status().is_redirection())
            .map(str::to_string);
        match to {
            Some(to) => call(&to),
            // No redirect: sokki.org refused; the caller downloads directly.
            None => Err(ureq::Error::StatusCode(answer.status().as_u16())),
        }
    });
    let mut resp = match via {
        Some(Ok(resp)) => resp,
        Some(Err(e)) => {
            log::info!(
                "sokki.org link for {} failed ({e}); downloading directly",
                m.url
            );
            call(m.url).with_context(|| format!("downloading {}", m.url))?
        }
        None => call(m.url).with_context(|| format!("downloading {}", m.url))?,
    };
    let resumed = resp.status().as_u16() == 206;
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(resumed)
        .truncate(!resumed)
        .open(&part)
        .with_context(|| format!("creating {}", part.display()))?;
    let mut done = if resumed { have } else { 0 };
    // ureq refuses a body that reaches its limit exactly ("larger than
    // request limit" at 333,590,944 of 333,590,944 bytes, EmbeddingGemma,
    // 30.11.): a little room, and the size check below still holds.
    let mut reader = resp
        .body_mut()
        .with_config()
        .limit(m.size + (1 << 20))
        .reader();
    let mut buf = vec![0u8; 1 << 20];
    let mut last = std::time::Instant::now();
    loop {
        let n = reader.read(&mut buf).context("downloading the model")?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])
            .with_context(|| format!("writing {}", part.display()))?;
        done += n as u64;
        if last.elapsed() >= Duration::from_millis(300) {
            last = std::time::Instant::now();
            progress(PullProgress {
                status: "downloading".into(),
                completed: done,
                total: m.size,
            });
        }
    }
    out.flush()?;
    drop(out);
    if done != m.size {
        bail!("The download ended early");
    }
    progress(PullProgress {
        status: "verifying".into(),
        completed: done,
        total: m.size,
    });
    let mut f = std::fs::File::open(&part)?;
    let mut hasher = Sha256::new();
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let got: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if got != m.sha256 {
        let _ = std::fs::remove_file(&part);
        bail!("The downloaded model is damaged; please download it again");
    }
    std::fs::rename(&part, dest).with_context(|| format!("saving {}", dest.display()))?;
    progress(PullProgress {
        status: "success".into(),
        completed: m.size,
        total: m.size,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ollama_vs_openai_detection() {
        assert!(is_ollama("http://localhost:11434"));
        assert!(!is_ollama("http://localhost:1234/v1"));
        let s = LlmSettings {
            provider: "local".into(),
            base_url: "http://localhost:11434/".into(),
            ..Default::default()
        };
        let cfg = config(&s, "Robin");
        assert_eq!(cfg.base_url, "http://localhost:11434");
        assert_eq!(cfg.user_name.as_deref(), Some("Robin"));
    }

    #[test]
    fn a_closed_port_is_not_listening_an_open_one_is() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        assert!(listening(&format!("http://localhost:{port}")));
        assert!(listening(&format!("http://127.0.0.1:{port}/v1")));
        drop(l);
        assert!(!listening(&format!("http://127.0.0.1:{port}")));
    }

    /// 20.11.2026: Ollama ran but took >3 s to list its models; the check
    /// said "not_running" and a second Ollama was started.
    #[test]
    fn a_running_but_slow_ollama_is_not_reported_as_not_running() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        // Connections wait in the listen queue: accepted, never answered.
        let s = LlmSettings {
            provider: "local".into(),
            base_url: format!("http://127.0.0.1:{port}"),
            ..Default::default()
        };
        let st = check_with(&s, "Ich", false, Duration::from_secs(1));
        assert_eq!(st.state, "error", "{st:?}");
        drop(l);
    }

    #[test]
    fn nothing_at_the_address_is_not_running_or_not_installed() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        let s = LlmSettings {
            provider: "local".into(),
            base_url: format!("http://127.0.0.1:{port}"),
            ..Default::default()
        };
        let st = check_with(&s, "Ich", false, Duration::from_secs(1));
        assert!(
            st.state == "not_running" || st.state == "no_ollama",
            "{st:?}"
        );
    }

    #[test]
    fn builtin_model_is_called_like_an_openai_server_without_temperature() {
        let s = LlmSettings {
            provider: BUILTIN.into(),
            ..Default::default()
        };
        let cfg = config(&s, "Robin");
        assert_eq!(cfg.backend, Backend::OpenAiCompatible);
        assert_eq!(cfg.model, BUILTIN_MODEL.id);
        assert_eq!(cfg.context_tokens, 32_768);
        assert_eq!(cfg.temperature, None);
        assert_eq!(cfg.user_name.as_deref(), Some("Robin"));
        // Speaker turns only for Gemma: they made Claude's notes worse (R16).
        assert!(cfg.speaker_turns);
        for provider in ["claude_cli", "anthropic", "local"] {
            let other = LlmSettings {
                provider: provider.into(),
                ..Default::default()
            };
            assert!(!config(&other, "Robin").speaker_turns, "{provider}");
        }
        assert!(BUILTIN_MODEL.url.contains(BUILTIN_MODEL.file));
        assert_eq!(BUILTIN_MODEL.sha256.len(), 64);
        // Gemma 4's card values, and min-p 0 as in the summary test.
        let arg = |name: &str| {
            let i = BUILTIN_MODEL
                .sampling
                .iter()
                .position(|a| *a == name)
                .unwrap();
            BUILTIN_MODEL.sampling[i + 1]
        };
        assert_eq!(arg("--temp"), "1.0");
        assert_eq!(arg("--top-p"), "0.95");
        assert_eq!(arg("--top-k"), "64");
        assert_eq!(arg("--min-p"), "0");
        assert!(!BUILTIN_MODEL.sampling.contains(&"--presence-penalty"));
    }

    #[test]
    fn summaries_and_dictation_cleanup_share_one_download() {
        assert_eq!(BUILTIN_MODEL.files(), CLEANUP_MODEL.files());
        assert_eq!(BUILTIN_MODEL.download_size(), 4_977_171_584 + 98_653_248);
        assert_eq!(BUILTIN_MODEL.context, 32_768);
        assert_eq!(CLEANUP_MODEL.context, 8_192);
    }

    #[test]
    fn a_local_job_counts_while_open_a_cloud_one_does_not() {
        let ollama = LlmSettings {
            provider: "local".into(),
            ..Default::default()
        };
        let llm = open(&ollama, "Ich").unwrap();
        assert!(llm._job.is_some());
        assert!(local_job_running());
        drop(llm);
        let cloud = LlmSettings {
            provider: "anthropic".into(),
            ..Default::default()
        };
        assert!(open(&cloud, "Ich").unwrap()._job.is_none());
    }

    #[test]
    fn cleanup_model_has_gemmas_sampling_and_its_draft_model() {
        let m = CLEANUP_MODEL;
        let files = m.files();
        assert_eq!(files.len(), 2);
        for f in &files {
            assert!(f.url.ends_with(f.file), "{f:?}");
            assert!(f.url.contains("/resolve/bfc15c38"), "pinned: {f:?}");
            assert_eq!(f.sha256.len(), 64);
        }
        assert_eq!(files[1].file, "mtp-gemma-4-E4B-it.gguf");
        assert_eq!(m.download_size(), 4_977_171_584 + 98_653_248);
        assert_eq!(m.context, 8_192);
        assert_eq!(
            m.sampling,
            ["--temp", "1.0", "--top-p", "0.95", "--top-k", "64"]
        );
    }

    /// The only test that sets the models folder (it is set once per run).
    #[test]
    fn the_replaced_9b_goes_only_once_gemma_is_there() {
        let dir = std::env::temp_dir().join(format!("sokki-replaced-{}", std::process::id()));
        let llm = dir.join("llm");
        std::fs::create_dir_all(&llm).unwrap();
        set_builtin_paths(BuiltinPaths {
            server: None,
            models_dir: Some(dir.clone()),
        });
        let old = llm.join(REPLACED_FILES[0]);
        std::fs::write(&old, b"old model").unwrap();
        assert!(replaced_model_waiting());
        assert_eq!(remove_replaced_models(), 0);
        assert!(old.exists(), "kept while Gemma is missing");
        // Gemma's files, as sparse files of the right size.
        for f in BUILTIN_MODEL.files() {
            std::fs::File::create(llm.join(f.file))
                .unwrap()
                .set_len(f.size)
                .unwrap();
        }
        assert!(!replaced_model_waiting());
        assert_eq!(remove_replaced_models(), 9);
        assert!(!old.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn watchdog_stops_the_server_when_sokki_lets_go() {
        use std::process::{Command, Stdio};
        let dir = std::env::temp_dir().join(format!("sokki-watchdog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pidfile = dir.join("pid");
        let mut child = Command::new("/bin/sh")
            .arg("-c")
            .arg(WATCHDOG)
            .arg("sokki-llm")
            .arg("/bin/sh")
            .arg("-c")
            .arg(format!("echo $$ > '{}'; exec sleep 100", pidfile.display()))
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut pid = String::new();
        for _ in 0..50 {
            pid = std::fs::read_to_string(&pidfile).unwrap_or_default();
            if !pid.trim().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let pid = pid.trim().to_string();
        assert!(!pid.is_empty(), "the server did not start");
        let alive = |pid: &str| {
            Command::new("/bin/kill")
                .args(["-0", pid])
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .success()
        };
        assert!(alive(&pid));
        assert!(child.try_wait().unwrap().is_none());
        // Sokki exits or drops the server: its end of stdin closes.
        drop(child.stdin.take());
        let mut stopped = false;
        for _ in 0..60 {
            if !alive(&pid) && child.try_wait().unwrap().is_some() {
                stopped = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(stopped, "the server kept running");
    }

    #[test]
    fn random_keys_differ() {
        let (a, b) = (random_key(), random_key());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }

    #[test]
    fn cloud_provider_uses_its_key_and_default_model() {
        let mut s = LlmSettings {
            provider: "local".into(),
            keys: [("anthropic".to_string(), " key-a ".to_string())].into(),
            ..Default::default()
        };
        assert_eq!(config(&s, "Ich").backend, Backend::Ollama);
        s.provider = "anthropic".into();
        let cfg = config(&s, "Ich");
        assert_eq!(cfg.backend, Backend::Anthropic);
        assert_eq!(cfg.model, "claude-opus-5-5");
        assert_eq!(cfg.api_key.as_deref(), Some("key-a"));
        s.provider = "openrouter".into();
        s.cloud_model = "google/gemini-3.8-flash".into();
        let cfg = config(&s, "Ich");
        assert_eq!(cfg.base_url, "https://openrouter.ai/api/v1");
        assert_eq!(cfg.model, "google/gemini-3.8-flash");
        assert!(cfg.api_key.is_none());
    }

    /// `scripts/fake-llm-cli` copied as `claude` into a fresh folder, in `mode`.
    fn fake_claude(tag: &str, mode: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sokki-engine-fake-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/fake-llm-cli");
        std::fs::copy(script, dir.join("claude")).unwrap();
        std::fs::write(dir.join("fake-cli-mode"), mode).unwrap();
        dir.join("claude")
    }

    static FAILED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static SUCCEEDED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    #[test]
    fn a_cli_provider_is_configured_found_and_checked_without_tokens() {
        let bin = fake_claude("check", "ok");
        let mut s = LlmSettings {
            provider: "claude_cli".into(),
            cli_path: bin.to_string_lossy().into(),
            ..Default::default()
        };
        let cfg = config(&s, "Ich");
        assert_eq!(cfg.backend, Backend::Cli(CliKind::Claude));
        assert_eq!(cfg.model, "sonnet");
        assert_eq!(cfg.base_url, bin.to_string_lossy());
        assert!(
            leaves_device("claude_cli") && leaves_device("anthropic") && !leaves_device(BUILTIN)
        );
        assert_eq!(check(&s, "Ich", false).state, "ready");
        std::fs::write(bin.parent().unwrap().join("fake-cli-mode"), "logged_out").unwrap();
        assert_eq!(check(&s, "Ich", false).state, "logged_out");
        s.cli_path = "/nonexistent/claude".into();
        assert_eq!(check(&s, "Ich", false).state, "no_cli");
        // Nothing local is held while a CLI job runs.
        s.cli_path = bin.to_string_lossy().into();
        let job = open(&s, "Ich").unwrap();
        assert!(!local_job_running());
        drop(job);
    }

    #[test]
    fn a_failing_cli_tells_the_host_and_a_working_one_clears_it() {
        set_cli_events(CliEvents {
            failed: |e, _| {
                assert_eq!(e.failure, meeting_core::cli_llm::CliFailure::Limit);
                FAILED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            },
            succeeded: |_| {
                SUCCEEDED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            },
        });
        let bin = fake_claude("events", "limit");
        let s = LlmSettings {
            provider: "claude_cli".into(),
            cli_path: bin.to_string_lossy().into(),
            ..Default::default()
        };
        let ask = |m: &Llm| {
            meeting_core::summary::LlmSummarizer::new(m.config())
                .provisional_title("[00:01] Anna: Hallo.")
        };
        // No built-in model in tests: the error comes back, the host heard it.
        assert!(run_job(&s, "Ich", false, ask).is_err());
        assert_eq!(FAILED.load(std::sync::atomic::Ordering::SeqCst), 1);
        // Until it resets, the CLI isn't asked and the host isn't told again.
        assert_eq!(check(&s, "Ich", false).state, "limited");
        std::fs::write(bin.parent().unwrap().join("fake-cli-mode"), "ok").unwrap();
        assert!(run_job(&s, "Ich", false, ask).is_err());
        assert_eq!(FAILED.load(std::sync::atomic::Ordering::SeqCst), 1);
        // "Try now" (or the reset): the next job asks it again.
        assert!(retry_cli_now(&s));
        assert_eq!(check(&s, "Ich", false).state, "ready");
        let (title, fell_back) = run_job(&s, "Ich", true, ask).unwrap();
        assert_eq!(title, "Fake meeting about the test");
        assert!(!fell_back);
        assert_eq!(SUCCEEDED.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
    /// The Mac's app folders and Unix permissions.
    #[cfg(unix)]
    #[test]
    fn the_claude_apps_own_cli_is_found_newest_version_first() {
        use std::os::unix::fs::PermissionsExt;
        let home = std::env::temp_dir().join(format!("sokki-bundle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let root = home.join("Library/Application Support/Claude/claude-code");
        for v in ["2.1.9", "2.1.10"] {
            let bin = root
                .join(v)
                .join("abc123")
                .join("claude.app/Contents/MacOS/claude");
            std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
            std::fs::write(&bin, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let found = app_bundled_cli(CliKind::Claude, &home).unwrap();
        assert!(
            found.ends_with("claude.app/Contents/MacOS/claude"),
            "{found:?}"
        );
        assert!(found.to_string_lossy().contains("/2.1.10/"), "{found:?}");
        assert!(app_bundled_cli(CliKind::Claude, &home.join("nothing")).is_none());
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn copilot_cli_provider_configuration_and_missing_binary() {
        assert!(CLI_PROVIDERS.contains(&"copilot_cli"));
        assert_eq!(cli_kind("copilot_cli"), Some(CliKind::Copilot));
        assert_eq!(cli_provider(CliKind::Copilot), "copilot_cli");
        assert_eq!(default_cli_model(CliKind::Copilot), "");
        assert!(leaves_device("copilot_cli"));

        let s = LlmSettings {
            provider: "copilot_cli".into(),
            cli_path: "/nonexistent/copilot".into(),
            ..Default::default()
        };
        let cfg = config(&s, "Ich");
        assert_eq!(cfg.backend, Backend::Cli(CliKind::Copilot));
        assert_eq!(cfg.model, "");
        assert!(!cfg.speaker_turns);
        assert_eq!(model_key(&s), "copilot_cli|");
        assert_eq!(check(&s, "Ich", false).state, "no_cli");
        assert!(copilot_models(&s, true).is_err());
    }

    #[test]
    fn copilot_catalog_cache_hits_expires_forces_switches_binary_and_forgets() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{Arc, Mutex};

        let cache = CopilotCatalogCache::new();
        let calls = Arc::new(AtomicUsize::new(0));
        let base = std::time::Instant::now();
        let clock = Arc::new(Mutex::new(base));
        let ttl = Duration::from_secs(300);
        let bin_a = PathBuf::from("/opt/homebrew/bin/copilot");
        let bin_b = PathBuf::from("/usr/local/bin/copilot");

        let now = || *clock.lock().unwrap();
        let fetch = |p: &std::path::Path| {
            let n = calls.fetch_add(1, Ordering::SeqCst) + 1;
            Ok(vec![meeting_core::cli_llm::CopilotModel {
                id: format!("model-{n}-{}", p.display()),
                name: format!("Model {n}"),
                is_auto: false,
            }])
        };

        // 1. Cold fetch populates cache; second call within TTL hits cache.
        let first = cache.get_or_fetch(&bin_a, false, ttl, now, fetch).unwrap();
        let second = cache.get_or_fetch(&bin_a, false, ttl, now, fetch).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(first, second);

        // 2. Forced refresh bypasses fresh cache and updates the cached value.
        let forced = cache.get_or_fetch(&bin_a, true, ttl, now, fetch).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_ne!(forced, first);
        let cached_after_force = cache.get_or_fetch(&bin_a, false, ttl, now, fetch).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(cached_after_force, forced);

        // 3. Expiry past TTL triggers a fresh fetch.
        *clock.lock().unwrap() = base + Duration::from_secs(301);
        let expired = cache.get_or_fetch(&bin_a, false, ttl, now, fetch).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_ne!(expired, forced);

        // 4. Switching binary path misses the cache and replaces the entry.
        let other_bin = cache.get_or_fetch(&bin_b, false, ttl, now, fetch).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 4);
        assert!(other_bin[0].id.contains("/usr/local/bin/copilot"));

        // 5. forget() clears the cache (as after sign-in), forcing a fresh fetch.
        cache.forget();
        let after_forget = cache.get_or_fetch(&bin_b, false, ttl, now, fetch).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 5);
        assert_ne!(after_forget, other_bin);
    }

    #[test]
    fn copilot_catalog_cache_coalesces_concurrent_cold_fetches() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{Arc, Barrier};

        let cache = Arc::new(CopilotCatalogCache::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let entered = Arc::new(Barrier::new(2));
        let bin = Arc::new(PathBuf::from("/opt/homebrew/bin/copilot"));

        let c1 = Arc::clone(&cache);
        let calls1 = Arc::clone(&calls);
        let entered1 = Arc::clone(&entered);
        let bin1 = Arc::clone(&bin);

        let t1 = std::thread::spawn(move || {
            c1.get_or_fetch(
                &bin1,
                false,
                Duration::from_secs(300),
                std::time::Instant::now,
                |_| {
                    calls1.fetch_add(1, Ordering::SeqCst);
                    entered1.wait();
                    c1.wait_for_coalescing_waiters(1);
                    Ok(vec![meeting_core::cli_llm::CopilotModel {
                        id: "claude-sonnet-4.6".into(),
                        name: "Claude Sonnet 4.6".into(),
                        is_auto: false,
                    }])
                },
            )
            .unwrap()
        });

        // Wait until t1 is inside the fetcher, then launch a concurrent caller.
        entered.wait();
        let r2 = cache
            .get_or_fetch(
                &bin,
                false,
                Duration::from_secs(300),
                std::time::Instant::now,
                |_| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(vec![])
                },
            )
            .unwrap();
        let r1 = t1.join().unwrap();

        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "concurrent cold requests must coalesce into a single fetch"
        );
        assert_eq!(r1, r2);
        assert_eq!(r2[0].id, "claude-sonnet-4.6");
    }

    #[test]
    fn copilot_catalog_cache_recovers_waiter_after_fetcher_panic() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{mpsc, Arc, Barrier};

        let cache = Arc::new(CopilotCatalogCache::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let entered = Arc::new(Barrier::new(2));
        let waiter_started = Arc::new(Barrier::new(2));
        let bin = Arc::new(PathBuf::from("/opt/homebrew/bin/copilot"));

        // Thread 1 holds `in_flight`, waits until thread 2 is about to block
        // on the Condvar, then panics inside the fetcher.
        let c1 = Arc::clone(&cache);
        let calls1 = Arc::clone(&calls);
        let entered1 = Arc::clone(&entered);
        let waiter_started1 = Arc::clone(&waiter_started);
        let bin1 = Arc::clone(&bin);
        let t1 = std::thread::spawn(move || {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = c1.get_or_fetch(
                    &bin1,
                    false,
                    Duration::from_secs(300),
                    std::time::Instant::now,
                    |_| {
                        calls1.fetch_add(1, Ordering::SeqCst);
                        entered1.wait();
                        waiter_started1.wait();
                        // Block until t2 is waiting on the Condvar before panicking.
                        c1.wait_for_coalescing_waiters(1);
                        panic!("simulated fetcher panic");
                    },
                );
            }));
        });

        // Wait until t1 is inside `fetch` (so `in_flight` is populated).
        entered.wait();

        // Thread 2 waits on t1's in-flight fetch; after t1 panics, `InFlightGuard`
        // must wake t2 so it performs a fresh fetch instead of deadlocking.
        let (tx, rx) = mpsc::channel();
        let c2 = Arc::clone(&cache);
        let calls2 = Arc::clone(&calls);
        let waiter_started2 = Arc::clone(&waiter_started);
        let bin2 = Arc::clone(&bin);
        let t2 = std::thread::spawn(move || {
            waiter_started2.wait();
            let res = c2.get_or_fetch(
                &bin2,
                false,
                Duration::from_secs(300),
                std::time::Instant::now,
                |_| {
                    calls2.fetch_add(1, Ordering::SeqCst);
                    Ok(vec![meeting_core::cli_llm::CopilotModel {
                        id: "recovered-model".into(),
                        name: "Recovered Model".into(),
                        is_auto: false,
                    }])
                },
            );
            let _ = tx.send(res);
        });

        let recovered = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("waiter must wake after fetcher panic instead of hanging")
            .expect("waiter fresh fetch succeeds");
        t1.join().unwrap();
        t2.join().unwrap();

        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(recovered.len(), 1);
        assert_eq!(recovered[0].id, "recovered-model");

        // Subsequent lookup hits the recovered cache entry without re-fetching.
        let cached = cache
            .get_or_fetch(
                &bin,
                false,
                Duration::from_secs(300),
                std::time::Instant::now,
                |_| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(vec![])
                },
            )
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(cached, recovered);
    }

    #[test]
    fn copilot_catalog_cache_forget_during_inflight_fetch_discards_stale_result() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{Arc, Barrier};

        let cache = Arc::new(CopilotCatalogCache::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let entered = Arc::new(Barrier::new(2));
        let release = Arc::new(Barrier::new(2));
        let bin = Arc::new(PathBuf::from("/opt/homebrew/bin/copilot"));

        let c1 = Arc::clone(&cache);
        let calls1 = Arc::clone(&calls);
        let entered1 = Arc::clone(&entered);
        let release1 = Arc::clone(&release);
        let bin1 = Arc::clone(&bin);
        let t1 = std::thread::spawn(move || {
            c1.get_or_fetch(
                &bin1,
                false,
                Duration::from_secs(300),
                std::time::Instant::now,
                |_| {
                    calls1.fetch_add(1, Ordering::SeqCst);
                    entered1.wait();
                    release1.wait();
                    Ok(vec![meeting_core::cli_llm::CopilotModel {
                        id: "stale-pre-login".into(),
                        name: "Stale".into(),
                        is_auto: false,
                    }])
                },
            )
            .unwrap()
        });

        // Wait until t1 is inside `fetch`, then invalidate with `forget()` before
        // letting t1 complete.
        entered.wait();
        cache.forget();
        release.wait();

        let inflight_res = t1.join().unwrap();
        assert_eq!(inflight_res[0].id, "stale-pre-login");

        // Because `forget()` ran while t1 was in flight, its result must NOT be
        // stored in the cache; the next lookup must fetch fresh models.
        let next = cache
            .get_or_fetch(
                &bin,
                false,
                Duration::from_secs(300),
                std::time::Instant::now,
                |_| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(vec![meeting_core::cli_llm::CopilotModel {
                        id: "fresh-post-login".into(),
                        name: "Fresh".into(),
                        is_auto: false,
                    }])
                },
            )
            .unwrap();
        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "stale in-flight result must not populate cache after concurrent forget()"
        );
        assert_eq!(next[0].id, "fresh-post-login");
    }

    #[test]
    fn copilot_catalog_cache_coalesces_overlapping_forced_refreshes() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{Arc, Barrier};

        let cache = Arc::new(CopilotCatalogCache::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let entered = Arc::new(Barrier::new(2));
        let bin = Arc::new(PathBuf::from("/opt/homebrew/bin/copilot"));

        // Seed a warm entry so both callers must bypass the cache via `force = true`.
        let seeded = cache
            .get_or_fetch(
                &bin,
                false,
                Duration::from_secs(300),
                std::time::Instant::now,
                |_| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(vec![meeting_core::cli_llm::CopilotModel {
                        id: "initial-model".into(),
                        name: "Initial".into(),
                        is_auto: false,
                    }])
                },
            )
            .unwrap();
        assert_eq!(seeded[0].id, "initial-model");
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let c1 = Arc::clone(&cache);
        let calls1 = Arc::clone(&calls);
        let entered1 = Arc::clone(&entered);
        let bin1 = Arc::clone(&bin);
        let t1 = std::thread::spawn(move || {
            c1.get_or_fetch(
                &bin1,
                true,
                Duration::from_secs(300),
                std::time::Instant::now,
                |_| {
                    calls1.fetch_add(1, Ordering::SeqCst);
                    entered1.wait();
                    c1.wait_for_coalescing_waiters(1);
                    Ok(vec![meeting_core::cli_llm::CopilotModel {
                        id: "refreshed-model".into(),
                        name: "Refreshed".into(),
                        is_auto: false,
                    }])
                },
            )
            .unwrap()
        });

        // Wait until t1 is actively fetching, then issue an overlapping forced refresh.
        entered.wait();
        let r2 = cache
            .get_or_fetch(
                &bin,
                true,
                Duration::from_secs(300),
                std::time::Instant::now,
                |_| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(vec![])
                },
            )
            .unwrap();
        let r1 = t1.join().unwrap();

        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "overlapping forced refreshes in the same generation must share one fetch"
        );
        assert_eq!(r1, r2);
        assert_eq!(r2[0].id, "refreshed-model");

        // A later non-overlapping forced refresh must still fetch fresh models.
        let r3 = cache
            .get_or_fetch(
                &bin,
                true,
                Duration::from_secs(300),
                std::time::Instant::now,
                |_| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(vec![meeting_core::cli_llm::CopilotModel {
                        id: "sequential-forced".into(),
                        name: "Sequential".into(),
                        is_auto: false,
                    }])
                },
            )
            .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_eq!(r3[0].id, "sequential-forced");
    }

    #[test]
    fn copilot_catalog_cache_forced_waiter_refetches_after_concurrent_forget() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{mpsc, Arc, Barrier};

        let cache = Arc::new(CopilotCatalogCache::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let entered = Arc::new(Barrier::new(2));
        let waiter_ready = Arc::new(Barrier::new(2));
        let release = Arc::new(Barrier::new(2));
        let bin = Arc::new(PathBuf::from("/opt/homebrew/bin/copilot"));

        let c1 = Arc::clone(&cache);
        let calls1 = Arc::clone(&calls);
        let entered1 = Arc::clone(&entered);
        let release1 = Arc::clone(&release);
        let bin1 = Arc::clone(&bin);
        let t1 = std::thread::spawn(move || {
            c1.get_or_fetch(
                &bin1,
                true,
                Duration::from_secs(300),
                std::time::Instant::now,
                |_| {
                    calls1.fetch_add(1, Ordering::SeqCst);
                    entered1.wait();
                    release1.wait();
                    Ok(vec![meeting_core::cli_llm::CopilotModel {
                        id: "stale-forced".into(),
                        name: "Stale Forced".into(),
                        is_auto: false,
                    }])
                },
            )
            .unwrap()
        });

        entered.wait();

        let (tx, rx) = mpsc::channel();
        let c2 = Arc::clone(&cache);
        let calls2 = Arc::clone(&calls);
        let waiter_ready2 = Arc::clone(&waiter_ready);
        let bin2 = Arc::clone(&bin);
        let t2 = std::thread::spawn(move || {
            waiter_ready2.wait();
            let res = c2
                .get_or_fetch(
                    &bin2,
                    true,
                    Duration::from_secs(300),
                    std::time::Instant::now,
                    |_| {
                        calls2.fetch_add(1, Ordering::SeqCst);
                        Ok(vec![meeting_core::cli_llm::CopilotModel {
                            id: "fresh-after-forget".into(),
                            name: "Fresh After Forget".into(),
                            is_auto: false,
                        }])
                    },
                )
                .unwrap();
            let _ = tx.send(res);
        });

        waiter_ready.wait();
        // Wait until t2 is blocked on the Condvar before `forget()` invalidates t1.
        cache.wait_for_coalescing_waiters(1);
        cache.forget();
        release.wait();

        let r1 = t1.join().unwrap();
        let r2 = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("forced waiter must complete after forget()");
        t2.join().unwrap();

        assert_eq!(r1[0].id, "stale-forced");
        assert_eq!(r2[0].id, "fresh-after-forget");
        assert_eq!(
            calls.load(Ordering::SeqCst),
            2,
            "forced waiter must perform a fresh fetch when forget() invalidated the in-flight fetch"
        );
    }

    #[cfg(unix)]
    #[test]
    fn found_clis_with_hint_discovers_custom_cli_path_for_matching_provider_only() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("sokki-llm-found-hint-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let custom_copilot = dir.join("custom-copilot-bin");
        std::fs::write(&custom_copilot, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&custom_copilot, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path_str = custom_copilot.to_string_lossy().into_owned();

        assert_eq!(
            cli_path_hint(CliKind::Copilot, "claude_cli", &path_str),
            path_str
        );
        assert_eq!(
            cli_path_hint(CliKind::Claude, "claude_cli", &path_str),
            path_str
        );
        assert_eq!(cli_path_hint(CliKind::Claude, "builtin", &path_str), "");

        let found = found_clis_with_hint("copilot_cli", &path_str);
        let copilot = found
            .iter()
            .find(|c| c.provider == "copilot_cli")
            .expect("custom copilot cli_path should be discovered");
        assert_eq!(copilot.path, path_str);
        let claude = found.iter().find(|c| c.provider == "claude_cli");
        if let Some(c) = claude {
            assert_ne!(
                c.path, path_str,
                "custom copilot path must not be reported as claude_cli"
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
