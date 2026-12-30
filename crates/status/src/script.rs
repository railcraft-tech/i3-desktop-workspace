use crate::context::StatusContext;
use crate::DEFAULT_SCRIPT;
use anyhow::{anyhow, Context, Result};
use rhai::{Dynamic, Engine, Map, Scope, AST};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub text: String,
    pub color: Option<String>,
    pub name: Option<String>,
    pub markup: Option<String>,
}

pub struct ScriptEngine {
    engine: Engine,
    explicit: bool,
    path: Option<PathBuf>,
    ast: AST,
    modified: Option<SystemTime>,
}

impl ScriptEngine {
    pub fn load(explicit: Option<&Path>) -> Result<Self> {
        let mut engine = Engine::new();
        engine.set_max_operations(200_000);
        engine.register_fn("template", template);
        let path = explicit.map(Path::to_path_buf).or_else(script_path);
        let (source, modified) = read_script(path.as_deref())?;
        let ast = compile(&engine, &source)?;
        Ok(Self {
            engine,
            explicit: explicit.is_some(),
            path,
            ast,
            modified,
        })
    }

    pub fn render(&mut self, context: &StatusContext) -> Result<Vec<Block>> {
        self.reload_if_changed()?;
        render_ast(&self.engine, &self.ast, context)
    }

    fn reload_if_changed(&mut self) -> Result<()> {
        if !self.explicit && self.path.is_none() {
            if let Some(path) = script_path() {
                self.replace_script(Some(path))?;
            }
            return Ok(());
        }
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        if !self.explicit && !path.is_file() {
            self.replace_script(script_path())?;
            return Ok(());
        }
        let modified = fs::metadata(&path).and_then(|meta| meta.modified()).ok();
        if modified != self.modified {
            self.replace_script(Some(path))?;
        }
        Ok(())
    }

    fn replace_script(&mut self, path: Option<PathBuf>) -> Result<()> {
        let (source, modified) = read_script(path.as_deref())?;
        self.ast = compile(&self.engine, &source)?;
        self.path = path;
        self.modified = modified;
        Ok(())
    }
}

pub fn script_path() -> Option<PathBuf> {
    let home = agents::home_dir().ok()?;
    let path = home.join(".config/i3-status-aibar/status.rhai");
    path.is_file().then_some(path)
}

pub fn render(engine: &Engine, source: &str, context: &StatusContext) -> Result<String> {
    Ok(blocks_to_line(&render_blocks(engine, source, context)?))
}

pub fn render_blocks(engine: &Engine, source: &str, context: &StatusContext) -> Result<Vec<Block>> {
    let ast = compile(engine, source)?;
    render_ast(engine, &ast, context)
}

fn compile(engine: &Engine, source: &str) -> Result<AST> {
    engine
        .compile(source)
        .map_err(|err| anyhow!("compile status script: {err}"))
}

fn render_ast(engine: &Engine, ast: &AST, context: &StatusContext) -> Result<Vec<Block>> {
    let mut scope = Scope::new();
    let value: Dynamic = engine
        .call_fn(&mut scope, ast, "render", (context.to_dynamic(),))
        .map_err(|err| anyhow!("render status script: {err}"))?;
    value_to_blocks(value)
}

pub fn blocks_to_line(blocks: &[Block]) -> String {
    blocks
        .iter()
        .map(plain_text)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" | ")
}

