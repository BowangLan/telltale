# macOS builds

Run `./scripts/package-macos.sh` on a Mac with a recent stable Rust toolchain and Xcode command line tools. Use the default host target. The script builds the locked release, assembles a native app, checks its signature, and writes an architecture-specific zip and SHA-256 file under `target/packages`.

The default signature is ad hoc for local testing. You may specify a local identity with `TELLTALE_SIGN_IDENTITY`. The script does not notarize, upload, or publish anything. Public distribution still requires Developer ID signing with a secure timestamp and notarization.

## Publish a GitHub release

Only pushing a `v*` tag publishes a release. Commits to `main`, including version bumps, never do.

1. Bump `version` in `Cargo.toml` (for example `0.1.0` → `0.2.0`) and merge that commit to `main`. This sets the version built into the app and its file names.
2. Tag that commit and push the tag:

```sh
git checkout main && git pull
git tag v0.2.0
git push origin v0.2.0
```

The Release workflow builds arm64 and x86_64 packages from the tagged commit and attaches each zip and checksum to a new release with generated notes. The release is created only after both builds succeed. If a build is cancelled because GitHub has no runner available, rerun it from the Actions tab.

The first release needs no bump: `Cargo.toml` already says `0.1.0`, so tag `v0.1.0`.

A tag that differs from `Cargo.toml` fails before building and publishes nothing. Delete the tag with `git push origin :v0.2.0` (and `git tag -d v0.2.0` locally), merge the bump, then tag again.

Pull requests that touch the workflow or this script run the same build without publishing.

Without secrets the apps are signed ad hoc, so downloaders must clear the quarantine flag or right-click Open. Add these repository secrets to sign with Developer ID and notarize:

| Secret | Value |
|---|---|
| `MACOS_CERTIFICATE` | Base64 of the exported Developer ID Application `.p12` (`base64 -i cert.p12`) |
| `MACOS_CERTIFICATE_PASSWORD` | The `.p12` export password |
| `TELLTALE_SIGN_IDENTITY` | The identity name, e.g. `Developer ID Application: Name (TEAMID)` |
| `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` | Apple account, team ID and an app-specific password for `notarytool` |

## Install your own build

1. Unzip the archive. Move Telltale.app into `~/Applications`, checking any existing copy before replacing it.
2. Run the following in a shell with `~/.local/bin` on its path. The symlink command will fail if that name is taken.

```sh
mkdir -p "$HOME/.local/bin"
ln -s "$HOME/Applications/Telltale.app/Contents/MacOS/telltale" "$HOME/.local/bin/telltale"
```

3. Open a fresh shell, check `command -v telltale`, and launch the app from Finder. Verify panel appearance, Settings, and reload. On builds with stdin support, first run `printf '1\n2\n' | telltale chart --close-after 2s` on a clean account before opening Finder and confirm the pipe leaves no saved config behind.
