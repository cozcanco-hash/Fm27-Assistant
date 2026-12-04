# Game edits and undo

The installed, Apple-notarized 0.10.1 app adds six scalar fields to the earlier
history-Boolean edit and durable undo journal: CA, PA, condition, current-club
balance, transfer budget and weekly wage budget. All six actual live apply/undo
cycles passed on the pinned Steam ARM64 build with SIP enabled. Normal local
save/reload verification also passed for all six fields on a separate career
copy in 0.10.0, whose native writer sources are unchanged in 0.10.1. Installed
0.10.1 also passed all six live apply/undo cycles, including CA through the
actual desktop interface, and rejects invalid CA/PA companion bounds before
journalling.
Contracts and other gameplay setters remain
disabled. Read support alone never establishes a valid setter.

## Scalar editing

The source candidate adds CA, PA, condition, current-club balance, current
transfer budget and weekly wage budget to the same prepare/preview/apply/undo
workflow. Version 0.9.1 is the historical Boolean-only baseline. Installed
0.10.0 passed cold launch, actual native-owner callback delivery and all six
live apply/undo cycles. Fresh inspection after every undo observed the exact
original value. The separate career trial also passed: all six edited values
were saved normally, explicitly undone in the still-open game, and observed
again after reloading the edited file without saving those undos. Source/UI
tests and notarization alone do not establish that runtime result.

The new adapter registers only its own process-lifetime callback through the
game's existing native callback lifecycle. Registration preserves the existing
callbacks and validates the recursive list mutex; this mutex is not claimed as
a game-world lock. Each action runs after a normal tick on the verified native
owner thread, with current record, game state and exact-image checks. No game
executable, SIP setting, licence or permission flag is changed.

CA/PA use the native model operation, including its dependent recalculation.
Version 0.10.1 reads both current abilities afresh under the host's operation
permit and verifies the same player and native context. CA above current PA or
PA below current CA is rejected before creating an intent, including on undo.
Raise PA first when raising CA past its old ceiling; lower CA first when
lowering PA below it. The native adapter still rechecks both fields on its
owner thread. The separate reads are not an atomic transaction against game
actors.
Condition changes only its fixed two-byte field; balance changes only its
fixed four-byte field, preserving the bookkeeping counters. Transfer/wage
updates use their fixed native property setters. Native requests cannot select
an address or arbitrary property. Undo restores the exact original stored
field; it is not a rollback of RNG, audit history or the entire simulation.

Money inputs are whole GBP, and the wage budget is GBP per week. Ordinary
game cash inputs, independent native fields and the game's pounds formatter
must first agree for that exact club/field. Rounded or monthly display strings
are never parsed into native amounts. Linked-club balance redirection,
unsupported budget modes and the wage recalculation sentinel deny editing.
Transfer inputs are zero or at least 500 GBP because the normal game display
maps 1–499 GBP to zero. A success receipt also requires the actual ordinary
transfer calculation to match before and after the update.

Applying and undoing affect the open game. The game's own Save command keeps
either result in the career file. Unknown outcomes are journalled without an
automatic retry or automatic restore. Actual-game verification uses a separate
byte-identical career copy and retains the main career and SQLite backups.

## Interaction

Load the career in the Steam ARM64 game, open **Asistan**, and take a fresh
roster with **Kadroyu al**. In **Kadro**, open a player and choose
**Düzenlemeyi hazırla** under **Oyunda düzenle**. The desktop player drawer
exposes the same workflow and backend. Preparation is read-only. The checkbox
or numeric input and **Oyuna uygula** require the game's current eligibility predicate to be
true. The unchanged value cannot be submitted.

Only an independently observed native value can produce a successful receipt.
**Geri al** restores the exact original field through its verified adapter,
after fresh identity, permission and expected-value checks. The journal
retains both operations. A roster recapture or connection change invalidates
the old undo scope. A timeout after dispatch is an unknown result, not a failed
write: it locks the target and is never retried or automatically restored.

Both applying and undoing change the open game. Use the game's normal Save
operation to persist either result. Undo does not automatically rewrite an
already saved career file. Loading a previously saved edited value can therefore
replace an unsaved undo, just as it replaces other unsaved game changes.

## Implementation boundary

The exact supported Steam build is 27.0.0.2493426, macOS ARM64. The owned
startup connector uses the game's existing `Bindings.Set` update handler on
its main thread for the history Boolean, and its own registered native-owner
callback for the six scalars. It does not patch the game executable, use an
external task port, or change SIP. The Boolean adapter independently reads the
verified PERSON bit; the scalar adapters independently sample their typed raw
fields. A managed display cache alone is never an acknowledgement.

The host holds its operation and roster mutation gates, persists the intent
before dispatch, authenticates the game peer, and validates a closed typed
receipt. UI JSON cannot select a method/address or manufacture verification.
The private diagnostic controller still rejects game edits. The journal uses
SQLite with FULL synchronous durability; startup converts interrupted pending
entries to indeterminate and never replays them.

Own operations are serialized. The ordinary game API does not provide an atomic
compare-and-set against another game UI actor. The observed load request stamps
are not a universal world epoch. Concurrent reload exclusion and save/reload
persistence are not established by the unit tests. Changes affect the open
game; the game must save them normally to make them durable in a career file.

