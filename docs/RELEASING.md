# Releasing OpenScrcpy

The release path is tag-driven: pushing a `vX.Y.Z` tag (or dispatching the
workflow for an existing `vX.Y.Z` tag) runs `.github/workflows/gpui-release.yml`.
A validation job first requires the tag to exist under `refs/tags/` and to be
an ancestor of `main`, then the workflow checks formatting/lints/tests and the
tag/version match, and builds the native GPUI app on Linux, macOS and Windows
in parallel. The Linux AppImage is signed with the project Minisign key and
bundles pinned checksummed `appimagetool` / immutable type2-runtime artifacts;
macOS produces a universal `.dmg`/`.zip` and Windows produces a portable `.zip`
plus an NSIS 3.13.0 installer. A final publish job downloads all artifacts,
generates a unified `SHA256SUMS.txt` and creates the GitHub release; it refuses
to overwrite an existing release or move `latest`.
`.github/workflows/gpui-ci.yml` runs the workspace test/lint/build matrix on
Linux, Windows and macOS.

The updater reads the GitHub releases API directly and verifies the
version-bound Minisign signature of the Linux AppImage before replacing it.

The commands below use `origin` for the GitHub remote. In a checkout where the
GitHub remote has another name, substitute that name.

## First publication in a new repository

These steps only apply when the repository has no release yet (for example,
after moving the project to a new owner). Do them **before** pushing the first
tag, otherwise the release job fails on the first platform.

1. **Push `main` without tags.** Tags are pushed separately in step 5;
   `git push <remote> main` does not push them by default.

2. **Configure the repository** under **Settings**:

   - **Actions > General**: allow the workflows to run. The release job
     requests `contents: write` itself, so the default read-only token is fine.
   - **Secrets and variables > Actions**: add the secrets listed below.
   - **Security**: enable **Private vulnerability reporting** so
     [SECURITY.md](../SECURITY.md) works as written.
   - **Branches**: protect `main` and require the branch checks
     `verify (ubuntu-22.04)`, `verify (windows-latest)`,
     `verify (macos-latest)` and `build-check` from `Pull Request CI`, with no
     force pushes or deletions. `GPUI CI` adds packaging smokes on all three
     operating systems (Linux packaging changes must also pass it). The release
     workflow trusts the tag, so the tag should only be created from a commit
     that passed CI.
   - Add a short description, the website field and topics
     (`android`, `adb`, `scrcpy`, `screen-mirroring`, `desktop-app`, `rust`,
     `gpui`, `linux`, `macos`, `windows`).

3. **Configure the updater signing key.** The Minisign **public** key is
   committed in `packaging/updater.pub`; the matching private key is never
   committed. Its base64 form is embedded in
   `crates/openscrcpy-platform/src/updater.rs` (`APP_UPDATE_PUBKEY_B64`) and a
   Rust test verifies both copies stay identical. Store the private key as:

   | Secret | Value |
   | --- | --- |
   | `TAURI_SIGNING_PRIVATE_KEY` | the full contents of the private key file |
   | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | the password chosen when the key was generated |

   If the old private key is not available, generate a new legacy Ed25519
   key pair with:

   ```bash
   minisign -G -E -p openscrcpy.pub -s openscrcpy.key
   ```

   The release workflow pins Minisign 2.0.1 and the updater expects legacy
   Ed25519 signatures (`.minisig`, published as base64 in the `.sig` asset),
   so `-E` is required: the default `minisign -G` on 2.0.1 creates a minisign2
   (SLH-DSA) key that is incompatible with the pinned signer and updater.
   `scripts/sign-appimage.sh` rejects keys whose first line mentions
   `minisign2` before signing.

   Put the raw contents of `openscrcpy.pub` in `packaging/updater.pub`, update
   the base64 constant (`base64 -w0 packaging/updater.pub`) in `updater.rs`, and
   store the private key in `TAURI_SIGNING_PRIVATE_KEY`. **Changing the key
   breaks in-app updates for every existing installation**, because the old app
   verifies the new signature with the old public key. Only rotate it when the
   key is lost or intentionally retired.

   `scripts/sign-appimage.sh` checks that the signature verifies against
   `packaging/updater.pub` and that the trusted comment contains
   `version:<version>`. Do not publish a release whose signature fails that
   check.

