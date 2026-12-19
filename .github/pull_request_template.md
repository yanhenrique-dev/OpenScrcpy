## Summary

<!-- What does this change and why? Link the issue it closes. -->

Closes #

## Type of change

- [ ] Bug fix
- [ ] New feature
- [ ] Refactor / internal cleanup
- [ ] Documentation
- [ ] Build, CI or release

## How was it tested?

<!-- Commands run and platforms/device models used. -->

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] `cargo build --release --locked -p openscrcpy-gpui`
- [ ] Tested manually on: <!-- Linux / Windows / macOS + device model -->

## Checklist

- [ ] User-facing strings use `crates/openscrcpy-core/locales/*.json` and every locale is updated
- [ ] Inputs that reach a process argument are validated in `crates/openscrcpy-core/src/validate.rs`
- [ ] Tests were added or updated for the changed behaviour
- [ ] Documentation (`README.md`, `GUIDE.md`, `docs/`) reflects the change
- [ ] No secrets, binaries or generated files are included
- [ ] Screenshots or a recording are attached for visible UI changes
