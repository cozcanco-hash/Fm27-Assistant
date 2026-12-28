<p align="center">
  <img src="desktop/src/assets/fm27-icon.png" width="112" height="112" alt="FM27 Assistant icon">
</p>

<h1 align="center">FM27 Assistant</h1>
<p align="center"><strong>Your club. Your decisions. Inside your game.</strong></p>
<p align="center">A native in-game Football Manager 27 assistant for Apple Silicon macOS.<br>Live squad capture, passive CA/PA and hidden-trait reading, club finances, AI chat and verifiable <code>.fmf</code> tactics inside FM27's own UI.</p>
<p align="center"><a href="https://github.com/cozcanco-hash/Fm27-Assistant/actions/workflows/rust-desktop.yml"><img src="https://github.com/cozcanco-hash/Fm27-Assistant/actions/workflows/rust-desktop.yml/badge.svg" alt="Rust checks and in-game build"></a> <a href="https://github.com/cozcanco-hash/Fm27-Assistant/releases"><img src="https://img.shields.io/badge/macOS-releases-65a30d" alt="Apple Silicon releases"></a></p>
<p align="center"><strong>Football Manager 27 (<code>27.1.1.2511875</code>) · Apple Silicon (ARM64) · SIP Enabled · Turkish UI</strong></p>
<p align="center"><a href="#inside-football-manager">In-Game Experience</a> · <a href="#live-verified-capabilities">Capabilities</a> · <a href="#in-game-screenshots">Screenshots</a> · <a href="#safety-boundaries">Safety Boundaries</a> · <a href="#architecture">Architecture</a> · <a href="#building-from-source">Build</a></p>

![FM27 Assistant home page inside Football Manager 27](screenshots/in-game-home.png)

## Inside Football Manager

FM27 Assistant embeds directly into Football Manager 27's top navigation bar (**Asistan**) using native Unity UI Toolkit components, backed by a windowless Rust launcher and local service (`fm27-service`). There is no separate user-facing Assistant window in the production flow.

- **Single-click live capture (`Load Game`)**: Resolves your active manager and managed club from the running FM27 process and captures your squad (`playerCount`, game date, live source provenance) over a per-session authenticated loopback channel.
- **Passive private field inspection**: Reads `CA`, `PA`, hidden mental/physical attributes (e.g., consistency, dirtiness, important matches, injury proneness, versatility, personality), and `61` preferred-move traits passively from pinned `GameAssembly.dylib` / `game_plugin.bundle` offsets (`27.1.1.2511875`).
- **Keyboard shortcut suppression (`Exclusive Input`)**: Automatically calls `FM.Input.GameInputManager::OnExclusiveInputBegin/End` when Assistant text inputs or pages are active so keys like `c`, `t`, and `Space` stay inside the Assistant instead of triggering background FM shortcuts.
- **Return cleanly (`Oyuna dön`)**: Releases exclusive input and restores the normal Football Manager screen while preserving your active workspace and selection.

## Live-Verified Capabilities

Verified in live **Football Manager 27 (`27.1.1.2511875`)** on Apple Silicon macOS with **SIP enabled**:

| Area | Verified functionality |
| --- | --- |
| **Live Squad & Profiles** | Captures the managed club squad (`Galatasaray`, 30 players), 49 visible attributes, paginated roster views, and player profiles. |
| **Explicit Privacy Policy** | Both `hiddenInformation` and `editorEnabled` default to **OFF** (`—` / `null` in UI, CSV exports, and AI prompts) until explicitly enabled per workspace in **Tercihler ve Editör**. |
| **Club Finances & Staff** | Reads live read-only **Sponsorlar** (`sponsorships`) and **Borçlar / Krediler** (`debtsAndLoans`) tables plus the full club **Personel** directory (`staffPage`, 63 staff members observed). |
| **Scouting, Filters & Shortlists** | Multi-criteria player search (`scoutPlayers`), quick search (`quickSearchPlayers`), favourites, saved filters, named local shortlists (create/rename/duplicate/JSON export & import), and multi-player role comparison. |
| **Team Analysis & Reports** | Shared Rust role-fit scoring across formations, configurable attribute weights & selection penalties, appearance scaling (`100% / 115% / 130%`, `Normal / Compact`, high contrast), 143-column CSV roster export, and on-demand reports. Periodic tasks run when a fresh squad is loaded during the same verified game session. |
| **AI Assistant (Codex)** | Connects to your local official **Codex CLI** + ChatGPT account, selects available models, streams Turkish tactical replies grounded in the current policy-filtered squad snapshot, and exports conversations to JSON. |
| **AI Tactics Workshop (`.fmf`)** | Generates two-phase `.fmf` tactics (in-possession and out-of-possession formations, player roles, and 28 team instructions), saves into FM27's `tactics/` folder, and loads cleanly via **TAKTİKLER → Yükle...** inside FM27 `27.1.1.2511875`. Saved tactics include compatible files exported from FM's own Tactics menu. Custom titles, both formations and player roles survive a career save and reload. |
| **Edit Previews & Managed Inspect** | Saved edit templates, player attribute cloning previews, built-in plans, CSV edit previews, and verified managed inspection of `KeepHistoryAfterRetirement`. |

