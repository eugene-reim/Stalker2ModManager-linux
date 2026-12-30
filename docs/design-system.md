# S2MM design system

Design language for the S2MM desktop app, maintained on the team's Doop
canvas. Doop canvas tokens are the design source of truth; the repository
tracks a snapshot in `design/tokens.json` and the usage rules below.
Decision record: `docs/decisions/decision-22-doop-design-system-source-of-truth.md`.

## Canvas and page structure

- Canvas id: `UQg9Sgi3eG`
- Link: https://doop.svc.lambda-lab.uk/c/UQg9Sgi3eG
- Style guide: `s2mm-design-system` on the canvas (depth, control states,
  accent roles, typography, spacing/elevation, component usage, dropdown
  behavior, contrast limits and Stage B token handoff)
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
  definitions with their frames and 5 showcase frames (buttons; text actions
  and cards; inputs and controls; structure and navigation; overlays and
  feedback) covering variants and states.
- `Screens` (`SJOER1BBqS`, link
  https://doop.svc.lambda-lab.uk/c/UQg9Sgi3eG?page=SJOER1BBqS): 30 desktop
  1320-wide frames including Settings (RU and EN), Tweaks (RU), Mods (RU),
  Mods - Selection mode (RU), Mods - Autosort modal (RU), profile and launch
  menu overlays, dialogs, and full-page Settings (RU and EN) and Tweaks (RU)
  frames. All frames are drafts pending visual approval.

The default empty `Page 1` remains on the canvas and is not used.

## Token snapshot schema

`design/tokens.json` is a curated snapshot of the Doop token export with a
clear machine-readable schema:

- `schemaVersion`: snapshot schema version (`1`).
- `meta`: source (`Doop`), canvas id, URL, page ids, export date, export
  method, token count and schema note.
- `color.primitives`: verbatim Doop color tokens (30) with exact CSS variable
  names, types, values and descriptions.
- `color.semantic`: role map from semantic role names to those Doop variables.
- `size`: verbatim Doop spacing (11), control heights (2), radius (4) and
  border/focus width (2) tokens.
- `typography`: verbatim Doop font families (2), weights (3), font sizes (7),
  line heights (7), letter spacings (2), plus `roles` with composite text
  styles derived from those tokens.
- `effects`: composite elevation and focus recipes (`menuPopover`, `modal`,
  `focusRing`) composed from shadow/ring color tokens and spacing tokens, with
  floating border/radius token references.

The Doop token arrays under `color`, `size` and `typography` together contain
all 70 exported tokens with names and values unchanged. `typography.roles`
and `effects` are Stage A design specs because Doop has no composite
text-style or shadow token type. The snapshot includes role tokens added
during Stage A iterations:

- `--color-border-control` (`#8A8C77`): interactive rest border when a control
  sits on `elevated` or `overlay` (4.11:1 elevated, 3.67:1 overlay, >= 3:1 on
  every surface). `--color-border-strong` is for control/surface and falls to
  3.22:1 on elevated and 2.87:1 on overlay.
- `--color-border-overlay` (`rgba(236,232,219,0.16)`): decorative floating
  surface hairline for menus, popovers, modals and toasts (text-primary at 16%,
  about 1.57:1 over overlay/elevated); never an interactive control rest
  boundary. Controls and triggers keep `border-strong`/`border-control`
  (>= 3:1).
- `--color-overlay-hover` (`rgba(236,232,219,0.07)`): hover row fill on
  overlay menus and popovers (text-primary at 7% alpha). Overlay is the top
  surface tier, so hover tints instead of stepping to a lighter surface. Use
  with `text-primary` (8.47:1); `text-secondary` is 5.05:1, but primary is
  preferred on hovered rows.

## Depth and surfaces

Five surface tiers get lighter as elevation rises, so adjacent levels separate
without relying on borders. There is no pure black or white.

| Token | Value | Role |
| --- | --- | --- |
| `--color-canvas` | `#0F100D` | App background, lowest level. Never place controls or menus directly on canvas. |
| `--color-surface` | `#191B15` | Inline panels and grouped content; first step above canvas. |
| `--color-control` | `#24261E` | Input, Textarea, Select trigger and secondary Button. Never darker than canvas. |
| `--color-elevated` | `#2A2C24` | Raised inline cards and nested panels. |
| `--color-overlay` | `#32342B` | Menus, popovers, modals, dropdown lists and selected rows on overlay. |

Elevation rules:

- Menus and popovers: `overlay` surface, 1px `border-overlay` (decorative
  text-primary at 16%), radius 8 (`--radius-lg`), two-layer popover shadow
  `0 var(--space-8) var(--space-24) var(--color-shadow), 0 var(--space-2) var(--space-4) var(--color-shadow-soft)`
  (8px offset/24px blur at 55% + 2px offset/4px blur at 35%). Popover width is
  at least the trigger width or content width, max 352px
  (`calc(var(--space-48) * 7 + var(--space-16))`); long labels ellipsize.
  Toast uses the same `border-overlay`, radius 8 and popover shadow.
- Modals and dialogs: `overlay` surface, 1px `border-overlay`, radius 12
  (`--radius-xl`), two-layer shadow
  `0 var(--space-16) var(--space-40) var(--color-shadow), 0 var(--space-2) var(--space-8) var(--color-shadow-soft)`
  (16px offset/40px blur at 55% + 2px offset/8px blur at 35%), with an actual
  `--color-scrim` layer behind the modal at 64% over the app canvas.
- Inline panels: `surface` with `border-subtle` dividers for separations, no
  heavy outlines.
- Menus, popovers and modals must read as elevated layers (surface + border +
  shadow), not stark bordered boxes; floating surfaces use `border-overlay`,
  never a white border or panel outline.
- Selected rows on overlay: `--color-accent-soft` background with
  `--color-text-primary` (7.96:1). Never accent text on `accent-soft` over
  overlay (4.45:1, forbidden).
- Hover rows on overlay menus/popovers: `--color-overlay-hover` background
  with `--color-text-primary` (8.47:1). Keep `text-primary` on hovered rows
  (`text-secondary` is 5.05:1) and keep accent reserved for selected and focus
  states.
- Keyboard-active/focus rows on overlay: unselected rows get `overlay-hover`
  background plus an inset 2px accent ring
  (`box-shadow: inset 0 0 0 var(--focus-ring-width) var(--color-focus-ring)`);
  selected rows keep `accent-soft` while focused. Separator, heading and
  disabled rows get no ring or hover tint. Focus rings apply only via
  `:focus-visible`/keyboard-like focus and static `state="focus"` specimens;
  mouse clicks show hover/active without a ring.

## Color roles and contrast rules

Semantic roles bind components; do not use raw hex values in code or frames.

Borders and state:

- `--color-border-subtle` `#5C5E4F`: non-interactive dividers and separators
  only; never an interactive control rest border.
- `--color-border-strong` `#787A66`: interactive rest border on `control` or
  `surface` (3.48:1 control, 3.95:1 surface; 3.22 elevated, 2.87 overlay; use
  on control/surface only).
- `--color-border-control` `#8A8C77`: interactive rest border on `elevated` or
  `overlay` (4.11:1 elevated, 3.67:1 overlay; >= 3:1 everywhere). Controls and
  triggers keep `border-strong`/`border-control`; never use `border-overlay`
  for interactive rest boundaries.
- `--color-border-overlay` `rgba(236,232,219,0.16)`: decorative
  floating-surface border for menus, popovers, modals and toasts only
  (text-primary at 16%, about 1.57:1 over overlay/elevated); not an interactive
  boundary and not required to meet 3:1.
- `--color-border-accent` `#E0A526`: focus border, paired with the focus ring.
- `--color-overlay-hover` `rgba(236,232,219,0.07)`: overlay menu/popover row
  hover fill; use with `text-primary` (8.47:1).

Text:

- `--color-text-primary` `#ECE8DB`: primary text and headings.
- `--color-text-secondary` `#B9B5A6`: secondary text; >= 4.5:1 on every
  assigned surface.
- `--color-text-tertiary` `#939183`: metadata on canvas, surface or control
  only; avoid on elevated/overlay (4.46/3.98:1) and never for required
  instructions.
- `--color-text-disabled` `#66685D`: disabled labels and icons; excluded
  from contrast targets.

Accent and status:

- `--color-accent` `#E0A526`: amber accent for primary actions, active
  navigation, focus and selected states.
- `--color-accent-hover` `#F0B63A`: hover of accent primary actions/icons.
- `--color-accent-ink` `#1B1404`: text/icons on accent fills (8.34:1).
- `--color-accent-soft` `rgba(224,165,38,0.14)`: selected/tinted background;
  pair with `text-primary` (7.96:1 on overlay, 11.02:1 on surface), never
  accent text on overlay (4.45:1, below 4.5:1 and forbidden).
- `--color-ok` `#8BB662` / `--color-ok-soft` `rgba(139,182,98,0.14)`: success
  status and feedback.
- `--color-danger` `#EC927B` / `--color-danger-soft` `rgba(236,146,123,0.16)`:
  danger, destructive actions, validation errors.
- `--color-info` `#89BACE` / `--color-info-soft` `rgba(137,186,206,0.14)`:
  informational status and feedback.
- Effect colors: `--color-shadow` `rgba(0,0,0,0.55)`,
  `--color-shadow-popover` `rgba(0,0,0,0.45)` (legacy single-layer popover
  token retained for compatibility; menus/toasts use the two-layer recipe),
  `--color-shadow-soft` `rgba(0,0,0,0.35)`,
  `--color-scrim` `rgba(0,0,0,0.64)`,
  `--color-focus-ring` `rgba(224,165,38,0.9)`.

Accent is reserved for primary actions, active navigation, focus, selected
states and key highlights. Do not use accent-colored body text or section
headings, and do not spread accent across every component. `ok`, `danger` and
`info` are status/feedback tones only. Interactive rest boundaries and focus
must be >= 3:1 against their adjacent surface; secondary text must be >= 4.5:1
on its assigned surfaces; disabled and decorative states are excluded.

Measured dark-theme contrast targets (variant 2: elevated `#2A2C24`, overlay
`#32342B`):

| Pair | On canvas | On surface | On control | On elevated | On overlay |
| --- | --- | --- | --- | --- | --- |
| `text-primary` | 15.57 | 14.17 | 12.50 | 11.54 | 10.31 |
| `text-secondary` | 9.29 | 8.46 | 7.46 | 6.89 | 6.15 |
| `text-tertiary` | 6.02 | 5.47 | 4.83 | 4.46 | 3.98 |
| `border-strong` | 4.34 | 3.95 | 3.48 | 3.22 | 2.87 |
| `border-control` | 5.54 | 5.04 | 4.45 | 4.11 | 3.67 |
| `border-subtle` | 2.88 | 2.62 | 2.31 | 2.14 | 1.91 |
| `accent` border/focus | 8.71 | 7.92 | 6.99 | 6.45 | 5.76 |

`border-overlay` is a decorative floating-surface hairline (text-primary at
16%, about 1.57:1 over overlay/elevated); it is not an interactive boundary
and is not required to meet 3:1.

Additional measured pairs: `text-primary` on `overlay-hover` over overlay
8.47 (`text-secondary` 5.05, primary preferred); `accent-ink` on accent 8.34;
`text-primary` on `accent-soft` over overlay 7.96; accent text on
`accent-soft` over overlay 4.45 (forbidden); `text-secondary` on
`accent-soft` over overlay 4.75; `text-primary` on `accent-soft` over surface
11.02; accent on `accent-soft` over surface 6.16; `ok` on `ok-soft` over
surface 5.77; `danger` on `danger-soft` over surface 5.59; `info` on
`info-soft` over surface 6.34; on plain overlay `ok` 5.40, `danger` 5.39,
`info` 6.00; primary text on `danger-soft` over surface 10.68; `accent-hover`
10.41 on canvas and 6.89 on overlay; accent border/focus >= 5.76 on all
surfaces.

## Typography and fonts

- UI font: `Inter` (`--font-ui`: `'Inter', sans-serif`), weights 400/500/600.
- Mono font: `JetBrains Mono` (`--font-mono`: `'JetBrains Mono', monospace`),
  weights 400/500 (available weight token 600 is for UI titles).
- Both families cover Latin and Cyrillic so Russian and English render with
  matching rhythm and weights. Do not use Segoe UI Variable, Barlow Condensed
  or IBM Plex Mono in new specs. Do not use condensed or uppercase display
  headings; hierarchy comes from Inter size and weight.
- Doop hosts both families through generated frame links; the app bundles
  them locally for offline use (no runtime web loading) through the
  `@fontsource-variable` Inter and JetBrains Mono packages.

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
  rows), `--radius-lg` 8px (panels/cards and menus/popovers), `--radius-xl`
  12px (modals).
