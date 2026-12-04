---
name: FM Assistant — game content workspace
description: A quiet extension of FM's management desk.
colors:
  canvas: "#111522"
  rail: "#171c2d"
  surface: "#1d2438"
  raised: "#28324a"
  accent: "#a438c2"
  selected: "#382442"
  text: "#f1f3fa"
  muted: "#b6bfd3"
  line: "#38425b"
  positive: "#87dfba"
typography:
  body:
    fontFamily: "Game-inherited native font"
    fontSize: "14px"
  heading:
    fontFamily: "Game-inherited native font"
    fontSize: "26px"
rounded:
  control: "6px"
  panel: "8px"
spacing:
  small: "8px"
  medium: "16px"
  large: "24px"
components:
  button-primary:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.text}"
    rounded: "{rounded.control}"
    padding: "8px 14px"
---
# FM Assistant — game content workspace

## Overview

A quiet extension of FM's management desk: dark navy surfaces, restrained purple
actions, readable data rows and a compact navigation rail. The native FM toolbar
remains the outer frame. This is an operational screen, not a promotional dashboard.

## Colors

| Token | sRGB | Use |
| --- | --- | --- |
| canvas | #111522 | Main page |
| rail | #171c2d | Navigation |
| surface | #1d2438 | Grouped content |
| raised | #28324a | Secondary actions |
| accent | #a438c2 | Primary actions |
| selected | #382442 | Selected destination |
| text | #f1f3fa | Body and labels |
| muted | #b6bfd3 | Supporting copy |
| line | #38425b | Dividers |
| positive | #87dfba | Verified status |

Game-inherited fonts; 14-unit body, 12-unit supporting copy, 18-unit section
headings, 26-unit page headings. Native text scaling and row density remain
supported. Base spacing is 4, 8, 12, 16, 24 units. Controls have at least 36 units
height, wrap long labels and never assume that every label fits 150 units.

## Typography

The game supplies the native font. Supporting text is 12 units, body 14, section
headings 18 and page headings 26. User text-scale preferences remain available.

## Layout

- Header: Assistant + managed club, one prominent Load Game, quiet Oyuna dön.
- Rail: Ana sayfa, Kadro, Taktik atölyesi, AI Asistan, Takım analizi, Kulüp ve
  maliye, Diğer araçlar. Preferences anchored below; selected destination is shown.
- Secondary tools live on a dedicated page, grouped by player work, club work and
  editor work. Every original rail destination remains reachable.
- Main content: local back action and screen heading; the rail never scrolls
  sideways. Toolbars wrap; content retains native vertical scrolling.
- Home: club workspace with a focused tactic/AI starting area and a concise squad
  preview. No grid of six duplicate navigation cards or internal timestamps.
- Chat: explicit request modes, conversation, composer and contextual review.
  Model and export settings stay available in a collapsed options area.
- Tactics: preparation, review and file export in a clear reading order, with
  the two phases displayed alongside each other when space permits.

## Components

The incumbent game screenshot was inspected on 2026-11-08. It shows clipped
150-unit controls, a 200-unit double-axis scrolling rail, duplicate navigation,
huge chat chrome and white default inputs. The replacement is implemented in
the native renderer. A standalone design preview is for visual review only;
it cannot prove game input, memory capture, tactic acceptance or runtime layout.

## Do's and Don'ts

Preserve native focus-border colors. Keep Help reachable before Load Game.
Do not label a cached snapshot as a fresh read, or a design preview as the game.
New modal windows, raw AI JSON and duplicate navigation grids do not belong here.
