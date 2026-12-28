# Release Notes

## 0.25.2 — 2026-12-04

### Football Manager 27 (`27.1.1.2511875`) Support & Live Audit
- **Updated native target pinning**: Pinned `FM 27.1.1.2511875` (`GameAssembly.dylib` and `game_plugin.bundle` offsets/tokens/SHA-256) on Apple Silicon macOS with SIP enabled.
- **Passive private field inspection**: Added byte-verified passive reading of `CurrentAbility`, `PotentialAbility`, 13 hidden attributes, and 61 preferred-move traits on `27.1.1.2511875`, strictly gated behind explicit workspace privacy preferences (`hiddenInformation`).
- **Exclusive keyboard input handling**: Hooked `FM.Input.GameInputManager::OnExclusiveInputBegin/End` so typing inside Assistant views (`c`, `t`, `Space`, etc.) no longer leaks shortcuts to Football Manager 27.
- **In-game workspace & `.fmf` tactics**: Verified live squad capture, finances (`Sponsorlar`, `Borçlar / Krediler`), staff (`Personel`), scouting/shortlists, team analysis, CSV/report exports, Codex AI chat, and native FM27 loading of AI-generated `.fmf` tactic files.
- **Fail-closed safety boundaries**: Direct scalar C++ edits, staff edits, and direct in-memory tactic writes remain safely disabled on `27.1.1.2511875`.
