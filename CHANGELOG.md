# Changelog

All notable changes to Zylthra are documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and Zylthra adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [3.0.0] - 2026-12-18

### Breaking Changes
- **Complete Tauri v2 Architecture Overhaul**: Replaced the legacy Python/PyQt6 monolith (which depended on the discontinued `data.mostly.ai` / `datallm` backend) with a native **Tauri v2 (Rust + Svelte 5 + TypeScript)** desktop workbench and standalone **`zylthra` CLI**.
- **MIT License Alignment**: Removed the GPLv3-licensed PyQt6 dependency so the entire stack ships cleanly under the MIT license.
- **Schema v3.0 Format**: Introduced versioned, portable YAML/JSON schemas with typed columns, DAG dependency waves, seeded reproducibility, and automatic v2 project migration.

### Added
- **Offline-First Hybrid Synthetic Engine (`zylthra-core`)**:
  - **Deterministic generators**: UUIDv4, sequences, names, emails, phones, IBANs, companies, cities, countries, ISO dates/timestamps, and weighted categoricals using seeded `ChaCha8Rng`.
  - **Statistical generators**: Uniform, Normal, Log-Normal, Exponential, and Poisson distributions with min/max clamping and precision rounding.
  - **ReDoS-proof pattern synthesizer**: Bounded AST regex/mask generator (`[A-Z]{2}-[0-9]{4}`).
  - **Sandboxed computed expressions**: Pure AST evaluator supporting arithmetic, comparisons, conditionals (`if(cond, a, b)`), and string transforms (`upper`, `lower`, `round`, `concat`, `abs`) across prior DAG waves.
  - **Optional Multi-Provider LLM Enrichment**: Local-first Ollama and LM Studio auto-detection plus BYOK OpenAI-compatible, Anthropic, and Gemini structured-output providers with retry/backoff, pre-flight token/cost estimation, and strict `NetworkPolicyGuard` (`AirGapped`, `LocalOnly`, `CloudEnabled`, HTTPS + SSRF protection).
- **Resilient Pipeline & Multi-Format Export**:
  - Kahn's topological sort DAG planner with cycle detection, cancellation tokens, and atomic JSONL checkpointing with resume.
  - Atomic exporters for CSV (with OWASP formula-injection neutralization), JSONL, JSON, SQL `INSERT`, and SQLite `.db`, plus single-pass quality profiling (null rate, distinct count, min/mean/p50/p95/max, 10-bin histograms).
- **Utilitarian Studio UI & Theming**:
  - 3 bespoke WCAG-AA themes (`Graphite` dark, `Paper` light, `Nordic` cool slate) with self-hosted **JetBrainsMono Nerd Font** (Regular/Medium/SemiBold/Bold WOFF2) across the entire desktop app and GitHub Pages showcase, tabular monospace data grids, schema studio, live generation console, provider hub, and local SQLite project library.
  - **Headless Blender 2D Smooth-Outline Iconography**: Project icon and 19 in-app 2D outline icons with smooth rounded turns authored via `assets/blender/generate_2d_icons.py`.
- **Standalone CLI (`zylthra-cli`)**: `zylthra templates`, `zylthra validate`, `zylthra generate`, and `zylthra migrate-v2` for CI pipelines and headless batch synthesis.
- **Legacy v2 Migration**: Imports exported legacy v2 JSON configs (`zylthra migrate-v2`) into v3.0 YAML schemas while stripping plaintext `api_key` values and preserving columns whose names contain `"part"`.

### Fixed
- Eliminated plaintext API key storage in SQLite (secrets now live exclusively in the OS keyring or environment variables, with zero-secret persistence guards and redaction).
- Fixed legacy CSV formula injection, non-atomic file writes, thread-affinity crashes, and `"part"` column deletion bugs.

## [2.1.0] - 2025-07-02

### Changed
- Legacy Python/PyQt6 release (archived in git history prior to the v3.0.0 Tauri v2 overhaul).
