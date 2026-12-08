# Install `vt` on macOS

**Intel and Apple Silicon are preview targets.** The CLI is native on both; the Docker image runs Linux amd64 Chrome.

## 1. Prepare Docker Desktop

Install and start Docker Desktop. On Apple Silicon, enable amd64 emulation (Rosetta if available). This command should print `x86_64`:

```bash
docker run --rm --platform linux/amd64 alpine uname -m
```

## 2. Install and check `vt`

Use `uname -m` to pick the archive from [Releases](https://github.com/monforje/vt/releases):

| Mac | Archive for v0.2.0 |
|---|---|
| Apple Silicon (`arm64`) | `vt-0.2.0-aarch64-apple-darwin.tar.gz` |
| Intel (`x86_64`) | `vt-0.2.0-x86_64-apple-darwin.tar.gz` |

If your shell is running under Rosetta on an Apple Silicon Mac, choose the Apple Silicon archive anyway. Download `SHA256SUMS` with the archive. From the download directory (adjust `archive` for the target and version you downloaded):

```bash
archive=vt-0.2.0-aarch64-apple-darwin.tar.gz
shasum -a 256 "$archive"
```

Check the hash against the matching entry in `SHA256SUMS` before installing:

```bash
mkdir -p "$HOME/.local/bin"
tar -xzf "$archive" -C "$HOME/.local/bin" vt
export PATH="$HOME/.local/bin:$PATH"
vt --version
vt chrome install
vt doctor
vt shot http://localhost:3000  # Replace with the URL of your running app
```

Add the `PATH` entry to your shell configuration for future sessions; make sure the agent inherits it too.

## 3. Connect an agent (optional)

From the project root, run `vt setup --agent agents --project`. See [Agent Setup](../../README.md#agent-setup) for other install locations.

`vt shot` handles direct localhost URLs automatically; use `host.docker.internal` for DevTools MCP, hardcoded test URLs, and app redirects or requests that must reach the host. For `vt serve`, keep your project under your home directory and allow Docker Desktop to access it and the Chrome cache. See the [macOS smoke test](../next-updates/cross-platform_closed.md#smoke-тест-docker-desktop) for a fuller runtime check.
