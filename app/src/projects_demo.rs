//! A made-up project at every stage, for pictures (`--view project-…`),
//! `--try` and the tests of the screens. Nothing here runs.

use crate::model::{App, Tab_};
use crate::project_stages::Stage;
use crate::project_try::{Found, Need, Trial, Want};
use crate::projects::*;
use crate::projects_ui::{Page, PlanTab, Sheet, Tab, View};
use crate::providers::Provider;

const CREW: [(&str, &str, usize, u64); 9] = [
    ("Juno", "Chief of staff", 6, 21),
    ("Tansy", "Builder", 3, 33),
    ("Kit", "Designer", 7, 46),
    ("Quill", "Writer", 0, 16),
    ("Wren", "Reviewer", 4, 45),
    ("Lark", "Researcher", 1, 28),
    ("Moss", "Reader", 5, 37),
    ("Pip", "Helper", 2, 11),
    ("Bell", "Outreach", 8, 40),
];

// words, short test, builder (index in CREW), what the tester did, saw, quote
const LINES: [(&str, &str, usize, &str, &str, &str); 12] = [
    ("The shop page opens properly on a phone and a computer", "Open the page at phone, tablet and computer width and scroll to the end.", 1, "Opened the page at phone, tablet and computer width, and scrolled to the bottom of each.", "Nothing cut off, no sideways scrolling. It loaded in 1.2 seconds.", "390px ok  820px ok  1440px ok  loaded in 1.2s"),
    ("All 8 mugs show a picture, a price and what's in stock", "Compare every mug on the page with the stock table.", 2, "Counted the mugs on the page and compared each one with the stock table.", "8 of 8 match: picture, price and stock.", "8/8 mugs match"),
    ("A sold-out mug can't be bought", "Set one mug to 0 and try to buy it.", 1, "Set the blue mug to 0 in stock, then tried to buy it from the page and from an old basket.", "Both tries were refused, with \u{201c}Sold out\u{201d} shown.", "409 Sold out (2 of 2 refused)"),
    ("The basket is still there after closing the page", "Fill a basket, close the browser, open it again.", 1, "Added 3 mugs, closed the browser, and opened it again.", "The same 3 mugs were waiting.", "basket restored: 3 items"),
    ("Delivery cost is right for Sweden, Norway and Finland", "Compare the price for each country with the delivery table.", 1, "Placed a basket for each country and compared the price with the delivery table.", "Every price matches.", "SE 49 ok  NO 89 ok  FI 99 ok"),
    ("A test card payment goes through", "Pay for one mug with the payment company's test card.", 1, "Paid for one mug with the payment company's test card.", "Payment accepted, and the order number was shown.", "payment succeeded, order 1007"),
    ("A refused card shows a clear message", "Pay with the test card that is always refused.", 1, "Paid with the test card that always gets refused.", "\u{201c}Your card was refused. Nothing was charged.\u{201d} The basket was kept.", "card_declined, basket kept"),
    ("The buyer gets an order email within a minute", "Place 3 test orders and time each email.", 3, "Placed 3 test orders and timed each email.", "They arrived after 8, 11 and 9 seconds, with the right mugs listed.", "mail 1: 8s  mail 2: 11s  mail 3: 9s"),
    ("Every order lands in your orders table", "Place 5 test orders and look in the table.", 1, "Placed 5 test orders, then looked in the table.", "5 orders, 5 rows, no doubles.", "5 rows, 5 distinct order numbers"),
    ("A refund gives the money back", "Refund a test payment and check the balance.", 1, "Refunded one of the test payments and checked the balance.", "The full amount came back, and the order is marked \u{201c}Refunded\u{201d}.", "refund succeeded, amount 24900"),
    ("The page feels like your brand", "", 2, "", "", ""),
    ("One full run works from start to finish", "Buy a mug as a new customer, start to finish.", 1, "Bought a mug as a new customer, start to finish, with everything switched on.", "Page, basket, payment, email, table and refund all worked in one go.", "full run: 9 steps, 9 ok"),
];