4. **Write release notes.** Add `docs/RELEASE_NOTES_<version>.md`; the publish
   job uses that file when creating the release, otherwise falls back to
   GitHub's generated notes.

5. **Push the tag** that points at the release commit:

   ```bash
   git tag -a "v2.0.0" -m "OpenScrcpy 2.0.0"
   git push origin main
   git push origin "v2.0.0"
   ```

6. Watch the `GPUI Release CI` workflow. It creates the release, uploads every
   artifact and `SHA256SUMS.txt`.

## Automated bump (optional)

The `Bump Version` workflow and the `Tag on Version Bump Merge` workflow
require a `RELEASE_TOKEN` secret. Create a fine-grained personal access token
with repository permissions:

- `Contents: Read and write` (`contents:write`) — push the bump branch, create
  the tag and edit releases;
- `Pull requests: Read and write` (`pull-requests:write`) — open the bump PR.

The `workflow` scope is not needed for these workflows: it is only for editing
files under `.github/workflows/*` and does not control whether a workflow is
triggered. Save the token as `RELEASE_TOKEN` under **Settings > Secrets and
variables > Actions**. Without it, both workflows stop immediately with an
explanatory error; use the manual path below. The bump workflow updates
`Cargo.toml` and `Cargo.lock` and opens a `chore/version-bump-v<version>` PR;
merging that PR validates that the branch suffix matches the version in
`Cargo.toml`, refuses an already-existing tag, and creates and pushes the tag.

## Manual release

1. Bump the same version in `Cargo.toml` (`[workspace.package]`) and root
   `Cargo.lock` (the three `openscrcpy-*` packages):

   ```bash
   VERSION=2.7.3
   sed -i "s/^version = \"[^\"]*\"/version = \"$VERSION\"/" Cargo.toml
   for pkg in openscrcpy-core openscrcpy-gpui openscrcpy-platform; do
     sed -i "/^name = \"$pkg\"$/ { n; s/^version = \".*\"/version = \"$VERSION\"/ }" Cargo.lock
   done
   ```

2. Run the gates locally:

   ```bash
   cargo fmt --all -- --check
   cargo clippy --locked --workspace --all-targets -- -D warnings
   cargo test --locked --workspace
   cargo build --release --locked -p openscrcpy-gpui
   cargo audit --file Cargo.lock
   ```

3. Commit the bump and push it to `main`:

   ```bash
   git add Cargo.toml Cargo.lock
   git commit -m "chore: bump version to v$VERSION"
   git push origin main
   ```

4. Create and push the tag (the release workflow rejects a tag that does not
   match the workspace version). The tag must point at the commit that passed
   the gates; do not move or force-push an existing release tag:

   ```bash
   git tag "v$VERSION"
   git push origin "v$VERSION"
   ```

5. Watch the `GPUI Release CI` workflow. When it finishes, check that the
   release contains `OpenScrcpy_${VERSION}_amd64.AppImage`, its `.sig`,
   `OpenScrcpy_${VERSION}_macos-universal.dmg`, `OpenScrcpy_${VERSION}_macos-universal.zip`,
   `OpenScrcpy_${VERSION}_windows-x64.zip`,
   `OpenScrcpy_${VERSION}_windows-x64-setup.exe` and `SHA256SUMS.txt`.

6. Smoke-test the updater once: install the previous version, let it detect the
   new release, install it and confirm the app relaunches with its data intact.

## Known limitations

- The Windows installer/executable and macOS app are not signed/notarized
  with platform certificates (macOS is ad-hoc signed only); users may see
  SmartScreen or Gatekeeper warnings. The README documents the override.
- Automatic in-app update replacement is implemented for the Linux AppImage.
  On macOS and Windows the update dialog opens the direct release download for
  the matching `.dmg`/installer/`.zip`, and users install it manually for now.
- The AppImage is built by `scripts/package-appimage.sh`; it bundles non-system
  shared libraries discovered with `ldd` (failing on unresolved `not found`
  entries) while excluding host graphics/display libraries (GL/EGL/Vulkan,
  DRM/GBM, X11/xcb and Wayland), so verify the AppImage on a clean desktop
  before publishing. The publish job also refuses to overwrite an existing
  GitHub release or to move `latest` automatically.
