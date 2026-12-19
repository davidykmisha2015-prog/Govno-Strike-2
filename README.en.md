# Govno-Strike 2

> 🌐 **[🇺🇦 Українська](README.md)** | **🇬🇧 English**

A meme-flavored 3D Counter-Strike 2-inspired FPS built in **Rust + Bevy 0.15**, focused on high FPS, bhop physics, and deep customization.

## Features

- **Weapons:** `USP-S` (toggleable silencer), `Glock-17` (3-round burst), `AK-47`, `AWP` (1x/2x scope) + Buy Menu (`B`).
- **Movement & Physics:** Source-style Bhop (`Auto-Bhop` + air-strafe), 3D AABB collisions, accurate OBB dummy hitboxes.
- **Maps & Sandbox:** `Test` and `Farm` maps, Sandbox modifiers (`Only AWP / Glock / AK-47 / USP-S`, `Low Gravity`, `Headshot Only`, `Turbo Speed`), and **Snow** mode.
- **Customization:** Stretched resolutions (`4:3`, `16:10`, `16:9`), master & music volume sliders, static/dynamic crosshair, color picker (sky, weapon, hands, crosshair), **HUD Editor** (drag HUD blocks with mouse), custom menu logo, menu music, and custom weapon/hit SFX (`.mp3`, `.ogg`, `.wav`).
- **`.cfg` Configs:** Save/load all settings and auto-load `configs/autoexec.cfg` on startup.
- **Profile & Discord:** Auto-saved local profile + **Discord OAuth2 (PKCE)** login with automatic rank detection from server roles.

## Controls

| Key | Action |
|---|---|
| `W A S D` / `Space` / `Ctrl` / `Shift` | Move / Jump (Bhop) / Crouch / Walk |
| `LMB` / `RMB` / `R` | Shoot / Alt-mode (silencer, burst, scope) / Reload |
| `B` / `1` `2` `Q` / Scroll | Buy Menu / Switch weapon |
| `F` / `H` | Reset dummy / Toggle hitboxes |
| `F3` / `TAB` / `ESC` | Debug overlay / Scoreboard / Pause |

## Build & Run (Linux)

Requires [Rust](https://rustup.rs/) (`cargo`) plus `clang` + `lld` (configured in `.cargo/config.toml` for fast linking; remove `.cargo/config.toml` if you don't have `lld`).

```bash
# Release build (maximum FPS)
cargo build --release
./target/release/govno-strike-2
```

> Keep the `resources/` folder next to the binary (contains the font, menu logo, default avatar, game icon, and menu music).

## WARNING!
Building may create a total crash of your machine, be careful ;3

## Tests

```bash
cargo test
```
