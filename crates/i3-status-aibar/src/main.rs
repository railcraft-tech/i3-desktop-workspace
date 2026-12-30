use anyhow::Result;
use serde_json::{json, Map, Value};
use status::{
    collect_system, load_snapshot, Block, ScriptEngine, Snapshot, StatusContext, AGENT_REFRESH_SECS,
    INTERVAL_SECS,
};
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

fn main() -> Result<()> {
    let mut once = false;
    let mut script = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--once" => once = true,
            "--script" => {
                let path = args
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("--script needs a path"))?;
                script = Some(PathBuf::from(path));
            }
            "--help" | "-h" => {
                println!("i3-status-aibar [--once] [--script PATH]");
                println!("Default script: built-in, or ~/.config/i3-status-aibar/status.rhai");
                return Ok(());
            }
            other => anyhow::bail!("unknown argument: {other}"),
        }
    }

    let i3bar = !io::stdout().is_terminal();
    let snapshot = Arc::new(Mutex::new(if once {
        load_snapshot()
    } else {
        Snapshot::default()
    }));
    if !once {
        let shared = Arc::clone(&snapshot);
        thread::spawn(move || loop {
            let fresh = load_snapshot();
            if let Ok(mut guard) = shared.lock() {
                *guard = fresh;
            }
            thread::sleep(Duration::from_secs(AGENT_REFRESH_SECS));
        });
    }

    let mut engine = ScriptEngine::load(script.as_deref())?;
    if i3bar {
        println!("{{\"version\":1}}");
        println!("[");
        io::stdout().flush()?;
    }
    let mut first = true;
    loop {
        let current = snapshot
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        let context = StatusContext::collect(&current, collect_system());
        let blocks = match engine.render(&context) {
            Ok(blocks) => blocks,
            Err(err) => vec![Block {
                text: format!("i3-status-aibar: {err}"),
                color: Some("#FF0000".into()),
                name: None,
                markup: None,
            }],
        };
        if i3bar {
            if !first {
                println!(",");
            }
            println!("{}", blocks_json(&blocks));
        } else {
            println!("{}", status::blocks_to_line(&blocks));
        }
        io::stdout().flush()?;
        first = false;
        if once {
            return Ok(());
        }
        thread::sleep(Duration::from_secs(INTERVAL_SECS));
    }
}

fn blocks_json(blocks: &[Block]) -> String {
    let items = blocks
        .iter()
        .map(|block| {
            let mut map = Map::new();
            map.insert("full_text".into(), Value::String(block.text.clone()));
            map.insert(
                "markup".into(),
                Value::String(block.markup.clone().unwrap_or_else(|| "none".into())),
            );
            if let Some(color) = &block.color {
                map.insert("color".into(), Value::String(color.clone()));
            }
            if let Some(name) = &block.name {
                map.insert("name".into(), Value::String(name.clone()));
            }
            Value::Object(map)
        })
        .collect::<Vec<_>>();
    json!(items).to_string()
}
