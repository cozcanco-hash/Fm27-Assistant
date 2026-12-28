# AI tactic files

The active product route is now **AI → review → save FMF → load manually in
FM's tactics screen**. This replaces the direct normal-tactic Apply/Undo
priority at the user's request on 2026-11-08. It uses the existing in-game
Assistant page and the background Rust host. It creates no separate window.
Neither live application route has been enabled.

## Implemented source

- In the AI page, choose **Taktik dosyası iste**. The prompt uses the currently
  projected roster and real on-disk tactic templates, with ordinary privacy
  preferences preserved. Editor mode is not required.
- **Taktik dosyasını incele** accepts only a completed, admitted `tactics`
  answer from the current conversation. It shows the proposed instruction
  changes and the actually encoded positions/roles for both phases.
- **Tactics klasörüne kaydet (.fmf)** builds a native FMF container, not JSON
  with an FMF extension. It requires the reviewed payload digest, current
  roster and current policy. It writes a new unique file and preserves
  existing tactics. Saving does not change the game's active tactic.
- The user loads that file from FM's own tactics screen. Returning to the
  previous tactic is a manual game operation; this route does not promise
  programmatic Undo or back up the currently active game tactic.

For the joint test, first save the current tactic to its own file in FM, then
load the Assistant output. Restore the original by loading that earlier file.
This keeps the file workflow reversible without a live game writer.

Free formations and player roles are implemented in source. The AI supplies
exactly11 linked logical slots, each with independent in-possession and
out-of-possession position and role. It can use different and asymmetric
shapes without following any template formation. There are26 distinct
position cells,40 supported IP roles and39 supported OOP roles. Slot0 is the
single goalkeeper in both phases; every phase must have11 unique positions.
The file defines roles for logical slots, not the identities of actual selected
players. FM owns actual first-eleven selection.

Role compatibility is evaluated from each phase's own centre-back/defensive-
midfielder counts. In particular, side wide-centre-back roles require at
least3 centre backs, and a solo OOP defensive midfielder cannot use the
Pressing Defensive Midfielder role. Role duties are derived from the game's
actual role+phase normalization; the AI cannot provide old duty/control bits.
FR/FL are wide-forward cells, distinct from centre-forward FCR/FC/FCL.

The bundled FM-exported template (originally a fm-ai-assistent fixture) supplies a compatible file container and
base team instructions. Compatible `.fmf` files in Tactics extend the file
base library; their formations do not restrict generation. New lineups
intentionally start with empty custom player instruction vectors, no inherited
player/packed override trees, and the source constructor's auxiliary metadata
defaults. The review explicitly shows the reset. The source compatibility
catalogue excludes nine unreached legacy label-only IP roles and the
No-Nonsense Full-Back candidate whose native candidate and ordinary setter
masks disagree. It does not silently substitute another role.

Existing saved drafts without `lineup` retain the previous template-preserving
behavior. Newly requested AI tactics require a full generated lineup. Zero
team-instruction changes are allowed when a valid new lineup is supplied.

Twenty-eight team instruction families are supported: mentality, passing
directness, tempo, attacking transition, set-piece approach, attacking width,
creative freedom, time wasting, engagement line, defensive line, defensive
line behaviour, pressing frequency, defensive transition, tackling, cross
engagement, pressing trap, prevention of short goalkeeper distribution,
dribbling, patience, long shots, crossing style, supporting runs, attack
direction, pass reception, build-up strategy, goal kicks, goalkeeper
distribution speed and goalkeeper distribution target. Unknown/compound disk
encodings fail closed; support for a family is not a promise that every
combination or every game-export format is supported.

## File contract

The container codec ports the FMF parser from the fm-ai-assistent Java project. AFE header,
Zstandard index and AES-128-CTR/Zstandard `.tac` resource are bounded. The
parser checks the complete 15-byte signature for each supported tactic
format, including the header written by FM 27.1.1's tactics menu. A named
export preserves the upper flag bits and uses the saved custom-title state
in the lower two bits.
FM 27.1.1 retained the title and both phases after importing that file and
reopening the career. Older exports can be loaded and saved through FM's
tactics menu with the desired title before saving the career.

The native source closes the actual slot layout: four variable-length COW
strings;19B NumericState prefix; style COW string/code;11 IP/OOP pairs with
an explicit linkage byte after each pair; optional override trees;191B auxiliary
member. The old18B team-instruction patch window remains intentional and
excludes the numeric control byte. Role records are26+24*n24+12*n16 bytes;
the second count is parsed, never treated as padding. Fresh26B records use
the genuine constructor controls0/1 and empty vectors. Identity linkage0..10
is an explicit logical-player pairing policy, not the game's automatic
formation-matching heuristic. New tactics emit includeTrees0 followed by the
actual auxiliary constructor image: version1 +187 zero bytes. That member is
not misidentified as formation coordinates. No guessed geometry is emitted.

A review/save decodes its newly composed tactic and checks every requested
position, selected role/duty, linkage, numeric choice and reset against the
planned payload before wrapping it. Untouched archive resources/timestamps
are preserved. Legacy no-lineup drafts preserve the old opaque suffix. These
are checks of the exported format. The game test above covers the title,
formations and roles after reopening the career.

The frozen source contracts are
`work/fm27-file-role-serialization-20261108/SOURCE-CONTRACT.md` and
`work/fm27-static-role-compatibility-20261108/SOURCE-CONTRACT.md` in the shared
workspace. The latter's frozen catalogue SHA256 is
`b8b1ed31e7fe00a935a7d2c4d64ec6b8d18dc8a6e8bd72a8ecea3cf7eb34a9ef`.
The embedded finite catalogue is transformed from it and independently reviewed.
Neither source catalogue is live game/selectability or native Apply authority.

Bounds: 4 MiB archive and inflated tactic; 256 KiB inflated index; at most64
index entries/directories, depth4; exactly11 players per phase; at most32
templates and256 filesystem entries per scan, with a16 MiB scan-data threshold.
Duplicate instruction keys, unknown fields/options, stale template hashes,
unknown role bits and missing version information are rejected.

The default macOS directory is
`~/Library/Application Support/Sports Interactive/Football Manager 27/tactics`.
A custom game user-data location is supported by the backend-only
`FM_ASSISTANT_TACTICS_DIRECTORY` environment variable (absolute directory).
Neither AI nor the panel supplies a path. Absolute local paths are displayed
locally but are not included in AI prompts. Export filenames are unique
`FM27-Asistan-<tactic-title>-<timestamp>-<random>.fmf` names. The saved tactic
list shows both phase formations, roles and supported instructions. Generated
files are not fed back as templates automatically. On macOS/Unix, a complete private temporary file is
published without replacing any existing destination, using a pinned directory
descriptor. Symbolic-link template files and destination files are not followed.

## Verification boundary

Source formatting and strict workspace/all-target compilation are checked.
Regression tests cover the real fixture, instruction masks, both phase roles,
unknown suffix/resource preservation, corrupt input bounds, stale templates,
duplicate/unknown fields and exclusive file publication. Added fixtures cover
free IP/OOP plans, correct decoded positions/roles, wide-CB/solo-DM phase
conditions, derived duties, distinct forward cells, input reordering, variable
metadata strings, second instruction vectors and the exact fresh26B record.
The baseline implementation was compiled during deferred testing. The
later FM 27.1.1 verification used a separate test career.

On 2026-11-08, package 0.24.0 was Developer ID signed, Apple-notarized and
installed in `/Applications/FM27 Assistant.app`. Game testing began later.
