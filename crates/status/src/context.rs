use crate::system::SystemStatus;
use agents::{Provider, Snapshot};
use chrono::Local;
use rhai::{Array, Dynamic, Map};

#[derive(Debug, Clone)]
pub struct StatusContext {
    pub agents: Vec<AgentStatus>,
    pub system: SystemStatus,
}

#[derive(Debug, Clone)]
pub struct AgentStatus {
    pub name: String,
    pub active: i64,
    pub detail: String,
    pub windows: Vec<WindowStatus>,
}

#[derive(Debug, Clone)]
pub struct WindowStatus {
    pub name: String,
    pub used: f64,
    pub used_text: String,
    pub reset: String,
}

impl StatusContext {
    pub fn collect(snapshot: &Snapshot, system: SystemStatus) -> Self {
        let agents = Provider::ALL
            .into_iter()
            .map(|provider| agent_status(snapshot, provider))
            .collect();
        Self { agents, system }
    }

    pub fn to_dynamic(&self) -> Dynamic {
        let mut map = Map::new();
        let agents = self
            .agents
            .iter()
            .map(AgentStatus::to_dynamic)
            .collect::<Array>();
        map.insert("agents".into(), Dynamic::from(agents));
        map.insert("ipv6".into(), self.system.ipv6.clone().into());
        map.insert("wireless".into(), self.system.wireless.clone().into());
        map.insert("ethernet".into(), self.system.ethernet.clone().into());
        map.insert("battery".into(), self.system.battery.clone().into());
        map.insert("disk".into(), self.system.disk.clone().into());
        map.insert("load".into(), self.system.load.clone().into());
        map.insert("memory_used".into(), self.system.memory_used.clone().into());
        map.insert(
            "memory_available".into(),
            self.system.memory_available.clone().into(),
        );
        map.insert(
            "memory".into(),
            format!(
                "{} | {}",
                self.system.memory_used, self.system.memory_available
            )
            .into(),
        );
        map.insert("time".into(), self.system.time.clone().into());
        map.insert("ipv6_ok".into(), self.system.ipv6_ok.into());
        map.insert("wireless_ok".into(), self.system.wireless_ok.into());
        map.insert("ethernet_ok".into(), self.system.ethernet_ok.into());
        map.insert("load_value".into(), self.system.load_value.into());
        map.insert(
            "memory_available_gib".into(),
            self.system.memory_available_gib.into(),
        );
        Dynamic::from(map)
    }
}

impl AgentStatus {
    fn to_dynamic(&self) -> Dynamic {
        let mut map = Map::new();
        map.insert("name".into(), self.name.clone().into());
        map.insert("active".into(), self.active.into());
        map.insert("detail".into(), self.detail.clone().into());
        let windows = self
            .windows
            .iter()
            .map(WindowStatus::to_dynamic)
            .collect::<Array>();
        map.insert("windows".into(), Dynamic::from(windows));
        Dynamic::from(map)
    }
}

impl WindowStatus {
    fn to_dynamic(&self) -> Dynamic {
        let mut map = Map::new();
        map.insert("name".into(), self.name.clone().into());
        map.insert("used".into(), self.used.into());
        map.insert("used_text".into(), self.used_text.clone().into());
        map.insert("reset".into(), self.reset.clone().into());
        Dynamic::from(map)
    }
}

fn agent_status(snapshot: &Snapshot, provider: Provider) -> AgentStatus {
    let active = snapshot
        .sessions
        .iter()
        .filter(|session| session.provider == provider && session.state.is_active())
        .count() as i64;
    let usage = snapshot.usage_for(provider);
    let windows = usage
        .map(|usage| {
            usage
                .windows
                .iter()
                .map(|window| WindowStatus {
                    name: window.name.clone(),
                    used: window.used_percent,
                    used_text: format!("{:.0}%", window.used_percent),
                    reset: window
                        .resets_at
                        .map(|stamp| stamp.with_timezone(&Local).format("%m-%d %H:%M").to_string())
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    AgentStatus {
        name: provider.label().to_string(),
        active,
        detail: usage
            .and_then(|usage| usage.detail.clone())
            .unwrap_or_default(),
        windows,
    }
}
