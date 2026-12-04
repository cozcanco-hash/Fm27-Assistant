# FM27 Assistant — Rust desktop

A personal, local macOS tactical workspace. **Rust + Tauri 2 + React +
SQLite.** Starts with 24 fictional
players and calculates its analysis in Rust. No JVM or Spring server is needed
to render the desktop interface.

## Branding

The shared app icon is `src/assets/fm27-icon.png`. It is used in the interface,
the repository README and the generated macOS icon set. Regenerate platform icons
with `npm run icons`. The mark combines a tactics board, passing route and
conversation bubble in the app’s charcoal/lime palette.

## Implemented in the Rust app

- Turkish interface: overview, searchable/paginated squad, player profile,
  tactic board, AI chat and data/connection settings.
- 4–3–3 DM, 4–2–3–1 and 4–4–2 formations, with unique-player assignment across
  the entire eleven using the Hungarian algorithm.
- Explicit role attribute weights, missing-data coverage, condition adjustment
  for selection and exclusion of injured players.
- Strict custom JSON import, maximum 4 MiB / 5,000 players. SQLite transaction
  commits before new state becomes visible. Last three valid snapshots retained.
- Persistent roster and formation between launches. Demo/manual/FM27 provenance and
  the source timestamp remain visible.
- A version-checked native ARM64 FM27 Steam adapter with SIP enabled, authenticated
  game-process identity and passive first-team capture. Missing observations stay
  unknown. See [the live connection contract and limitations](LIVE-GAME.md).
- A native macOS in-game panel (Command–Option–A) for the shared conversation,
  model choice and roster refresh. It starts hidden and uses an authenticated
  local connection to the desktop host.
- Game edits and explicit undo for CA, PA, condition, club balance, transfer
  budget, weekly wage budget and retirement history, with a durable intent
  journal, fresh game checks and independent native readback. See
  [the enabled fields and actual-game acceptance state](GAME-EDITS.md).
- Optional CA/PA and hidden attributes, advanced combined filters, three-player
  role comparison, named local shortlists and development across game dates.
  Existing role weights are unchanged. See [the scouting contract](SCOUTING.md).
- Local Codex app-server integration: account check, official ChatGPT browser
  login, account model discovery, streamed replies, stop and timeout handling.
  The integration requires the official Codex CLI; credentials stay there.
- ARM64 `.app`/`.dmg` pipeline, native WebView readiness test, core tests,
  browser interaction tests and a repeatable synthetic performance measurement.

This is a focused new implementation, not feature parity with the Java source.
FM save parsing, complete staff/recruitment databases and the full MCP tool
set have **not** been ported. The current unreleased source includes a bounded
`.fmf` tactic reader/writer with free phase formations/roles and an in-game AI file workflow; see
[its exact scope and deferred game validation](TACTIC-FILES.md).
Custom JSON is our application schema, not an automatically supported FM export.

## Current in-game production source

The default macOS executable is a windowless Rust launcher/service. Its product
interface is the Assistant page inside FM27. Tauri/React and WebKit are absent
from default Cargo builds; the older separate desktop surface is available only
with the explicit `desktop-debug` feature and `--desktop` argument. The source
split does not change the game adapter or any SIP setting.

```bash
npm run production:build
```

This compiles the native component and headless executable; it does not apply Developer ID signing,
install, start FM, capture a roster or perform a test. Use the separately
reviewed bundle/signing workflow for distribution. Current feature progress and
live acceptance are recorded in [IMPLEMENTATION.md](IMPLEMENTATION.md). A source
build is not full FMRTE feature parity.

## Develop the optional desktop debug tools on macOS

