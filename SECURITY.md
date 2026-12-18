# Security Policy

## Supported Versions

| Version | Supported |
| ------- | --------- |
| 3.x     | Yes       |
| 2.x (legacy Python/PyQt6) | No (EOL — migrate to v3.0.0) |

## Security Architecture

Zylthra v3 is designed to be **offline-first** and **zero-secret on disk**:

- **Air-Gapped by Default**: `NetworkPolicyGuard` defaults to `AirGapped` and blocks all outbound HTTP requests unless you explicitly enable `LocalOnly` (loopback `127.0.0.1` / `::1` / `localhost` for Ollama or LM Studio) or `CloudEnabled` (HTTPS-only with private-IP SSRF protection).
- **OS Keyring Secret Storage**: Provider API keys are stored exclusively in your operating system keyring (or read from process environment variables) and are never written to SQLite, YAML/JSON schemas, checkpoints, or logs.
- **Strict Tauri v2 CSP & Capabilities**: The desktop shell enforces a strict Content Security Policy (`default-src 'self'`) and least-privilege capability grants.
- **Safe Exports & Sandboxed Expressions**: CSV exports neutralize spreadsheet formula injection (`=`, `+`, `-`, `@`, `\t`, `\r`) by default, filenames are sanitized against path traversal, and computed column expressions run in a pure AST sandbox without shell or filesystem access.

## Reporting a Vulnerability

Please **do not** report security vulnerabilities through public GitHub issues.

Use one of the following private channels:

1. **GitHub Private Vulnerability Reporting** (preferred): Open a private advisory via the repository's **Security -> Advisories -> Report a vulnerability** page.
2. **Direct Email**: Send details to `izeno.contact@gmail.com` with the subject `[SECURITY] Zylthra: <short summary>`.

Include:
- Affected version and platform (OS / architecture)
- Minimal reproduction steps or proof-of-concept schema
- Expected vs. actual security impact

We aim to acknowledge reports within 48 hours and provide a coordinated remediation timeline within 7 days.