# FMRTE 27 feature port

The requested target is every gameplay and local-workspace feature represented
in the recovered FMRTE 27 analysis. The current observed boundary contains
**110 scope items in 18 categories**, 431 UI binding types and 6,005 binding
records. It is an inventory of the shipped surfaces, not a claim of recovered
original C# source or complete behavioral equivalence.

The [full feature inventory](../../fm27-live-analysis/fmrte-port-scope.md) links
each scope item to the existing metadata, resource or selected native-code
evidence. The machine-readable inventory preserves unclassified surfaces and
unknowns. The [domain schema](../../fm27-live-analysis/fmrte-domain-schema.json)
contains 200 domain entities, 1,558 named properties and 139 enumerations.
These names and signatures do not establish the current game's memory layout,
units, ownership or write behavior.

The [item-by-item status ledger](../../fm27-live-analysis/feature-status-ledger-20261107.md)
keeps all 110 items in scope and records working subsets separately from missing
surfaces, static evidence, live read verification and game-write verification.

## Current implementation

The2026-11-08 source packaged in installed0.24.0 adds180 bounded edit-field domains (160 player/club and20 Staff), the first
restricted normal14-group/47-choice instruction lane, and a public current-club staff
membership list and dedicated Staff card through the real in-game Assistant
page. Staff CA/PA, current/home/world raw reputation and fifteen exactly reversible coaching/scouting/mental fields have separate guarded Save/status/LIFO Undo source for the
narrow current-member pure-NPC/current-FULL/natural-empty-audit subset. Full
Staff personal details/attributes and other subtypes remain unavailable. These are source
subsets, not110-feature parity. After the user deferred tests, only compilation,
static analysis and source review were performed. No new game observation,
write, test, installation or launch validates these additions. See
[the current implementation ledger](IMPLEMENTATION.md) for exact scope and
deferred acceptance. The installed-release observations below are historical.

The fifteen scaled Staff fields now preserve positive stored bytes1..100,
including finer values such as87 that display17. Normal requested values stay
1..20; original-receipt-only Undo restores the exact original byte when a
normal inverse would lose precision. Explicit durable raw endpoints, truthful
store/model entry evidence, person-wide native/Core LIFO and original-bound
inverse-attempt credits are integrated. Legacy absent-codec rows remain strict
exact5x. No new runtime acceptance or additional inventory item is claimed.

The currently installed package is **0.24.0**, Developer ID signed and
Apple-notarized; it was installed without launching the app/game or testing
new features. The following runtime observations refer to historical
**0.10.1**, opened from `/Applications` with SIP enabled. All six scalar edit/undo cycles passed:
CA, PA, condition, club balance, transfer budget and weekly wage budget. All
six also passed normal local save/reload verification on a separate career copy
in 0.10.0; native writer sources are unchanged in 0.10.1. Installed **0.10.1**
also passed both fresh CA/PA companion rejections before journalling and an
actual desktop UI CA preview/apply/undo cycle. The earlier **0.9.1** Boolean
pilot also verified normal local save/reload persistence. See
[Game edits](GAME-EDITS.md). Its preceding **0.8.1** in-game
capture/profile and actual CSV retain the private values described below; see
[the installed verification](../../fm27-live-analysis/native-model/verification-081-installed.json).
Historical version labels below identify when each subset was first observed.

- The Rust player contract, validation, storage, filtering and profile display
  accept all 49 observed technical, mental, physical/foot and goalkeeper fields,
  plus 13 hidden/personality fields. Existing 29-field imports remain valid.
  An absent observation stays absent. The
  [field map](../../fm27-live-analysis/fmrte-attribute-port-map.json) records each
  original metadata identity and the independently chosen Rust key.
- The live first-team capture creates bounded ordinary read interests for the
  current roster, removes its own branches, then uses the authenticated peer
  admission and persistence path. On 7 November 2026, a real game run returned
  **30 players with all 49 normal attributes each**, without scrolling the
  squad list or opening player profiles first. Age, foot, injury and available
  condition/morale were also admitted. Missing CA/PA, minutes and hidden
  attributes remain unknown; zero/masked ratings are not invented as values.
- **Asistan** appears next to **Kulüp** in the actual game's primary menu. A
  real click opened the shared conversation panel and requested the capture.
  The assistant player profile then displayed Osimhen's observed pace 18,
  finishing 15 and offTheBall 18. The exact attribute and foot identity chains
  are retained in the [identity evidence](../../fm27-live-analysis/attribute-model/README.md).
- The installed 0.7.0 **Asistan → Kadro** view searches and pages the committed
  roster and opens its full profile directly in the game-owned panel. It uses
  the same Rust role analysis as the desktop. A committed roster revision
  change clears the old profile, including when another import reuses a UID
  and capture timestamp. Actual Osimhen search/profile operation was observed.