Role scores are Assistant heuristics for comparison and selection guidance; they do not reproduce Football Manager's match-engine formula or guarantee match outcomes.

## In-Game Screenshots

| Team Analysis (`Takım analizi`) | Club Finances (`Sponsorlar`) |
| :---: | :---: |
| ![FM27 Assistant Team Analysis inside FM27](screenshots/in-game-analysis.png) | ![FM27 Assistant Club Sponsorships inside FM27](screenshots/in-game-finances.png) |

| AI `.fmf` Tactic Loaded Natively in FM27 `27.1.1` (`TAKTİKLER → Yükle...`) |
| :---: |
| ![Generated .fmf tactic loaded inside FM27 Tactics](screenshots/in-game-fmf-loaded.png) |

## Safety Boundaries

FM27 Assistant is designed to stay strictly fail-closed wherever native write safety or runtime proofs are incomplete:

- **System Integrity Protection (SIP)** stays enabled at all times; save files (`.fm`) on disk are never patched or overwritten by the Assistant.
- **Direct C++ scalar memory writes** (such as `conditionPercent`, attributes, CA/PA mutations, club budgets) remain intentionally fail-closed on `27.1.1.2511875`.
- **Direct in-memory tactic writes** (`tacticWriteReadiness` reports `writeEnabled: false`) and **staff edits** (`staffEditAction`) remain intentionally disabled; the verified path for applying tactical setups is `.fmf` export and loading through FM27's own **Yükle...** dialog.

## Architecture

| Layer | Role | Implementation |
| --- | --- | --- |
| **In-Game UI & Adapter** | Embedded Unity UI Toolkit **Asistan** workspace, native memory read probes, exclusive input control | `desktop/crates/fm27-native` (Rust `cdylib`) |
| **Core Domain & Protocol** | Squad analysis, scouting, `.fmf` tactic parser/writer, policy filtering, SQLite persistence, Codex client, local IPC bridge | `desktop/crates/fm27-core` (Rust) |
| **Background Launcher / Service** | Windowless host (`fm27-assistant`, `fm27-service`) managing FM launch/attachment and local state | `desktop/src-tauri` (Rust) |

Detailed internal documentation lives in [`desktop/README.md`](desktop/README.md), [`desktop/LIVE-GAME.md`](desktop/LIVE-GAME.md), [`desktop/TACTIC-FILES.md`](desktop/TACTIC-FILES.md), [`desktop/GAME-EDITS.md`](desktop/GAME-EDITS.md), [`desktop/SCOUTING.md`](desktop/SCOUTING.md), and [`desktop/IMPLEMENTATION.md`](desktop/IMPLEMENTATION.md).

## Building from Source

### Requirements

- **macOS (Apple Silicon / ARM64)**
- **Football Manager 27** (`Steam` build `27.1.1.2511875`)
- **Rust** `1.99.1` (pinned in `desktop/rust-toolchain.toml`, with `clippy` and `rustfmt`)
- **Node.js** `24` and Xcode Command Line Tools
- **Codex CLI** (optional, required only for ChatGPT / AI Assistant and AI `.fmf` tactic generation; uses your own ChatGPT login)

### Build Commands

```bash
cd desktop
npm ci
npm run icons
npm run production:build
bash scripts/bundle-in-game.sh target/release "target/FM27 Assistant.app"
```

`npm run production:build` compiles the native plugin (`fm27-native`) and headless launcher (`fm27-assistant` / `fm27-service`) in release mode. Distributable `.app` bundles require Developer ID signing and Apple notarization.

## Verification

Run the workspace checks from the `desktop` directory.

```bash
cd desktop
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

- **Automated workspace suite**: `cargo test --locked --workspace` (715 unit and integration tests passed for 0.25.3) and strict Clippy + `rustfmt` checks.
- **Live FM27 `27.1.1.2511875` audit**: End-to-end verification of `Asistan` navigation, live capture, passive CA/PA/traits, privacy masking, finances/staff tables, AI chat streaming, `.fmf` generation & native FM27 import, exclusive keyboard input locking, fail-closed write gates, and clean shutdown.
- **In-game macOS testing guide**: See [`TESTING.md`](TESTING.md).

## Project & Attribution

FM27 Assistant is a **KUTRA** project. Its icon combines a football tactics board, a passing route, and a conversation bubble in charcoal and lime.

The `.fmf` container codec and the bundled tactic template in `desktop/crates/fm27-core` were ported from [JelmerBouma1985/fm-ai-assistent](https://github.com/JelmerBouma1985/fm-ai-assistent) at commit `a06ac845acfd6c0eccbd61e3a633b3518584e457`. That project publishes no license, and no license grant is asserted over the ported parts. The Java application itself is no longer part of this repository.

*This is an independent open-source project and is not affiliated with Sports Interactive, SEGA, or FMRTE.*