- `--border-width` 1px; `--focus-ring-width` 2px.

Elevation recipes:

- `Elevation/Menu Popover`: `0 var(--space-8) var(--space-24) var(--color-shadow), 0 var(--space-2) var(--space-4) var(--color-shadow-soft)`
  (8px offset/24px blur at 55% + 2px offset/4px blur at 35%) on `overlay` with
  `border-overlay` and radius 8 (`--radius-lg`); Toast uses the same floating
  recipe. The legacy `--color-shadow-popover` token is retained for
  compatibility.
- `Elevation/Modal`: `0 var(--space-16) var(--space-40) var(--color-shadow), 0 var(--space-2) var(--space-8) var(--color-shadow-soft)`
  (16px offset/40px blur at 55% + 2px offset/8px blur at 35%) on `overlay`
  with `border-overlay`, radius 12 (`--radius-xl`) and `--color-scrim` at 64%
  behind.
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
  typography, `border-overlay`, radius 8 and the two-layer popover shadow.
- Checkbox and Radio accept a plain string `label` exposed as `aria-label`;
  place visible text beside the control and use `aria-describedby` for extra
  explanation instead of passing rich content as the label.
- App primitives mirror these surface roles: `Panel` accepts `surface`
  (`panel`, `inset`, `canvas`, `raised`), `selected` and `as="fieldset"`;
  `CardButton` accepts `surface` (`panel`, `raised`) and `selected`;
  `SectionTitle` accepts `as` (`h2`/`h3`), `secondary`, `right`, `truncate`
  and `className`; `TextButton` accepts `tone` (`accent`, `ok`, `danger`,
  `muted`, `dim`) and `underline`.
