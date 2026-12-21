# macOS builds

Run `./scripts/package-macos.sh` on a Mac with a recent stable Rust toolchain and Xcode command line tools. Use the default host target. The script builds the locked release, assembles a native app, checks its signature, and writes an architecture-specific zip and SHA-256 file under `target/packages`.

The default signature is ad hoc for local testing. You may specify a local identity with `TELLTALE_SIGN_IDENTITY`. The script does not notarize, upload, or publish anything. Public distribution still requires Developer ID signing with a secure timestamp and notarization.

## Install your own build

1. Unzip the archive. Move Telltale.app into `~/Applications`, checking any existing copy before replacing it.
2. Run the following in a shell with `~/.local/bin` on its path. The symlink command will fail if that name is taken.

```sh
mkdir -p "$HOME/.local/bin"
ln -s "$HOME/Applications/Telltale.app/Contents/MacOS/telltale" "$HOME/.local/bin/telltale"
```

3. Open a fresh shell, check `command -v telltale`, and launch the app from Finder. Verify panel appearance, Settings, and reload. On builds with stdin support, first run `printf '1\n2\n' | telltale chart --close-after 2s` on a clean account before opening Finder and confirm the pipe leaves no saved config behind.
