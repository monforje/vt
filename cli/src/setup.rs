//! Установка skill `vt` и вывод MCP-конфига для разных AI-агентов
//! (Claude Code, Antigravity, agy, FreeHand, Codex, Cursor, OpenCode, универсальный ~/.agents/skills).
use crate::docker::home;
use crate::errors::*;
use crate::util::{cwd, emit};
use anyhow::Result;
use clap::{Args, ValueEnum};
use serde_json::json;
use std::path::{Path, PathBuf};

pub const SKILL_MD: &str = include_str!("../../skills/vt/SKILL.md");

const REFERENCES: &[(&str, &str)] = &[
    ("auth.md", include_str!("../../skills/vt/references/auth.md")),
    ("selectors.md", include_str!("../../skills/vt/references/selectors.md")),
    ("flow.md", include_str!("../../skills/vt/references/flow.md")),
    ("troubleshooting.md", include_str!("../../skills/vt/references/troubleshooting.md")),
    ("screenshots.md", include_str!("../../skills/vt/references/screenshots.md")),
    ("guide.md", include_str!("../../skills/vt/references/guide.md")),
    ("performance.md", include_str!("../../skills/vt/references/performance.md")),
    ("mcp.md", include_str!("../../skills/vt/references/mcp.md")),
];

#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
pub enum Agent {
    Agents,
    Claude,
    Antigravity,
    Agy,
    Freehand,
    Codex,
    Cursor,
    Opencode,
    All,
}

#[derive(Args)]
pub struct SetupArgs {
    /// Агент, для которого установить skill (по умолчанию — автоопределение)
    #[arg(long, value_enum)]
    pub agent: Vec<Agent>,
    /// Установить в текущий проект вместо домашнего каталога
    #[arg(long)]
    pub project: bool,
    /// Только вывести SKILL.md в stdout
    #[arg(long)]
    pub print_skill: bool,
    #[arg(long)]
    pub json: bool,
}

struct Target {
    name: &'static str,
    probe: &'static str,
    user_rel: &'static str,
    project_rel: &'static str,
}

const TARGETS: &[Target] = &[
    Target { name: "agents",      probe: ".agents",             user_rel: ".agents/skills/vt/SKILL.md",             project_rel: ".agents/skills/vt/SKILL.md" },
    Target { name: "claude",      probe: ".claude",             user_rel: ".claude/skills/vt/SKILL.md",             project_rel: ".claude/skills/vt/SKILL.md" },
    Target { name: "antigravity", probe: ".gemini/antigravity", user_rel: ".gemini/antigravity/skills/vt/SKILL.md", project_rel: ".agent/skills/vt/SKILL.md" },
    Target { name: "agy",         probe: ".gemini/antigravity-cli", user_rel: ".gemini/config/skills/vt/SKILL.md", project_rel: ".agents/skills/vt/SKILL.md" },
    Target { name: "freehand",    probe: ".freehand",           user_rel: ".freehand/skills/vt/SKILL.md",           project_rel: ".freehand/skills/vt/SKILL.md" },
    Target { name: "codex",       probe: ".codex",              user_rel: ".codex/skills/vt/SKILL.md",              project_rel: ".codex/skills/vt/SKILL.md" },
    Target { name: "cursor",      probe: ".cursor",             user_rel: ".cursor/skills/vt/SKILL.md",             project_rel: ".cursor/skills/vt/SKILL.md" },
    Target { name: "opencode",    probe: ".config/opencode",    user_rel: ".config/opencode/skills/vt/SKILL.md",    project_rel: ".opencode/skills/vt/SKILL.md" },
];

fn agent_name(a: Agent) -> &'static str {
    match a {
        Agent::Agents => "agents",
        Agent::Claude => "claude",
        Agent::Antigravity => "antigravity",
        Agent::Agy => "agy",
        Agent::Freehand => "freehand",
        Agent::Codex => "codex",
        Agent::Cursor => "cursor",
        Agent::Opencode => "opencode",
        Agent::All => "all",
    }
}

