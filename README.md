<div align="center">

# `vt` — Visual Testing for Coding Agents

**One CLI + Docker for screenshots, UI checks, and browser flows. Use it with Codex, OpenCode, Claude Code, or directly from the terminal.**

[![Release](https://img.shields.io/github/v/release/monforje/vt?style=for-the-badge&logo=github&color=black)](https://github.com/monforje/vt/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/monforje/vt/ci.yml?style=for-the-badge&logo=githubactions&label=CI)](https://github.com/monforje/vt/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/Rust-Static%20musl-orange?style=for-the-badge&logo=rust)](cli/Cargo.toml)
[![Docker](https://img.shields.io/badge/Runtime-Docker-2496ED?style=for-the-badge&logo=docker&logoColor=white)](cli/docker/Dockerfile)
[![MCP](https://img.shields.io/badge/MCP-Optional%20DevTools-6e56cf?style=for-the-badge)](.mcp.json)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow?style=for-the-badge)](LICENSE)

[Quick Start](#quick-start) · [Agent Setup](#agent-setup) · [Platforms](#platforms) · [What You Can Test](#what-you-can-test) · [DevTools MCP](#live-devtools-sessions) · [Architecture](#how-it-works)

</div>

---

## Quick Start

Install Docker, download the archive for your OS from [GitHub Releases](https://github.com/monforje/vt/releases), and put the extracted `vt` (or `vt.exe`) on `PATH`. Follow the install guide for [Nix](docs/guides/nix.md), [Windows](docs/guides/windows.md), [macOS](docs/guides/macos.md), or [Debian / Ubuntu](docs/guides/debian.md). See [Platforms](#platforms) for target names and runtime requirements.

```bash
vt doctor                            # Checks Docker and the image (Chrome is bundled in it)
vt snap http://localhost:3000        # Text snapshot of your running app
vt shot http://localhost:3000        # Screenshot; prints the artifact path
```

`vt` builds its Docker image as needed. Chrome Headless Shell ships inside the image, so there is nothing else to install: no system Chrome, Node.js, Playwright or `vt chrome install`. The same commands work from a terminal, a script, or an agent with shell access.

## Agent Setup

**Codex, OpenCode, and other clients that discover Agent Skills in `.agents/skills` can use the same skill.** No Claude Code plugin or MCP setup is required for screenshots, layout checks, or flows.

```bash
vt setup --agent agents --project   # .agents/skills/vt/SKILL.md in this project
vt setup --agent agents             # ~/.agents/skills/vt/SKILL.md for this user
```

Choose the project install to share the skill with the team, or the user install to keep it available across projects. The [skill](skills/vt/SKILL.md) tells the agent when to run `vt` and where to find the results; `vt` still needs to be on the agent's `PATH`, and the agent needs permission to run it with Docker. Try asking: “Check this page at mobile width with `vt` and show me the screenshot.”

For client-specific skill directories, use `vt setup --agent claude`, `--agent antigravity`, `--agent codex`, `--agent cursor`, or `--agent opencode`. Plain `vt setup` detects local agent directories; `vt setup --agent all` installs to all supported locations. The [Claude Code plugin](.claude-plugin/plugin.json) is another optional way to load the skill and connect DevTools.

## Platforms

| Platform | Status | Release target / package |
|---|---|---|
| Linux x86_64 | **Ready** | `x86_64-unknown-linux-musl` (`.tar.gz`); Debian/Ubuntu also have an `amd64` `.deb` (`sudo apt install ./vt_VERSION_amd64.deb` (replace `VERSION`)) |
| NixOS / Nix | **Ready on x86_64 Linux** | `nix profile install github:monforje/vt` |
| Linux ARM64 | **Preview** | `aarch64-unknown-linux-musl` (`.tar.gz`); requires amd64 emulation via QEMU/binfmt |
| macOS Intel / Apple Silicon | **Preview** | `x86_64-apple-darwin` / `aarch64-apple-darwin` (`.tar.gz`); Docker Desktop with Linux containers, plus amd64 emulation on Apple Silicon |
| Windows x64 | **Preview** | `x86_64-pc-windows-msvc` (`.zip`); Docker Desktop with Linux containers, no Developer Mode required |

The CLI is built natively for each release target, but the browser container is **`linux/amd64`** on every platform. Releases include `SHA256SUMS`. For an unreleased revision, the Release workflow also produces a `vt-release-bundle` artifact. The preview targets have CI builds; see the [platform notes and Docker Desktop smoke tests](docs/next-updates/cross-platform_closed.md) for host validation.

- **Networking:** Linux uses host networking. On macOS/Windows, Docker Desktop uses bridge networking. `vt` rewrites loopback addresses in direct capture URLs (including `goto` and `wait_http`) and in `BASE_URL` for `vt pw` / `vt k6`. Use `host.docker.internal` explicitly for MCP, hardcoded test URLs, and app redirects or requests that must reach the host.
- **Files:** On Windows, `.vt/latest` is a text pointer, not a symlink. Use `run_dir` or the artifact paths from the output; `vt diff-run A latest` still works. For `vt serve`, keep the project under your home directory and make the project accessible to Docker Desktop.

## What You Can Test

`vt` is designed around a **cheap-first escalation ladder** — agents start with 100–500 token text checks and only spend image tokens when needed:

```mermaid
flowchart LR
    T1["1. Text & Lint<br/>~100-500 tokens<br/>vt snap / vt lint / vt a11y"]
    T2["2. Targeted Visuals<br/>~300-1500 tokens<br/>vt shot --selector / vt grid"]
    T3["3. Regression & Flows<br/>vt check / vt diff-run<br/>vt flow / vt guide"]
    T4["4. Perf, Load & Debug<br/>vt lh / vt k6 / vt pw<br/>vt mcp (optional)"]
    T1 --> T2 --> T3 --> T4
```

| Layer | Command | What It Checks / Produces |
|---|---|---|
| **Text & A11y Tree** | `vt snap URL [--interactive] [--dom]` | Compact accessibility tree or DOM selectors (~100–500 tokens) |
| **Layout Linting** | `vt lint URL [--selector CSS] [--rules contrast,overlap]` | Overflow, clipping, overlaps, duplicate names, contrast (`exit 1` on fail) |
| **WCAG Accessibility** | `vt a11y URL [--impact serious\|critical]` | Automated `axe-core` audit (`wcag2aa` etc.) |
| **Screenshots & Matrix** | `vt shot URL --matrix` / `vt grid URL` | Full-page, element crops, or `viewports × themes` matrix in one auth pass |
| **Visual Regression** | `vt check URL --name home` | Pixel diff against baselines + region bounding boxes |
| **Run-to-Run Diff** | `vt diff-run <A> <B>` | Compares frames by name, new failed network requests, and console errors |
| **Multi-Step Scenarios** | `vt flow steps.yaml [--auth app]` | YAML/JSON user journeys (`goto`, `fill`, `click`, `wait_for`, `shot`, plugins) |
| **Auto-Generated Guides** | `vt guide steps.yaml -o guide.pdf` | Step-by-step PDF/HTML documentation with highlighted targets & captions |
| **Lighthouse Audits** | `vt lh URL --min 90` | Performance, Accessibility, Best Practices, SEO scores + screenshot |
| **Load & Browser Perf** | `vt k6 run script.js` | `k6` HTTP load tests & browser-level performance scenarios |
| **Full Playwright** | `vt pw test` | Runs your existing Playwright test suite inside the container |
| **Live Step Debugging** *(optional)* | `vt mcp` | `chrome-devtools-mcp` over stdio with an isolated browser and opt-in idle shutdown |

---

## Live DevTools sessions

`vt mcp` is an optional stdio server for interactive Chrome DevTools, not a requirement for `vt` commands. Register `vt` with the argument `mcp` in your client's MCP settings; the config format depends on the client. The Claude Code plugin comes with a [`.mcp.json`](.mcp.json) for this.

- Enable this MCP only in clients/projects that need interactive debugging or Chrome performance traces. CLI workflows do not use it, and `vt serve` keeps a separate browser.
- `vt mcp` defaults to `--profile debug`: navigation, page actions, console, network and performance tracing, without the emulation or memory categories. Inline screenshots fit within **1280×1600**. Add `--full-size-screenshots` when exact pixels matter, or `--profile full` to restore the upstream tool catalog and uncapped screenshots.
- The browser session stays alive while the MCP connection is open, so tabs, sign-in and manual traces survive pauses. To release it automatically, set `VT_MCP_IDLE_SEC` in the client’s MCP environment (`0` by default; try `300` for a disposable session). Idle shutdown **closes the connection**: reconnect for a new browser. With idle enabled, unanswered requests hold the session for up to `VT_MCP_PENDING_SEC` (default `300`). A running manual trace is not an unanswered request; leave idle disabled if you need to pause before stopping a trace.
- TLS verification stays on; add `--accept-insecure-certs` only for a trusted test site. Usage statistics, CrUX and upstream update checks are disabled. No project files or host browser profile are mounted for MCP.
- Close or disable the MCP server in the client when done. `vt ps` lists MCP containers, and `vt gc` can remove containers whose local `vt` owner died.

---

## Project Setup and Run Results

- **Configure once in `vt.yaml`.** Set a base URL for relative routes, defaults for viewport and theme, readiness checks, and auth profiles. `vt login app` stores a session for `--auth app`; `vt` can re-login and retry when a profile is configured and its credentials are available. Capture commands don't overwrite the stored session unless you pass `--save-auth`.
- **Check just what changed.** Use `vt lint /settings --selector main --no-shot` to scope layout checks; keep known noise out with targeted `lint.ignore` entries. For a repeatable UI gate, pair a scoped lint check with `vt flow .vt/ui-smoke.yaml --strict` and put the project commands in `AGENTS.md`.
- **Debug failed steps without guessing.** `click` and `wait_for` report ambiguous matches and support zero-based `nth` and text with non-breaking spaces. Click diagnostics can show which element intercepted the click. `visible_on_page` prioritizes the active dialog and `main`; `vt snap` flags inner scrolling containers.
- **Read one result per run.** `--json` on browser jobs emits a `vt/1` manifest with the exit status, warnings, diagnostics, and artifact paths. `.vt/runs/<id>/` keeps each run's manifest, captured frames, network/console logs, and failure artifacts when available. Use `vt validate` and `vt schema` for configs, flows, and manifests.
- **Keep repeated checks fast.** Use `vt serve` for a warm browser, `vt ps` to inspect active jobs, and `vt gc` to clean up old runs and orphaned containers. Browser jobs have concurrency and resource limits.

## How It Works

```mermaid
flowchart TB
    Agent["AI Agent<br/>(Claude / Antigravity / Codex / Cursor / OpenCode)"]
    CLI["vt CLI (Native Rust binary)<br/>Embedded Dockerfile, .cts, idle-wrap.cjs, SKILL.md"]
    Cache["~/.cache/vibe-harness/<br/>build and slot locks"]
    Docker["Docker Container (vibe-harness/vt)<br/>Node 24 · Playwright · Chrome Headless Shell · Lighthouse · axe-core · k6 · chrome-devtools-mcp"]
    App["Target Web App<br/>(localhost / *.localhost / VPN / Docker network)"]

    Agent -->|"CLI commands or stdio MCP"| CLI
    CLI -->|"Project mount for CLI jobs only"| Docker
    Cache -.->|"Parallel job limit"| CLI
    Docker -->|"host network / Docker Desktop bridge"| App
```

### Powered by Battle-Tested Engines (Inside Docker)

- **Playwright** `1.65.0` & `@playwright/test`, with its matching **Chrome Headless Shell** baked into the image
- **Lighthouse** `13.6.0`
- **chrome-devtools-mcp** `1.12.0` (runs directly by default; optional idle shutdown)
- **k6** `2.3.0` (with browser module)
- **axe-core** `4.10.3`

---

## 🛠 Development & Testing

```bash
# Run Rust unit tests (inside Docker rust:alpine)
cli/build.sh --test

# Run full test suite via mise (unit, E2E, Playwright, k6, MCP, acceptance)
mise run test
```

### Closed reviews

- [Browser context, run manifests, and resource limits](docs/reviews/review-2026-11-18_closed.md)
- [UI audit: locator diagnostics and scoped layout lint](docs/reviews/review-2026-12-07_closed.md)
- [Cross-platform builds and Docker Desktop smoke tests](docs/next-updates/cross-platform_closed.md)
- [Chrome DevTools MCP profiles, session lifecycle, and smoke tests](docs/reviews/review-2026-12-08-mcp_closed.md)

## License

[MIT](LICENSE)
