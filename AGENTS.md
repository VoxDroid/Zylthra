# Zylthra Engineering & Agent Guide

## Architecture
- `crates/zylthra-core`: Headless Rust synthetic dataset engine (schema validation, Kahn DAG planner, deterministic/statistical/pattern/computed generators, provider-agnostic LLM client with SSRF/DNS pinning, atomic multi-format export, SQLite project store, OS keyring secret guard).
- `crates/zylthra-cli`: Standalone CLI (`zylthra validate`, `templates`, `migrate-v2`, `generate`).
- `src-tauri`: Thin Tauri v2 desktop shell exposing least-privilege IPC commands (`dialog:allow-save`, `freezePrototype: true`, strict CSP).
- `src` & `public/fonts`: Svelte 5 + TypeScript 7 + Vite 8 studio UI with three WCAG-AA themes (`graphite`, `paper`, `nordic`), self-hosted JetBrainsMono Nerd Font WOFF2 weights, and Blender-authored 2D smooth-outline icons.

## Commands
- Frontend checks: `npm run check && npm run test:coverage && npm run build`
- Rust checks: `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
- Rust coverage: `cargo llvm-cov --package zylthra-core --package zylthra-cli --summary-only --fail-under-lines 85`

## Hard Constraints
- Never commit API keys, secrets, `.env` files, or local `.sqlite`/`.db` databases.
- Keep all dependencies MIT-compatible and zero vendor lock-in.
- Keep `src-tauri` capabilities minimal (`core:default`, `dialog:allow-save`).
- Preserve deterministic seeded RNG reproducibility across offline runs.
- Always push changes to a feature branch and verify green CI before merging to `main`.