- Surface context: bordered interactive components other than Menu have an
  `on` prop (`surface` default, `elevated`, `overlay`). Set `on="elevated"` or
  `on="overlay"` when placed there so rest borders use `border-control`
  (>= 3:1) and ghost hover uses `overlay-hover`. Menu has no `on` prop: it is
  always on the `overlay` surface with `border-overlay`.
- Buttons: primary is accent fill + `accent-ink` with `accent-hover` on
  hover; secondary is control fill + border; ghost is transparent with a
  calm hover step; danger is solid `danger` with canvas ink for destructive
  confirmation only. Use one primary action per region.
- Menus and modals: `overlay` surface; Menu and Modal use `border-overlay`
  (controls/triggers keep `border-strong`/`border-control`). Menus use radius 8
  (`--radius-lg`) with the two-layer popover shadow; modals use radius 12
  (`--radius-xl`) with the two-layer modal shadow and real scrim. Menu width is
  max(trigger width, content width), capped at 352px
  (`calc(var(--space-48) * 7 + var(--space-16))`), with long labels ellipsized;
  MenuItem rows are 36px on md menus and 28px on compact sm menus. MenuItem
  kinds: `item`, `check`, `separator`, `heading`; selected rows use
  `accent-soft` + `text-primary` with the check mark only when selected;
  hovered rows use `overlay-hover` + `text-primary`; keyboard-active/focus rows
  use `overlay-hover` plus an inset 2px accent ring (unselected) or keep
  `accent-soft` (selected), applied only via `:focus-visible` and static focus
  specimens; disabled rows use `text-disabled` and exclude ring/hover styling.
  Menu/Modal secondary actions and close IconButtons use `on="overlay"`. Place
  Modal inside an Overlay instance on a positioned stage so the real scrim
  layer dims the backdrop. Toast uses `border-overlay`, radius 8 and the
  popover shadow.