Prerequisites: Xcode command-line tools, Rust via rustup and Node.js 24. The
checked-in toolchain file pins Rust 1.99.1. See [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```bash
cd desktop
npm ci
cargo test --locked -p fm27-core
npm run desktop:dev
```

Build:

```bash
npm run desktop:build
```

Output: `target/release/bundle/macos/FM27 Assistant.app` and the DMG in
`target/release/bundle/dmg/`. An installed application needs no Rust, Node.js,
Java or development tools. Codex CLI is needed only for ChatGPT features.

Local builds are ad-hoc signed. Developer ID signing and notarization are separate
distribution steps, including explicit signing of the bundled native adapter.

## Checks

```bash
cargo fmt --all --check
cargo clippy --locked -p fm27-core --all-targets -- -D warnings
cargo test --locked -p fm27-core
cargo run --locked --quiet -p fm27-core --example preview > /tmp/preview-state.json
cmp fixtures/preview-state.json /tmp/preview-state.json
npm run build
npx playwright install chromium --only-shell
npm test
```

On a Mac, also run `npm run icons`, then check both default and
`--features desktop-debug` desktop builds. The ordinary workspace checks are
`cargo clippy --locked --workspace --all-targets -- -D warnings` and
`cargo test --locked --workspace`. After an explicit desktop-debug
release build, `bash scripts/macos-smoke.sh` opens the debug application with
a minimal PATH. A successful report requires React to load and query the
Rust/SQLite backend; it does not sign into ChatGPT or use a real FM game.

`cargo run --locked --release -p fm27-core --example benchmark` measures 25
lineup calculations for a synthetic 5,000-player dataset and reports median
and p95. This excludes UI, network and AI latency. No Java-versus-Rust RAM or
speed multiplier is claimed without equivalent measured workloads.

During the user's current overnight deferral, do not execute tests, smoke
scripts, benchmarks, AI calls, application launches or game actions. Only
source/static/compile checks are authorized for this phase.

The browser development preview uses checked-in **Rust-generated results**;
there is no second role-scoring engine in TypeScript. File import and real AI
are disabled in the browser preview. Regenerate its fixtures after changing
Rust calculations:

```bash
cargo run --quiet -p fm27-core --example preview > fixtures/preview-state.json
```

## Data contract

See [the complete fictional sample](fixtures/demo-squad.json). Root fields:

| Field | Contract |
| --- | --- |
| `schemaVersion` | `1` |
| `club`, `season` | Nonempty text, at most 100 / 30 characters |
| `capturedAt` | ISO 8601 timestamp including time zone |
| `source` | Files accept `demo` or `manual`; only authenticated game capture can assign `live` |
| `players` | 1–5,000 entries with unique positive IDs |

Each player has `id`, `name`, `age` (14–60 or `null`), `positions`, `foot`, `condition`
(0–100), `morale` (1–20 or `null`), `form` (0–10 or `null`), `minutes`, `injured` and
`attributes`. Positions: `GK/DC/DL/DR/DM/MC/AML/AMR/AMC/ST`; foot:
`left/right/both`. Age, foot, condition, morale, minutes and injury status may be missing
or null; these are not assigned zero/false defaults. Attribute values are 1–20; omit unknown ones instead of
using zero. Unknown fields and attribute keys are rejected.

The player contract now covers 49 technical, mental, physical/foot and
goalkeeper fields, plus 13 hidden/personality fields. See
[the full FMRTE feature port scope](FEATURE-PORT.md) for the evidence boundary
and the features still awaiting a verified game adapter.

Role scores use the weighted average of known attributes, divided by 20 and
scaled to 100. Coverage is the known share of total role weight; less than
70% yields **no score**. Selection respects positions and injuries and adds
a condition penalty to the assignment cost. Displayed role skill remains
separate from that penalty. Overall XI fit appears only when all 11 slots
are covered. These are transparent product heuristics, not FM match-engine
formulas or guarantees of winning tactics.

Optional additions keep schema version 1 backward compatible: player fields
`currentAbility`, `potentialAbility` (1–200) and `hiddenAttributes` (known keys,
1–20). Root `careerId` identifies a career and `gameDate` is `YYYY-MM-DD` in
game time. Manual development requires both. Unknown values are never inferred.
Lists and 24 distinct game-date points persist by career; unidentified imports
are isolated instead of merging unrelated saves.

## Storage and ChatGPT

The default app data directory on macOS is
`~/Library/Application Support/studio.kutra.fm27assistant/`. SQLite holds
rosters and formation. `FM27_DATA_DIR` can override it for tests. Java's existing
H2 data is left in place and is not silently migrated.

AI connects only after a user action. No model request is sent just by opening
the application. Sending a message passes the selected XI, up to 20 alternatives
and bounded recent conversation to the local Codex process, which uses the
signed-in ChatGPT account. Demo provenance and missing data are included. The
application does not accept API keys or start model requests in API-key mode.
Subscription limits still apply. See [the official app-server documentation](https://learn.chatgpt.com/docs/app-server).

Codex discovery checks PATH, common user installations, NVM and Homebrew.
`FM27_CODEX_PATH` can specify an absolute executable path. The frontend has
no general filesystem, shell or HTTP plugins. Rust exposes specific commands;
the chat thread selects a named read-only permission profile, restricts command
reads to its workspace/minimal runtime and CLI binaries, disables command network
access, and automatically declines
command/file-change permission requests. Authentication tokens are neither
read by our code nor returned to the frontend. The host verifies the effective
profile, network setting and sole workspace root before starting a model turn;
an incompatible CLI fails closed. Codex CLI **0.162.0** was verified with an
actual ChatGPT reply. The deprecated `readOnly.access` override is not sent.
See [the official permission-profile documentation](https://learn.chatgpt.com/docs/permissions).

Conversations and model choice are persisted per career in SQLite, up to 40
messages / 256 KiB of text. Rust supplies bounded completed history to each
ephemeral Codex turn. The bundled native macOS panel shares the same conversation
and pending reply through an authenticated local connection. The older
[experimental C# panel](../game-plugin/README.md) is a separate reference. Closing the Mac
window keeps the assistant in the background while the connection is enabled;
Quit fully stops it. Game rendering and live data extraction are separate
acceptance milestones; the panel uses the last admitted desktop roster. Actual
FM27 roster admission has been verified with 30 Galatasaray players on the
supported build. Protocol tests use a deterministic fake CLI and
never spend model credits.

## Next game-independent milestones

1. Manual tactic instructions and richer, documented role definitions.
2. Squad editing and version comparison, with an explicit restore UI.
3. Controlled `.fmf` decoder migration using the Java fixtures.
4. Additional verified FM fields and game versions, preserving unknown values.
5. Read-only property prefetch independent of virtualized squad rows.
