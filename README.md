<div align="center">

# `vt` — The Best Plugin for Agent Visual Testing

**One static binary + Docker. Zero host browser mess. Built for every AI coding agent.**

[![Release](https://img.shields.io/github/v/release/monforje/vt?style=for-the-badge&logo=github&color=black)](https://github.com/monforje/vt/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/monforje/vt/ci.yml?style=for-the-badge&logo=githubactions&label=CI)](https://github.com/monforje/vt/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/Rust-Static%20musl-orange?style=for-the-badge&logo=rust)](cli/Cargo.toml)
[![Docker](https://img.shields.io/badge/Runtime-Docker-2496ED?style=for-the-badge&logo=docker&logoColor=white)](cli/docker/Dockerfile)
[![MCP](https://img.shields.io/badge/MCP-chrome--devtools-6e56cf?style=for-the-badge)](.mcp.json)

[Quick Start](#-quick-start) · [Supported Agents](#-works-with-every-ai-agent) · [Platforms](#-platforms) · [Test Matrix](#-what-you-can-test) · [Architecture](#-how-it-works) · [Roadmap](docs/next-updates/cross-platform.md)

</div>

---

## Why `vt`?

AI agents are blind to UI regressions unless you give them fast, token-efficient eyes.
`vt` gives **any** AI agent a complete browser testing lab inside a single static CLI + Docker container:

- **Zero host dependencies** — no Node, Python, Playwright, or system Chrome pollution. Just `vt` + Docker.
- **Token-efficient by design** — start cheap with `vt snap` (a11y/DOM text, ~100–500 tokens) and `vt lint`, then escalate to `vt shot`, `vt grid`, or `vt check` only when needed.
- **Warm browser mode (`vt serve`)** — keeps Chrome warm for 1.5–3× faster runs and auto-exits when idle.
- **Self-healing auth (`--auth`)** — detects expired sessions (401 / `/login` redirect), re-logs in via `vt.yaml` profile, and retries automatically.
- **Full-stack diagnostics** — every run saves `manifest.json`, `shots/`, `network.jsonl`, `console.jsonl`, `steps.jsonl`, and `error.png` under `.vt/runs/<id>/`.
- **Resource-safe for parallel agents** — global `VT_SLOTS` semaphore, memory/CPU/PID limits, orphan reaping, and idle-killing MCP wrapper.

---

## 🖥 Platforms

| Platform | Status | Distribution | Notes |
|---|---|---|---|
| ![Linux](https://img.shields.io/badge/Linux%20x86__64-Supported-2ea44f?style=flat-square&logo=linux&logoColor=white) | **Ready** | Static `musl` `.tar.gz` | Works on any Linux distro with Docker |
| ![Debian](https://img.shields.io/badge/Debian%20%2F%20Ubuntu-Supported-A81D33?style=flat-square&logo=debian&logoColor=white) | **Ready** | `.deb` (`amd64`) | `sudo apt install ./vt_*_amd64.deb` |
| ![NixOS](https://img.shields.io/badge/NixOS%20%2F%20Nix-Supported-5277C3?style=flat-square&logo=nixos&logoColor=white) | **Ready** | `flake.nix` | `nix run github:monforje/vt` |
| ![macOS](https://img.shields.io/badge/macOS%20(Darwin)-Roadmap-lightgrey?style=flat-square&logo=apple&logoColor=white) | **Planned** | — | See [cross-platform roadmap](docs/next-updates/cross-platform.md) |
| ![Windows](https://img.shields.io/badge/Windows-Roadmap-lightgrey?style=flat-square&logo=windows&logoColor=white) | **Planned** | — | See [cross-platform roadmap](docs/next-updates/cross-platform.md) |
| ![ARM64](https://img.shields.io/badge/ARM64%20(aarch64)-Roadmap-lightgrey?style=flat-square&logo=arm&logoColor=white) | **Planned** | — | See [cross-platform roadmap](docs/next-updates/cross-platform.md) |

---

## 🤖 Works with Every AI Agent

`vt` is **agent-agnostic**. One command (`vt setup`) installs the `SKILL.md` for your agents, and `vt mcp` exposes `chrome-devtools-mcp` over standard stdio with zero agent-specific env vars.

| Agent | Skill Auto-Install (`vt setup`) | MCP (`vt mcp`) |
|---|---|---|
| ![Claude Code](https://img.shields.io/badge/Claude%20Code-Supported-D97757?style=flat-square&logo=anthropic&logoColor=white) | `~/.claude/skills/vt/SKILL.md` | ✅ `.mcp.json` / `vt mcp` |
| ![Antigravity](https://img.shields.io/badge/Antigravity-Supported-4285F4?style=flat-square&logo=google&logoColor=white) | `~/.gemini/antigravity/skills/vt/SKILL.md` | ✅ `vt mcp` |
| ![Codex](https://img.shields.io/badge/OpenAI%20Codex-Supported-412991?style=flat-square&logo=openai&logoColor=white) | `~/.codex/skills/vt/SKILL.md` | ✅ `vt mcp` |
| ![Cursor](https://img.shields.io/badge/Cursor-Supported-000000?style=flat-square) | `~/.cursor/skills/vt/SKILL.md` | ✅ `vt mcp` |
| ![OpenCode](https://img.shields.io/badge/OpenCode-Supported-10b981?style=flat-square) | `~/.config/opencode/skills/vt/SKILL.md` | ✅ `vt mcp` |
| ![Universal](https://img.shields.io/badge/Any%20Agent%20(.agents)-Supported-6366f1?style=flat-square) | `~/.agents/skills/vt/SKILL.md` | ✅ `vt mcp` |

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

### 2. Initialize Browser & Agent Skills

```bash
vt chrome install   # Downloads chrome-headless-shell into ~/.cache/vibe-harness/
vt doctor           # Verifies Docker, image, and Chrome
vt setup            # Installs SKILL.md for detected agents (or: vt setup --agent all)
```

> The Docker image (`vibe-harness/vt`) builds automatically on first run.

---

## 📊 Coverage & Test Capabilities

`vt` covers the entire frontend verification pyramid — from 100-token DOM snapshots to full load testing:

```mermaid
flowchart LR
    A["1. Cheap Text Checks<br/>vt snap / vt lint / vt a11y"] --> B["2. Visual Inspection<br/>vt shot / vt grid / --matrix"]
    B --> C["3. Regression & Diffs<br/>vt check / vt diff-run / vt diff"]
    C --> D["4. E2E Flows & Docs<br/>vt flow / vt guide (PDF/HTML)"]
    D --> E["5. Perf, Load & Live Debug<br/>vt lh / vt k6 / vt pw / vt mcp"]
```

### Testing & Verification Matrix

```mermaid
xychart-beta
    title "vt Coverage Across Verification Layers (%)"
    x-axis ["DOM/A11y", "Layout Lint", "Responsive Matrix", "Visual Diff", "Auth Flows", "Perf (LH)", "Load (k6)", "Live MCP"]
    y-axis "Built-in Automation (%)" 0 --> 100
    bar [100, 100, 100, 100, 100, 100, 100, 100]
```

| Layer | Command | What It Checks / Produces |
|---|---|---|
| **Text & A11y Tree** | `vt snap URL [--interactive] [--dom]` | Compact accessibility tree or DOM selectors (~100–500 tokens) |
| **Layout Linting** | `vt lint URL [--rules contrast,overlap]` | Overflow, clipping, overlaps, duplicate names, contrast (`exit 1` on fail) |
| **WCAG Accessibility** | `vt a11y URL [--impact serious\|critical]` | Automated `axe-core` audit (`wcag2aa` etc.) |
| **Screenshots & Matrix** | `vt shot URL --matrix` / `vt grid URL` | Full-page, element crops, or `viewports × themes` matrix in one auth pass |
| **Visual Regression** | `vt check URL --name home` | Pixel diff against baselines + region bounding boxes |
| **Run-to-Run Diff** | `vt diff-run <A> <B>` | Compares frames by name, new failed network requests, and console errors |
| **Multi-Step Scenarios** | `vt flow steps.yaml [--auth app]` | YAML/JSON user journeys (`goto`, `fill`, `click`, `wait_for`, `shot`, plugins) |
| **Auto-Generated Guides** | `vt guide steps.yaml -o guide.pdf` | Step-by-step PDF/HTML documentation with highlighted targets & captions |
| **Lighthouse Audits** | `vt lh URL --min 90` | Performance, Accessibility, Best Practices, SEO scores + screenshot |
| **Load & Browser Perf** | `vt k6 run script.js` | `k6` HTTP load tests & browser-level performance scenarios |
| **Full Playwright** | `vt pw test` | Runs your existing Playwright test suite inside the container |
| **Live Step Debugging** | `vt mcp` | `chrome-devtools-mcp` over stdio with idle auto-kill (`idle-wrap.cjs`) |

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
    CLI -->|"Mounts /opt/chrome:ro + /work"| Docker
    Cache -->|"Mounted read-only"| Docker
    Docker -->|"--network host"| App
```

### Powered by Battle-Tested Engines (Inside Docker)

- **Playwright** `1.65.0` & `@playwright/test`
- **Lighthouse** `13.6.0`
- **chrome-devtools-mcp** `1.12.0` (wrapped with `idle-wrap.cjs` to free RAM/CPU after idle)
- **k6** `2.3.0` (with browser module)
- **axe-core** `4.10.3`

---

## 🛠 Development & Testing

```bash
# Run Rust unit tests (29 tests, inside Docker rust:alpine)
cli/build.sh --test

# Run full test suite via mise (unit, E2E, Playwright, k6, MCP, acceptance)
mise run test
```

## 📄 License

MIT
