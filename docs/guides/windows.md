# Install `vt` on Windows

**Windows x64 is a preview target.** Run the native `vt.exe` from PowerShell with Docker Desktop using Linux containers. You do not need Windows Developer Mode or Docker Desktop Host Networking.

## 1. Prepare Docker Desktop

Install and start Docker Desktop, then check that the server is running Linux containers:

```powershell
docker version
docker info --format '{{.OSType}}'
```

The second command should print `linux`.

## 2. Install and check `vt`

Download `vt-0.2.0-x86_64-pc-windows-msvc.zip` and `SHA256SUMS` from [Releases](https://github.com/monforje/vt/releases). Use the matching filename if you choose a different version. In PowerShell, from the download directory:

```powershell
$archive = 'vt-0.2.0-x86_64-pc-windows-msvc.zip'
(Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash
```

Compare the hash (case-insensitively) with the entry in `SHA256SUMS`. Then extract the archive and make `vt.exe` available in the current shell:

```powershell
$vtDir = Join-Path $env:LOCALAPPDATA 'Programs\vt'
Expand-Archive -LiteralPath $archive -DestinationPath $vtDir
$env:Path = "$vtDir;$env:Path"
vt --version
vt chrome install
vt doctor
vt shot http://localhost:3000  # Replace with the URL of your running app
```

To persist the change, add `$vtDir` to your **user** `Path` in Windows Environment Variables and reopen your terminal and agent.

## 3. Connect an agent (optional)

From the project root, run `vt setup --agent agents --project`. See [Agent Setup](../../README.md#agent-setup) for other install locations.

`vt shot` handles direct localhost URLs automatically; use `host.docker.internal` for DevTools MCP, hardcoded test URLs, and app redirects or requests that must reach the host. `.vt/latest` is a text pointer on Windows: use the printed artifact paths or `run_dir`. For `vt serve`, keep your project under your home directory and allow Docker Desktop to access it and the Chrome cache. See the [Windows smoke test](../next-updates/cross-platform_closed.md#smoke-тест-docker-desktop) for a fuller runtime check.
