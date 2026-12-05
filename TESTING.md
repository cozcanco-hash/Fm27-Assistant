# Test FM27 Assistant on an Apple Silicon Mac

The Assistant opens inside Football Manager 27 on Apple Silicon macOS. The tested
game build is Steam FM27 `27.1.1.2511875`. Use a test career to run through the checks.

## Open the Assistant

1. Open [GitHub Releases](https://github.com/cozcanco-hash/Fm27-Assistant/releases).
   If the release has an Apple Silicon app archive, extract it and copy
   **FM27 Assistant.app** to Applications. A source-only release can be built
   with the commands in [Building from Source](README.md#building-from-source).
2. Start Steam, close Football Manager if it is open, then open **FM27 Assistant**.
   The launcher starts Football Manager with the Assistant page.
3. Load a career, select **Asistan** in the game's top navigation, then select
   **Load Game** in the Assistant to read the open squad.

## Checks

- In **Kadro**, open a player profile, compare roles, and add a player to a shortlist.
- In **Taktik atölyesi → Kaydedilmiş taktikler**, open a tactic saved through FM's
  Tactics menu. Review the title, both phases, the player roles, and supported
  team instructions.
- Load a newly generated `.fmf` using **Taktikler → Yükle** in the game. Save
  the test career and reopen it. Compare the custom tactic title and both phases.
  Keep a separate FM tactic file to restore your previous setup.
- Create a daily report. Advance the game a day and select **Load Game** in the
  Assistant. Reading the same game day twice should give one report for that
  date. The schedule belongs to the current verified game session.
- To test **AI Asistan**, sign in to the official Codex CLI beforehand. Check a
  streamed reply, stop a reply, and return to the game using **Oyuna dön**.
- Quit Football Manager and check that the Assistant closes with it.

Report the app version, FM build, macOS version, and the steps to reproduce a
problem in [GitHub Issues](https://github.com/cozcanco-hash/Fm27-Assistant/issues).
