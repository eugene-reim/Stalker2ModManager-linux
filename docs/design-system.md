# S2MM design system

Design language for the S2MM desktop app, maintained on the team's Doop
canvas. Doop canvas tokens are the design source of truth; the repository
tracks a snapshot in `design/tokens.json` and the usage rules below.
Decision record: `docs/decisions/decision-22-doop-design-system-source-of-truth.md`.

## Canvas and page structure

- Canvas id: `UQg9Sgi3eG`
- Link: https://doop.svc.lambda-lab.uk/c/UQg9Sgi3eG
- Style guide: `s2mm-design-system` on the canvas (depth, control states,
  accent roles, typography, spacing/elevation, component usage, contrast
  limits and Stage B token handoff)
- Frames use `var(--token)` only; no local palettes, hex values or re-declared
  tokens. Only the dark theme is defined; canvas tokens hold dark values
  directly. The earlier Figma prototype was abandoned in favor of Doop.

Pages on canvas `UQg9Sgi3eG`:

- `Foundations` (`o9eQXuCkZ9`, link
  https://doop.svc.lambda-lab.uk/c/UQg9Sgi3eG?page=o9eQXuCkZ9): color and
  depth, typography, spacing/radius/elevation, and a controls/depth demo frame
  with Russian UI strings, focus, error, open select menu and menu states.
- `Components` (`sjyCOKCbL0`, link
  https://doop.svc.lambda-lab.uk/c/UQg9Sgi3eG?page=sjyCOKCbL0): 27 component
  definitions and 5 showcase frames (buttons; text actions and cards; inputs
  and controls; structure and navigation; overlays and feedback) covering
  variants and states.
- `Screens` (`SJOER1BBqS`, link
  https://doop.svc.lambda-lab.uk/c/UQg9Sgi3eG?page=SJOER1BBqS): 1320-wide
  desktop frames for Settings (RU and EN), Tweaks (RU), Mods (RU), Mods -
  Selection mode (RU), Mods - Autosort modal (RU), plus full-page Settings
  (RU and EN) and Tweaks (RU) frames. All frames are drafts pending visual
  approval.

The default empty `Page 1` remains on the canvas and is not used.

## Token snapshot schema

`design/tokens.json` is a curated snapshot of the Doop token export with a
clear machine-readable schema:

- `schemaVersion`: snapshot schema version (`1`).
- `meta`: source (`Doop`), canvas id, URL, page ids, export date, export
  method, token count and schema note.
- `color.primitives`: verbatim Doop color tokens (29) with exact CSS variable
  names, types, values and descriptions.
- `color.semantic`: role map from semantic role names to those Doop variables.
- `size`: verbatim Doop spacing (11), control heights (2), radius (4) and
  border/focus width (2) tokens.
- `typography`: verbatim Doop font families (2), weights (3), font sizes (7),
  line heights (7), letter spacings (2), plus `roles` with composite text
  styles derived from those tokens.
- `effects`: composite elevation and focus recipes (`menuPopover`, `modal`,
  `focusRing`) composed from shadow/ring color tokens and spacing tokens.

The Doop token arrays under `color`, `size` and `typography` together contain
all 69 exported tokens with names and values unchanged. `typography.roles`
and `effects` are Stage A design specs because Doop has no composite
text-style or shadow token type. The snapshot includes two tokens added during
Stage A:

- `--color-border-control` (`#8A8C77`): interactive rest border when a control
  sits on `elevated` or `overlay`. `--color-border-strong` falls below 3:1
  there (2.96 on elevated, 2.41 on overlay); `border-control` meets >= 3:1 on
  every surface (3.78 elevated, 3.08 overlay).
- `--color-overlay-hover` (`rgba(236,232,219,0.07)`): hover row fill on
  overlay menus and popovers (text-primary at 7% alpha). Overlay is the top
  surface tier, so hover tints instead of stepping to a lighter surface. Use
  with `text-primary` (7.16:1); do not use `text-secondary` on hovered rows
  (4.28:1).

## Depth and surfaces

Five surface tiers get lighter as elevation rises, so adjacent levels separate
without relying on borders. There is no pure black or white.

| Token | Value | Role |
| --- | --- | --- |
| `--color-canvas` | `#0F100D` | App background, lowest level. Never place controls or menus directly on canvas. |
| `--color-surface` | `#191B15` | Inline panels and grouped content; first step above canvas. |
| `--color-control` | `#24261E` | Input, Textarea, Select trigger and secondary Button. Never darker than canvas. |
| `--color-elevated` | `#30322A` | Raised inline cards and nested panels. |
| `--color-overlay` | `#3D4034` | Menus, popovers, modals, dropdown lists and selected rows on overlay. |

Elevation rules:

- Menus and popovers: `overlay` surface, 1px border (`border-strong`, or
  `border-control` when the backdrop is elevated/overlay), popover shadow
  `0 var(--space-4) var(--space-12) var(--color-shadow-popover)` (4px offset,
  12px blur).
- Modals and dialogs: `overlay` surface, 1px border (`border-strong`, or
  `border-control` over elevated/overlay), two-layer shadow
  `0 var(--space-16) var(--space-40) var(--color-shadow), 0 var(--space-2) var(--space-8) var(--color-shadow-soft)`
  (16px offset/40px blur and 2px offset/8px blur layers), with an actual
  `--color-scrim` layer behind the modal at 64% over the app canvas.
- Inline panels: `surface` with `border-subtle` dividers for separations, no
  heavy outlines.
- Menus, popovers and modals must read as elevated layers (surface + border +
  shadow), not stark bordered boxes.
- Selected rows on overlay: `--color-accent-soft` background with
  `--color-text-primary`. Never accent text on `accent-soft` over overlay
  (3.81:1).
- Hover rows on overlay menus/popovers: `--color-overlay-hover` background
  with `--color-text-primary` (7.16:1). Keep accent reserved for selected and
  focus states; never use `text-secondary` on a hovered row (4.28:1).

## Color roles and contrast rules

Semantic roles bind components; do not use raw hex values in code or frames.

Borders and state:

- `--color-border-subtle` `#5C5E4F`: non-interactive dividers and separators
  only; never an interactive control rest border.
- `--color-border-strong` `#787A66`: interactive rest border on `control` or
  `surface` (3.48:1 on control, 3.95:1 on surface).
- `--color-border-control` `#8A8C77`: interactive rest border on `elevated` or
  `overlay` (>= 3.08:1 everywhere).
- `--color-border-accent` `#E0A526`: focus border, paired with the focus ring.
- `--color-overlay-hover` `rgba(236,232,219,0.07)`: overlay menu/popover row
  hover fill.

Text:

- `--color-text-primary` `#ECE8DB`: primary text and headings.
- `--color-text-secondary` `#B9B5A6`: secondary text; >= 4.5:1 on every
  assigned surface.
- `--color-text-tertiary` `#939183`: metadata on canvas, surface or control
  only; avoid on elevated/overlay (4.10/3.34:1) and never for required
  instructions.
- `--color-text-disabled` `#66685D`: disabled labels and icons; excluded
  from contrast targets.

Accent and status:

- `--color-accent` `#E0A526`: amber accent for primary actions, active
  navigation, focus and selected states.
- `--color-accent-hover` `#F0B63A`: hover of accent primary actions/icons.
- `--color-accent-ink` `#1B1404`: text/icons on accent fills (8.34:1).
- `--color-accent-soft` `rgba(224,165,38,0.14)`: selected/tinted background;
  pair with `text-primary` (6.82:1 on overlay, 11.02:1 on surface), never
  accent text on overlay.
- `--color-ok` `#8BB662` / `--color-ok-soft` `rgba(139,182,98,0.14)`: success
  status and feedback.
- `--color-danger` `#EC927B` / `--color-danger-soft` `rgba(236,146,123,0.16)`:
  danger, destructive actions, validation errors.
- `--color-info` `#89BACE` / `--color-info-soft` `rgba(137,186,206,0.14)`:
  informational status and feedback.
- Effect colors: `--color-shadow` `rgba(0,0,0,0.55)`,
  `--color-shadow-popover` `rgba(0,0,0,0.45)`,
  `--color-shadow-soft` `rgba(0,0,0,0.35)`,
  `--color-scrim` `rgba(0,0,0,0.64)`,
  `--color-focus-ring` `rgba(224,165,38,0.9)`.

Accent is reserved for primary actions, active navigation, focus, selected
states and key highlights. Do not use accent-colored body text or section
headings, and do not spread accent across every component. `ok`, `danger` and
`info` are status/feedback tones only. Interactive rest boundaries and focus
must be >= 3:1 against their adjacent surface; secondary text must be >= 4.5:1
on its assigned surfaces; disabled and decorative states are excluded.

Measured dark-theme contrast targets:

| Pair | On canvas | On surface | On control | On elevated | On overlay |
| --- | --- | --- | --- | --- | --- |
| `text-primary` | 15.57 | 14.17 | 12.50 | 10.61 | 8.65 |
| `text-secondary` | 9.29 | 8.46 | 7.46 | 6.33 | 5.16 |
| `text-tertiary` | 6.02 | 5.47 | 4.83 | 4.10 | 3.34 |
| `border-strong` | 4.34 | 3.95 | 3.48 | 2.96 | 2.41 |
| `border-control` | 5.54 | 5.04 | 4.45 | 3.78 | 3.08 |
| `border-subtle` | 2.88 | 2.62 | 2.31 | 1.96 | 1.60 |
| `accent` border/focus | 8.71 | 7.92 | 6.99 | 5.93 | 4.83 |

Additional measured pairs: `text-primary` on `overlay-hover` over overlay
7.16 (`text-secondary` 4.28, avoid); `accent-ink` on accent 8.34;
`text-primary` on `accent-soft` over overlay 6.82; accent text on
`accent-soft` over overlay 3.81 (forbidden); `text-primary` on
`accent-soft` over surface 11.02; accent on `accent-soft` over surface 6.16;
`ok` on `ok-soft` over surface 5.77; `danger` on `danger-soft` over surface
5.59; `info` on `info-soft` over surface 6.34; primary text on `danger-soft`
over surface 10.68.

## Typography and fonts

- UI font: `Inter` (`--font-ui`: `'Inter', sans-serif`), weights 400/500/600.
- Mono font: `JetBrains Mono` (`--font-mono`: `'JetBrains Mono', monospace`),
  weights 400/500 (available weight token 600 is for UI titles).
- Both families cover Latin and Cyrillic so Russian and English render with
  matching rhythm and weights. Do not use Segoe UI Variable, Barlow Condensed
  or IBM Plex Mono in new specs. Do not use condensed or uppercase display
  headings; hierarchy comes from Inter size and weight.
- Doop hosts both families through generated frame links; Stage B bundles
  them locally for the offline desktop app (no runtime web loading).

| Role | Font | Weight | Size/line | Tracking | Use |
| --- | --- | --- | --- | --- | --- |
| `UI/Caption` | Inter | 400 | 12/16 | 0 | Captions and helper text |
| `UI/Body` | Inter | 400 | 14/20 | 0 | Body copy and descriptions |
| `UI/Label Strong` | Inter | 500 | 14/20 | 0 | Field labels, emphasis, subsection titles |
| `UI/Control Sm` | Inter | 500 | 12/16 | 0 | sm controls (28px), dense rows, toolbars, filters |
| `UI/Control Md` | Inter | 500 | 14/20 | 0 | md controls (36px), forms, dialogs, primary actions |
| `UI/Section Title` | Inter | 600 | 16/22 | 0 | Section headings |
| `UI/Modal Title` | Inter | 600 | 20/26 | 0 | Modal titles |
| `UI/Page Title` | Inter | 600 | 28/32 | -0.5px | Page headers |
| `Mono/Code Path` | JetBrains Mono | 400 | 12/18 | 0 | Paths, CVar keys, code values |
| `Mono/Keycap Metadata` | JetBrains Mono | 500 | 11/14 | +0.2px | Keycaps, counts, technical metadata |

Typography tokens include `--text-caption-size/line`, `--text-body-size/line`,
`--text-section-title-size/line`, `--text-modal-title-size/line`,
`--text-page-title-size/line/tracking`, `--text-mono-code-size/line` and
`--text-mono-keycap-size/line/tracking`.

## Spacing, radius and elevation

- Spacing (4px base): `--space-2` 2, `--space-4` 4, `--space-6` 6,
  `--space-8` 8, `--space-12` 12, `--space-16` 16, `--space-20` 20,
  `--space-24` 24, `--space-32` 32, `--space-40` 40, `--space-48` 48.
- Panel padding 16; modal padding 20-24; control gaps 8; dense row gaps 4-8.
- Control heights: `--height-control-sm` 28px, `--height-control-md` 36px.
- Radius: `--radius-sm` 4px (badges/chips), `--radius-md` 6px (controls/menu
  rows), `--radius-lg` 8px (panels/cards), `--radius-xl` 12px (modals/
  popovers).
- `--border-width` 1px; `--focus-ring-width` 2px.

Elevation recipes:

- `Elevation/Menu Popover`: `0 var(--space-4) var(--space-12) var(--color-shadow-popover)`
  (4px offset, 12px blur) on `overlay` with 1px border.
- `Elevation/Modal`: `0 var(--space-16) var(--space-40) var(--color-shadow), 0 var(--space-2) var(--space-8) var(--color-shadow-soft)`
  (16px offset/40px blur and 2px offset/8px blur layers) on `overlay` with
  1px border and `--color-scrim` at 64% behind.
- `Focus/Ring`: 2px accent focus ring `0 0 0 var(--focus-ring-width) var(--color-focus-ring)`.

Numeric shadow offsets and blur use spacing tokens; shadow colors use the
shadow color tokens. Doop has no dedicated shadow token type, so recipes are
composed this way and recorded in `design/tokens.json` under `effects` with
the same token references (and documented resolved pixel equivalents).

## Component usage

The canvas `Components` page defines 27 components: Button, IconButton,
TextButton, Input, Textarea, SelectTrigger, Checkbox, Radio, Toggle, Badge,
PillFilter, CardButton, Tab, Tabs, MenuItem, Menu, Panel, PageHeader,
SectionTitle, SubsectionTitle, NavItem, Progress, Empty, Toast, Modal, Overlay
and DropOverlay. Screens compose them through Doop component instances only.

- Sizes: `sm` (28px, `UI/Control Sm`) for dense rows, toolbars, inline table
  actions and compact filters; `md` (36px, `UI/Control Md`) for forms,
  dialogs, Settings and primary page actions.
- Controls on control surface: Input, Textarea, SelectTrigger and secondary
  Button sit on `control`, never canvas. Select triggers share Input/Button
  surface and radius; their menus use `overlay` with matching row height and
  typography plus elevation.
- Surface context: bordered interactive components have an `on` prop
  (`surface` default, `elevated`, `overlay`). Set `on="elevated"` or
  `on="overlay"` when placed there so rest borders use `border-control`
  (>= 3:1) and ghost hover uses `overlay-hover`. Menus default to `surface`;
  pass `on="elevated"` or `on="overlay"` as appropriate.
- Buttons: primary is accent fill + `accent-ink` with `accent-hover` on
  hover; secondary is control fill + border; ghost is transparent with a
  calm hover step; danger is solid `danger` with canvas ink for destructive
  confirmation only. Use one primary action per region.
- Menus and modals: `overlay` surface + border + shadow; rows are 36px on md
  menus and 28px on compact sm menus. MenuItem kinds: `item`, `check`,
  `separator`, `heading`; selected rows use `accent-soft` + `text-primary`
  with the check mark only when selected; hovered rows use `overlay-hover` +
  `text-primary`. Menu/Modal secondary actions and close IconButtons use
  `on="overlay"`. Place Modal inside an Overlay instance on a positioned stage
  so the real scrim layer dims the backdrop.
- States: hover shifts fill one surface step (control to elevated) or
  strengthens border; active/pressed uses accent fill + accent-ink for
  primary actions and darkens overlay controls one step; disabled uses
  `text-disabled` plus reduced opacity with no elevation change and no
  hover/active/focus response; error uses danger border with danger-soft tint
  and helper text (never replaces the focus ring). Checked states are enum
  props (`checked="true"` / `checked="false"`); field font is `font="ui"` or
  `font="mono"`.
- Focus rings: Button, IconButton, Checkbox, Radio and Toggle use an offset
  ring (accent border plus `outline: var(--focus-ring-width) solid
  var(--color-focus-ring)` and `outline-offset: var(--space-2)`); fields
  (Input, Textarea, SelectTrigger), TextButton, PillFilter, CardButton,
  Tabs/Tab, NavItem and MenuItem use a flush ring (accent border plus
  `box-shadow: 0 0 0 var(--focus-ring-width) var(--color-focus-ring)`). Both
  are 2px and >= 3:1 on every surface. Decorative 2px widths use `--space-2`,
  not `--focus-ring-width`.
- Panel uses `surface` on canvas and `elevated` for nested raised cards;
  pills, cards, tabs, nav items, progress, empty states, toasts, overlays and
  drop overlays follow the variants and slots documented in the canvas style
  guide `s2mm-design-system`.
- Deferred component API gaps are tracked in GitHub issue #129: MenuItem
  icon/danger props, Button icon/split support (including SplitButton with
  joined radii/divider), Modal width prop/variant, and generic Button/Input
  icon APIs. Screens use truthful token-only frame CSS
  workarounds where needed until Stage B or the API follow-up resolves them.

## Token sync workflow

Doop canvas tokens are canonical. Change flow:

1. Edit tokens on Doop canvas `UQg9Sgi3eG` (`create_tokens` or the canvas
   token editor); keep names as CSS custom properties and keep frames on
   `var(--token)` only.
2. Export the canvas tokens with Doop `get_tokens` (format `json`, or HTTP
   `/api/canvases/UQg9Sgi3eG/tokens?format=json`) and refresh
   `design/tokens.json`: update the verbatim token arrays, the semantic role
   map, and any affected typography roles or effect recipes. Do not hand-edit
   a token value that differs from Doop.
3. Stage B adds `src/styles.css` `@theme` tokens equal to this snapshot and a
   check in `npm test` that fails on drift between `src/styles.css` tokens
   and this snapshot. Tailwind utilities and components consume semantic
   tokens only.
4. Update code and docs only after the canvas and snapshot change; run
   checks and refresh screenshots after canvas edits. No hand-editing code
   tokens without updating Doop.

Stage A is design-only: no product code, fonts in the app or i18n
dictionaries change. The approved specifications here and in
`design/tokens.json` feed the separate Stage B follow-up issue after visual
approval: bundle Inter and JetBrains Mono offline, replace `src/styles.css`
tokens (including `--color-overlay-hover`), restyle the shared primitives
from issue #124, update the source guard test, migrate screens, and verify
with full `/check` and `/rebuild`. Deferred component API gaps stay tracked
in #129.
