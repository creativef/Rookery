//! Whether the team suits the plan, from what Rookery knows itself: each
//! agent's model, role and browser, and the lines it has. Never from what an
//! agent says of itself. These are remarks: they never stop the start, and
//! nothing changes until the person presses the step that puts it right.

use crate::model::App;
use crate::projects::*;
use crate::providers::Provider;

/// The most that are shown at once.
pub const SHOWN: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Grade {
    /// Made to be quick and cheap.
    Light,
    Strong,
    /// Rookery doesn't know this one, or the engine picks it.
    Unknown,
}

/// What a model's own name says. Anything it doesn't say is unknown.
pub fn grade(model: &str) -> Grade {
    let id = model.to_lowercase();
    let mut words = id.split(|c: char| !c.is_ascii_alphanumeric());
    const LIGHT: [&str; 7] = ["haiku", "mini", "nano", "flash", "lite", "tiny", "small"];
    const STRONG: [&str; 5] = ["opus", "sonnet", "fable", "astra", "sol"];
    let few = |w: &str| w.strip_suffix('b').and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| n <= 14);
    if words.clone().any(|w| LIGHT.contains(&w) || few(w)) {
        Grade::Light
    } else if words.any(|w| STRONG.contains(&w)) {
        Grade::Strong
    } else {
        Grade::Unknown
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Fix {
    Model { id: String, label: String },
    /// Someone else builds, or tests, those lines.
    Build(u64),
    Test(u64),
    /// Draft an agent who only tests: it's made when the person says so.
    Draft,
    Browser,
    Nothing,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Fit {
    /// The facts it rests on: other facts make it a new remark.
    pub key: String,
    pub agent: u64,
    pub items: Vec<u32>,
    pub text: String,
    pub fix: Fix,
}

fn tests_by_role(role: &str) -> bool {
    let r = role.to_lowercase();
    ["test", "check", "review", "quality", "proof", "audit", "verif", "inspect"].iter().any(|w| r.contains(w)) || r.split(|c: char| !c.is_alphanumeric()).any(|w| w == "qa")
}

impl App {
    /// "Haiku 5.5", or what the person typed.
    fn model_of(&self, agent: u64) -> String {
        self.agent_by_id(agent).map(|a| self.model_label(a.provider, &a.model)).unwrap_or_default()
    }
    /// For whoever plans, and on the team page: what it runs on.
    pub(crate) fn runs_on(&self, agent: u64) -> String {
        let g = self.agent_by_id(agent).map(|a| grade(&a.model)).unwrap_or(Grade::Unknown);
        format!("{}{}", self.model_of(agent), match g {
            Grade::Light => ", a light model",
            Grade::Strong => "",
            Grade::Unknown => ", strength unknown",
        })
    }

    fn better_model(&self, agent: u64) -> Option<(String, String)> {
        let list = match self.agent_by_id(agent)?.provider {
            Provider::Claude => crate::catalog::claude_models(),
            Provider::Codex => crate::catalog::codex_models(),
            // which of a provider's many models to pay for isn't Rookery's to guess
            _ => return None,
        };
        list.into_iter().find(|m| grade(&m.id) == Grade::Strong).map(|m| (m.id, m.label))
    }

    /// Someone whose role is testing and who builds none of these lines.
    fn better_tester(&self, p: &Project, not: u64, items: &[u32]) -> Fix {
        let builds = |a: u64| p.items.iter().any(|i| i.builder == a && (items.contains(&i.n) || items.iter().any(|n| p.item(*n).is_some_and(|x| x.full))) && !i.full);
        let fits = |a: &&crate::model::Agent| !a.archived && a.provider.is_real() && a.id != p.chief && a.id != not && tests_by_role(&a.role) && !builds(a.id);
        let on = self.agents.iter().filter(fits).find(|a| p.member(a.id).is_some());
        let free = p.over_by(1) == 0;
        match on.or_else(|| self.agents.iter().filter(fits).find(|_| free)) {
            Some(a) => Fix::Test(a.id),
            None if p.hires.iter().any(|h| h.tests) => Fix::Nothing,
            None => Fix::Draft,
        }
    }

    /// What doesn't suit this plan, the most important first.
    pub fn fits(&self, p: &Project) -> Vec<Fit> {
        let mut out: Vec<Fit> = Vec::new();
        let live = || p.items.iter().filter(|i| i.st != St::LeftOut);
        let many = |n: usize| if n == 1 { "a line".to_string() } else { format!("{n} lines") };
        for m in &p.team {
            let Some(a) = self.agent_by_id(m.agent) else { continue };
            let name = &a.name;
            let mut add = |kind: &str, items: Vec<u32>, facts: &str, text: String, fix: Fix| {
                let key = format!("{kind}/{}/{facts}/{items:?}", a.id);
                if !items.is_empty() && !p.fit_ok.contains(&key) {
                    out.push(Fit { key, agent: a.id, items, text, fix });
                }
            };
            // the hardest part on a light model
            let first: Vec<u32> = live().filter(|i| !i.full && i.builder == a.id && (!p.staged() || i.stage == 1)).map(|i| i.n).collect();
            if grade(&a.model) == Grade::Light {
                let fix = match self.better_model(a.id) {
                    Some((id, label)) => Fix::Model { id, label },
                    None => p.team.iter().find(|o| o.builds && o.agent != a.id && self.agent_by_id(o.agent).is_some_and(|x| grade(&x.model) == Grade::Strong) && !live().any(|i| first.contains(&i.n) && i.tester == o.agent)).map(|o| Fix::Build(o.agent)).unwrap_or(Fix::Nothing),
                };
                let what = if p.staged() { "stage 1, the riskiest part," } else { "this project" };
                add("0light", first, &a.model, format!("{name} builds {what} on {}. That's a light model, made to be quick and cheap.", self.model_of(a.id)), fix);
            }
            // nobody else looks at the whole
            let own: Vec<u32> = live().filter(|i| i.tester == a.id && !i.judge && (i.builder == a.id && !i.full || i.full && live().any(|x| !x.full && x.builder == a.id))).map(|i| i.n).collect();
            if !own.is_empty() {
                let fix = self.better_tester(p, a.id, &own);
                add("1own", own, "", format!("{name} also tests work it built itself, so nobody else would notice its mistakes."), fix);
            }
            // a tester by plan, not by role
            let tests: Vec<u32> = live().filter(|i| i.tester == a.id && !i.judge && !i.by_reading).map(|i| i.n).collect();
            if !tests_by_role(&a.role) && !tests.is_empty() {
                let fix = self.better_tester(p, a.id, &tests);
                let role = if a.role.trim().is_empty() { "It has no role that says so.".to_string() } else { format!("Its role is \u{201c}{}\u{201d}.", crate::truncate(a.role.trim(), 60)) };
                add("2role", tests.clone(), &a.role, format!("{name} tests {}, and testing isn't what it's for. {role}", many(tests.len())), fix);
            }
            // building for a page it can't look at (what it needs for its
            // own part is among the tries)
            let tried = p.trials.iter().any(|t| t.agent == a.id && t.need == crate::project_try::Need::Browser);
            if !a.web && !tried {
                let live_page = |i: &Item| i.text.contains("http") || i.test.contains("http") || p.wants.iter().any(|w| !w.pages.is_empty() && w.items.contains(&i.n));
                let blind: Vec<u32> = live().filter(|i| !i.full && i.builder == a.id && live_page(i)).map(|i| i.n).collect();
                let n = blind.len();
                add("3web", blind, "", format!("{name} builds {} about a live web page, and has no browser to look at it.", many(n)), Fix::Browser);
            }
        }
        out.sort_by(|a, b| a.key[..1].cmp(&b.key[..1]));
        // one remark about a tester is enough
        let own: Vec<u64> = out.iter().filter(|f| f.key.starts_with('1')).map(|f| f.agent).collect();
        out.retain(|f| !(f.key.starts_with('2') && own.contains(&f.agent)));
        out.truncate(SHOWN);
        out
    }

    /// The person keeps it as it is. It comes back only with other facts.
    pub fn keep_fit(&mut self, id: u64, key: &str) {
        if let Some(p) = self.projects.get_mut(id) {
            if !p.fit_ok.iter().any(|k| k == key) {
                p.fit_ok.push(key.to_string());
            }
        }
    }

    /// The one step that puts it right.
    pub fn mend_fit(&mut self, id: u64, f: &Fit) {
        match &f.fix {
            Fix::Model { id: model, label } => {
                let name = self.name_of(f.agent);
                if let Some(a) = self.agents.iter_mut().find(|a| a.id == f.agent) {
                    a.model = model.clone();
                }
                self.say(format!("{name} runs on {label} now, everywhere in Rookery"));
            }
            Fix::Browser => self.give_browser(id, f.agent),
            Fix::Build(to) | Fix::Test(to) => {
                let test = matches!(f.fix, Fix::Test(_));
                let Some(p) = self.projects.get_mut(id) else { return };
                match p.team.iter_mut().find(|m| m.agent == *to) {
                    Some(m) => {
                        m.tests |= test;
                        m.builds |= !test;
                    }
                    None => p.team.push(Member { agent: *to, job: crate::projects_ui::part_words(test).into(), builds: !test, tests: test, mine: true }),
                }
                for x in p.items.iter_mut().filter(|x| f.items.contains(&x.n)) {
                    if test {
                        x.tester = *to;
                    } else {
                        x.builder = *to;
                    }
                }
                p.settle_team();
            }
            Fix::Draft => {
                self.seed_counter += 1;
                let h = Hire { id: self.seed_counter, skill: "test the work and do nothing else".into(), why: f.text.clone(), items: f.items.clone(), name: String::new(), job: "Tests what others built by using it, and says plainly what doesn't work".into(), told: "Use the real thing, never only its files. Try to find out that it doesn't work, and write down exactly what you did and what you saw. Never change the work.".into(), builds: false, tests: true };
                if let Some(p) = self.projects.get_mut(id) {
                    p.hires.push(h);
                }
            }
            Fix::Nothing => {}
        }
    }
}

impl Fix {
    pub fn word(&self, app: &App) -> Option<String> {
        match self {
            Fix::Model { label, .. } => Some(format!("Use {label}")),
            Fix::Build(a) => Some(format!("Let {} build it", app.name_of(*a))),
            Fix::Test(a) => Some(format!("Let {} test it", app.name_of(*a))),
            Fix::Draft => Some("Draft a tester".into()),
            Fix::Browser => Some("Give it a browser".into()),
            Fix::Nothing => None,
        }
    }
}