- The installed 0.7.0 bundle admitted **30 player contract readouts** and **five
  club finance readouts**. The observed wage and expiry were compared against
  the real player tile; transfer and wage budget text matched the game portal.
  The current club is read through Team.Club, and currency/period/date display
  text remains game-authored. This does not implement numerical contract/date
  filters, clauses, financial history or game edits. See the
  [domain evidence](../../fm27-live-analysis/domain-model/README.md).
- **CSV olarak kaydet** exports the committed snapshot to Downloads with 82
  columns in 0.7.0 (the previous 79 plus three contract display columns). Its
  actual app output was parsed and checked against the committed snapshot:
  30 distinct live player IDs, all 1,470 normal attribute values, 90 contract
  cells, and blank cells for unknown CA/PA/hidden values. This is an export,
  not another live admission.
- The signed **0.8.0-r2 candidate** admitted CA and PA for 29 players and all
  13 hidden/personality values for those same players (377 values). This uses
  the independently reconstructed native-game field layout, an opaque verified
  image capability and a typed private batch inside the owned capture lifecycle.
  Osimhen's actual in-game Assistant profile displayed CA 165, PA 170 and the
  13 imported values. Singo's ordinary condition was unknown, so the stricter
  private read left his ability/hidden fields unknown. The candidate also kept
  all 1,470 normal values, 30 contracts and five finance readouts. See
  [the captured roster](../../fm27-live-analysis/native-model/live-full-roster-080-r2.json).
  This is a live read feature, not a native edit/lifetime capability.
- Version0.8.1 removes the arbitrary one-hour idle-request timeout while keeping
  bounded frames and peer authentication. The actual installed CSV retained
  1,470 normal cells, 58 CA/PA cells, 377 hidden cells and 90 contract cells,
  with 15 unavailable private cells blank. A multi-hour idle run and rejection
  during a concurrent same-process reload remain unverified.

The actual-game capture, profile screenshot and CSV verification are under
`work/fm27-live-analysis/native-model/`. Those observations establish the
specific features above; none is a claim that all 110 scope items or all
gameplay editing have been completed.

## Acceptance for every ported feature

Each scope item needs a Rust data/operation contract, a version-anchored game
adapter, actual-game evidence and a usable interaction. Track read and write
verification separately. A setter name in FMRTE, a property identifier in FM,
or an editable input in our UI is insufficient evidence of a working editor.

Before a game edit is enabled, establish exact units, admissible values and
object lifetime, then recheck session, player/object identity and the current
value immediately before applying it. Read the value back and retain the
before/after receipt for undo/conflict handling. A bulk operation also needs
explicit partial-failure behavior. Relationships, contracts and newly
allocated records require their own consistency/lifetime rules.

The installed baseline adapters permit the seven fixed fields described in Game edits
behind current identity, eligibility, durable intent and independent native
readback checks. Undo affects the open game; saving the undo is a separate
normal game operation. Other gameplay setters remain disabled.
FMRTE's licensing/updater infrastructure is not a gameplay
feature of FM Assistant; the new application has its own implementation.

Current normal-tactic source supports14 finite instruction groups /47 choices:
Tempo, PassingDirectness, TeamWidth, CreativeFreedom, TimeWasting, PassReception
and BuildUpStrategy, plus PlayForSetPieces, Patience, Dribbling, CrossingStyle,
ShotsFromDistance, GoalKicks and GoalkeeperUpForAttackingSetPieces. Actual loaded
complete unique2/3/4/5-option phase/order/membership is still required;
unknown selectability remains draft-only for AI. This is the current stored
full/IP slot0, no-applicable-history subset, not formation/lineup/full tactics.
No new game acceptance or test execution is claimed. Current Native Inspect/
Apply/Undo is blocked before owned-channel admission until the common contextual
selected-option/conflict/projected-position reader contract is closed; these
identities currently support drafts only. Prior immutable source checkpoints
are not newly certified as write-ready by their build results.

Current financial detail source adds two read-only current-managed-Club tables
(sponsors and debts/loans), with nine exact game-formatted text columns and
25-row pages. Native read, typed Core, authenticated Host and real in-game UI
are connected; runtime/tests remain deferred. Loan/sponsor editing, financial
history, numeric/date parsing and full financial parity are not implemented.
These two scope items become partialSource, not complete.

Ten additional Staff attribute routes are source connected through the same
exact1–20/raw5x codec and selected-byte inverse; see the [implementation ledger](IMPLEMENTATION.md).
No additional subtype, Human fallback, raw1x codec or passive private disclosure
was enabled. All new20-field Staff runtime acceptance remains deferred.
