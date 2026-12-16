# GitHub Copilot CLI via the Copilot SDK as Sokki's language model

16 Dec 2026, on macOS arm64 (`copilot` CLI `1.0.128-2`, Rust `copilot-sdk` `2.0.15` with `default-features = false`). All measurements use made-up synthetic text; no real transcripts.

## Why SDK over `copilot -p`

`copilot -p` (headless print mode) cannot match Sokki's requirements for `claude_cli` and `codex_cli`:

- **No `--system-prompt` flag** for GitHub-hosted models (only BYOK `providers.json` entries accept a custom `systemMessage`). Running a meeting summary under Copilot's default coding-agent system prompt adds ~25 KB of unrelated terminal-assistant instructions.
- **No `--json-schema` / `--output-schema` flag** (`--output-format json` emits JSONL session events, not schema-constrained assistant output).
- **No lightweight `auth status` CLI subcommand** to check sign-in without spending tokens.

The official Rust `copilot-sdk` crate (`v2.0.15`, `default-features = false`, so Cargo never downloads a CLI binary at build time) speaks JSON-RPC over stdio to the user's already-installed `copilot` CLI (`copilot --headless --stdio ...`) and provides every capability cleanly:

1. **Full system-prompt replacement** (`SystemMessageConfig::replace(system)`): Sokki's exact prompt is sent verbatim with zero coding-agent scaffolding.
2. **Provider-native structured JSON output** (`response_schema` on `SendOptions`): passed as `response_format: { type: "json_schema", ... }` for the turn.
3. **Zero-token `auth.getStatus` and `models.list` RPCs**: Sokki can detect sign-in state and dynamically populate the user's available models (cached for 5 minutes in `sokki-engine::llm`).
4. **Hardened zero-tool isolation**: `available_tools: Some(vec![])`, `on_permission_request: deny_all`, `infinite_sessions: disabled`, `--disable-builtin-mcps`, `--no-custom-instructions`, `--no-ask-user`, isolated empty `config_directory`, `enable_config_discovery: Some(false)`, and empty `mcp_servers`.

## Session creation latency optimization

In the initial feasibility probe with default SDK session options, `create_session` took **21,083 ms** because the CLI discovered user MCP servers and custom instructions from the user's home configuration directory before starting the turn.

Adding `--disable-builtin-mcps`, `--no-custom-instructions`, `--no-ask-user`, an empty ephemeral `config_directory`, `enable_config_discovery: Some(false)`, and empty `mcp_servers` eliminated that startup stall completely:

| Operation (synthetic probe, macOS arm64) | Before isolation | After isolation |
| --- | --- | --- |
| Client start + protocol handshake | ~90 ms | 89 ms |
| `auth.getStatus` (0 tokens) | ~15 ms | 15 ms |
| `models.list` (0 tokens, 32 models) | ~800 ms | 796 ms |
| `create_session` | 21,083 ms | **32 ms** |
| Cold turn 1 (structured JSON schema reply) | — | 3,283 ms |
| Warm turn 2 (same process, new session) | — | 1,368 ms |

Process hygiene check: `Client::stop()` followed by `child.kill()` / `child.wait()` on error leaves zero lingering `copilot` child processes.

## Model selection and installer

- **Default model:** `""` (Auto), labeled **Copilot Fusion (Auto)** in Settings and Onboarding. When selected, the Settings row shows a dynamic model `<select>` populated from `models.list()` so users can stay on Copilot Fusion (Auto) or pin any model available on their GitHub Copilot plan without changing Sokki's hardcoded list.
- **Account score:** Unmeasured on the R16 benchmark yet, so `NOTE_SCORES["copilot_cli|"]` stays unset and the UI displays `Measuring` (`notesPaths.measuring`).
- **One-click setup & sign-in:** Uses GitHub's official installer (`curl -fsSL https://gh.io/copilot-install | bash` on macOS/Linux with `~/.local/bin` on `PATH` and `stdin` closed; `winget install --id GitHub.Copilot --accept-source-agreements --accept-package-agreements` on Windows) and `copilot login` (browser web-flow into the system credential store).
- **Attribution:** `sends_to("copilot_cli")` returns `"GitHub"`; transcripts go to GitHub under the user's Copilot account, with automatic fallback to the local built-in model and a `CliLimitReached` / failure notice if Copilot hits a quota or rate limit.