/// The made-up crew takes the place of the demo's agents. Returns their ids.
fn crew(app: &mut App) -> Vec<u64> {
    while app.agents.len() < CREW.len() {
        let mut a = app.agents[0].clone();
        a.id = 900 + app.agents.len() as u64;
        app.agents.push(a);
    }
    for (a, (name, role, palette, seed)) in app.agents.iter_mut().zip(CREW) {
        a.name = name.into();
        a.handle = format!("@{}", name.to_lowercase());
        a.role = role.into();
        a.palette = palette;
        a.seed = seed;
        a.provider = Provider::Claude;
        a.model = "sonnet".into();
        a.archived = false;
    }
    app.agents.iter().take(CREW.len()).map(|a| a.id).collect()
}

fn proof(n: usize, by: u64, at: i64) -> Proof {
    let l = LINES[n];
    Proof {
        by,
        at,
        checks: vec![Check { did: l.3.into(), saw: l.4.into(), quote: l.5.into(), step: 0 }],
        steps: vec![Step { id: String::new(), what: "Ran".into(), detail: format!("node proof/check-{}.js", n + 1), out: l.5.into(), failed: false, done: true }],
        prints: Vec::new(),
        pics: Vec::new(),
    }
}

/// The mug shop, planned.
fn shop(app: &mut App, ids: &[u64], id: u64) -> Project {
    let now = crate::mail::now_secs();
    let mut p = Project::blank(id, "Mug shop", "A small online shop for my mugs. People can pick one, pay by card and get an email with their order.", ids[0]);
    p.folder = crate::project_files::free_folder("mug-shop");
    p.state = State::Plan;
    let m = |k: usize, job: &str, builds: bool| Member { agent: ids[k], job: job.into(), builds, tests: !builds, mine: false };
    p.team = vec![m(1, "Builds the shop, basket and payments", true), m(2, "Designs the page and the mug pictures", true), m(3, "Writes the product texts and emails", true), m(4, "Tests everything, and builds nothing", false)];
    for (k, l) in LINES.iter().enumerate() {
        let n = k as u32 + 1;
        p.items.push(Item { n, text: l.0.into(), test: l.1.into(), judge: k == 10, builder: ids[l.2], tester: ids[4], early: k == 1, full: k == 11, stage: [1, 1, 1, 2, 2, 3, 3, 3, 3, 3, 4, 4][k], after: if n == 7 || n == 10 { vec![6] } else { Vec::new() }, ..Default::default() });
    }
    p.stages = ["The 8 mugs can be seen, and a sold-out one can't be bought", "The basket and the delivery cost are right", "A mug can be paid for, and the order arrives", "The whole shop works, and feels like yours"].map(|n| Stage { name: n.into(), without: false }).to_vec();
    p.stage = 1;
    p.wants = vec![
        Want { agent: ids[1], test: false, items: vec![1, 3, 6], programs: vec!["node".into()], browser: false, pages: Vec::new(), commands: vec!["npm install".into(), "node server.js".into()] },
        Want { agent: ids[4], test: true, items: vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12], programs: Vec::new(), browser: true, pages: vec![("https://dashboard.stripe.com/test/payments".into(), true)], commands: vec!["node proof/check.js".into()] },
    ];
    p.commands_said = Some(true);
    p.commands = true;
    p.trials = trials(ids);
    let give = |name: &str, kind: InputKind, about: &str, used: &str| Input { name: name.into(), kind, from: format!("~/Desktop/{name}"), copy: format!("from-you/{name}"), about: about.into(), used_for: used.into(), may_change: false, before: String::new() };
    p.inputs = vec![give("mug-photos", InputKind::Folder, "24 pictures", "Pictures for the 8 mugs"), give("prices.xlsx", InputKind::File, "Spreadsheet, 18 KB", "Prices and stock"), give("brand-guide.pdf", InputKind::File, "PDF, 2.1 MB", "Colours and tone of voice")];
    p.yours = vec![Yours { title: "Open an account with a payment company".into(), why: "Only you can sign for it.".into(), steps: steps(), minutes: 6, items: vec![6, 7, 10], wish: Wish::Give }];
    p.made = now - 5400;
    p.talk.push(Line { who: ids[0], at: now - 5000, text: "The plan is ready. I'd test with play money only, so nothing real is charged until you say so.".into() });
    p.heard = p.talk.len();
    app.projects.demo = true;
    p
}

