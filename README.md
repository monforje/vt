<h1 align="center">
  <img src=".github/brand/banner.svg" width="100%" alt="vt — Give your agent eyes.">
</h1>

<p align="center">
  <strong>Visual testing for coding agents</strong><br>
  Check layouts and compare screenshots from the CLI. Chrome runs in Docker.
</p>

<p align="center">
  <a href="https://github.com/monforje/vt/releases/latest"><strong>Download vt</strong></a> &nbsp;·&nbsp;
  <a href="#quick-start">Quick start</a> &nbsp;·&nbsp;
  <a href="#agent-setup">Agent setup</a> &nbsp;·&nbsp;
  <a href="#what-you-can-test">Commands</a> &nbsp;·&nbsp;
  <a href="#platforms">Platforms</a>
</p>

## Catch an overlap at 360px

> “I changed the checkout. Use `vt` to check it at mobile width, fix any overlapping buttons, and show me both screenshots.”

In this sample checkout, **Get tickets** covers the **+** button. `vt lint` identifies both controls (`#add` and `#buy`) and marks the overlap in the screenshot. After the CSS fix, the same check passes.

<picture>
  <source media="(max-width: 540px)" srcset=".github/brand/overlap-mobile.png">
  <img src=".github/brand/overlap.png" width="100%" alt="At 360px the checkout button hides the quantity control and lint exits 1. After the fix both fit and lint exits 0.">
</picture>

```bash
vt lint http://localhost:3000/checkout --viewport 360x800 --rules overlap
```

## Quick start

