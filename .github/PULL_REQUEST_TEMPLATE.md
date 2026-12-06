## Summary
<!-- What does this PR change and why? -->

## Subsystems Touched
- `[ ]` `src-tauri/src/sys/` (Win32 / NT / DXGI / PowerProf / CIM FFI)
- `[ ]` `src-tauri/src/governor/` & `commands.rs` (Adaptive governor, Rules, Ledger, Tauri IPC)
- `[ ]` `src/` (SolidJS 1.9 Dark Obsidian Liquid Glass UI, uPlot Waveforms, Three.js WebGL2/GLSL Shaders)
- `[ ]` `docs/` & `.github/` (Architecture, Release Notes, Guides, CI)

## Safety & Ponytail Engineering Checklist
- `[ ]` **Ponytail Discipline**: Smallest complete implementation; zero dead abstractions or unused config options (`// shortcut: ...` annotated where applicable).
- `[ ]` **Kernel Safety**: Protected Process Shield (`is_protected_process`) respected, `REALTIME_PRIORITY_CLASS` blocked, RAII `HANDLE` drop guards used on all opened handles, and un-elevated `ERROR_ACCESS_DENIED` paths handled gracefully.
- `[ ]` **IPC Contract Sync**: `docs/IPC_CONTRACT.md`, `src-tauri/src/sys/types.rs`, and `src/types/arbiter.ts` are strictly synchronized (`camelCase`).
- `[ ]` **UI & Accessibility**: Verified in both Windows **Dark** and **Light** modes (`>= 4.5:1` contrast), Lucide SVG icons only, visible keyboard focus states, `prefers-reduced-motion` respected, and WebGL2 resources disposed on unmount.

## Verification Executed
- `[ ]` `npm run typecheck` & `npm run build`
- `[ ]` `cargo clippy --all-targets -- -D warnings`
- `[ ]` `cargo test`
