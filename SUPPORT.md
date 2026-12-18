# Support

Need help with Zylthra v3? Use the channels below so we can assist you quickly.

## Before Asking
1. Check the [README](README.md) for installation, CLI usage, and provider setup.
2. Browse [GitHub Discussions](https://github.com/VoxDroid/Zylthra/discussions) and [existing issues](https://github.com/VoxDroid/Zylthra/issues) to see if your question is already answered.
3. For security issues, follow [SECURITY.md](SECURITY.md) instead of posting publicly.

## Common Questions

### Why did Zylthra v3 replace MOSTLY AI / DataLLM?
MOSTLY AI GmbH ceased independent operations in March 2026 and the legacy `data.mostly.ai` endpoint is no longer available. Zylthra v3 runs 100% locally offline for deterministic, statistical, pattern, and computed columns, and supports local (Ollama, LM Studio) or BYOK cloud LLM providers when you want free-text synthesis.

### How do I migrate a Zylthra v2 project?
Export your legacy v2 configuration as JSON and run `zylthra migrate-v2 legacy_config.json -o migrated.yaml`. Zylthra extracts your schema columns into Schema v3.0 YAML (preserving columns containing `"part"`) and intentionally strips any legacy plaintext API keys.

### How do I run Zylthra headless in CI?
Use the bundled `zylthra` CLI:
```bash
zylthra templates
zylthra validate examples/schemas/saas_support_tickets.yaml
zylthra generate examples/schemas/saas_support_tickets.yaml --rows 1000 --format csv --output ./tickets.csv
```

## Getting Help
- **Questions & Ideas**: [GitHub Discussions](https://github.com/VoxDroid/Zylthra/discussions)
- **Bug Reports & Feature Requests**: [GitHub Issues](https://github.com/VoxDroid/Zylthra/issues/new/choose)
- **Direct Contact**: `izeno.contact@gmail.com`