/// What was tried for the mug shop, all of it there.
fn trials(ids: &[u64]) -> Vec<Trial> {
    let every: Vec<u32> = (1..=12).collect();
    let t = |id: u64, agent: u64, need: Need, items: &[u32], why: &str| Trial { id, agent, need, items: items.to_vec(), found: Found::Worked, why: why.into(), at: 1, usd: 0.0, tokens: 0, late: false, pressed: false };
    vec![
        t(801, 0, Need::Folder, &every, "Rookery wrote a small file there, read it back and took it away again."),
        t(802, ids[1], Need::Engine, &[1, 3, 4, 5, 6, 7, 9, 10], "Juno wrote this plan on the same engine and model."),
        t(803, ids[2], Need::Engine, &[2, 11], "Juno wrote this plan on the same engine and model."),
        t(804, ids[3], Need::Engine, &[8], "Juno wrote this plan on the same engine and model."),
        t(805, ids[4], Need::Engine, &every, "Juno wrote this plan on the same engine and model."),
        t(806, ids[1], Need::Program("node".into()), &[1, 3, 6], "It started and said \u{201c}v24.1.0\u{201d}."),
        t(807, ids[4], Need::Browser, &every, "A window of its own opened."),
        t(808, ids[4], Need::Page { url: "https://dashboard.stripe.com/test/payments".into(), signed_in: true }, &[6, 7, 10], "dashboard.stripe.com opened with no sign-in button or password box in sight. The page is called \u{201c}Payments\u{201d}."),
    ]
}

fn steps() -> Vec<String> {
    ["Go to stripe.com and make a free account.", "Open Developers, then API keys, and stay in test mode.", "Copy the test key (it starts with sk_test) and paste it below."].map(String::from).to_vec()
}

fn prove(p: &mut Project, upto: &[u32], ago: i64) {
    let now = crate::mail::now_secs();
    for (k, n) in upto.iter().enumerate() {
        if let Some(i) = p.item_mut(*n) {
            i.st = St::Proven;
            i.by = vec![i.builder];
            i.made = "Works on the page and in the basket. It's in work/.".into();
            let by = if i.judge { 0 } else { i.tester };
            i.proof = Some(proof(*n as usize - 1, by, now - ago + 300 * k as i64));
        }
    }
}

/// The mug shop, seven of twelve proven and waiting for the account.
fn under_way(app: &mut App, ids: &[u64], id: u64) -> Project {
    let now = crate::mail::now_secs();
    let mut p = shop(app, ids, id);
    p.state = State::Running;
    p.started = now - 4200;
    p.looked = true;
    p.stage = 3;
    p.try_it = "http://localhost:3000".into();
    prove(&mut p, &[1, 2, 3, 4, 5, 9], 3900);
    let x = p.item_mut(3).unwrap();
    x.st = St::Recheck;
    x.problems = vec!["Tansy changed work/basket.js after this was proven.".into()];
    p.item_mut(8).unwrap().st = St::Testing;
    p.item_mut(8).unwrap().by = vec![ids[3]];
    p.work_job = Some(Job { qid: 77, agent: ids[4], kind: JobKind::Test(8), at: now - 95, steps: vec![Step { what: "Ran".into(), detail: "node proof/send-orders.js".into(), done: true, ..Default::default() }], refused: Vec::new(), runs: Vec::new(), grants: Vec::new(), heard: 0 });
    p.asks = vec![
        Ask { id: 501, kind: AskKind::Do, title: "Open an account with a payment company".into(), why: "Card payments need an account only you can sign for.".into(), steps: steps(), minutes: 6, items: vec![6], hold: false, at: now - 2400, agent: ids[1], answer: None, beside: false, wish: Wish::Do },
        Ask { id: 502, kind: AskKind::Judge, title: "Does the page feel like your brand?".into(), why: "Kit used the green from your brand guide and your own words from the mug descriptions.".into(), steps: Vec::new(), minutes: 0, items: vec![11], hold: false, at: now - 900, agent: ids[2], answer: None, beside: false, wish: Wish::Do },
    ];
    p.item_mut(11).unwrap().st = St::Built;
    p.used = vec![Used { agent: ids[0], usd: 1.32, tokens: 0 }, Used { agent: ids[1], usd: 4.08, tokens: 0 }, Used { agent: ids[2], usd: 1.44, tokens: 0 }, Used { agent: ids[3], usd: 0.86, tokens: 0 }, Used { agent: ids[4], usd: 1.70, tokens: 0 }];
    p.talk.push(Line { who: 0, at: now - 2000, text: "Can people order without making an account?".into() });
    p.talk.push(Line { who: ids[0], at: now - 1960, text: "Yes. They give a name, an address and an email, and that's all. It's how line 6 will be tested.".into() });
    p.talk.push(Line { who: ids[0], at: now - 800, text: "The shop, the basket and the orders table are proven. The order email took 4 minutes at first, so Wren sent it back. Quill has fixed it and it's being tested now.".into() });
    p.heard = p.talk.len();
    p
}