- States: hover shifts fill one surface step (control to elevated) or
  strengthens border, and overlay menu rows use `overlay-hover`; active/pressed
  uses accent fill + accent-ink for primary actions and darkens overlay
  controls one step; disabled uses `text-disabled` plus reduced opacity with no
  elevation change and no hover/active/focus response; error uses danger border
  with danger-soft tint and helper text (never replaces the focus ring).
  Checked states are enum props (`checked="true"` / `checked="false"`); field
  font is `font="ui"` or `font="mono"`.
- Focus modality and rings: keyboard focus rings are emitted only via
  `:focus-visible` (plus keyboard-like programmatic focus) and static
  `state="focus"` specimens; never draw a ring/outline from bare `:focus` or
  `:focus-within`. Mouse clicks show hover/active only and must never leave a
  focus ring; text inputs may keep the caret and a subtle active border on
  click, but not the ring. Button, IconButton, Checkbox, Radio and Toggle use
  an offset ring (accent border plus `outline: var(--focus-ring-width) solid
  var(--color-focus-ring)` and `outline-offset: var(--space-2)`); fields
  (Input, Textarea, SelectTrigger), TextButton, PillFilter, CardButton,
  Tabs/Tab and NavItem use a flush ring (accent border plus
  `box-shadow: 0 0 0 var(--focus-ring-width) var(--color-focus-ring)`).
  MenuItem rows use an inset 2px accent ring
  (`box-shadow: inset 0 0 0 var(--focus-ring-width) var(--color-focus-ring)`)
  plus `overlay-hover` on unselected rows so keyboard focus is distinct from
  selected `accent-soft` and plain hover; selected rows keep `accent-soft`
  while focused, and separator/heading/disabled rows get no ring or hover
  tint. All rings are 2px and >= 3:1 on every surface. Decorative 2px widths
  use `--space-2`, not `--focus-ring-width`.
