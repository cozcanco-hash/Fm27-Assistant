# FM27 on macOS with SIP enabled

This adapter supports the Steam macOS build **27.0.0.2493426**, running as
native ARM64. Both the app bundle version and the complete GameAssembly SHA-256
are checked. Another build requires a verified adapter update; Windows memory
offsets are never reused.

Current production source uses the native in-game Assistant page and a
windowless Rust helper. The separate Tauri desktop interface is now an opt-in
`desktop-debug` development feature. The newer in-game Load Game/resume/editor
work is tracked in [IMPLEMENTATION.md](IMPLEMENTATION.md); new source additions
remain untested in the running game during the user's deferral. Instructions
and release results below describe the older desktop/AppKit stages.

Open **Veri & bağlantı**, prepare the FM27 connection, then save and close the
game if it is already running. Use **FM27’yi Asistan ile aç**, load the career,
open **Kadro**, leave it open, and choose **FM27’den kadroyu al**. The current
adapter explicitly requests the first team's properties through the normal
binding API; the squad list does not need to be scrolled. Incomplete identity
or a changed game context rejects the capture and preserves the previous snapshot.
Refreshing takes another capture. Existing snapshots remain visible when the
game disconnects. A stored FM27 origin is distinct from an active connection.

The current edit path supports CA, PA, condition, current-club balance,
transfer budget, weekly wage budget and KeepHistoryAfterRetirement, with an
explicit undo journal. It requires a fresh capture from the current connection.
See [Game edits](GAME-EDITS.md) for exact units, enabled scope, acknowledgement
rules and actual-game acceptance state.
Historical read-only release statements below describe those earlier versions.

## Native content-page experiment

The opt-in `FM27_NATIVE_PAGE=1` candidate renders Asistan inside FM's existing
Unity MenuBody instead of starting the AppKit panel described below. An invisible
host can provide the production capture service. It is a local experiment, not
the installed 0.10.1 package or a complete SI navigation/history integration.

Every **Load Game** resolves the game's active manager and managed club team
(`GameCurrentManager` / `GameCurrentManagerClubTeam`). No club name or ID is
supplied by the page. The first roster page is pinned to the capture timestamp
and must match its club, origin, count and game date; subsequent pages also
require one roster revision. A different career/manager during the read rejects
it. This selects the managed club, not a club whose profile happens to be open.

The loaded club's name becomes the page heading. Loading clears the previous
club and rows. Closing invalidates both the roster and any pending result, so
reopening after a manager/career switch requires a fresh Load Game. Failures
remain inline with an empty roster. An unemployed manager has no current club
to load; national-team-only and real multi-manager switches are not verified.

The initial native page and two Galatasaray captures were verified in game on
7 November 2026 with SIP enabled and no Assistant window. **Oyuna dön** restored
the previous game screen. Direct Kadro/Taktikler navigation is still unverified.
The managed-club heading and stricter first-page guard were then verified in
the signed local candidate on the same date: Load Game changed the native
heading to Galatasaray and displayed 30 matching live players. The first page
was bound to the newly committed capture. SIP stayed enabled and the main save
did not change. Synthetic two-club tests passed; a real second-club/manager
switch was not exercised. Evidence is kept in
`work/fm27-managed-club-page-20261107` at the enclosing task workspace.

## Installed AppKit panel

The bundled macOS panel opens through **Asistan**, next to **Kulüp** in the
game's primary navigation, the macOS **FM Assistant** menu, or
**Command–Option–A**. It starts hidden, shares the desktop conversation/model,
and can request an authenticated roster refresh. Keep the desktop assistant
running; closing its window hides it while the connection is enabled. Quit
stops both local services. Opening the panel sends no model request. Its native
worker reads the private loopback discovery file; transport credentials never
enter the web view. The panel is an owned AppKit child window, not a Unity hook.

