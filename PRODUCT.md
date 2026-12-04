# FM Assistant

## Platform

Native macOS, inside Football Manager 27's existing Unity UI Toolkit content page.

## Users and purpose

The owner plays the Steam edition of FM27 on an Apple silicon Mac. The Assistant
must be usable without leaving the game, opening another window or using a popup.
A background helper is permitted. Turkish is the product language.

## Confirmed workflows

- One **Load Game** button reads the currently managed club and squad.
- Returning from an FM screen retains the Assistant screen and selection after
  the current career has been verified.
- Squad, player profiles, observation, analysis, club finances and AI conversation
  share the same verified snapshot and explicit editor/hidden-information policy.
- AI can propose a tactic file, including both phases' formations and roles.
  Review and export create an `.fmf` file; FM's own tactic screen loads it.
- Editing is optional. Existing validation, preview, apply and undo controls must
  remain intact. Redesign does not expand supported game fields or permissions.

## Constraints

SIP remains enabled. No separate product window. No invented player data, scores,
AI replies, capture progress or game acceptance. No game writes as part of visual
verification. Current game import acceptance is still a joint test, not a claim.

## Current redesign brief

The owner rejected the crowded UI and explicitly delegated a complete redesign
without further questions or game tasks until it is ready. Preserve FM's visual
context and remove navigation clutter, clipped button labels and duplicate tools.
