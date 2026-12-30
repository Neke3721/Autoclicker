# Autoclicker

A lightweight, native Windows autoclicker written in Rust with a custom Win32 + `tiny-skia` UI -> **~1.2 MB standalone executable**, **~1.7–3.5 MB RAM**, zero OpenGL/Electron overhead, and zero idle CPU wakeups.

![Platform](https://img.shields.io/badge/platform-Windows%2010%2F11-0078D6?style=flat-square)
![Language](https://img.shields.io/badge/written%20in-Rust-DEA584?style=flat-square)
[![Releases](https://img.shields.io/github/v/release/Neke3721/Autoclicker?style=flat-square)](https://github.com/Neke3721/Autoclicker/releases/latest)

<p align="center">
  <img src="assets/clicker.png" alt="Clicker tab" height="480" />
  &nbsp;
  <img src="assets/options-target.png" alt="Options tab and CPS Test Target" height="480" />
</p>

## Features

- **High-Precision Timing** — Up to 50 CPS with dynamic `timeBeginPeriod(1)` + hybrid sleep/spin-wait (active only while clicking), optional random CPS range, and realistic randomized press-hold duration (`15–40 ms`).
- **Mouse & Keyboard Auto-Presser** — Supports LMB, RMB, MMB, or any keyboard key, with Single and Double click modes.
- **Flexible Activation** — Custom keyboard or mouse hotkeys (`Ctrl` / `Alt` / `Shift` combinations supported), **Toggle** or **Hold** mode, and an editable/disableable exit hotkey.
- **3 Custom Profiles** — Switch between 3 independent presets with one click (from the app or directly from the system tray menu); **right-click** any profile slot to rename it inline.
- **Process Window Lock** — Pick any open app from the dropdown and lock clicking to its `.exe` process. Automatically pauses when switching windows and resumes when returning.
- **Click Position & Auto-Stop** — Click at the current cursor position or at a fixed `(X, Y)` screen point (with quick point picker), and optionally auto-stop after `N` clicks or `X` seconds.
- **Smooth Status Overlay & Audio Chime** — Anti-aliased layered Win32 overlay (`ACTIVATED` / `PAUSED`) with smooth fade-in/out, 6 screen positions, opacity control, and optional clean two-tone `waveOut` audio feedback.
- **Built-in CPS Test Target** — Slide-out monochrome archery target with live 2-second rolling CPS readout and total hit counter.
- **Lightweight & Clean UX** — Single-instance lock, system tray integration (releases render buffers while hidden), Per-Monitor DPI support, **OLED** (`#000000`) & **Dark** themes, and **English / Polish** languages.

## Download

Grab the latest standalone `autoclicker.exe` from the [Releases](https://github.com/Neke3721/Autoclicker/releases/latest) page — no installation or runtime required.

> **Note:** Because the binary is unsigned, Windows SmartScreen may show a warning on first launch (*More info → Run anyway*). You can also build it yourself from source below.

## Quick Tips

- **Default hotkeys:** `F6` to Start / Stop, `F7` to Exit (both customizable).
- **Rename a profile:** Right-click any of the 3 profile buttons at the bottom (`Enter` to save, `Esc` to cancel, empty resets to default).
- **Numeric fields:** Click to type a value, drag horizontally, or scroll the mouse wheel.
- **Configuration:** Automatically saved to `%APPDATA%\Autoclicker\config.json`.

## Build from Source

Requires the [Rust toolchain](https://rustup.rs/) with the MSVC target on Windows.

```powershell
git clone https://github.com/Neke3721/Autoclicker.git
cd Autoclicker
cargo build --release
```

The compiled executable will be at `target\release\autoclicker.exe`.

## Project Structure

```text
src/
├── main.rs            # Entry point, single-instance mutex, Per-Monitor DPI setup
├── config.rs          # Persistent JSON config & 3-slot profile management
├── engine.rs          # High-precision clicker worker, hotkeys, process lock, waveOut audio
├── gfx.rs             # tiny-skia + ab_glyph 2D canvas, icons, vector flags
├── overlay.rs         # Layered Win32 status overlay with fade animation
├── tray.rs            # Native Windows system tray icon & localized menu
└── ui/
    ├── mod.rs         # Native Win32 window loop, DPI scaling, profile bar, input handling
    ├── tab_clicker.rs # Clicker tab layout
    ├── tab_options.rs # Options tab layout & dropdown popups
    ├── target.rs      # Slide-out CPS test target panel
    ├── theme.rs       # OLED / Dark palettes, DWM titlebar styling, EN/PL strings
    └── widgets.rs     # Sliders, checkboxes, segmented buttons, numeric inputs
```