The primary-navigation action is an owned UIToolkit Button, created through
exact-signature managed APIs on the verified Unity main thread. It requires
the shipped desktop menu ancestry and both existing squad/tactics anchors.
An existing AOT `System.Action` marshal wrapper supplies the click callback;
no delegate layout or gameplay callback is patched. The watcher reinstalls
only its own button when that menu is rebuilt, and removes it on disconnect.
The staged 0.6.0 candidate was observed with one installed button, and an
actual click opened the assistant. A 34-path read probe also returned
Osimhen's age 27, pace 18 and finishing 15 before opening his profile; those
values subsequently matched the actual game UI. Its owned root was removed.
This establishes that read path, not full FMRTE editor parity.

The game already grants the dynamic-loader and library-validation exceptions
needed to load a signed startup library. The launcher uses those existing
permissions; it does not patch or re-sign the game or change SIP. Developer ID
signing/notarization alone does not grant external process-memory access.
See [Apple’s DYLD entitlement documentation](https://developer.apple.com/documentation/BundleResources/Entitlements/com.apple.security.cs.allow-dyld-environment-variables).

`fm27-native` reads the initialized IL2CPP runtime through its exported
reflection APIs. Production roster capture creates bounded, owned ordinary
`SI.Bindable` read interests on the verified game main thread, then merges
their primitives with current same-identity cached data. It pins each temporary
source with an owned non-temporary Name child before yielding. Work advances
in cooperative 4ms chunks, at most 24 operations per chunk, with a 15s read
deadline and bounded cleanup. All own roots must be removed and context anchors
rechecked before a successful roster can be returned. The full current plan
uses 141 fixed paths/player and seven team properties, bounded to 500 players/70,000
queries. It never sleeps or manually drives the game's Update on the main thread.

The opt-in one-player property diagnostic uses the same ordinary read API and
removes its own nodes on completion, timeout, cancellation or release. It does
not admit a roster or make an edit. No gameplay setter is invoked. GC handles
are pointer-sized in this exact build. The cache join is anchored to the current
manager and club team, and the entire main-team player list supplies membership.
Player IDs are actual `UniqueId` values, distinct from native table indices and
reference schema IDs.

The passive worker attaches to IL2CPP only for each bounded read/metadata request and
handle cleanup, then detaches before waiting on transport. An already attached
engine thread is borrowed and never detached. Keeping a worker attached while
idle can block IL2CPP's native-thread abort/join during normal game shutdown;
the scoped guard also unwinds on request failures.

Captures include observed names, supported positions, age, preferred foot,
injury status, 49 normal attributes and available condition/morale. Exact
attribute values require equal min/max in 1–20; zeros and masked ranges remain
unknown. The 13 hidden/personality fields and CA/PA are accepted only if actually
observed and valid. Missing minutes and all other missing fields stay unknown. The native
condition sentinel `-1` becomes unknown, never zero. Unsupported wing-back-only
positions are not invented as natural full-back positions. Role scores need
enough observed attributes; unknown readiness never means fit for selection.

The full native `GameDate` ordinal is decoded, but no native persistent career
GUID was established. `careerId` therefore remains null. These captures are
isolated in storage and cannot accidentally merge development/history across
careers. The year label comes from `CurrentGameYear`, without guessing a league
season range.

The host verifies the Unix socket peer PID, UID and executable, plus a fresh
session token, supported game image, monotonic sequence and capture time. Only
this path can assign `Source::Live`; ordinary JSON imports cannot claim it.
SQLite commits before the UI changes. A capture receipt retains build, image
hash, peer, session, sequence and observed dates in connection status.

The library is bundled at `Contents/Resources/native/libfm27_native.dylib` and
must be explicitly signed before signing/notarizing the containing app.
Never rebuild or re-sign a library already loaded in a running game; stage a
new app and restart the saved game for adapter updates.

## Actual-game verification

On 7 November 2026, the production peer/admission path imported the owner's
Galatasaray first team: **30 distinct actual UniqueIds**, game date
**2026-06-29**, persisted as live data in the normal SQLite workspace. The game
ran natively as ARM64 with SIP enabled. This proves roster transport/admission;
it does not establish unobserved attributes, match-engine parity, or a tested
career GUID.

The 0.6.0 production-prefetch candidate then imported all **30 actual players
with 49 normal values each (1,470 total)**, age and foot for every player,
and the observed injury states, without scrolling or opening a profile first.
Osimhen's pace 18, finishing 15 and offTheBall 18 matched the real player UI.
The actual desktop CSV export preserved those values in 79 columns and left
unavailable CA/PA/hidden values blank. The first panel attempt exposed an old
8s client deadline even though the capture had persisted; the client now waits
35s and the host bounds connection/input separately. Delayed-response regression
tests exercise both sides without manufacturing live data. Final candidate
receipt and installation evidence are retained alongside the capture reports.

Earlier, the installed, Developer ID signed/notarized **0.5.2** bundle was verified
against a fresh game process using its own packaged library: 30 actual players
were admitted, the in-game panel refreshed the persisted roster, and a real
ChatGPT reply sent from the game appeared in both game and desktop views. The
request-scoped attachment fix also passed normal Quit and restart/reconnection
on 0.5.1 (the native logic is unchanged in 0.5.2); process exit was observed
within a 7.6-second upper bound without sending a termination signal.

The final **0.6.0** bundle was Apple-accepted and stapled, passed Gatekeeper's
Notarized Developer ID assessment, and replaced 0.5.2 while retaining its bundle
and the existing database backup. A fresh game process was observed mapping
`/Applications/FM27 Assistant.app/Contents/Resources/native/libfm27_native.dylib`.
An actual click on the primary **Asistan** action opened the panel; **Kadroyu al**
then admitted a fresh live snapshot with 30 distinct players/all 1,470 normal
values and no error notice. SIP was independently checked as enabled. Evidence:
`work/fm27-live-analysis/native-model/live-full-roster-060-installed.json` and
`work/fm27-notarization-live-0.6.0/STATUS.json`. This release does not enable game
edits or claim the unavailable CA/PA/hidden fields.

The installed **0.7.0** bundle was also Apple-accepted, stapled and assessed as
Notarized Developer ID. A fresh game mapped its native library from
`/Applications/FM27 Assistant.app/Contents/Resources/native/libfm27_native.dylib`.
The primary **Asistan** button and **Kadroyu al** imported 30 distinct players,
all 1,470 normal attributes, 30 player contract readouts and five club finance
readouts. The **Kadro** tab displayed the committed roster and actual finance
text. These display strings preserve the game's currency, period and dates;
they do not establish raw numeric contract/budget units. The actual CSV export
now has 82 columns, including three contract display fields. Evidence:
`work/fm27-live-analysis/native-model/live-full-roster-installed-070.json`,
`work/fm27-live-analysis/native-model/verification-070-installed.json`, and
`work/fm27-notarization-live-0.7.0/STATUS.json`.

In the signed **0.8.0-r2 candidate**, the actual authenticated capture then
admitted CA/PA and all 13 hidden/personality fields for 29 players. Singo lacked
a positive ordinary condition anchor and retained unknown private fields.
The in-game Osimhen profile displayed CA165/PA170 and all13 imported values.
All30 players retained49 normal values, contracts and the existing five club
finance readouts. Evidence: `live-full-roster-080-r2.json` and
`in-game-private-profile-080-r2.png` under `work/fm27-live-analysis/native-model/`.

The native plugin's exact universal-file hash and loaded Mach-O identity gate
the passive table layout. The production join keeps owned source roots alive
while a detached worker takes two equal bounded native samples, then rechecks
source UID/index/condition, world anchors, capture nonce and deadlines on the
main thread. Only its non-deserializable typed result can fill missing known
fields; diagnostic JSON cannot. Conflicts/cancellation/late receipts discard
the provisional roster before cleanup and host admission. Hashing participates
in the overall31s coordinator deadline and has a separate cooperative5s limit.
Host40s, native panel45s, server50s and web-view55s response budgets include
cleanup/persistence/transport margins without automatically retrying a capture.

Five retained pool stamps are compared for load-save, new-game database/create
and quit request types. An observed advance rejects the capture; static event
names alone do not prove coverage of every GUI route.
Uninitialized pools are observed as absent, never initialized by the adapter.
The stamp is not a universal atomic native-world epoch: a request already sent
before the baseline and unproven native/network routes are not excluded by
that signal alone. Existing processing/root/source and two-pass native guards
remain mandatory. Static evidence is in `load-request-pool-stamp-20261107.md`.
The private no-argument record diagnostic remains separate from host admission.
Neither this read feature nor its guards enables a gameplay setter or establishes
native edit ownership, dirty notification, save persistence or full FMRTE parity.

The exact Apple-accepted, stapled **0.8.0-r2** candidate was subsequently copied
to `/Applications/FM27 Assistant.app`, verified by signed executable/library
hashes, strict signature validation and Gatekeeper. The installed0.7 bundle and
an exact SQLite backup were retained. The separate verified0.8 candidate was
allowed to remain open only after confirming that no process mapped the old
installed destination; its mapped code was never replaced or re-signed.
A cold launch with the library mapped specifically from the installed path and
the user-controlled same-process reload test remain unverified at this cut.
The game menu ignored automated input; a manual reload handoff is pending.
The before/after-wait diagnostic stamps were equal, so no reload rejection is
claimed from that wait. Full evidence: `verification-080-r2.json` and
`work/fm27-notarization-live-0.8.0/STATUS.json`.

## Reload follow-up and idle connection fix

After the owner reported reloading the same career, the same game PID26300
remained open. The assistant connection was found disconnected after several
hours of inactivity. Preparing a new authenticated session reconnected that
same process without restarting the game; a fresh ordinary capture persisted
30 players, all1,470 normal values,29 CA/PA pairs,377 hidden values,30 contract
readouts and five finance readouts. Osimhen remained CA165/PA170. Evidence:
`live-full-roster-after-user-reload-080-r2.json` and
`load-epoch-after-user-reload-reconnected-080-r2.json`.

The observed five pool stamps did not change across the reported reload. This
does not verify coverage of that input route or cancellation during a concurrent
reload; those remain unverified. Do not label that negative test passed.

Version0.8.1 removes the native connector's arbitrary one-hour idle-request
deadline. It blocks without a runtime attachment until the first frame byte;
the remaining header/body then share a10s deadline, preserve the existing
maximum frame size and authentication, and terminate on peer close. Tests cover
a prior read timeout, a delayed idle request, partial headers/bodies, closed
peers, oversized/empty frames and the ordinary bounded reply path. No real
multi-hour run of this new version is claimed from those short regression tests.

## Installed 0.8.1 verification

The Apple-accepted, stapled 0.8.1 bundle replaced the installed 0.8.0 bundle,
which was retained with a SQLite backup. Strict signature validation, signed
executable/library hashes and Gatekeeper's Notarized Developer ID assessment
passed. The installed application completed a cold launch in 388ms according
to its WebView readiness report. A fresh game process (PID35353) mapped the
library from `/Applications/FM27 Assistant.app/Contents/Resources/native/`.

An actual click on **Asistan** in the game's primary menu opened the panel;
**Kadroyu al** admitted a new live snapshot at 2026-11-07T13:40:28.550457+00:00.
It contained 30 distinct players, 1,470 normal values, 29 CA/PA pairs, 377 hidden
values, 30 contract readouts and five finance readouts. **Asistan → Kadro**
searched Osimhen and displayed CA165/PA170. SIP remained enabled. The installed
app's actual 82-column CSV matched all normal, ability, hidden and contract
cells; Singo's 15 unknown private cells stayed blank.

The 139 Rust workspace tests, strict formatting/clippy checks, 16 browser tests
and native release build passed. These are regression checks, separate from
the actual-game observations above. Evidence is retained in
`verification-081-installed.json`, `live-full-roster-installed-081.json`,
`in-game-private-profile-installed-081.png` and `live-csv-installed-081.json`
under `work/fm27-live-analysis/native-model/`. Signing/install receipts are in
`work/fm27-notarization-live-0.8.1/`.

The first staged-candidate launch showed a blank WebView and no readiness
receipt. Normal Quit succeeded; an unchanged candidate relaunch and the
installed cold launch passed. Its transient cause remains unresolved. The
reported same-process reload did not advance the observed pool stamps, so
concurrent-reload rejection remains unverified. No gameplay writes or complete
FMRTE feature parity are claimed.

## Installed 0.9.1 game edit pilot

The Apple-accepted, stapled 0.9.1 app cold-launched from `/Applications` in
584ms. The new game process (PID42766) mapped that installed app's native
library, and SIP remained enabled. A fresh authenticated capture admitted
30 players before editing was available.

The in-game **Asistan → Kadro** profile changed Osimhen's ordinary
KeepHistoryAfterRetirement Boolean from true to false and explicitly undid it
to true. The first cycle was independently corroborated by separate passive
record diagnostics; no other field changed in the compared history, condition
and private readouts across 30 observed players. Two apply/undo cycles produced
four durable journal entries, with both applies undone and both undo receipts
confirmed. The desktop inspector also read the restored true value, received
the current game permission, and displayed the same four journal entries.

After those two cycles, the original career save still matched its exact
pre-test SHA-256 backup. The owner subsequently saved the main career as
**Can Özcan - Galatasaray**, and the local file changed. That latest user save
was separately backed up without overwriting either earlier backup or the
career file. A byte-identical local **FM Assistant edit pilot 20261107.fm**
copy was created for the controlled save/reload test. After its normal load,
fresh capture and independent native inspection found the Boolean true. A third
apply changed it to false; the owner saved only the test copy. The changed
file was preserved, and undo after that save restored the live native value to
true without changing the saved file. The owner reloaded that file without
saving the undo. A new capture, the ordinary/native inspector and a separate
passive native record diagnostic all observed false. The edited Boolean thus
survived the tested normal local save/reload route. The owner then loaded the
main career without saving the test session. A fresh capture at
2026-11-07T15:55:58.268264+00:00 and native inspection verified the original true
value. The main career file still matches the separately backed-up latest user
save, and no further game writes were made. All three apply operations
are undone in the durable journal, each with its own confirmed undo receipt;
loading the saved test value is a separate game action. Neither undo across a
changed capture/connection scope nor every cloud/serializer route is claimed.
This is a one-field pilot; CA/PA, condition and all
other gameplay setters remain disabled. See [Game edits](GAME-EDITS.md) and
`work/fm27-game-edits-20261107/verification-091.json` for the precise boundary.

## Installed 0.10.1 scalar edits and undo

The installed Apple-accepted 0.10.1 bundle starts the verified Steam ARM64 game
with SIP enabled. Its actual UI readiness, installed native mapping and
read-only native-owner callback proof passed. All six scalar fields passed
live apply/undo in that installation: CA, PA, condition, current-club balance,
current transfer budget and weekly wage budget. CA164→165→164 was also exercised
through the real desktop prepare/preview/apply/undo controls. CA190 against
fresh PA171 and PA160 against CA164 were rejected before journalling, with the
existing journal byte-for-byte unchanged at the row level.

The six native writer sources are identical to the 0.10.0 sources that passed
the controlled normal local save/reload trial. In that trial the owner saved
all six edits in a separate career copy; explicit undos then restored the open
game without rewriting that file. Reloading it without saving those undos
returned all six saved edited values. This does not establish every serializer,
cloud route, concurrent game actor or cross-session undo behavior.

The owner returned to the main Galatasaray career without saving the test
session. Final snapshot27 and fresh typed inspection found the initial
CA165/PA170, condition100 and all three original GBP amounts, while the main
file still matched its exact owner-save backup. The final live snapshot retained
30 players, 1,470 normal values, 29 ability pairs, 377 hidden values and
30 contracts. All 42 journal entries are settled: 21 undone applies and
21 confirmed undos, including the earlier Boolean tests. Evidence and backups
are under `work/fm27-scalar-edits-20261107/`; see
[Game edits](GAME-EDITS.md) for units, input restrictions and undo scope.
