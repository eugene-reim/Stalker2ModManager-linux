---
type: C4 Component
title: VanillaDialog
status: stable
groma:
  id: vanilladialog
  parent: react-frontend
  code:
    - scanner: react
      file: src/components/VanillaDialog.tsx
    - scanner: typescript
      file: src/components/VanillaDialog.tsx
      symbol: VanillaDialog
description: Restore-to-vanilla dialog (also the first-start welcome) with a quarantine/backup report
---

## Derived relationships

| Source | Target | Description | Technology |
| --- | --- | --- | --- |
| [src/components/VanillaDialog.tsx](../../../../../../src/components/VanillaDialog.tsx) | [src/App.tsx](../../../../../../src/App.tsx) | Invokes supplied callback: onClose | react |
| [src/components/VanillaDialog.tsx](../../../../../../src/components/VanillaDialog.tsx) | [src/pages/SettingsPage.tsx](../../../../../../src/pages/SettingsPage.tsx) | Invokes supplied callback: onClose | react |
