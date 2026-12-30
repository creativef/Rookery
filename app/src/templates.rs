// Rookery — templates: a team (agents, the rooms they share, workflows) as
// one small file to keep or give to someone else. A template carries
// instructions and wiring only: no chats, no memories, no folders, no keys.
// Imported agents always start at Ask first.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::model::{App, Permission, Reasoning};
use crate::providers::Provider;

pub const VERSION: u32 = 1;

#[derive(Clone, Serialize, Deserialize)]
pub struct TAgent {
    pub name: String,
    pub handle: String,
    pub role: String,
    pub instructions: String,
    pub provider: Provider,
    #[serde(default)]
    pub model: String,
    pub reasoning: Reasoning,
    #[serde(default)]
    pub palette: usize,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub browser_on: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct TRoom {
    pub name: String,
    #[serde(default)]
    pub topic: String,
    /// Members by their place in `agents`.
    pub members: Vec<usize>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Template {
    pub rookery_template: u32,
    pub name: String,
    pub agents: Vec<TAgent>,
    #[serde(default)]
    pub rooms: Vec<TRoom>,
    /// Workflows as saved, with each step's agent given by its place in
    /// `agents` (and no past runs).
    #[serde(default)]
    pub workflows: Vec<Value>,
}

/// What an import brought in.
pub struct Added {
    pub agents: usize,
    pub rooms: usize,
    pub workflows: usize,
}

impl App {
    /// A template of the chosen agents, the rooms made only of them, and
    /// the workflows that use only them.
    pub fn make_template(&self, name: &str, agent_ids: &[u64]) -> Template {
        let place = |id: u64| agent_ids.iter().position(|a| *a == id);
        let agents = agent_ids
            .iter()
            .filter_map(|id| self.agent_by_id(*id))
            .map(|a| TAgent {
                name: a.name.clone(),
                handle: a.handle.clone(),
                role: a.role.clone(),
                instructions: crate::guard::scrub(&a.instructions).0,
                provider: a.provider,
                model: a.model.clone(),
                reasoning: a.reasoning,
                palette: a.palette,
                seed: a.seed,
                browser_on: a.browser_on,
            })
            .collect();
        let rooms = self
            .channels
            .iter()
            .filter(|r| !r.archived && !r.members.is_empty() && r.members.iter().all(|m| place(*m).is_some()))
            .map(|r| TRoom { name: r.name.clone(), topic: r.topic.clone(), members: r.members.iter().filter_map(|m| place(*m)).collect() })
            .collect();
        let workflows = self
            .flows
            .iter()
            .filter(|f| f.steps.iter().all(|s| s.agent_id.map_or(true, |a| place(a).is_some())))
            .filter_map(|f| {
                let mut f = f.clone();
                f.runs.clear();
                for s in &mut f.steps {
                    s.agent_id = s.agent_id.and_then(place).map(|p| p as u64);
                    s.text = crate::guard::scrub(&s.text).0;
                }
                serde_json::to_value(&f).ok()
            })
            .collect();
        Template { rookery_template: VERSION, name: name.to_string(), agents, rooms, workflows }
    }

    /// Add a template's team. Names already in use get a number; every
    /// agent starts at Ask first, in a fresh folder of its own.
    pub fn add_template(&mut self, t: &Template) -> Result<Added, String> {
        if t.rookery_template == 0 || t.rookery_template > VERSION {
            return Err("That template is from a newer Rookery. Update Rookery first.".into());
        }
        if t.agents.is_empty() || t.agents.len() > 20 {
            return Err("A template holds 1 to 20 agents.".into());
        }
        let keep_draft = self.draft.clone();
        let (keep_sel, keep_tab) = (self.selected, self.tab);
        let mut ids = Vec::new();
        for a in &t.agents {
            let mut name = a.name.trim().chars().take(40).collect::<String>();
            if name.is_empty() {
                name = "Newcomer".into();
            }
            let base = name.clone();
            let mut n = 2;
            while self.agents.iter().any(|x| x.name.eq_ignore_ascii_case(&name)) {
                name = format!("{base} {n}");
                n += 1;
            }
            let mut d = keep_draft.clone();
            d.name = name.clone();
            d.handle = format!("@{}", name.to_lowercase().replace(' ', "-"));
            d.role = a.role.chars().take(120).collect();
            d.instructions = crate::guard::scrub(&a.instructions).0.chars().take(20_000).collect();
            d.provider = a.provider;
            d.model = a.model.clone();
            d.reasoning = a.reasoning;
            d.permission = Permission::Ask;
            d.palette = a.palette;
            d.avatar_seed = a.seed;
            d.workspace = String::new();
            d.browser_on = a.browser_on;
            d.editing = None;
            self.draft = d;
            self.add_agent_from_draft();
            ids.push(self.agents.last().map(|x| x.id).unwrap_or(0));
        }
        self.draft = keep_draft;
        let mut rooms = 0;
        for r in &t.rooms {
            let members: Vec<u64> = r.members.iter().filter_map(|i| ids.get(*i).copied()).collect();
            if !members.is_empty() && self.new_room(&r.name, &r.topic, members).is_ok() {
                rooms += 1;
            }
        }
        let mut workflows = 0;
        for w in &t.workflows {
            let Ok(mut f) = serde_json::from_value::<crate::flow::Flow>(w.clone()) else { continue };
            f.runs.clear();
            for s in &mut f.steps {
                s.agent_id = s.agent_id.and_then(|p| ids.get(p as usize).copied());
            }
            self.seed_counter += 1;
            f.id = self.seed_counter + 70_000;
            self.flows.push(f);
            workflows += 1;
        }
        self.selected = keep_sel.min(self.agents.len().saturating_sub(1));
        self.tab = keep_tab;
        Ok(Added { agents: ids.len(), rooms, workflows })
    }
}

pub fn to_json(t: &Template) -> String {
    serde_json::to_string_pretty(t).unwrap_or_default()
}

pub fn from_json(s: &str) -> Result<Template, String> {
    serde_json::from_str(s).map_err(|_| "That isn't a Rookery template.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_carries_the_team_but_no_chat_memory_folder_or_key_and_comes_back_at_ask_first() {
        let mut app = App::demo();
        let a = app.agents[0].id;
        let b = app.agents[1].id;
        app.agents[0].instructions = "Be brief. Use key sk-ant-api03-abcdefghijklmnopqrstuv1234".into();
        app.agents[0].permission = Permission::Full;
        let t = app.make_template("Shop team", &[a, b]);
        let json = to_json(&t);
        assert!(!json.contains("sk-ant-api03"), "no key");
        assert!(!json.contains(&app.agents[0].workspace) || app.agents[0].workspace.is_empty(), "no folder");
        assert!(!json.contains("\"messages\"") && !json.contains("\"memories\""), "no chat or memory");
        let rooms_before = app.channels.len();
        let n = app.agents.len();
        let back = from_json(&json).unwrap();
        let added = app.add_template(&back).unwrap();
        assert_eq!(added.agents, 2);
        assert_eq!(app.agents.len(), n + 2);
        let new = &app.agents[n];
        assert!(new.permission == Permission::Ask, "imported agents start at Ask first");
        assert_ne!(new.name, app.agents[0].name, "a name already in use gets a number");
        assert!(new.instructions.starts_with("Be brief."));
        assert_eq!(app.channels.len(), rooms_before + added.rooms);
        assert!(from_json("{\"nope\":1}").is_err());
    }
}
