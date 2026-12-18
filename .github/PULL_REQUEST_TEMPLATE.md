## Summary
<!-- Describe what changed and why. -->

## Type of Change
- [ ] Bug fix
- [ ] New feature (generator, exporter, provider, or UI)
- [ ] Documentation or schema recipe
- [ ] Refactor / CI / build improvement

## Verification Checklist
- [ ] `npm run check` passes with 0 errors
- [ ] `npm test` and `npm run build` pass
- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `cargo test --workspace` passes
- [ ] No secrets, API keys, or local `.db` files are committed