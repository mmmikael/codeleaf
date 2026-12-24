# Contributing to Codeleaf

Bug reports, ideas and pull requests are welcome. Codeleaf is meant to stay a small editor for single files rather than become an IDE, so for anything bigger than a small fix, open an issue first.

The [README](README.md#development) explains how to run the app. Before you push, make sure these pass (CI runs them too):

```bash
pnpm lint
```

```bash
pnpm test
```

```bash
cargo test --manifest-path src-tauri/Cargo.toml
```

Add or update tests for what you changed, match the code around it, and add a screenshot if the change is visible.

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE).