fn select_targets(agents: &[Agent], home_dir: &Path, project: bool, base: &Path) -> Vec<(&'static str, PathBuf)> {
    let all = agents.contains(&Agent::All);
    let selected: Vec<&Target> = if all {
        TARGETS.iter().collect()
    } else if !agents.is_empty() {
        TARGETS.iter().filter(|t| agents.iter().any(|a| agent_name(*a) == t.name)).collect()
    } else {
        let mut found: Vec<&Target> = TARGETS.iter().filter(|t| home_dir.join(t.probe).exists()).collect();
        if found.is_empty() {
            // Универсальный каталог по умолчанию, если ни один агент не найден
            found.push(&TARGETS[0]);
        }
        found
    };
    selected.into_iter()
        .map(|t| (t.name, base.join(if project { t.project_rel } else { t.user_rel })))
        .collect()
}

pub fn run(a: SetupArgs) -> Result<i32> {
    if a.print_skill {
        out!("{SKILL_MD}");
        return Ok(0);
    }
    let home_dir = home();
    let base = if a.project { cwd() } else { home_dir.clone() };
    let targets = select_targets(&a.agent, &home_dir, a.project, &base);
    let mut installed = Vec::new();
    let mut written = std::collections::HashSet::new();
    for (name, path) in targets {
        if written.insert(path.clone()) {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| infra(format!("не могу создать {}: {e}", parent.display())))?;
            }
            let refs = path.with_file_name("references");
            std::fs::create_dir_all(&refs)?;
            for (file, contents) in REFERENCES { std::fs::write(refs.join(file), contents)?; }
            std::fs::write(&path, SKILL_MD).map_err(|e| infra(format!("не могу записать {}: {e}", path.display())))?;
        }
        installed.push(json!({"agent": name, "path": path.display().to_string()}));
    }
    let mcp = json!({
        "mcpServers": {
            "chrome-devtools": {
                "command": "vt",
                "args": ["mcp"]
            }
        }
    });
    if a.json {
        emit(&json!({"ok": true, "installed": installed, "mcp": mcp}), true);
    } else {
        outln!("Установлен skill vt:");
        for item in &installed {
            outln!("  ✓ {} -> {}", item["agent"].as_str().unwrap_or(""), item["path"].as_str().unwrap_or(""));
        }
        outln!("\nДля подключения chrome-devtools MCP в любом агенте добавьте в конфиг MCP:");
        outln!("{}", serde_json::to_string_pretty(&mcp)?);
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_embedded() {
        assert!(SKILL_MD.contains("name: vt"));
        for (file, contents) in REFERENCES {
            assert!(SKILL_MD.contains(&format!("(references/{file})")));
            assert!(!contents.trim().is_empty());
        }
    }

    #[test]
    fn agy_and_freehand_targets() {
        let h = Path::new("fake-home");
        let p = Path::new("fake-project");
        let agents = [Agent::Agy, Agent::Freehand];
        assert_eq!(select_targets(&agents, h, false, h), vec![
            ("agy", h.join(".gemini/config/skills/vt/SKILL.md")),
            ("freehand", h.join(".freehand/skills/vt/SKILL.md")),
        ]);
        assert_eq!(select_targets(&agents, h, true, p), vec![
            ("agy", p.join(".agents/skills/vt/SKILL.md")),
            ("freehand", p.join(".freehand/skills/vt/SKILL.md")),
        ]);
    }

    #[test]
    fn target_selection() {
        let h = Path::new("/tmp/fake-home");
        let p = Path::new("/tmp/fake-proj");
        let t = select_targets(&[Agent::Claude, Agent::Antigravity], h, true, p);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0], ("claude", p.join(".claude/skills/vt/SKILL.md")));
        assert_eq!(t[1], ("antigravity", p.join(".agent/skills/vt/SKILL.md")));

        let all = select_targets(&[Agent::All], h, false, h);
        assert_eq!(all.len(), TARGETS.len());
    }
}
