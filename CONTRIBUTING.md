# Contributing to Zylthra

Thank you for helping build **Zylthra**! All contributors are expected to follow our [Code of Conduct](CODE_OF_CONDUCT.md).

## Architecture Overview

Zylthra v3 is a MIT-licensed **Tauri v2** workspace:

- `crates/zylthra-core` — Pure Rust synthetic data engine (generators, DAG planner, hybrid LLM providers, `NetworkPolicyGuard`, OS keyring secrets, atomic exporters, quality profiler, SQLite store, v2 migration).
- `crates/zylthra-cli` — Headless CLI binary (`zylthra templates | validate | generate | migrate-v2`).
- `src-tauri/` — Tauri v2 desktop shell, IPC command bridge, strict CSP, and least-privilege capabilities.
- `src/` — Svelte 5 + TypeScript + Vite studio UI with 3 WCAG-AA themes (`graphite`, `paper`, `nordic`) and Blender-authored 2D smooth-outline icons.
- `assets/blender/generate_2d_icons.py` — Reproducible headless Blender 2D outline icon generator for the app icon and in-app SVG/PNG icon set.

## Prerequisites

- **Rust** `1.94+` (`rustfmt`, `clippy`)
- **Node.js** `22.12+` (recommended `24 LTS`, see `.nvmrc`) and `npm`
- **Linux system libraries** (for Tauri v2 desktop builds): `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `librsvg2-dev`, `libssl-dev`, `libayatana-appindicator3-dev`, `libxdo-dev`, `patchelf`, `pkg-config`
- **Blender** `3.4+` (only required when regenerating 2D outline icons via `assets/blender/generate_2d_icons.py`)

## Local Development

```bash
# Install frontend dependencies
npm ci

# Run frontend typecheck, unit tests, and build
npm run check
npm run test:coverage
npm run build

# Run Rust formatting, lints, and workspace tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Run the standalone CLI
cargo run -p zylthra-cli -- templates
```

## Regenerating 2D Outline Icons (Headless Blender)

```bash
blender --background --python assets/blender/generate_2d_icons.py
```

## Pull Request Guidelines

1. Branch from `main` using a descriptive branch name (`feat/...`, `fix/...`, `docs/...`).
2. Keep changes focused and add unit/integration tests for any new generator, exporter, IPC command, or UI behavior.
3. Never commit secrets, API keys, or local `.db` / checkpoint files.
4. Ensure all CI gates (`npm run check`, `npm run test:coverage`, `npm run build`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`) pass before opening a PR.