fn done(app: &mut App, ids: &[u64], id: u64) -> Project {
    let now = crate::mail::now_secs();
    let mut p = under_way(app, ids, id);
    p.asks.clear();
    p.work_job = None;
    p.items.iter_mut().for_each(|i| i.problems.clear());
    prove(&mut p, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12], 3900);
    p.state = State::Finished;
    p.stage = 4;
    p.try_it = "http://localhost:3000".into();
    p.ended = now - 240;
    p.used[1].usd = 6.90;
    p.report = Some(Report {
        have: "A shop with your 8 mugs, a basket, card payment, order emails and refunds. Every order is written to orders.csv, which opens in Numbers. It runs with test money for now.".into(),
        untested: vec!["Many people buying at the same time.".into(), "Older phones, from before 2019.".into()],
        left: vec![Yours { title: "Switch from test money to real money".into(), why: "I stopped here on purpose, because this charges real cards.".into(), steps: vec!["In Stripe, finish \u{201c}Activate your account\u{201d}.".into(), "Copy the live key.".into(), "Tell me here that it's ready, and I'll put it in and try one real order with you.".into()], minutes: 10, items: Vec::new(), wish: Wish::Do }],
        at: now - 240,
    });
    p.learned = vec!["Prices in prices.xlsx include tax.".into(), "The page builds with \u{201c}npm run build\u{201d} in work/.".into()];
    p
}

/// Two more houses, so the street looks lived in.
fn neighbours(app: &mut App, ids: &[u64]) {
    let now = crate::mail::now_secs();
    let mut a = shop(app, ids, 702);
    a.name = "Winter newsletter".into();
    a.goal = "Five letters for the winter, written, checked and ready to send.".into();
    a.state = State::Finished;
    a.items.truncate(8);
    a.tidy_stages();
    prove(&mut a, &[1, 2, 3, 4, 5, 6, 7, 8], 900_000);
    a.team.retain(|m| m.agent != ids[1]);
    a.max_usd = 10.0;
    a.used = vec![Used { agent: ids[3], usd: 6.10, tokens: 0 }];
    a.ended = now - 864_000;
    let mut b = shop(app, ids, 703);
    b.name = "Tax papers".into();
    b.goal = "All receipts of the year sorted, added up and checked.".into();
    b.chief = ids[0];
    b.items.truncate(9);
    b.tidy_stages();
    b.state = State::Running;
    prove(&mut b, &[1, 2], 9000);
    b.team = vec![Member { agent: ids[5], job: "Reads and sorts the receipts".into(), builds: true, tests: false, mine: false }, Member { agent: ids[6], job: "Checks every sum".into(), builds: false, tests: true, mine: false }];
    b.item_mut(3).unwrap().st = St::Building;
    b.item_mut(3).unwrap().builder = ids[5];
    b.work_job = Some(Job { qid: 78, agent: ids[5], kind: JobKind::Build(3), at: now - 60, steps: Vec::new(), refused: Vec::new(), runs: Vec::new(), grants: Vec::new(), heard: 0 });
    b.max_usd = 12.0;
    b.used = vec![Used { agent: ids[5], usd: 2.35, tokens: 0 }];
    app.projects.list.push(a);
    app.projects.list.push(b);
}

