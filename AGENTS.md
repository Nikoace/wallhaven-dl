# AGENTS.md

Development guidelines and engineering standards for `wallhaven-dl`.
Both human contributors and AI coding agents must follow these rules.

## 1. Project Identity & Design Principles

- **Goal**: A fast, lightweight Wallhaven wallpaper downloader and Hyprland desktop wallpaper switcher written in Rust.
- **Edition**: Rust 2024 (`Cargo.toml`).
- **Minimal dependencies**: Prefer the Rust standard library (`std::thread::scope`, `std::process::Command`, `std::fs`, etc.) before adding a crate. Every new dependency must justify its compile-time and binary-size cost.
- **Pure ASCII Rust source**: All files under `src/` must contain **pure ASCII** characters only. All user-facing localized text belongs in `locales/en.json` and `locales/zh_CN.json`.
- **XDG Base Directory compliance**:
  - Config/credentials/blocklist: `$XDG_CONFIG_HOME/wallhaven-dl/` (fallback `~/.config/wallhaven-dl/`)
  - Cache (e.g. preview thumbnails): `$XDG_CACHE_HOME/wallhaven-dl/` (fallback `~/.cache/wallhaven-dl/`)
  - State (e.g. applied wallpaper history): `$XDG_STATE_HOME/wallhaven-dl/` (fallback `~/.local/state/wallhaven-dl/`)
  - Runtime lock: `$XDG_RUNTIME_DIR/wallhaven-dl-<uid>.lock` (fallback temp dir with `<uid>`)

## 2. Module Architecture

Keep `src/main.rs` thin (CLI dispatch, top-level error handling, high-level orchestration only). Do not pile domain logic back into `main.rs`.

| Module | Responsibility |
| :--- | :--- |
| `src/main.rs` | Entry point, high-level workflow orchestration, top-level error/exit handling |
| `src/cli.rs` | `clap` CLI definition, `ValueEnum`s, input validation, `CLI > Config > Default` resolution |
| `src/config.rs` | XDG path helpers, `config.toml` loading, secure API key storage, cache cleanup, wallpaper history |
| `src/blocklist.rs` | Persistent blocklist (`blocklist.toml` + `config.toml`), ID/tag normalization, `-tag` query injection, ID filtering |
| `src/lock.rs` | Single-instance advisory `flock` guard (`O_CLOEXEC`, UID-scoped) |
| `src/i18n.rs` | Embedded locale loading, env detection, single-pass template formatting |
| `src/theme.rs` | Desktop/terminal theme color detection, Wallhaven 29-color palette mapping, candidate color ranking |
| `src/api.rs` | Wallhaven API v1 client (search + direct `/w/<id>`), `X-API-Key` header auth, proxy support, rate-limit retry, typed API errors |
| `src/download.rs` | Safe filename sanitization, atomic `.part` file download, bounded concurrent downloads |
| `src/wallpaper.rs` | Wallpaper backends (`awww`, `swww`, `hyprpaper`, shell-free custom command), monitor & transition opts, local random picker, desktop notifications |
| `src/tui/` | Full-screen `ratatui` + `ratatui-image` TUI (`mod.rs`, `app.rs`, `onboarding.rs`, `render.rs`, `worker.rs`), multi-protocol rendering (Kitty/Sixel/iTerm2/Halfblocks), first-run setup wizard, local gallery tab |

## 3. Security & Reliability Standards

1. **Secrets handling**:
   - Always send the Wallhaven API key via the `X-API-Key` HTTP header — **never** in URL query parameters (`?apikey=...`), and never log or print the key in error messages.
   - Persist credentials with `0600` permissions. Explicitly enforce `set_permissions(0o600)` even when overwriting an existing file. Reject empty/whitespace-only keys.
   - Support reading the API key from stdin (`-k -`) so secrets do not have to enter shell history.
2. **Filesystem hygiene**:
   - Create private cache directories with `0700` permissions and cached files with `0600` (prevents leaking Sketchy/NSFW thumbnails on multi-user systems).
   - Every network download (wallpapers and thumbnails) must write to a same-directory `.part` temporary file, flush, close, atomically `rename`, and delete the `.part` file on any error path.
   - Sanitize untrusted API fields before building filenames (`safe_component` must strip path separators and dots so traversal or hidden files are impossible).
3. **Subprocess safety**:
   - Never invoke `sh -c` to probe binaries or spawn daemons. Use native Rust `PATH` lookup and `std::process::Command`.
   - Pass filesystem paths to `Command::arg` directly as `&Path` / `&OsStr`, never via lossy UTF-8 string conversion.
   - Use `O_CLOEXEC` on lock file descriptors so spawned background daemons cannot inherit the instance lock.
4. **Error handling**:
   - Avoid `.unwrap()` and `.expect()` on runtime/fallible paths (acceptable only in tests or for compile-time-embedded static assets verified by unit tests).
   - Distinguish lock contention (`EWOULDBLOCK` / `EAGAIN`) from filesystem/permission errors in `InstanceLock`.
   - Provide localized, actionable errors for common HTTP failures (e.g., `401 Unauthorized`, `429 Too Many Requests`, network failures).

## 4. Localization (i18n) Rules

- Every user-facing status message, warning, prompt, and error must be defined in both `locales/en.json` and `locales/zh_CN.json` and mapped as a field on `I18n`.
- Never hardcode English or Chinese user-facing prose in `src/*.rs` (except `clap` doc comments / low-level fallback panic text).
- Keep `locales/en.json` and `locales/zh_CN.json` strictly in sync; `i18n::tests::embedded_locales_are_valid_and_in_sync` enforces this in CI.
- Template substitution (`I18n::fmt`) must be single-pass so substituted values containing `{other_key}` are never re-expanded.

## 5. Testing & Quality Gates

Before considering any change complete, all of the following must pass with zero warnings:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo build --release --locked
```

Testing expectations:
- Keep business logic (filter resolution, selection parsing, theme config parsing, color distance mapping, filename sanitization, i18n formatting) in pure, unit-testable functions decoupled from live network/desktop calls.
- Any bug fix should include a regression unit test.
- Never let tests touch real user config files (`~/.config/wallhaven-dl`); pass explicit temp directories or isolate paths in unit tests.

## 6. Documentation & Git Conventions

- Keep `README.md` in sync whenever CLI flags, defaults, backends, or key behaviors change.
- Use Conventional Commits (`feat:`, `fix:`, `refactor:`, `docs:`, `test:`, `ci:`, `chore:`).
- Pin third-party GitHub Actions in `.github/workflows/` to immutable full commit SHAs.