Install Docker and get the [latest release](https://github.com/monforje/vt/releases/latest) for your platform. Put the extracted `vt` or `vt.exe` on your `PATH`, or use a package from the guides below.

[Debian / Ubuntu](docs/guides/debian.md) · [Nix](docs/guides/nix.md) · [macOS](docs/guides/macos.md) · [Windows](docs/guides/windows.md)

Run these commands with your app running at `http://localhost:3000`, or substitute its URL.

```bash
vt chrome install                 # Download Chrome Headless Shell once
vt snap http://localhost:3000     # Read the page as text
vt shot http://localhost:3000     # Save a screenshot and print its path
```

The first browser command builds the Docker image. Run `vt doctor` to check Docker, the image, and Chrome. The container supplies Node.js and Playwright, so you can use the same CLI from a shell, a script, or an agent.

## Agent setup

From the project root, install the [vt skill](skills/vt/SKILL.md) for Codex, OpenCode, or another client that reads `.agents/skills`.

```bash
vt setup --agent agents --project
```

This writes `.agents/skills/vt/SKILL.md` and the linked files in `references/`. Omit `--project` for a user install in `~/.agents/skills`. The agent needs `vt` on its `PATH` and permission to run Docker. Screenshots, checks, and browser flows work without MCP.

Try this prompt with your agent.

> “Check the settings page at 375px and 1440px in both themes. Show me a grid and flag anything that gets cut off.”

<details>
<summary>Claude Code, Cursor, Antigravity, and other install locations</summary>

Use `vt setup --agent claude`, or replace `claude` with `cursor`, `antigravity`, `codex`, or `opencode`. Plain `vt setup` detects local agent directories. Use `vt setup --agent all` to install to all supported locations.

The [Claude Code plugin](.claude-plugin/plugin.json) can also load the skill and connect [Chrome DevTools MCP](#live-devtools-sessions).

</details>

## What you can test

**Read the page first. Zoom in where it breaks.** Start with a text snapshot or layout report. If you need pixels, capture just the element that changed.

```bash
vt snap http://localhost:3000 --interactive
vt lint http://localhost:3000 --selector main --no-shot
vt shot http://localhost:3000 --selector main
vt grid http://localhost:3000 --viewports 375x667,1440x900 --themes light,dark
```

| Goal | Command | Result |
| --- | --- | --- |
| Inspect the page | `vt snap URL` | Accessibility tree, interactive elements with `--interactive`, or selectors with `--dom` |
| Find layout issues | `vt lint URL` | Overflow, clipping, overlaps, duplicate names, and contrast issues with annotated screenshots |
| Check accessibility | `vt a11y URL --impact serious` | Automated axe-core audit with affected elements |
| Compare screens | `vt grid URL` · `vt shot URL --matrix` | One grid or individual captures across viewports and themes in one login |
| Catch regressions | `vt check URL --name home` | Creates a baseline on the first run, then reports pixel differences and changed regions |
| Compare runs | `vt diff-run A latest` | Matched frames, new failed requests, and console errors |
| Replay a journey | `vt flow steps.yaml` | YAML or JSON steps for navigation, input, clicks, waits, and screenshots |
| Resume a flow | `vt session start draft` · `vt flow steps.yaml --session draft` | Keep the tab open for inspection and explicit continuation |
| Review results | `vt last --error` · `vt inspect ID --steps 5` | Failure details or the last five steps of a specific run |
| Make a guide | `vt guide steps.yaml -o guide.pdf` | PDF or HTML walkthrough with highlighted targets and captions |
| Rebuild a guide | `vt guide build layout.yaml --from-run ID -o guide.html` | Use [saved frames and markers](skills/vt/references/guide.md) without replaying the flow |
| Crop saved frames | `vt img batch crops.yaml` | Extract multiple regions in image pixels |
| Audit performance | `vt lh URL --min 90` | Lighthouse scores and screenshot |
| Test under load | `vt k6 run script.js` | HTTP and browser performance scenarios |
| Run a test suite | `vt pw test` | Playwright tests in the container |
| Debug interactively | `vt mcp` | Isolated Chrome DevTools session over stdio |

## Project setup and run results

Set a base URL in `vt.yaml` to use relative routes. Add viewport and theme defaults to reuse the same matrix across checks.

```yaml
base_url: http://localhost:3000
defaults:
  viewports: [375x667, 1440x900]
  themes: [light, dark]
```

```bash
vt shot /checkout --matrix
vt lint /checkout --selector main --no-shot
vt check /checkout --name checkout
```

**Every run leaves a trail.** Add `--json` to a browser command for a `vt/1` manifest with exit status, warnings, diagnostics, and artifact paths. Each run gets a directory under `.vt/runs/<id>/` with the manifest, frames, network and console logs, and failure artifacts when available.

<details>
<summary>Authentication, repeatable checks, and troubleshooting</summary>

- **Sign in once.** Configure an auth profile in `vt.yaml`. Use `vt login app` to save a session and `--auth app` to reuse it. A failed preflight can refresh the login before a flow starts. Once steps have run, vt leaves recovery to you. Use [actors](skills/vt/references/auth.md) to switch between isolated profiles in one flow. Captures only overwrite the stored session with `--save-auth`.
- **Scope checks.** Use `lint.ignore` for known noise. Pair scoped lint with `vt flow .vt/ui-smoke.yaml --strict` and record your project commands in `AGENTS.md`. Use `vt validate` and `vt schema` to check configs, flows, and manifests.
- **Choose one element.** Single-target actions and assertions require a unique match or an explicit zero-based `nth`. Check `failed.candidates` for suggested selectors. `expect_text` searches visible content and visible field values by default. Use `exact: true` for a full match.
- **Recover a flow.** Inspect the current tab with `vt session snap draft`. Check the server state before repeating a write, especially if `operations` reports `unknown`. Resume with `vt flow steps.yaml --session draft --from-step 10` and finish with `vt session stop draft`. Step numbers start at 1. Live sessions require `vt serve` and a project under your home directory.
- **Keep results together.** Use `vt flow steps.yaml --agent --group checkout` for a brief JSON result and `vt runs --group checkout` for history. Preview cleanup with `vt gc --group checkout --dry-run`. Omitting `--dry-run` removes all completed runs in that group by default.
- **Reuse the browser.** Use `vt serve` for a warm browser, `vt ps` to inspect jobs, and `vt gc` to clean up old runs and orphaned containers. Browser jobs have concurrency and resource limits.

</details>

## Platforms

| Platform | Status | Release target or package |
| --- | --- | --- |
| Linux x86_64 | **Ready** | `x86_64-unknown-linux-musl` · [Debian / Ubuntu](docs/guides/debian.md) also have an amd64 `.deb` |
| [NixOS / Nix](docs/guides/nix.md) | **Ready on x86_64 Linux** | `nix profile install github:monforje/vt` |
| Linux ARM64 | Preview | `aarch64-unknown-linux-musl` · requires amd64 emulation via QEMU/binfmt |
| [macOS](docs/guides/macos.md) | Preview | `x86_64-apple-darwin` or `aarch64-apple-darwin` · amd64 emulation on Apple Silicon |
| [Windows x64](docs/guides/windows.md) | Preview | `x86_64-pc-windows-msvc` · no Developer Mode required |

The CLI runs natively. The browser container uses **Linux amd64** on all platforms. On macOS and Windows, use Docker Desktop with Linux containers. Releases include `SHA256SUMS` and archives in `.tar.gz` format (`.zip` on Windows). The Release workflow also produces a `vt-release-bundle` for unreleased revisions. See [platform notes and Docker Desktop smoke tests](docs/next-updates/cross-platform_closed.md) for preview coverage.

<details>
<summary>Networking and file paths on Docker Desktop</summary>

Linux uses host networking. On macOS and Windows, Docker Desktop uses bridge networking. vt rewrites loopback addresses in direct capture URLs (including `goto` and `wait_http`) and in `BASE_URL` for `vt pw` and `vt k6`. Use `host.docker.internal` explicitly for MCP, hardcoded test URLs, and app redirects or requests that need to reach the host.

On Windows, `.vt/latest` is a text pointer. Use `run_dir` or the artifact paths in the output. `vt diff-run A latest` still works. For `vt serve`, keep the project under your home directory and make the project and Chrome cache accessible to Docker Desktop.

</details>

## Live DevTools sessions

Use `vt mcp` for interactive debugging and performance traces. Register the command `vt` with the argument `mcp` in your client's MCP settings. The [Claude Code configuration](.mcp.json) shows an example. CLI commands run independently and `vt serve` uses a separate browser.

<details>
<summary>Profiles, screenshot limits, privacy, and idle shutdown</summary>

- The default `--profile debug` includes navigation, page actions, console, network, and performance tracing. Inline screenshots fit within **1280×1600**. Use `--full-size-screenshots` for exact pixels or `--profile full` for the upstream tool catalog, including emulation and memory, and uncapped screenshots.
- Tabs, sign-in, and manual traces persist while connected. Set `VT_MCP_IDLE_SEC` in the client's MCP environment for automatic shutdown (default `0`, disabled). With a value of `300`, five idle minutes close the connection. Reconnect to start a new browser.
- With idle shutdown enabled, pending requests hold the session for up to `VT_MCP_PENDING_SEC` (default `300`). A running manual trace does not count as a pending request. Leave idle shutdown disabled for long pauses during traces.
- TLS verification stays on. Only use `--accept-insecure-certs` for a trusted test site. Usage statistics, CrUX, and upstream update checks are disabled. MCP mounts neither project files nor your host browser profile.
- Close or disable the server when done. `vt ps` lists MCP containers. `vt gc` can remove containers whose local vt owner died.

</details>

## How it works

The native Rust CLI embeds the Dockerfile, browser scripts, and agent skill. Docker mounts the cached Chrome Headless Shell read-only. CLI jobs also mount the project to write results.

```mermaid
flowchart LR
    Client["Coding agent<br/>or terminal"] --> CLI["vt CLI"]
    CLI --> Browser["Chrome in Docker"]
    Browser --> App["Your web app"]
    CLI --> Results[".vt/runs/"]
    style CLI fill:#ff5626,stroke:#151411,color:#151411
```

The [Docker image](cli/docker/Dockerfile) includes Playwright, Lighthouse, axe-core, k6, and chrome-devtools-mcp. The CLI keeps the browser cache and slot locks under `~/.cache/vibe-harness/`.

## Development and testing

```bash
cli/build.sh --test   # Rust unit tests in Docker
mise run test         # Unit, E2E, Playwright, k6, MCP, and acceptance tests
```

<details>
<summary>Closed reviews</summary>

- [Browser context, run manifests, and resource limits](docs/reviews/review-2026-11-18_closed.md)
- [UI audit, locator diagnostics, and scoped layout lint](docs/reviews/review-2026-12-07_closed.md)
- [Cross-platform builds and Docker Desktop smoke tests](docs/next-updates/cross-platform_closed.md)
- [Chrome DevTools MCP profiles, session lifecycle, and smoke tests](docs/reviews/review-2026-12-08-mcp_closed.md)

</details>

## License

[MIT](LICENSE)

<p align="center">
  <a href=".github/brand"><img src=".github/brand/icon.png" width="48" alt="vt brand assets"></a><br>
  <a href="https://github.com/monforje/vt/releases">Releases</a> &nbsp;·&nbsp;
  <a href="https://github.com/monforje/vt/actions/workflows/ci.yml">CI</a> &nbsp;·&nbsp;
  <a href=".github/brand">Brand assets</a>
</p>
