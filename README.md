<div align="center">

# `vt` — The Best Plugin for Agent Visual Testing

**One CLI binary + Docker. Zero host browser mess. Built for every AI coding agent.**

[![Release](https://img.shields.io/github/v/release/monforje/vt?style=for-the-badge&logo=github&color=black)](https://github.com/monforje/vt/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/monforje/vt/ci.yml?style=for-the-badge&logo=githubactions&label=CI)](https://github.com/monforje/vt/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/Rust-Static%20musl-orange?style=for-the-badge&logo=rust)](cli/Cargo.toml)
[![Docker](https://img.shields.io/badge/Runtime-Docker-2496ED?style=for-the-badge&logo=docker&logoColor=white)](cli/docker/Dockerfile)
[![MCP](https://img.shields.io/badge/MCP-Optional%20DevTools-6e56cf?style=for-the-badge)](.mcp.json)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow?style=for-the-badge)](LICENSE)

[Quick Start](#-quick-start) · [Supported Agents](#-works-with-every-ai-agent) · [Platforms](#-platforms) · [Test Matrix](#-what-you-can-test) · [Architecture](#-how-it-works) · [Docker Desktop smoke test](docs/next-updates/cross-platform_closed.md)

</div>

---

## Why `vt`?

AI agents are blind to UI regressions unless you give them fast, token-efficient eyes.
`vt` gives **any** AI agent a complete browser testing lab inside a single CLI + Docker container:

- **CLI-first, not MCP-bloated** — all core workflows (`snap`, `lint`, `a11y`, `shot`, `grid`, `check`, `flow`, `guide`, `lh`, `k6`, `pw`) run as fast CLI commands without loading dozens of MCP tool schemas into context.
- **Zero host dependencies** — no Node, Python, Playwright, or system Chrome pollution. Just `vt` + Docker.
- **Token-efficient by design** — start cheap with `vt snap` (a11y/DOM text, ~100–500 tokens) and `vt lint`, then escalate to `vt shot`, `vt grid`, or `vt check` only when needed.
- **Warm browser mode (`vt serve`)** — keeps Chrome warm for 1.5–3× faster runs and auto-exits when idle.
- **Self-healing auth (`--auth`)** — detects expired sessions (401 / `/login` redirect), re-logs in via `vt.yaml` profile, and retries automatically.
- **Full-stack diagnostics** — every run saves `manifest.json`, `shots/`, `network.jsonl`, `console.jsonl`, `steps.jsonl`, and `error.png` under `.vt/runs/<id>/`.
- **Resource-safe for parallel agents** — global `VT_SLOTS` semaphore, memory/CPU/PID limits and orphan reaping (including MCP containers).

---

## 🖥 Platforms

| Platform | Status | Distribution | Notes |
|---|---|---|---|
| ![Linux](https://img.shields.io/badge/Linux%20x86__64-Supported-2ea44f?style=flat-square&logo=linux&logoColor=white) | **Ready** | Static `musl` `.tar.gz` | Works on any Linux distro with Docker |
| ![Debian](https://img.shields.io/badge/Debian%20%2F%20Ubuntu-Supported-A81D33?style=flat-square&logo=debian&logoColor=white) | **Ready** | `.deb` (`amd64`) | `sudo apt install ./vt_*_amd64.deb` |
| ![NixOS](https://img.shields.io/badge/NixOS%20%2F%20Nix-Supported-5277C3?style=flat-square&logo=nixos&logoColor=white) | **Ready** | `flake.nix` | `nix run github:monforje/vt` |
| macOS Intel / Apple Silicon | **Preview** | Native `.tar.gz` | Docker Desktop in Linux container mode; Apple Silicon runs the `linux/amd64` image under emulation |
| Windows x64 | **Preview** | Native `.zip` with `vt.exe` | Docker Desktop with Linux containers; no Developer Mode required |
| Linux ARM64 | **Preview** | Static `musl` `.tar.gz` | Docker must be able to run `linux/amd64` images (QEMU/binfmt) |

---

## 🤖 Works with Every AI Agent

`vt` is **agent-agnostic** and **CLI-first**. All you really need is the `vt` binary + `SKILL.md` (`vt setup`) — **no MCP server is required** for screenshots, layout lint, a11y, visual regression, flows, Lighthouse, or k6.

> **Optional MCP (`vt mcp`):** `chrome-devtools-mcp` is also bundled for the rare cases when an agent needs live step-by-step DevTools debugging or performance traces. Everything else runs faster and cheaper via the CLI.

| Agent | Skill Auto-Install (`vt setup`) | Optional MCP (`vt mcp`) |
|---|---|---|
| ![Claude Code](https://img.shields.io/badge/Claude%20Code-Supported-D97757?style=flat-square&logo=anthropic&logoColor=white) | `~/.claude/skills/vt/SKILL.md` | Optional (`.mcp.json` / `vt mcp`) |
| ![Antigravity](https://img.shields.io/badge/Antigravity-Supported-4285F4?style=flat-square&logo=google&logoColor=white) | `~/.gemini/antigravity/skills/vt/SKILL.md` | Optional (`vt mcp`) |
| ![Codex](https://img.shields.io/badge/OpenAI%20Codex-Supported-412991?style=flat-square&logo=openai&logoColor=white) | `~/.codex/skills/vt/SKILL.md` | Optional (`vt mcp`) |
| ![Cursor](https://img.shields.io/badge/Cursor-Supported-000000?style=flat-square) | `~/.cursor/skills/vt/SKILL.md` | Optional (`vt mcp`) |
| ![OpenCode](https://img.shields.io/badge/OpenCode-Supported-10b981?style=flat-square) | `~/.config/opencode/skills/vt/SKILL.md` | Optional (`vt mcp`) |
| ![Universal](https://img.shields.io/badge/Any%20Agent%20(.agents)-Supported-6366f1?style=flat-square) | `~/.agents/skills/vt/SKILL.md` | Optional (`vt mcp`) |

<details>
<summary>Optional: MCP config snippet (only needed for live step-by-step DevTools)</summary>

```json
{
  "mcpServers": {
    "chrome-devtools": {
      "command": "vt",
      "args": ["mcp"]
    }
  }
}
```

</details>

### Live DevTools sessions

- Enable this MCP only in clients/projects that need interactive debugging or Chrome performance traces. CLI workflows do not use it, and `vt serve` keeps a separate browser.
- `vt mcp` defaults to `--profile debug`: navigation, page actions, console, network and performance tracing, without the emulation or memory categories. Inline screenshots fit within **1280×1600**. Add `--full-size-screenshots` when exact pixels matter, or `--profile full` to restore the upstream tool catalog and uncapped screenshots.
- The browser session stays alive while the MCP connection is open, so tabs, sign-in and manual traces survive pauses. To release it automatically, set `VT_MCP_IDLE_SEC` in the client’s MCP environment (`0` by default; try `300` for a disposable session). Idle shutdown **closes the connection**: reconnect for a new browser. With idle enabled, unanswered requests hold the session for up to `VT_MCP_PENDING_SEC` (default `300`). A running manual trace is not an unanswered request; leave idle disabled if you need to pause before stopping a trace.
- TLS verification stays on; add `--accept-insecure-certs` only for a trusted test site. Usage statistics, CrUX and upstream update checks are disabled. No project files or host browser profile are mounted for MCP.
- Close or disable the MCP server in the client when done. `vt ps` lists MCP containers, and `vt gc` can remove containers whose local `vt` owner died.

[Closed Chrome DevTools MCP audit](docs/reviews/review-2026-12-08-mcp_closed.md)

---

## ⚡ Quick Start

### 1. Install `vt`

```bash
# Debian / Ubuntu (.deb)
sudo apt install ./vt_0.2.0_amd64.deb

# NixOS / Nix
nix profile install github:monforje/vt

# Any Linux x86_64 (tar.gz)
tar -xzf vt-0.2.0-x86_64-unknown-linux-musl.tar.gz && sudo install -m 755 vt /usr/local/bin/vt
```

For Linux ARM64 and macOS, pick the matching `.tar.gz` from [Releases](https://github.com/monforje/vt/releases) and put `vt` on `PATH`. On Windows, extract `vt.exe` from the `x86_64-pc-windows-msvc.zip` release asset and add that directory to `PATH`.

### 2. Initialize Browser & Agent Skills

```bash
vt chrome install   # Downloads chrome-headless-shell into ~/.cache/vibe-harness/
vt doctor           # Verifies Docker, image, and Chrome
vt setup            # Installs SKILL.md for detected agents (or: vt setup --agent all)
```

> The Docker image (`vibe-harness/vt`) builds automatically on first run. On macOS and Windows, `vt` uses Docker Desktop's bridge network: direct HTTP(S) capture URLs and `BASE_URL` with `localhost`, `127.0.0.1`, or `[::1]` map to `host.docker.internal`. Use `host.docker.internal` explicitly in MCP, URLs hardcoded in Playwright/k6 scripts, or application redirects. On Linux, `vt` keeps host networking.

---

## 📊 Token-Efficient Escalation & Test Matrix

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

## 🏗 How It Works

```mermaid
flowchart TB
    Agent["AI Agent<br/>(Claude / Antigravity / Codex / Cursor / OpenCode)"]
    CLI["vt CLI (Static Rust musl binary)<br/>Embedded Dockerfile, .cts, idle-wrap.cjs, SKILL.md"]
    Cache["~/.cache/vibe-harness/<br/>chrome-headless-shell + slot locks"]
    Docker["Docker Container (vibe-harness/vt)<br/>Node 24 · Playwright · Lighthouse · axe-core · k6 · chrome-devtools-mcp"]
    App["Target Web App<br/>(localhost / *.localhost / VPN / Docker network)"]

    Agent -->|"CLI commands or stdio MCP"| CLI
    CLI -->|"Mounts /opt/chrome:ro; project mount for CLI jobs only"| Docker
    Cache -->|"Mounted read-only"| Docker
    Docker -->|"host network / Docker Desktop bridge"| App
```

### Powered by Battle-Tested Engines (Inside Docker)

- **Playwright** `1.65.0` & `@playwright/test`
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

## 📄 License

[MIT](LICENSE)