## Verification state

Installed 0.10.0 passed 204 Rust tests, 31 browser tests, strict formatting and
clippy, release builds, notarization, Gatekeeper and a 599ms cold launch. Its
game process mapped the installed library, and actual read-only proof verified
delivery on the native owner thread with SIP enabled. Source 0.10.1 passed
207 Rust tests, formatting, strict workspace clippy and release builds; Apple
accepted submission `a9bf01d8-5691-4816-8d0d-873806e0e211`. Behavioral UI and
native writer sources are unchanged from the fully tested 0.10.0 release.
The 0.10.1 app was installed and its actual UI readiness, installed native
mapping and read-only native-owner proof passed. The optional readiness report
directory was not created before that launch, so no 0.10.1 cold-launch latency
is claimed.

On the separate **FM Assistant scalar pilot 20261107** local career, fresh
30-player capture and inspection observed Osimhen (UID13158205) CA165/PA170,
condition100, Galatasaray (club1871) balance76068832GBP, transfer8590319GBP and
weekly wage budget2395158GBP/week. Six explicit apply/undo cycles restored all
of those values. A second sequence set CA164/PA171, condition99 and added
1000GBP to each financial amount. The owner saved only the pilot file normally.
All six explicit undos after saving returned the live values to their initial
values without rewriting the edited file. The owner reloaded the saved pilot
without saving those undos; fresh capture/inspection observed all six edited
values again. The main career SHA-256 remained unchanged. The journal retained
15 undone applies and 15 confirmed undos (including the earlier Boolean
operations), with no pending/unknown outcomes. Evidence is in
`work/fm27-scalar-edits-20261107/persistence-verification-010.json`.

In installed 0.10.1, CA190 against freshly read PA171 and PA160 against CA164
were both rejected before intent; all 30 existing journal rows were identical
before and after. The actual desktop UI prepared and previewed CA164→165,
applied it, and explicitly undid it to164 with confirmed messages and native
receipts. The other five scalar apply/undo cycles also passed. All selected
values returned to the saved pilot baseline, both save files remained
unchanged, and the durable journal then contained 21 undone applies and
21 confirmed undos with no pending/indeterminate entries. The owner then loaded
the main career without saving the test session. Fresh snapshot27 and inspection
at 2026-11-07T17:32 UTC restored every initial selected value, including
CA165/PA170 and condition100. The main file still matches its exact latest
owner-save backup; the edited pilot file was also unchanged by the 0.10.1
retest. The final roster retained 30 players, 1,470 normal values, 29 ability
pairs, 377 hidden values and 30 contracts. SIP remained enabled. See
`work/fm27-scalar-edits-20261107/verification-0101.json`.

### Historical 0.9.1 Boolean pilot

The frozen 0.9.1 code passed 163 Rust workspace tests, strict formatting/clippy,
22 browser tests and the native release build. Apple accepted submission
`8298a4da-89c8-4c67-bd59-44060631966a`; the stapled app was installed and
passed Gatekeeper and a cold launch. The new game process maps its library
from the installed app. SIP was checked as enabled.

An actual UI attempt from the restored cached roster was denied before
journalling or dispatch: a fresh capture from the current game connection is
required. In the installed 0.9.1 app, a fresh authenticated capture was followed
by an actual in-game panel edit of Osimhen (UID 13158205), true to false, and
explicit undo back to true. The durable journal recorded the apply as undone
and the undo as confirmed. A separate passive record diagnostic corroborated
the native bit after each operation. Across 30 observed player records, the
only difference in the compared history/condition/private readouts was that
player's history Boolean. This comparison does not cover all game state.

The owner then loaded a separate byte-identical test copy of the latest career
save. Fresh capture and native inspection found the history flag true. A third
apply changed it to false; the owner saved that test file normally. The file
changed while the main career file remained byte-identical to its latest user
save backup. Explicit undo after saving restored the live native flag to true
and produced a confirmed undo receipt without changing the saved test file.
The owner reloaded the test file without saving that undo. Fresh authenticated
capture, the native inspector and a separate passive record diagnostic all
observed false again. This verifies persistence of the edited Boolean through
that normal local save/reload route on the pinned build. The owner then loaded
the main career without saving the test session. A fresh 30-player capture at
2026-11-07T15:55:58.268264+00:00 and the native inspector confirmed the original
true value. The main file still matched the latest user save backup, and the
journal retained exactly three undone applies and three confirmed undos with
no additional writes. Full serializer coverage, cloud save routes and
undo across changed roster/connection scopes are not established by this test.

An AX-triggered action while
the game was inactive was discarded by the panel's visibility gate before
forwarding; its client timed out, with no undo intent or game write. Explicit
focus and a new user-intent action completed the actual undo. Do not infer
unobserved behaviors from synthetic IPC fixtures or successful notarization.

Pre-test career and SQLite backups, build gates and actual-game receipts are
kept in `work/fm27-game-edits-20261107/`. Static setter/reader/ABI evidence is
in `work/fm27-live-analysis/native-model/ordinary-write-20261107/`; the separate
save-coverage investigation records that the static serializer chain remains
open despite the successful runtime persistence test.

