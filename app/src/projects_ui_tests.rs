//! The Projects screens used as a person uses them: found by the names
//! VoiceOver reads, pressed with the mouse, typed into with the keyboard.

use egui::accesskit::{Node, Role};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2};

use crate::model::{App, Tab_};
use crate::projects::*;
use crate::projects_ui::{Sheet, Tab, View};

struct Hand {
    ctx: egui::Context,
    app: App,
    time: f64,
    size: Vec2,
}

impl Hand {
    fn on(view: &str) -> Hand {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        crate::theme::allow_relayout(&ctx);
        ctx.enable_accesskit();
        let dir = std::env::temp_dir().join(format!("rookery-hand-{view}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        crate::project_files::TEST_ROOT.with(|r| *r.borrow_mut() = Some(dir.join("made")));
        crate::changes::set_root(dir.join("snapshots"));
        let mut app = App::demo();
        app.onboarded = true;
        crate::apply_view(&mut app, view);
        let mut h = Hand { ctx, app, time: 0.0, size: Vec2::new(1440.0, 1000.0) };
        h.run(vec![]);
        h.run(vec![]);
        h
    }
    fn raw(&mut self, input: egui::RawInput) -> Vec<Node> {
        self.time += 0.3;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), time: Some(self.time), ..input };
        let app = &mut self.app;
        let o = self.ctx.run(input, |ctx| crate::shell::shell(ctx, app));
        o.platform_output.accesskit_update.unwrap().nodes.into_iter().map(|n| n.1).collect()
    }
    fn run(&mut self, events: Vec<Event>) -> Vec<Node> {
        self.raw(egui::RawInput { events, ..Default::default() })
    }
    fn find(&mut self, name: &str) -> Option<Pos2> {
        let n = self.run(vec![]);
        let hit = |n: &&Node| n.role() != Role::Label;
        let b = n.iter().filter(hit).find(|n| n.name() == Some(name)).or_else(|| n.iter().filter(hit).find(|n| n.name().is_some_and(|x| x.starts_with(name))))?.bounds()?;
        Some(Pos2::new((b.x0 + b.x1) as f32 / 2.0, (b.y0 + b.y1) as f32 / 2.0))
    }
    fn press(&mut self, name: &str) {
        let p = self.find(name).unwrap_or_else(|| panic!("nothing called \u{201c}{name}\u{201d} on screen"));
        self.run(vec![Event::PointerMoved(p)]);
        for pressed in [true, false] {
            self.run(vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
        }
        self.run(vec![]);
    }
    fn write(&mut self, into: &str, text: &str) {
        self.press(into);
        self.run(vec![Event::Text(text.into())]);
    }
    fn key(&mut self, key: Key) {
        self.run(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        self.run(vec![]);
    }
    fn page(&self) -> &crate::projects_ui::Page {
        &self.app.projects.ui
    }
    fn p(&self) -> &Project {
        &self.app.projects.list[0]
    }
}

#[test]
fn a_goal_typed_on_the_street_becomes_a_project_and_the_menu_leads_back() {
    let mut h = Hand::on("projects-empty");
    h.press("New project");
    assert!(h.page().view == View::New);
    // nothing starts without a goal
    assert!(h.app.projects.list.is_empty());
    h.write("The goal", "A page with my opening hours");
    h.write("Project name", "Opening hours");
    h.press("Continue");
    assert_eq!(h.app.projects.list.len(), 1);
    let id = h.p().id;
    assert!(h.page().view == View::One(id), "it opens");
    assert_eq!((h.p().name.as_str(), h.p().goal.as_str()), ("Opening hours", "A page with my opening hours"));
    assert!(h.p().state == State::Reading && h.p().chief_job.is_some(), "the chief is at it");
    h.press("Projects");
    assert!(h.page().view == View::Street, "the menu goes back to the street");
    h.press("Opening hours");
    assert!(h.page().view == View::One(id), "the card opens it again");
    h.press("Change the goal");
    assert!(h.page().sheet == Sheet::Goal);
    h.key(Key::Escape);
    assert!(h.page().sheet == Sheet::None && h.page().view == View::One(id), "Esc closes the sheet, not the project");
}

#[test]
fn a_plan_with_a_gap_cant_be_approved_until_its_filled() {
    let mut h = Hand::on("project-plan-gap");
    h.press("Add Wren");
    assert!(h.p().gaps().iter().all(|g| !g.0), "filled");
    h.press("Take Wren off the team");
    assert!(h.p().gaps().iter().any(|g| g.0));
    // the button is dimmed: pressing where it is does nothing
    if h.find("Approve and start").is_some() {
        h.press("Approve and start");
    }
    assert!(h.p().state == State::Plan, "not started");
    h.press("Add Wren");
    h.press("Approve and start");
    assert!(h.p().state == State::Running, "{:?}", h.p().state);
    assert!(h.p().items.iter().all(|i| i.judge || i.full || i.builder != i.tester));
}

#[test]
fn lines_can_be_reworded_added_and_removed_before_approving() {
    let mut h = Hand::on("project-plan");
    let n = h.p().items.len();
    h.write("Line 1", "Really: ");
    assert!(h.p().items[0].text.contains("Really: "), "{}", h.p().items[0].text);
    assert!(h.p().items[0].test.is_empty(), "the old test no longer fits the new words");
    h.press("Remove: All 8 mugs");
    assert!(h.p().items.len() == n - 1 && h.p().item(2).is_none());
    h.size.y = 2200.0;
    h.write("Add something it must do", "It works in the dark");
    h.press("Add");
    let new = h.p().items.iter().find(|i| i.text == "It works in the dark").expect("added").clone();
    assert!(new.builder != 0 && new.tester != 0 && new.builder != new.tester);
    assert!(h.p().items.last().unwrap().full, "the full run stays last");
}

#[test]
fn a_question_is_answered_from_its_card_and_the_chief_gets_what_is_typed() {
    let mut h = Hand::on("project-dash");
    h.press("I've done this");
    assert!(h.p().asks[0].answer.is_some(), "answered");
    h.press("It's right");
    assert!(h.p().item(11).unwrap().st == St::Proven, "you said so");
    h.write("Message Juno", "Is it on time?");
    h.key(Key::Enter);
    assert!(h.p().talk.iter().any(|l| l.who == 0 && l.text == "Is it on time?"));
    assert!(h.page().tab == Tab::Chief, "and the talk opens");
    h.press("Done means");
    h.press("Proven: The shop page");
    assert!(h.page().sheet == Sheet::Line(1));
    h.press("Test it again");
    assert!(h.p().item(1).unwrap().st == St::Recheck, "the tick is gone until it's tested");
    assert!(h.page().sheet == Sheet::None);
}

#[test]
fn a_change_of_plan_waits_for_a_yes_and_no_keeps_the_plan() {
    let mut h = Hand::on("project-change");
    let before = h.p().items.clone();
    h.press("No, keep the plan");
    assert!(h.p().change.is_none() && h.p().items == before);
    let mut h = Hand::on("project-change");
    h.press("Yes, change it");
    assert!(h.p().change.is_none());
    assert!(h.p().items.iter().any(|i| i.text.starts_with("Gift wrapping")));
    assert!(h.p().item(4).unwrap().st != St::Proven, "a reworded line has to be proven again");
}

#[test]
fn out_of_money_goes_on_with_a_new_limit() {
    let mut h = Hand::on("project-money");
    h.press("Go on, up to");
    assert!(h.p().state == State::Running && h.p().max_usd > 10.0);
}

#[test]
fn dropped_files_are_added_and_keys_wait_for_a_yes() {
    let mut h = Hand::on("project-new");
    h.app.projects.ui.form.inputs.clear();
    let dir = std::env::temp_dir().join(format!("rookery-drop-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("photos")).unwrap();
    std::fs::write(dir.join("photos/a.png"), b"x").unwrap();
    std::fs::write(dir.join("notes.txt"), b"hello").unwrap();
    std::fs::write(dir.join("server.key"), b"secret").unwrap();
    h.run(vec![Event::PointerMoved(Pos2::new(200.0, 300.0))]);
    let drop = |n: &str| egui::DroppedFile { path: Some(dir.join(n)), ..Default::default() };
    h.raw(egui::RawInput { dropped_files: vec![drop("photos"), drop("notes.txt"), drop("server.key")], ..Default::default() });
    h.run(vec![]);
    let names = |h: &Hand| h.page().form.inputs.iter().map(|i| i.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&h), ["photos", "notes.txt"]);
    assert!(h.page().sheet == Sheet::Secret, "the key is held back");
    h.press("Leave it out");
    assert_eq!(names(&h).len(), 2);
    h.size.y = 1800.0;
    h.press("Remove notes.txt");
    assert_eq!(names(&h), ["photos"]);
    h.press("photos: Look only");
    assert!(h.page().form.inputs[0].may_change);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_notification_opens_its_project_and_an_agents_program_is_never_started() {
    let mut app = App::demo();
    crate::projects_demo::view(&mut app, "projects");
    app.tab = Tab_::Agents;
    crate::projects_ui::open(&mut app, 703);
    assert!(app.tab == Tab_::Projects && app.projects.ui.view == View::One(703));
    for (f, shows) in [("work/index.html", true), ("report.pdf", true), ("work/run.sh", false), ("work/Shop.app", false), ("work/start.command", false), ("work/tool", false)] {
        assert_eq!(crate::projects_board::only_shows(f), shows, "{f}");
    }
}

#[test]
fn a_missing_agent_is_made_changed_first_or_covered_from_the_team_tab() {
    let mut h = Hand::on("project-plan-hire");
    h.size.y = 2000.0;
    let n = h.app.agents.len();
    if h.find("Approve and start").is_some() {
        h.press("Approve and start");
    }
    assert!(h.p().state == State::Plan, "not before you choose");
    h.press("Edit first");
    assert!(matches!(h.page().sheet, Sheet::Hire(_)));
    h.write("Name of the new agent", "Miss ");
    let word = format!("Create {}", h.page().hire.0.trim());
    h.press(&word);
    assert_eq!(h.app.agents.len(), n + 1);
    let a = h.app.agents.last().unwrap();
    assert!(a.name.contains("Miss") && a.name.contains("Fennel"), "{}", a.name);
    let id = a.id;
    assert!(h.page().sheet == Sheet::None && h.app.tab == Tab_::Projects && h.p().hires.is_empty());
    assert_eq!(h.p().item(7).unwrap().builder, id);
    h.press("Approve and start");
    assert!(h.p().state == State::Running);

    let mut h = Hand::on("project-hire");
    h.press("Create Fennel");
    assert!(h.app.agents.len() == n + 1 && h.p().hires.is_empty() && h.app.tab == Tab_::Projects);

    let mut h = Hand::on("project-hire");
    h.press("Use someone I have");
    h.press("Lark");
    assert!(h.app.agents.len() == n && h.p().hires.is_empty() && h.page().sheet == Sheet::None);
    let lark = h.app.agents.iter().find(|a| a.name == "Lark").unwrap().id;
    assert!(h.p().member(lark).is_some());

    let mut h = Hand::on("project-hire");
    h.press("Go without");
    assert!(h.app.agents.len() == n && h.p().hires.is_empty() && h.p().item(7).unwrap().without);
}

/// A made-up agent on the team, by name.
fn on_team(h: &Hand, name: &str) -> bool {
    h.app.agents.iter().any(|a| a.name == name && h.p().member(a.id).is_some())
}

#[test]
fn create_is_on_every_card_and_a_full_team_asks_who_steps_aside() {
    let mut h = Hand::on("project-plan-hires");
    h.size.y = 3000.0;
    let n = h.app.agents.len();
    for name in ["Fennel", "Sorrel", "Clover"] {
        assert!(h.find(&format!("Create {name}")).is_some(), "{name} can be created, full or not");
    }
    h.press("Create Fennel");
    assert!(matches!(h.page().sheet, Sheet::Aside(611)) && h.app.agents.len() == n, "nothing is made before the choice");
    assert!(h.find("Wren: Tests 1").is_none(), "the only tester can't be picked");
    // the suggestion is the one with nothing to do
    let lark = h.app.agents.iter().find(|a| a.name == "Lark").unwrap().id;
    assert_eq!(h.p().leavers(&h.p().hires[..1])[0].0.agent, lark);
    h.press("Lark: Has nothing");
    assert!(h.page().sheet == Sheet::None && h.app.agents.len() == n + 1);
    assert!(on_team(&h, "Fennel") && !on_team(&h, "Lark") && on_team(&h, "Wren"));
    assert!(h.app.agents.iter().any(|a| a.id == lark && !a.archived), "Lark is still in Rookery");
    assert_eq!((h.p().team.len() + 1, h.p().hires.len()), (TEAM_MAX, 2));
    assert!(h.p().gaps().is_empty(), "{:?}", h.p().gaps());

    // the same from "Edit first", with the words as they were changed
    h.press("Edit first");
    h.write("Name of the new agent", "Miss ");
    h.press("Pick who steps aside");
    h.press("Quill: Has nothing");
    assert!(h.app.agents.last().unwrap().name.contains("Miss") && h.p().hires.len() == 1 && !on_team(&h, "Quill"));
}

#[test]
fn create_all_makes_them_in_one_go_with_and_without_room() {
    let mut h = Hand::on("project-plan-hires-room");
    h.size.y = 2600.0;
    let n = h.app.agents.len();
    h.press("Create both");
    assert!(h.app.agents.len() == n + 2 && h.p().hires.is_empty() && h.p().team.len() == 4);
    assert!(on_team(&h, "Fennel") && on_team(&h, "Sorrel") && on_team(&h, "Tansy") && on_team(&h, "Wren"));

    for view in ["project-plan-hires", "project-hires"] {
        let mut h = Hand::on(view);
        h.size.y = 3000.0;
        h.press("Create all 3 and swap");
        assert!(h.app.agents.len() == n + 3 && h.p().hires.is_empty(), "{view}");
        assert_eq!(h.p().team.len() + 1, TEAM_MAX);
        assert!(on_team(&h, "Fennel") && on_team(&h, "Sorrel") && on_team(&h, "Clover") && on_team(&h, "Wren"), "{view}: the tester stays");
        assert!(h.p().gaps().is_empty(), "{view}: {:?}", h.p().gaps());
        if view == "project-plan-hires" {
            h.press("Approve and start");
            assert!(h.p().state == State::Running);
        }
    }
}

#[test]
fn the_lines_and_the_instructions_open_on_the_card() {
    let mut h = Hand::on("project-plan-hires");
    h.size.y = 3000.0;
    h.press("Show the lines that need Sorrel");
    h.press("Read its instructions: Sorrel");
    assert!(h.page().unfolded.contains(&(612, false)) && h.page().unfolded.contains(&(612, true)) && h.page().unfolded.len() == 2);
    h.press("Hide the lines that need Sorrel");
    assert!(!h.page().unfolded.contains(&(612, false)));
}

#[test]
fn commands_have_to_be_chosen_and_whats_missing_takes_an_approve_anyway() {
    let mut h = Hand::on("project-plan-choose");
    h.size.y = 3600.0;
    assert!(h.find("Approve").is_none(), "not before the choice");
    h.press("Choose about commands");
    assert!(h.page().plan == crate::projects_ui::PlanTab::Tools && h.p().commands_said.is_none(), "it only leads there");
    let n = h.run(vec![]);
    let picked = |n: &Node| n.name().is_some_and(|x| x.starts_with("Commands in this project's folder")) && n.toggled() == Some(egui::accesskit::Toggled::True);
    assert!(!n.iter().any(picked), "nothing is chosen beforehand");
    h.press("Commands in this project's folder: No commands");
    assert!(h.p().commands_said == Some(false) && !h.p().commands && h.p().state == State::Plan);
    // whether the engines can be held to that is looked at first
    assert!(h.p().trying() && h.find("Approve anyway").is_none());
    h.press("Approve and start");
    assert!(h.p().state == State::Plan, "not while it's being looked at");
    h.press("Skip what's still being tried");
    assert!(h.find("Approve and start").is_none());
    h.press("Approve anyway");
    assert!(h.p().state == State::Running && h.p().decided.iter().any(|d| d.contains("wasn't in reach")));
}

#[test]
fn whats_missing_can_be_tried_again_and_commands_changed_later() {
    let mut h = Hand::on("project-plan-tools-no");
    h.size.y = 3600.0;
    h.press("Try again: Tansy, the program node");
    assert!(h.p().trying() && h.find("Approve anyway").is_none(), "it waits for the answer");
    h.press("Skip what's still being tried");
    assert!(!h.p().trying());
    let mut h = Hand::on("project-dash-folder-no");
    h.size.y = 3000.0;
    h.press("Commands in this project's folder: Yes, allow commands");
    assert!(h.p().commands && h.p().asks.iter().all(|a| a.answer.is_some()), "and the card about it is gone");
    let mut h = Hand::on("project-ahead");
    h.press("Start stage 4");
    assert!(h.p().stages[2].without && h.page().sheet == Sheet::None);
}

#[test]
fn a_request_to_look_needs_words_and_couldnt_is_always_there() {
    let mut h = Hand::on("project-look-tell");
    h.press("Tell them");
    assert!(h.p().asks[0].answer.is_none(), "nothing was said");
    h.write("Look at today's payments: What you saw", "Three, no red");
    h.press("Tell them");
    assert!(h.p().asks[0].answer.as_deref().is_some_and(|a| a.contains("Three, no red")));
    let mut h = Hand::on("project-dash");
    h.press("I couldn't");
    assert!(h.p().asks[0].answer.as_deref().is_some_and(|a| a.starts_with("Couldn't")));
}

#[test]
fn a_remark_about_the_team_is_kept_or_put_right_from_the_team_tab() {
    let mut h = Hand::on("project-plan-fit");
    h.size.y = 2600.0;
    let n = h.app.fits(h.p()).len();
    assert!(n >= 2 && h.p().state == State::Plan);
    h.press("Use Opus 5.5: Tansy");
    assert!(h.app.agents.iter().any(|a| a.name == "Tansy" && a.model.contains("opus")));
    h.press("Keep it: Wren");
    assert!(h.p().fit_ok.len() == 1 && h.app.fits(h.p()).iter().all(|f| !f.text.starts_with("Wren")));
    h.press("Approve");
    assert!(h.p().state == State::Running, "remarks don't stop it");
}