/// Every view this file knows, for the tests that walk all screens.
#[cfg(test)]
pub const VIEWS: &[&str] = &[
    "projects",
    "projects-empty",
    "project-new",
    "project-new-pick",
    "project-new-none",
    "project-reading",
    "project-questions",
    "project-trouble",
    "project-plan",
    "project-plan-team",
    "project-plan-gap",
    "project-plan-hire",
    "project-hire",
    "project-hire-edit",
    "project-hire-cover",
    "project-plan-hires",
    "project-plan-hires-open",
    "project-plan-hires-room",
    "project-plan-aside",
    "project-hires",
    "project-aside",
    "project-plan-tools",
    "project-plan-tools-ok",
    "project-plan-tools-no",
    "project-plan-signin",
    "project-plan-trying",
    "project-plan-choose",
    "project-plan-fit",
    "project-look-tell",
    "project-signin",
    "project-signin-missed",
    "project-ahead",
    "project-stage-empty",
    "project-no-commands",
    "project-dash-list-no",
    "project-dash-folder-no",
    "project-splitting",
    "project-plan-files",
    "project-plan-you",
    "project-plan-limits",
    "project-dash",
    "project-dash-list",
    "project-dash-work",
    "project-dash-talk",
    "project-dash-folder",
    "project-asks",
    "project-look",
    "project-stuck",
    "project-change",
    "project-money",
    "project-engine",
    "project-missing",
    "project-proof",
    "project-recheck",
    "project-bird",
    "project-link",
    "project-secret",
    "project-limit",
    "project-forget",
    "project-finished",
    "project-finished-proof",
];

/// Three agents the chief of the mug shop would like, each a lot to read.
fn drafts() -> Vec<Hire> {
    let h = |id: u64, skill: &str, why: &str, items: &[u32], name: &str, job: &str, told: &str| Hire { id, skill: skill.into(), why: why.into(), items: items.to_vec(), name: name.into(), job: job.into(), told: told.into(), builds: true, tests: false };
    vec![
        h(611, "film and edit short product videos with captions and sound", "Nobody on the team has made a film, so the clips would be still pictures with a caption, and people couldn't see how big each mug is.", &[2, 7, 8, 10, 11], "Fennel", "Films and edits short product videos, with captions, sound and a version for phones", "Keep each film under 20 seconds. Use only the clips and music you're given, and check that every caption can be read on a phone. Save the originals beside the finished films, and never put a price in a film, because prices change."),
        h(612, "work out parcel sizes, postage and customs papers", "Postage that's worked out wrong is paid by the shop, and a parcel without its papers comes back.", &[5], "Sorrel", "Works out parcel sizes, postage and customs papers for small shops that send abroad", "Take every price from the post office's own table and write down the date you read it. Test the heaviest and the lightest order for each country. Say so when a country needs papers you can't make."),
        h(613, "translate the shop into Swedish, Norwegian and Finnish", "A page translated word for word reads badly, and buyers leave.", &[9, 4], "Clover", "Translates shop pages and emails so they read as if they were written in that language", "Keep the names of the mugs as they are. Use the everyday word, not the one from the dictionary, and keep each button's words short enough for a phone. List every sentence you weren't sure about."),
    ]
}

