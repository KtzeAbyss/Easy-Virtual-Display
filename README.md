# Easy Virtual Display

**English** · [简体中文](./README.zh-CN.md)

> Add, remove, and manage virtual monitors on Windows from a clean native desktop app — no command line, no Parsec account.

Easy Virtual Display is a Windows desktop application for installing and driving a **virtual display driver** through a friendly UI. A virtual display behaves like a real monitor that isn't physically attached to your machine — perfect for headless servers and GPU rigs, remote desktop and streaming, giving a laptop extra screen real estate, or testing multi-monitor layouts.

It builds on the early concept of [nomi-san/parsec-vdd](https://github.com/nomi-san/parsec-vdd).

> 📦 Prebuilt installers are available on the [Releases](https://github.com/KtzeAbyss/Easy-Virtual-Display/releases) page.

## Highlights

- **One-click driver install** — the driver is bundled; install it with a single UAC-elevated click, no separate download.
- **Add & remove displays anywhere** — from the main window or the system tray, up to 8 virtual displays.
- **Per-display control** — set resolution, refresh rate, and orientation (landscape / portrait / flipped) for each virtual monitor.
- **Custom resolution modes** — define up to 5 custom modes the driver should advertise.
- **GPU targeting** — pin virtual displays to a specific parent GPU (Auto / NVIDIA / AMD).
- **At-a-glance status** — driver state, driver version, max displays, and active display count.
- **Smart behaviors** — launch on login, close-to-tray, start in tray, _keep screen on_ while a display is active, and a _fallback display_ that auto-appears when no display is active.
- **Command line** — `evdctl` adds and removes displays from scripts, e.g. as Sunshine prep commands.
- **In-app updates** — checks GitHub Releases once a day and installs a new version when you say so. Switch the check off under _Settings → About & Updates_; the app makes no other network requests.
- **Polished UX** — light / dark / system themes and an English / 简体中文 interface.

## Command line

The installer puts `evdctl.cmd` next to `EasyVirtualDisplay.exe` (by default in `%LOCALAPPDATA%\EasyVirtualDisplay`). It asks the running app to add or remove a display and exits with the outcome; if the app is not running, it starts it in the tray first.

```bat
evdctl ensure --key <key> [--wait [seconds]]   :: add a display owned by <key>, unless it has one
evdctl release --key <key>                     :: remove the display owned by <key>, if any
evdctl status                                  :: driver status and displays, as JSON
```

A key lets `release` remove exactly the display its `ensure` added, never one you added yourself. `--wait` also waits until the display is active (15 seconds by default). Exit codes: `0` success, `1` invalid usage, `2` app unavailable, `3` operation failed, `4` timed out waiting.

Run `evdctl` as the same Windows user as the app; running it elevated is fine.

### Sunshine

To get a virtual display only while streaming, add a command preparation (globally under _General_, or per application) in the Sunshine web UI:

|      | Command                                                                                     |
| ---- | ------------------------------------------------------------------------------------------- |
| Do   | `"C:\Users\<you>\AppData\Local\EasyVirtualDisplay\evdctl.cmd" ensure --key sunshine --wait` |
| Undo | `"C:\Users\<you>\AppData\Local\EasyVirtualDisplay\evdctl.cmd" release --key sunshine`       |

`evdctl` only adds and removes the display. To stream it, or to make it the primary display, use Sunshine's own display settings or another tool.

## How it works

Easy Virtual Display is split into three cooperating layers:

| Layer           | Tech                             | Responsibility                                                                                                                                                                |
| --------------- | -------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Shell**       | Tauri 2 (Rust) + system WebView2 | Window, system tray, OS integrations (autostart, keep-awake, fallback display), driver lifecycle, and privilege elevation.                                                    |
| **Renderer**    | React 19 + TypeScript (Vite)     | The desktop UI — TanStack Query, react-hook-form + Zod, Tailwind CSS, Radix primitives, and i18next.                                                                          |
| **Native host** | .NET (C#)                        | Talks to the virtual display driver over `DeviceIoControl` / SetupAPI / CfgMgr32 and exposes it to the shell via a stdio JSON-RPC protocol, and to `evdctl` via a named pipe. |

Shared TypeScript contracts in `src/shared` keep the renderer and shell in lock-step. Privileged actions (install/uninstall the driver, write custom modes) are routed through a dedicated elevated host invocation so the main app never runs with more rights than it needs.

## Project layout

```
src/                 React renderer + shared TypeScript contracts
  renderer/          UI components, hooks, i18n
  shared/            contracts, IPC, locales (en, zh-CN)
src-tauri/           Tauri (Rust) shell — commands, tray, OS boundaries
native/              .NET host + virtual display control core
  EasyVirtualDisplay.Host/   stdio JSON-RPC host, admin CLI & evdctl pipe
  EasyVirtualDisplay.Vdd/    driver interop (DeviceIoControl / SetupAPI)
vendor/parsec-vdd/   bundled virtual display driver installer
```

## Getting started

### Prerequisites

- **Windows** (the driver and packaging are Windows-only)
- **Node.js** and **npm**
- **Rust** toolchain (stable) — for the Tauri shell
- **.NET 10 SDK** — for the native host (users need no .NET runtime, the host ships with its own)

### Install dependencies

```bash
npm install
```

### Run in development

```bash
npm run fetch:vdd   # once: downloads the driver installer into vendor/parsec-vdd/
npm run tauri:dev
```

### Checks

```bash
npm run typecheck
npm run test
```

### Build the Windows installer

```bash
npm run tauri:build
```

This fetches the driver installer (checked against a pinned SHA-256), publishes the .NET host, and produces an NSIS installer that bundles the renderer, the Rust shell, and the driver.

## Repository

- GitHub: https://github.com/KtzeAbyss/Easy-Virtual-Display
