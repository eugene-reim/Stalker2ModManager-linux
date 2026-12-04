---
type: C4 Component
title: Ui
status: stable
groma:
  id: ui
  parent: react-frontend
  code:
    - scanner: react
      file: src/components/ui.tsx
    - scanner: typescript
      file: src/components/ui.tsx
description: Shared UI kit components
---

Shared UI kit components (Modal, Input, Button and others). The Derived relationships list is partial: the React scanner does not record every callback prop, so real consumers such as KeyCapture, AutosortDialog and OptionsDialog are missing.

## Derived relationships

| Source | Target | Description | Technology |
| --- | --- | --- | --- |
| [src/components/ui.tsx](../../../../../../src/components/ui.tsx) | [src/components/About.tsx](../../../../../../src/components/About.tsx) | Invokes supplied callback: onClose | react |
| [src/components/ui.tsx](../../../../../../src/components/ui.tsx) | [src/components/ModFileTree.tsx](../../../../../../src/components/ModFileTree.tsx) | Invokes supplied callback: onChange | react |
| [src/components/ui.tsx](../../../../../../src/components/ui.tsx) | [src/components/Shell.tsx](../../../../../../src/components/Shell.tsx) | Invokes supplied callback: onClose | react |
| [src/components/ui.tsx](../../../../../../src/components/ui.tsx) | [src/components/VanillaDialog.tsx](../../../../../../src/components/VanillaDialog.tsx) | Invokes supplied callback: onClose | react |
| [src/components/ui.tsx](../../../../../../src/components/ui.tsx) | [src/pages/McmPage.tsx](../../../../../../src/pages/McmPage.tsx) | Invokes supplied callback: onChange | react |
| [src/components/ui.tsx](../../../../../../src/components/ui.tsx) | [src/pages/ModDetail.tsx](../../../../../../src/pages/ModDetail.tsx) | Invokes supplied callbacks: onChange, onClose | react |
| [src/components/ui.tsx](../../../../../../src/components/ui.tsx) | [src/pages/ModsPage.tsx](../../../../../../src/pages/ModsPage.tsx) | Invokes supplied callback: onChange | react |
| [src/components/ui.tsx](../../../../../../src/components/ui.tsx) | [src/pages/SettingsPage.tsx](../../../../../../src/pages/SettingsPage.tsx) | Invokes supplied callback: onChange | react |
| [src/components/ui.tsx](../../../../../../src/components/ui.tsx) | [src/pages/ToolsPage.tsx](../../../../../../src/pages/ToolsPage.tsx) | Invokes supplied callback: onClose | react |
| [src/components/ui.tsx](../../../../../../src/components/ui.tsx) | [src/pages/TweaksPage.tsx](../../../../../../src/pages/TweaksPage.tsx) | Invokes supplied callbacks: onChange, onClose | react |
