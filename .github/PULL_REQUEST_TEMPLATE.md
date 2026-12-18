## Summary
<!-- Describe what changed and why. -->

## Type of Change
- [ ] Bug fix
- [ ] New feature (generator, exporter, provider, or UI)
- [ ] Documentation or schema recipe
- [ ] Refactor / CI / build improvement

## Verification Checklist
- [ ] `npm run check` passes with 0 errors
- [ ] `npm run test:coverage` passes (100% coverage) and `npm run build` passes
- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `cargo test --workspace` passes
- [ ] No secrets, API keys, or local `.db`/`.sqlite` files are committed