fn plain_text(block: &Block) -> String {
    if block.markup.as_deref() != Some("pango") {
        return block.text.clone();
    }
    let mut text = String::new();
    let mut in_tag = false;
    for ch in block.text.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn read_script(path: Option<&Path>) -> Result<(String, Option<SystemTime>)> {
    let Some(path) = path else {
        return Ok((DEFAULT_SCRIPT.to_string(), None));
    };
    let source = fs::read_to_string(path)
        .with_context(|| format!("read status script {}", path.display()))?;
    let modified = fs::metadata(path).and_then(|meta| meta.modified()).ok();
    Ok((source, modified))
}

fn value_to_blocks(value: Dynamic) -> Result<Vec<Block>> {
    if value.is_string() || value.is_map() {
        return Ok(block_from_value(value).into_iter().collect());
    }
    if value.is_array() {
        return Ok(value
            .into_array()
            .unwrap_or_default()
            .into_iter()
            .filter_map(block_from_value)
            .collect());
    }
    Err(anyhow!(
        "render(ctx) must return a string, a block map, or an array"
    ))
}

fn block_from_value(value: Dynamic) -> Option<Block> {
    if value.is_string() {
        let text = value.into_string().unwrap_or_default();
        return (!text.is_empty()).then_some(Block {
            text,
            color: None,
            name: None,
            markup: None,
        });
    }
    if value.is_map() {
        let map = value.try_cast::<Map>()?;
        let text = map_string(&map, "full_text")
            .or_else(|| map_string(&map, "text"))
            .unwrap_or_default();
        if text.is_empty() {
            return None;
        }
        return Some(Block {
            text,
            color: map_string(&map, "color").filter(|color| !color.is_empty()),
            name: map_string(&map, "name").filter(|name| !name.is_empty()),
            markup: map_string(&map, "markup").filter(|markup| !markup.is_empty()),
        });
    }
    let text = value.to_string();
    (!text.is_empty()).then_some(Block {
        text,
        color: None,
        name: None,
        markup: None,
    })
}

fn map_string(map: &Map, key: &str) -> Option<String> {
    map.get(key).map(|value| value.to_string())
}

fn template(text: &str, values: Map) -> String {
    let mut rendered = text.to_string();
    for (key, value) in values {
        rendered = rendered.replace(&format!("{{{key}}}"), &value.to_string());
    }
    rendered
}

#[cfg(test)]
mod tests {
    use super::{render, render_blocks, template};
    use crate::context::{AgentStatus, StatusContext, WindowStatus};
    use crate::system::SystemStatus;
    use crate::DEFAULT_SCRIPT;
    use rhai::{Engine, Map};

    fn engine() -> Engine {
        let mut engine = Engine::new();
        engine.register_fn("template", template);
        engine
    }

    #[test]
    fn default_script_keeps_i3status_tail_and_puts_agents_first() {
        let engine = engine();
        let context = StatusContext {
            agents: vec![AgentStatus {
                name: "Claude".into(),
                active: 2,
                detail: String::new(),
                windows: vec![WindowStatus {
                    name: "5 hours".into(),
                    used: 16.0,
                    used_text: "16%".into(),
                    reset: "12-30 18:50".into(),
                }],
            }],
            system: SystemStatus {
                ipv6: "no IPv6".into(),
                wireless: "W: down".into(),
                ethernet: "E: 192.168.1.139 (1000 Mbit/s)".into(),
                battery: "No battery".into(),
                disk: "6.4 GiB".into(),
                load: "19.61".into(),
                memory_used: "18.5 GiB".into(),
                memory_available: "12.9 GiB".into(),
                time: "2026-12-30 14:31:33".into(),
                ipv6_ok: false,
                wireless_ok: false,
                ethernet_ok: true,
                load_value: 19.61,
                memory_available_gib: 12.9,
            },
        };
        let line = render(&engine, DEFAULT_SCRIPT, &context).unwrap();
        assert_eq!(
            line,
            "Claude 5h(16%) 2 | no IPv6 | W: down | E: 192.168.1.139 (1000 Mbit/s) | No battery | 6.4 GiB | 19.61 | 18.5 GiB | 12.9 GiB | 2026-12-30 14:31:33"
        );
        let blocks = render_blocks(&engine, DEFAULT_SCRIPT, &context).unwrap();
        assert_eq!(blocks[0].markup.as_deref(), Some("pango"));
        assert!(blocks[0].text.contains("5h(<span foreground=\"#00FF00\">16%</span>)"));
        assert_eq!(blocks[1].color.as_deref(), Some("#FF0000"));
        assert_eq!(blocks[3].color.as_deref(), Some("#00FF00"));
        assert_eq!(blocks[6].color.as_deref(), Some("#FF0000"));
    }

    #[test]
    fn template_replaces_braces() {
        let mut values = Map::new();
        values.insert("name".into(), "Grok".into());
        values.insert("used".into(), "34%".into());
        assert_eq!(template("{name} {used}", values), "Grok 34%");
    }

    #[test]
    fn script_can_template_agent_fields() {
        let engine = engine();
        let context = StatusContext {
            agents: vec![AgentStatus {
                name: "Grok".into(),
                active: 1,
                detail: String::new(),
                windows: vec![WindowStatus {
                    name: "week".into(),
                    used: 34.0,
                    used_text: "34%".into(),
                    reset: "01-05 10:00".into(),
                }],
            }],
            system: SystemStatus {
                ipv6: "no IPv6".into(),
                wireless: "W: down".into(),
                ethernet: "E: down".into(),
                battery: "No battery".into(),
                disk: "6.4 GiB".into(),
                load: "1.00".into(),
                memory_used: "1.0 GiB".into(),
                memory_available: "2.0 GiB".into(),
                time: "2026-12-30 14:31:33".into(),
                ipv6_ok: false,
                wireless_ok: false,
                ethernet_ok: false,
                load_value: 1.0,
                memory_available_gib: 2.0,
            },
        };
        let source = r#"
            fn render(ctx) {
                let agent = ctx.agents[0];
                let window = agent.windows[0];
                template("{name} {used} {reset} {active}", #{
                    name: agent.name,
                    used: window.used_text,
                    reset: window.reset,
                    active: agent.active.to_string()
                })
            }
        "#;
        let line = render(&engine, source, &context).unwrap();
        assert_eq!(line, "Grok 34% 01-05 10:00 1");
    }
}
