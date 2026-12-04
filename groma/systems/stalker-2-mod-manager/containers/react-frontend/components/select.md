---
type: C4 Component
title: Select
status: stable
groma:
  id: select
  parent: react-frontend
  code:
    - scanner: react
      file: src/components/Select.tsx
    - scanner: typescript
      file: src/components/Select.tsx
description: Shared select control
---

Shared select control. The Derived relationships list is partial: the React scanner records only some callback-prop usages, so real consumers such as OverwritePage and McmPage are not shown.

## Derived relationships

| Source | Target | Description | Technology |
| --- | --- | --- | --- |
| [src/components/Select.tsx](../../../../../../src/components/Select.tsx) | [src/pages/ModDetail.tsx](../../../../../../src/pages/ModDetail.tsx) | Invokes supplied callback: onChange | react |
| [src/components/Select.tsx](../../../../../../src/components/Select.tsx) | [src/pages/SettingsPage.tsx](../../../../../../src/pages/SettingsPage.tsx) | Invokes supplied callback: onChange | react |
