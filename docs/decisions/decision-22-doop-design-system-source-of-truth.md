---
id: decision-22
title: Doop design system tokens are the design source of truth
date: '2026-12-28'
status: accepted
---

## Context

Issue #127 establishes the S2MM design system. The maintainer accepted the
existing olive/amber palette identity but rejected how it was used: surfaces
merge, Settings dropdowns look too contrasty, inputs read as dark holes, and
mixed Windows-only and condensed Latin-only fonts make Cyrillic and Latin
render inconsistently. The design was first prototyped in Figma; that
prototype was stopped and abandoned at the maintainer's request, and the work
moved to the team's Doop canvas `UQg9Sgi3eG`
(https://doop.svc.lambda-lab.uk/c/UQg9Sgi3eG), a shared multiplayer canvas
that renders complete live HTML frames and exposes tokens, style guidelines
and components through MCP. At Stage A handoff the canvas holds 70 tokens, the
`s2mm-design-system` style guide, 27 components, and Foundations, Components
and Screens pages with representative Settings, Tweaks and Mods mockups. The
shared primitive layer from issue #124 stays; visual values evolve in Stage B.

## Decision

- Doop canvas `UQg9Sgi3eG` tokens and the `s2mm-design-system` style guide are
  the design source of truth for the S2MM dark theme: color roles, Inter and
  JetBrains Mono typography, spacing/height/radius tokens, menu/modal/focus
  elevation recipes, and component variants, states and usage rules. Frames
  reference tokens only.
- The repository tracks `design/tokens.json` as a snapshot of the Doop
  `get_tokens` JSON export: all 70 Doop tokens verbatim (30 color, 4 radius,
  15 spacing/sizing, 2 font families, 3 font weights, 7 font sizes, 7 line
  heights, 2 letter spacings) plus a semantic role map, composite typography
  roles and effects composed from those tokens because Doop has no composite
  text-style or shadow token type. The schema is documented in
  `docs/design-system.md`.
- `--color-border-control` (`#8A8C77`), `--color-border-overlay`
  (`rgba(236,232,219,0.16)`) and `--color-overlay-hover`
  (`rgba(236,232,219,0.07)`) are part of the Doop export and snapshot.
  `border-control` is the interactive rest border on elevated/overlay surfaces
  (4.11:1 / 3.67:1, >= 3:1 everywhere); `border-overlay` is the decorative
  floating-surface hairline for menus, popovers, modals and toasts
  (text-primary at 16%, not an interactive boundary); `overlay-hover` is the
  7% text-primary hover tint for overlay menu/popover rows because overlay is
  the top surface tier. `border-subtle` stays divider-only; selected rows on
  overlay pair `accent-soft` with `text-primary`, never accent text.
- Task 6 refinements keep elevated `#2A2C24` and overlay `#32342B` for the
  compressed upper surface scale, use `border-overlay` with radius 8 and the
  two-layer popover shadow for menus/Toasts and `border-overlay` with radius 12
  for modals, and make focus rings keyboard-only via `:focus-visible` (mouse
  clicks show hover/active only; text inputs may keep a caret and subtle active
  border without a ring). The universal dropdown behavior spec lives in
  `docs/design-system.md` and is the implementation reference for issue #134;
  deferred component API gaps stay in #129.
- Change flow: edit tokens on the Doop canvas, export via `get_tokens` JSON,
  update `design/tokens.json`, then update code and docs and refresh
  screenshots. Hand-editing code tokens without updating Doop is not allowed.
  Stage B adds `src/styles.css` `@theme` tokens equal to this snapshot and a
  check in `npm test` that fails on drift between code tokens and the
  snapshot.
- Stage A changes no product code, app fonts or i18n dictionaries. Stage B is
  a separate follow-up after maintainer visual approval: bundle Inter and
  JetBrains Mono offline, replace `src/styles.css` tokens, restyle the #124
  primitives, update the source guard test, migrate screens, and verify with
  full `/check` and `/rebuild`. Deferred component API gaps are tracked in
  issue #129.

## Alternatives

- Figma prototype as source of truth: rejected. The prototype was stopped and
  abandoned at the maintainer's request; Doop keeps frames, tokens, components
  and guidelines in one shared live canvas.
- Repository-only token definitions as source of truth: rejected. It would
  lose shared live preview and maintainer visual review, and invite drift
  between design and code.
- Keeping per-component hardcoded visual values: rejected. It produced merged
  surfaces, contrast failures and mixed Cyrillic/Latin typography.

## Consequences

- Visual changes start on canvas `UQg9Sgi3eG` and must refresh
  `design/tokens.json`; the canvas lives in the team workspace and editing it
  requires Doop access, while the repository keeps an offline-reviewable
  snapshot and rules.
- `typography.roles` and `effects` in the snapshot are curated design specs
  that must be kept in sync with exported token changes; Stage B drift check
  and docs/design-system.md keep code and rules aligned.
- Stage A ships no runtime change: current app styles and the typography note
  in `docs/BEHAVIOR.md` remain stale until Stage B bundles the new fonts and
  restyles the shared primitives.
- Mockup frames stay Draft until the maintainer approves them; Stage B work
  waits for that approval. Stage B must add `--color-overlay-hover` and
  `--color-border-overlay` to `src/styles.css`, apply elevated `#2A2C24` and
  overlay `#32342B`, and use `border-overlay` for floating menus, popovers,
  modals and Toasts while keeping `border-strong`/`border-control` (>= 3:1)
  for controls and triggers.
