---
id: TASK-16
title: AppImage OTA updater
status: To Do
assignee: []
created_date: '2026-12-03T11:00:57Z'
updated_date: '2026-12-03T15:05:58Z'
labels: []
milestone: m-3
dependencies: []
priority: low
type: feature
ordinal: 16000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
tauri-plugin-updater + @tauri-apps/plugin-process; minisign .AppImage.sig; bundle.createUpdaterArtifacts in a release-only tauri.release.conf.json; minisign pubkey in tauri.conf.json; private key in GitHub Secrets, kept offline — losing it breaks updates for installed copies. CI builds .AppImage + .AppImage.sig + latest.json with only the linux-x86_64-appimage entry (no deb entry, or deb clients try to install the AppImage). UI: startup check plus a Check for updates button; banner/progress/install/relaunch; blocked while an overlay session or run is active; dev guard S2MM_DISABLE_UPDATER=1 in scripts/rebuild-restart-appimage.sh. deb: no OTA (dpkg -i needs root; an APT repository is a separate project) — show update available plus a link to the release.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 An old AppImage updates itself to a new release through the updater and relaunches
- [ ] #2 deb installs show an update-available notice with a release link instead of an OTA
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
