---
id: decision-14
title: Launch from an S2MM profile through umu
date: '2026-12-04T18:17:49Z'
status: accepted
supersedes: [decision-1, decision-2, decision-3, decision-5]
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
A game may be installed by Steam, Lutris, another manager, or manually. The original installer should not be required every time S2MM starts the game.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Use Steam for Steam installs in Auto. For other installs use umu-run with compatible Proton and a user-selected existing Wine prefix. Store the executable, prefix, runner, environment and DLL overrides in S2MM. Manual setup is sufficient; explicit, read-only Lutris import may fill the same profile. Use the same command spec for Run and dry-run.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Launch does not consult Lutris for the game runtime or write its YAML. Legacy settings are retired manually on the existing local install. VFS support depends on the umu runtime passing the shim through; Gamescope sessions that strip LD_PRELOAD are unsupported for VFS. Existing external-tool launching and Steam VFS are separate work.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Delegating to the original launcher would retain the dependency; starting Proton directly outside its runtime worked locally but is unsupported upstream.
<!-- SECTION:ALTERNATIVES:END -->


## Implementation status

#57 integrated the unified launcher. Historical GOG acceptance is recorded in
#57; canonical verification and review are pending or recorded in that issue.
Real Steam VFS acceptance remains #69 / Phase 4 (decision-17).

#59 extends the saved-profile launch and VFS environment to external tools
through the VFS run lifecycle on Steam and GOG/Lutris, and adds
`s2mm vfs run [--dry-run] -- <program> [args...]` for native commands that need
no launch profile or umu. The earlier note that external-tool launching is
separate work is superseded by #59; decision-7 records the amendment.

#105 makes VFS the only launch mode for Steam, GOG and Lutris game and tool
launches. The legacy non-VFS deploy/apply/backup path is removed, old settings
fields are ignored safely, and no automatic game-folder migration is provided;
decision-7 records Amendment #105.
