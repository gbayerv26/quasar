---
name: Feature Request
about: Propose a grounded Windows 11 kernel-interface capability or UX enhancement
title: "[Feature]: "
labels: ["enhancement"]
assignees: []
---

## Problem Statement
<!-- Describe the concrete Windows 11 performance, latency, thermal, or observability problem you are experiencing. -->

## Proposed Solution
<!-- Describe the desired behavior clearly and concisely. -->

## Windows 11 Kernel-Interface & Safety Check
- **Underlying Win32 / NT / PowerProf API (if known)**:
- **Ring-3 Compatibility**: Does this work cleanly in user mode without custom `.sys` drivers or process injection?
- **Un-Elevated Behavior**: How should this behave when running in default `asInvoker` mode?

## Alternatives Considered
<!-- Why existing Persistent Rules, Intent Modes, Soft CPU Sets, or Job Caps do not cover this case. -->