pub fn view(app: &mut App, v: &str) {
    app.tab = Tab_::Projects;
    app.projects.list.clear();
    app.projects.demo = true;
    let ids = crew(app);
    let mut page = Page { view: View::One(701), ..Default::default() };
    let now = crate::mail::now_secs();
    let mut p = match v {
        "projects" | "projects-empty" | "project-new" | "project-new-pick" | "project-new-none" | "project-reading" | "project-questions" | "project-trouble" => shop(app, &ids, 701),
        x if x.starts_with("project-plan") => shop(app, &ids, 701),
        x if x.starts_with("project-finished") => done(app, &ids, 701),
        _ => under_way(app, &ids, 701),
    };
    let ask = |kind: AskKind, title: &str, why: &str, items: Vec<u32>| Ask { id: 503, kind, title: title.into(), why: why.into(), steps: Vec::new(), minutes: 0, items, hold: false, at: now - 60, agent: ids[1], answer: None, beside: false, wish: Wish::Do };
    match v {
        "projects" => {
            p = under_way(app, &ids, 701);
            neighbours(app, &ids);
            page.view = View::Street;
        }
        "projects-empty" => {
            page.view = View::Street;
            app.projects.ui = page;
            return;
        }
        "project-new" | "project-new-pick" | "project-new-none" => {
            page.view = View::New;
            page.form.goal = p.goal.clone();
            page.form.name = p.name.clone();
            page.form.inputs = p.inputs.iter().cloned().map(|x| Input { used_for: String::new(), ..x }).collect();
            if v == "project-new-pick" {
                page.form.mode = Mode::Mix;
                page.form.picked = vec![p.team[0].clone(), p.team[3].clone()];
                app.projects.teams = vec![crate::projects::SavedTeam { name: "Shop crew".into(), members: p.team.clone() }];
            }
            if v == "project-new-none" {
                app.agents.iter_mut().for_each(|a| a.provider = Provider::Verse);
            }
            app.projects.ui = page;
            return;
        }
        "project-reading" | "project-trouble" => {
            p.state = State::Reading;
            p.team.clear();
            p.items.clear();
            p.trouble = (v == "project-trouble").then(|| "Juno couldn't finish: the connection to Claude was lost.".into());
        }
        "project-questions" => {
            p.state = State::Questions;
            p.team.clear();
            p.items.clear();
            let q = |t: &str, o: &[&str], a: &str| Question { text: t.into(), options: o.iter().map(|s| s.to_string()).collect(), answer: a.into() };
            p.questions = vec![q("Which countries do you send to?", &["Sweden only", "Sweden, Norway and Finland", "All of Europe"], "Sweden, Norway and Finland"), q("Should it take real money when it's finished?", &["Test money only", "Real money"], "")];
        }
        "project-plan-team" => page.plan = PlanTab::Team,
        "project-plan-gap" => {
            page.plan = PlanTab::Team;
            p.team.pop();
            p.settle_team();
        }
        "project-plan-hire" | "project-hire" | "project-hire-edit" | "project-hire-cover" => {
            let h = Hire { id: 601, skill: "edit video".into(), why: "The page needs a short film of each mug, and nobody on the team has made one.".into(), items: vec![7, 10], name: "Fennel".into(), job: "Cuts short product films, with captions and sound".into(), told: "Keep each film under 20 seconds. Use only the clips and music you're given, and check that every caption can be read on a phone.".into(), builds: true, tests: false };
            page.hire = (h.name.clone(), h.job.clone(), h.told.clone());
            if v != "project-plan-hire" {
                p.asks.clear();
            }
            if v == "project-hire-edit" {
                page.sheet = Sheet::Hire(h.id);
            }
            if v == "project-hire-cover" {
                page.sheet = Sheet::Cover(h.id);
            }
            p.hires = vec![h];
            page.plan = PlanTab::Team;
        }
        "project-plan-hires" | "project-plan-hires-open" | "project-plan-hires-room" | "project-plan-aside" | "project-hires" | "project-aside" => {
            p.hires = drafts();
            p.asks.clear();
            page.plan = PlanTab::Team;
            if v == "project-plan-hires-room" {
                p.team.retain(|m| m.agent == ids[1] || m.agent == ids[4]);
                p.hires.truncate(2);
                p.settle_team();
            } else {
                // a full team, one of them with nothing to do
                p.team.push(Member { agent: ids[5], job: "Looks things up when someone asks".into(), builds: true, tests: false, mine: false });
            }
            if v == "project-plan-hires-open" {
                p.hires.truncate(1);
                page.unfolded = p.hires.iter().flat_map(|h| [(h.id, false), (h.id, true)]).collect();
            }
            if v.ends_with("aside") {
                let h = &p.hires[0];
                page.hire = (h.name.clone(), h.job.clone(), h.told.clone());
                page.sheet = Sheet::Aside(h.id);
            }
        }
        "project-plan-tools" | "project-plan-tools-ok" | "project-plan-tools-no" | "project-plan-signin" | "project-plan-trying" | "project-plan-choose" => {
            page.plan = if v == "project-plan-choose" { PlanTab::Done } else { PlanTab::Tools };
            let mut set = |k: usize, found: Found, why: &str| {
                p.trials[k].found = found;
                p.trials[k].why = why.into();
            };
            match v {
                "project-plan-tools-ok" => p.trials[1].usd = 0.03,
                "project-plan-trying" => {
                    for k in [2, 5, 6, 7] {
                        set(k, Found::Trying, "");
                    }
                }
                _ => {
                    set(5, Found::Failed, "There's no node on this Mac where agents can find it. Install it, then try again.");
                    set(7, Found::Person, "The page shows \u{201c}Sign in\u{201d}. So nobody is signed in there yet.");
                    set(3, Found::Untried, "Quill is paused. Resume it in its room, then try again.");
                    p.trials[1].usd = 0.03;
                }
            }
            if v == "project-plan-signin" {
                p.trials.rotate_left(7);
                app.tool_tries.look = Some(crate::project_try::Look::shown(p.id, ids[4], p.trials[0].id));
            }
            if v == "project-plan-tools" || v == "project-plan-choose" {
                p.commands = false;
                p.commands_said = None;
            }
            if v == "project-plan-tools-no" {
                p.commands = false;
                p.commands_said = Some(false);
                app.agents.iter_mut().filter(|a| a.id == ids[1]).for_each(|a| a.provider = Provider::Codex);
                let off = |k: usize, name: &str, items: &[u32]| Trial { id: 808 + k as u64, agent: ids[k], need: Need::CommandsOff, why: format!("Rookery started {name} with its commands off, and it had no way to run one. It still reads, searches and edits files."), items: items.to_vec(), ..p.trials[0].clone() };
                let rows = [off(1, "Codex", &[1, 3, 6]), off(2, "Claude Code", &[2, 11]), off(3, "Claude Code", &[8]), off(4, "Claude Code", &[1, 2, 3])];
                p.trials.splice(1..1, rows);
            }
        }
        "project-plan-fit" => {
            page.plan = PlanTab::Team;
            app.agents.iter_mut().filter(|a| a.id == ids[1]).for_each(|a| a.model = "claude-haiku-5-5".into());
            app.agents.iter_mut().filter(|a| a.id == ids[4]).for_each(|a| a.role = "Researcher".into());
            p.items[0].test = "Open https://example.com and compare the page with it at phone and computer width.".into();
            app.agents.iter_mut().for_each(|a| a.web = false);
        }
        "project-look-tell" => p.asks = vec![Ask { wish: Wish::Look("The number under \u{201c}Payments today\u{201d}, and any red text".into()), steps: vec!["Open the payment company's page as you always do.".into(), "Go to Payments and look at today.".into()], minutes: 2, ..ask(AskKind::Do, "Look at today's payments", "Wren can't see your own account, and the test needs to know whether the order arrived.", vec![6]) }],
        "project-signin" => {
            p.asks.clear();
            p.waiting = vec![Held { agent: ids[4], card: 1, kind: crate::browsing::AskKind::SignIn, site: "dashboard.stripe.com".into(), line: Some(8), until: now + 700 }];
        }
        "project-signin-missed" => {
            p.asks.clear();
            app.agents.iter_mut().filter(|a| a.id == ids[4]).for_each(|a| a.web = true);
            p.trials[7].late = true;
            p.trials[7].found = Found::Person;
            p.trials[7].why = "Nobody signed in while it waited.".into();
        }
        "project-ahead" => page.sheet = Sheet::Ahead,
        "project-stage-empty" => {
            p.stage = 1;
            p.work_job = None;
            for i in &mut p.items {
                i.st = if i.stage == 1 { St::LeftOut } else { St::Todo };
                i.proof = None;
            }
            p.asks = vec![ask(AskKind::Stage(1), "Start stage 2 with nothing proven?", "Every line of stage 1 was left out, so nothing shows that this works yet: The 8 mugs can be seen, and a sold-out one can't be bought. Stage 2 would be built on it: The basket and the delivery cost are right.", vec![])];
        }
        "project-no-commands" | "project-dash-list-no" | "project-dash-folder-no" => {
            p.commands = false;
            p.commands_said = Some(false);
            p.item_mut(6).unwrap().problems = vec!["It needs a command, and the person said no to commands.".into()];
            p.asks = vec![ask(AskKind::NoCommands, "This can't go on without commands", "You said no to commands in this project, and there was no way round it here:\n\u{201c}A test card payment goes through\u{201d} needs: node server.js\n\u{201c}A refused card shows a clear message\u{201d} needs: node proof/check.js", vec![6, 7])];
            page.tab = match v {
                "project-dash-list-no" => Tab::List,
                "project-dash-folder-no" => Tab::Folder,
                _ => Tab::Overview,
            };
        }
        "project-splitting" => {
            p.state = State::Planning;
            p.resent = 1;
        }
        "project-plan-files" => page.plan = PlanTab::Files,
        "project-plan-you" => page.plan = PlanTab::Yours,
        "project-plan-limits" => page.plan = PlanTab::Limits,
        "project-dash-list" => page.tab = Tab::List,
        "project-dash-work" => page.tab = Tab::Work,
        "project-dash-talk" => page.tab = Tab::Chief,
        "project-dash-folder" => {
            page.tab = Tab::Folder;
            p.commands = true;
        }
        "project-asks" => p.asks = vec![ask(AskKind::Allow { action: "Run a command".into(), detail: "npm install express better-sqlite3".into(), grant: "Bash(npm install:*)".into() }, "Tansy wants to run a command", "It fetches two building blocks for the shop from the internet.", vec![6])],
        "project-look" => p.asks = vec![Ask { hold: true, ..ask(AskKind::Look, "The first version works. Have a look", "The page and all 8 mugs are proven. Nothing goes on until you've seen it, so changes are cheap now.", vec![]) }],
        "project-stuck" => {
            let x = p.item_mut(8).unwrap();
            x.st = St::Fix;
            x.tries = 3;
            x.problems = vec!["The second email took 4 minutes.".into()];
            p.work_job = None;
            p.asks = vec![ask(AskKind::Stuck, "Stuck on: Every order sends an email within a minute", "It has had 10 steps and isn't proven, so I've stopped it.\n\nWhat was tried, the newest last:\n- Quill worked on it: the email goes out when the order is saved.\n- Tansy tested it: the second email took 4 minutes.\n- Quill worked on it: made it send at once.\n- Tansy tested it: the mail service still holds some back.\n\nThis line has cost $1.20 so far.", vec![8])];
        }
        "project-change" => {
            p.asks.clear();
            p.change = Some(Change { id: 9, why: "You asked for gift wrapping. It touches the basket and the price, so those have to be tested again.".into(), add: vec![Item { n: 13, text: "Gift wrapping can be added for 3 euros".into(), test: "Buy one mug with wrapping and one without.".into(), builder: ids[1], tester: ids[4], ..Default::default() }], edit: vec![(4, "The basket and its wrapping are still there after closing the page".into(), "Fill a basket with a wrapped mug, close, open again.".into())], remove: vec![10], team: Vec::new(), limit: None, hires: Vec::new(), stages: Vec::new() });
        }
        "project-money" => {
            p.asks.clear();
            p.state = State::Paused;
            p.work_job = None;
            p.item_mut(8).unwrap().st = St::Built;
            p.max_usd = 10.0;
            p.pause = Some(Pause::Money { next: 0.85 });
        }
        "project-engine" | "project-missing" => {
            p.state = State::Paused;
            p.work_job = None;
            p.item_mut(8).unwrap().st = St::Built;
            p.pause = Some(if v == "project-engine" { Pause::Engine { agent: ids[4], why: "Claude Code isn't signed in on this Mac. Sign in under Settings, then try again.".into() } } else { Pause::Team { why: "Wren tests on this project, and isn't in Rookery any more. Pick someone else to go on.".into() } });
            if v == "project-missing" {
                app.agents.iter_mut().filter(|a| a.id == ids[4]).for_each(|a| a.archived = true);
            }
        }
        "project-proof" => page.sheet = Sheet::Line(3 - 1),
        "project-recheck" => page.sheet = Sheet::Line(3),
        "project-bird" => page.sheet = Sheet::Bird(ids[4]),
        "project-link" => page.sheet = Sheet::Link,
        "project-secret" => {
            page.sheet = Sheet::Secret;
            page.held = vec!["/tmp/stripe-secret.key".into()];
        }
        "project-limit" => {
            page.sheet = Sheet::Limit;
            page.usd = 25.0;
        }
        "project-forget" => page.sheet = Sheet::Forget,
        "project-finished-proof" => page.tab = Tab::List,
        _ => {}
    }
    app.projects.list.insert(0, p);
    app.projects.ui = page;
}
