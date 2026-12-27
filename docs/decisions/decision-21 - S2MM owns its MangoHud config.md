---
id: decision-21
title: S2MM owns its MangoHud config
date: '2026-12-27'
status: accepted
---

## Context

User request for issue #120: toggle and configure the MangoHud overlay from
S2MM without touching the system MangoHud config. Upstream `src/config.cpp`
shows that `MANGOHUD_CONFIGFILE` replaces the whole config search, while
`MANGOHUD_CONFIG` overrides values from the file. Default-on options therefore
need an explicit `=0` to turn them off.

## Decision

- S2MM generates its own `<data>/mangohud.conf` from typed settings and sets
  `MANGOHUD=1` and `MANGOHUD_CONFIGFILE=<data>/mangohud.conf` on game launches.
- Inherited `MANGOHUD_CONFIG` is removed from the game launch environment.
- S2MM never reads or writes system MangoHud configs (`~/.config/MangoHud`,
  `/etc/MangoHud.conf` or per-app configs).
- Presets are UI shortcuts over the same typed settings; extra lines are
  appended last.

## Alternatives

- `MANGOHUD_CONFIG` env string: rejected. It is compact but escaping-prone,
  and for unset options it still merges the system MangoHud config.
- Editing `~/.config/MangoHud/MangoHud.conf`: rejected. It modifies the user
  config and affects other games.

## Consequences

The generated config is overwritten before each enabled launch, so user edits
to `<data>/mangohud.conf` are not persistent. Extra lines are the escape hatch
for advanced options. External tools and `s2mm vfs run` are unaffected.
