# OpenScrcpy — project instructions

- Active product: native GPUI shell in `crates/openscrcpy-gpui` using the
  shared `crates/openscrcpy-core` and `crates/openscrcpy-platform` crates.
  Legacy `src/` (Svelte) and `src-tauri/` remain in the repo for parity only.
- **UI refinement skill is always active.** `.opencode/opencode.json` loads
  `.opencode/skills/ui-refinement/SKILL.md` into every session. Read and follow
  it before reading, reviewing, planning or changing any UI file: slightly more
  compact, visually minimalist, reorganization-first, one-line rows over
  two-line stacks, classic layout/palette preserved.
- Security and lifecycle invariants are documented in the
  `openscrcpy-domain` skill references (`architecture.md`, `audit-map.md`).
- Build/test environment:
  `export PATH="/root/.cargo/bin:$PATH"` and
  `export RUSTUP_TOOLCHAIN=1.98.0-x86_64-unknown-linux-gnu`.
- Gates: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `npm run lint`, `npm test`, `npm run check:locales`.
- Visual harness: `/tmp/opencode/redesign/capture.sh` (Xvfb + fake adb/scrcpy;
  `fakebin-oldphone` simulates Android 10) after
  `cargo build --release -p openscrcpy-gpui`.
- Never bump versions, tag, push or publish a release unless the user asks.