- Panel uses `surface` on canvas and `elevated` for nested raised cards;
  pills, cards, tabs, nav items, progress, empty states, toasts, overlays and
  drop overlays follow the variants and slots documented in the canvas style
  guide `s2mm-design-system`.
- Deferred component API gaps are tracked in GitHub issue #129: MenuItem
  icon/danger props (including danger menu item styling), Button icon/split
  support (including SplitButton with joined radii/divider), Modal width
  prop/variant, and generic Button/Input icon APIs. Screens use truthful
  token-only frame CSS workarounds where needed until Stage B or the API
  follow-up resolves them.

## Dropdown and menu behavior

Universal behavior for Select dropdowns, context menus and action menus; this
is the Stage B implementation reference for GitHub issue #134 (universal
Dropdown component):

- Trigger click toggles open/close; clicking the trigger while open closes the
  menu without selecting.
- Outside click closes the menu. Escape closes the menu and restores focus to
  the trigger.
- Tab closes the menu and moves focus to the next focusable control after the
  trigger (focus moves on, not back).
- Selection (click, Enter or Space on an active item) closes the menu and
  returns focus to the trigger. For action menus that perform
  destructive/inline actions, selection still closes and returns focus. Focus
  return happens only on Escape or selection, never on Tab or outside click.
- Opening the menu sets the active item to the current selected item when one
  exists and scrolls that item into view; if there is no selected item, the
  first focusable item becomes active.
- Arrow Up/Down moves the active item and scrolls it into view; Home/End jump
  to the first/last item. Typeahead on printable characters moves the active
  item to the next matching label.
- If space below the trigger is short, the menu flips above the trigger;
  available height caps the menu with internal scrolling and keeps the trigger
  visible.
- ARIA: trigger `aria-haspopup` reflects the popup role, `aria-expanded`
  reflects open state, and `aria-controls` links to the menu/listbox id. Select
  uses `listbox`/`option`; action/context menus use
  `menu`/`menuitem`/`menuitemradio` (checkable items use `menuitemradio` with
  `aria-checked`). Doop Menu/MenuItem templates use `role=menu`/`role=menuitem`
  as the default action-menu template; production applies context roles.
- Visual states: menu surface `overlay` + `border-overlay` + radius 8 + the
  two-layer dark popover shadow (no white border/panel), item radius 6; hover
  is `overlay-hover` (7% text-primary tint) + `text-primary`; selected is
  `accent-soft` + `text-primary`; keyboard-active/focus is an inset 2px accent
  ring + `overlay-hover` on unselected rows (visibly distinct from selected and
  hover, readable on overlay), applied only via `:focus-visible` and static
  `state="focus"` specimens; mouse clicks show hover/active without a ring;
  disabled is `text-disabled`. Long labels ellipsize and menus cap at 352px
  wide; width is at least the trigger width or content width. Danger menu item
  styling is tracked in issue #129.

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
3. Stage B added `src/styles.css` `@theme` tokens equal to this snapshot and a
   check in `npm test` (`scripts/design-tokens.test.mjs`) that fails on drift
   between `src/styles.css` tokens and this snapshot. Tailwind utilities and
   components consume semantic tokens only.
4. Update code and docs only after the canvas and snapshot change; run
   checks and refresh screenshots after canvas edits. No hand-editing code
   tokens without updating Doop.

Stage A was design-only: no product code, fonts in the app or i18n
dictionaries changed. Stage B implements this design system in the app:
`src/styles.css` uses the `@theme` tokens from this snapshot (including
`--color-border-overlay`, `--color-overlay-hover`, elevated `#2A2C24` and
overlay `#32342B`), Inter and JetBrains Mono are bundled offline, the shared
primitives and screens are migrated, and the existing #134 universal
Dropdown/Select behavior is restyled to the design system. The source guards
in `scripts/ui-standards.test.mjs` and `scripts/dropdown.test.mjs` reject
legacy palette tokens, off-scale typography and old font names in `src/`.
Verification uses `/check`, `/rebuild` and screen review. Deferred component
API gaps stay tracked in #129.
