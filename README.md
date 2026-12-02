# wallhaven-dl

[![CI](https://github.com/Nikoace/wallhaven-dl/actions/workflows/ci.yml/badge.svg)](https://github.com/Nikoace/wallhaven-dl/actions/workflows/ci.yml)

A fast, lightweight Wallhaven wallpaper downloader & dynamic wallpaper switcher written in Rust, tailored for **Hyprland** (`awww` / `swww` / `hyprpaper`) and **Kitty** terminal graphics preview.

## Features

- **Tokyo Night Mode (`-T`)**: One-flag filter for dark/night-city aesthetics matching Tokyo Night desktops.
- **In-Terminal HD Image Preview (`-p`)**: Render thumbnails directly inside **Kitty** terminal via `kitten icat` and interactively pick wallpapers to download or apply.
- **Instant Hyprland Apply (`-a`)**: Smooth transition animation via `awww` / `swww`, with automatic desktop notifications.
- **Concurrency & Debounce Lock**: Single-instance PID lock and atomic `.part` file writes prevent duplicate downloads when spamming keybinds.
- **Sketchy & NSFW Support (`--sketchy` / `--nsfw`)**: Persistent local API key storage (`-k`) with `0600` file permissions.
- **i18n**: English and Simplified Chinese messages (auto-detected, or forced with `--lang en|zh`). All Rust source files are pure ASCII.

## Installation

```bash
cargo install --path . --root ~/.local --force
```

## Options

| Short | Long | Description |
| :--- | :--- | :--- |
| `-p` | `--preview` | Preview thumbnails in Kitty and select interactively |
| `-a` | `--apply` | Apply the downloaded wallpaper to Hyprland immediately |
| `-q` | `--query <Q>` | Search keyword |
| `-n` | `--limit <N>` | Number of wallpapers to fetch/preview (default: 5) |
| `-R` | `--random` | Random mode shortcut |
| `-T` | `--tokyo-night` / `--tn` | Tokyo Night dark/night-city preset |
| `-k` | `--set-key` / `--save-key` | Save API key persistently and exit (no download) |
| `-o` | `--output <DIR>` | Output directory (default: `~/Pictures/Wallpapers`) |
| | `--sketchy` | Enable Sketchy wallpapers (purity `110`) |
| | `--nsfw` | Enable NSFW (requires a saved API key for `001`) |
| | `--sorting <S>` | `toplist`, `hot`, `views`, `favorites`, `random`, `date_added` |
| | `--range <R>` | Toplist time range: `1d`, `3d`, `1w`, `1M`, `3M`, `6M`, `1y` |
| | `--categories <B>` | Bitmask General/Anime/People, e.g. `110`, `111` |
| | `--purity <B>` | Bitmask SFW/Sketchy/NSFW, e.g. `100`, `110`, `011`, `001`, `111` |
| | `--res <R>` | Minimum resolution (default: `1920x1080`) |
| | `--ratio <R>` | Aspect ratio (default: `16x9`) |
| | `--color <HEX>` | Filter by primary color |
| | `--page <N>` | Page number |
| | `--api-key <K>` | One-time API key override (or `WALLHAVEN_API_KEY`) |
| | `--lang <L>` | Message language: `en` or `zh` |

## Usage

```bash
# Save your Wallhaven API key once (just saves, never downloads)
wallhaven-dl -k <YOUR_API_KEY>

# Preview top 5 Tokyo Night wallpapers in Kitty terminal
wallhaven-dl -Tp -n 5

# Download & apply 1 random Tokyo Night wallpaper immediately
wallhaven-dl -TRa -n 1

# Preview 6 NSFW wallpapers in random mode
wallhaven-dl --nsfw -Rp -n 6

# Force English messages
wallhaven-dl --lang en -n 3 -p
```

## CI & Releases

Every push / PR to `main` runs `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` and a locked release build. The resulting Linux x86_64 binary is uploaded as a workflow artifact.

Pushing a `v*` tag additionally publishes a GitHub Release with the binary attached:

```bash
git tag v0.1.0 && git push origin v0.1.0
```
