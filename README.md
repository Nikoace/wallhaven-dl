# wallhaven-dl

[![CI](https://github.com/Nikoace/wallhaven-dl/actions/workflows/ci.yml/badge.svg)](https://github.com/Nikoace/wallhaven-dl/actions/workflows/ci.yml)

A fast, lightweight Wallhaven wallpaper browser, downloader & dynamic wallpaper switcher written in Rust, tailored for **Hyprland** (`awww` / `swww` / `hyprpaper` / custom command) with a full-screen **TUI** that works in any terminal.

## Features

- **Full-Screen Interactive TUI (default on TTY & `-p`/`--preview`)**:
  - **Multi-Protocol Image Rendering**: Auto-detects **Kitty**, **Sixel**, and **iTerm2** for HD graphics without requiring external `kitten`; gracefully falls back to **Unicode truecolor halfblocks** + 5-color palette swatches on non-graphics terminals (Alacritty, tmux, SSH), plus `o` to open in an external viewer/browser (`imv`/`feh`/`xdg-open`).
  - **First-Run Setup Wizard**: Selectable & searchable (`/`) bilingual catalog of 130+ Wallhaven positive preference tags across 10 categories (People & Beauty, Anime, Games, Nature, Sci-Fi, etc.), negative blocklist tags, resolution/ratio, AI filter, wallpaper backend, and optional API key (re-open anytime with `s`).
  - **Quick Tag Picker (`t`), Top Tabs & Local Gallery**: Clean top tab bar (`[Top]`, `[Hot]`, `[Local]`, plus pinned preference tag tabs); press `t` anytime to live-search the local tag catalog by English, Chinese, or category name, open a tag immediately, or pin/unpin it to the top tab bar (`Tab`). Local gallery supports apply/delete/undo rollback.
  - **Split, Grid & Fullscreen Views (`v`, `f`/`Space`, `H`)**: Split view (list + large preview + color palette) by default; press `v` to cycle Split -> Grid (2x2 / 3x2 on HD graphics terminals) -> Fullscreen (Split <-> Fullscreen on non-HD terminals), `f` or `Space` to toggle Fullscreen directly, and `H` to load an on-demand HD preview.
  - **Non-Blocking Async Worker**: Background threads handle search, thumbnail decoding, and downloads so scrolling never freezes the UI.
- **System Theme Color Matching (`-T` / `--match-theme`)**: Automatically extracts the active color palette from your desktop/terminal theme (`WALLHAVEN_THEME_COLOR`, Omarchy, Kitty, Hyprland, Pywal/Wallust, Waybar), snaps it to the closest Wallhaven official palette color, and ranks candidates by color similarity. Composes freely with `-q`.
- **Custom Blocklist (`--block-id` / `--block-tag` / `--exclude` / TUI `b`)**: Block unwanted wallpaper IDs (filtered client-side & in offline local mode) and unwanted tags/keywords (injected server-side via Wallhaven `-tag` syntax). Persisted cleanly in `$XDG_CONFIG_HOME/wallhaven-dl/blocklist.toml` and merged with `[blocklist]` in `config.toml`.
- **Auto-Pagination & Parallel Downloads**: Automatically paginates across pages (respecting `meta.last_page` and `meta.seed`) to fulfill `-n` new wallpapers, downloading in bounded parallel workers with atomic `.part` writes.
- **Instant Hyprland Apply (`-a`) & Offline Rollback (`--local` / `--prev`)**: Supports `awww`, `swww`, `hyprpaper`, custom `--apply-cmd`, per-monitor `--monitor`, history rollback (`--prev`), and offline random local switching (`--local`).
- **Persistent Config (`config.toml`) & Scripting (`--json` / `--dry-run` / `-Q`)**: Configure defaults once in `$XDG_CONFIG_HOME/wallhaven-dl/config.toml` (`CLI > Env > Config > Default`), or output structured JSON for `rofi` / `fuzzel` / `waybar`.
- **Secure Auth, Proxy & i18n**: API keys stored with enforced `0600` permissions (`-k -` reads from stdin) and sent via `X-API-Key` header; automatic `HTTP_PROXY` / `HTTPS_PROXY` support; English and Simplified Chinese messages (`--lang en|zh`).

## Installation

### From Source (Cargo)

```bash
cargo install --path . --root ~/.local --force --locked
```

### Arch Linux (`pacman` / `makepkg`)

Build and install as a `pacman`-managed package (`/usr/bin/wallhaven-dl`):

```bash
cd packaging/arch
makepkg -si
```

An AUR binary package template is also included at `packaging/arch/PKGBUILD.bin`.

## Options

| Short | Long | Description |
| :--- | :--- | :--- |
| `-p` | `--preview` | Launch interactive full-screen TUI (Kitty/Sixel/iTerm2/Halfblocks) with search, pagination & blocking |
| `-a` | `--apply` | Apply the downloaded wallpaper immediately |
| `-q` | `--query <Q>` | Search keyword |
| `-n` | `--limit <N>` | Number of wallpapers to fetch/preview (default: 5, >= 1) |
| `-R` | `--random` | Random mode shortcut |
| `-T` | `--match-theme` | Auto-detect current desktop/terminal theme color and match wallpapers |
| `-k` | `--set-key` / `--save-key` | Save API key persistently (`-` reads from stdin) and exit |
| `-o` | `--output <DIR>` | Output directory (default: `~/Pictures/Wallpapers`) |
| | `--id <ID_OR_URL>` | Download (and optionally `-a` apply) a specific wallpaper by ID or URL |
| | `--sketchy` | Enable Sketchy wallpapers (purity `110`) |
| | `--nsfw` | Enable NSFW (requires saved API key for `001`, defaults to `011`) |
| | `--sorting <S>` | `toplist`, `hot`, `views`, `favorites`, `random`, `date_added` |
| | `--order <O>` | Sort order: `desc` or `asc` |
| | `--range <R>` | Toplist time range: `1d`, `3d`, `1w`, `1M`, `3M`, `6M`, `1y` |
| | `--categories <B>` | Bitmask General/Anime/People, e.g. `110`, `111` |
| | `--purity <B>` | Bitmask SFW/Sketchy/NSFW, e.g. `100`, `110`, `011`, `001`, `111` |
| | `--res <R>` | Minimum resolution (default: `1920x1080`) |
| | `--resolutions <LIST>` | Exact resolutions (comma-separated, e.g. `2560x1440,3840x2160`) |
| | `--ratio <R>` | Aspect ratio (default: `16x9`) |
| | `--color <HEX>` | Filter by hex color (any hex is snapped to nearest Wallhaven palette color) |
| | `--page <N>` | Page number (>= 1) |
| | `--seed <SEED>` | Random sorting seed for consistent pagination |
| | `--ai-art` / `--no-ai-art` | Include (`ai_art_filter=0`) or explicitly hide (`ai_art_filter=1`) AI artwork |
| | `--exclude <TAG>` | One-time tag/keyword exclusion for this search (repeatable) |
| | `--block-id <ID_OR_URL>` | Add wallpaper ID(s) or URL(s) to persistent blocklist and exit |
| | `--unblock-id <ID_OR_URL>` | Remove wallpaper ID(s) from persistent blocklist and exit |
| | `--block-tag <TAG>` | Add tag/keyword(s) to persistent blocklist and exit |
| | `--unblock-tag <TAG>` | Remove tag/keyword(s) from persistent blocklist and exit |
| | `--list-blocked` | Show all active blocked IDs and tags, then exit |
| | `--backend <B>` | Wallpaper backend: `auto`, `awww`, `swww`, `hyprpaper`, `cmd` |
| | `--apply-cmd <CMD>` | Custom apply command template using `{path}` placeholder |
| | `--monitor <OUT>` | Target monitor output name (e.g. `DP-1`, `eDP-1`) |
| | `--local` | Pick and apply a random local wallpaper from output directory (offline) |
| | `--prev` | Roll back to the previously applied wallpaper from history |
| | `--clear-cache` | Clear cached preview thumbnails and exit |
| | `--dry-run` | Show matching wallpapers without downloading or applying |
| | `--json` | Output matching wallpapers as JSON to stdout |
| `-Q` | `--quiet` | Suppress informational stdout logs |
| | `--api-key <K>` | One-time API key override (or `WALLHAVEN_API_KEY`) |
| | `--lang <L>` | Message language: `en` or `zh` |
| | `--no-notify` | Disable `notify-send` desktop notifications |

## Configuration (`config.toml`)

Optional persistent defaults can be placed at `$XDG_CONFIG_HOME/wallhaven-dl/config.toml` (fallback `~/.config/wallhaven-dl/config.toml`). CLI flags always override config values.

```toml
positive_tags = ["anime", "cyberpunk"]
output = "~/Pictures/Wallpapers"
limit = 5
sorting = "toplist"
range = "1M"
categories = "110"
purity = "100"
res = "2560x1440"
ratio = "16x9"
ai_art = false
lang = "zh"
no_notify = false
backend = "auto" # auto | awww | swww | hyprpaper | cmd
# apply_cmd = "swaybg -i {path} -m fill"
# monitor = "DP-1"
transition_type = "grow"
transition_pos = "0.85,0.85"
transition_step = 90
transition_fps = 60

[blocklist]
tags = ["text", "minimalism"]
ids = ["abc123"]
```

## Usage

```bash
# Save your Wallhaven API key securely via stdin (never enters shell history)
printf '%s' '<YOUR_API_KEY>' | wallhaven-dl -k -

# Preview top 5 wallpapers matching your active desktop/terminal theme color
wallhaven-dl -Tp -n 5

# Manage your persistent blocklist (tags are excluded server-side; IDs filtered client-side)
wallhaven-dl --block-tag furry --block-tag "ai art"
wallhaven-dl --block-id https://wallhaven.cc/w/6oxgp6
wallhaven-dl --list-blocked

# Download & apply a specific wallpaper by ID or URL
wallhaven-dl --id https://wallhaven.cc/w/6oxgp6 -a

# Offline random local wallpaper / roll back to previous wallpaper
wallhaven-dl --local
wallhaven-dl --prev

# Output JSON for scripting with rofi/fuzzel/waybar
wallhaven-dl -T --json -n 10

# Clear thumbnail preview cache
wallhaven-dl --clear-cache
```

## CI & Releases

Every push / PR to `main` runs `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --all-targets` and a locked release build. The resulting Linux x86_64 binary is uploaded as a workflow artifact.

Pushing a `v*` tag additionally publishes a GitHub Release with the binary and `SHA256SUMS` attached:

```bash
git tag v0.2.0 && git push origin v0.2.0
```
