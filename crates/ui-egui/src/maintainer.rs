//! Settings → Maintainer: sign in to GitHub, then keep each FlowApps app in step with the project
//! it came from. Every app shows one button for its next step and one line saying where it stands.
//! Update merges, tests and publishes; Release shows only when a publish failed, and asks first.
//!
//! Only the FlowApps maintainers ever see more than the sign-in button, so this panel is English
//! only: its strings are plain literals, not `tl!` (the catalogs don't carry them).

use egui::{RichText, Ui};
use flowapps_launcher_core::maintainer::{
    Account, Action, DEVICE_PAGE, Fixer, REPOS, Release, Repo, RepoState, Run, RunState, Standing, Step, View, new_commits, next_step,
};

use crate::app::Host;
use crate::theme::Tokens;
use crate::widgets::{self, Kind};

/// How often an app with a running job is asked about again.
const POLL_S: f64 = 30.0;

/// The release waiting for confirmation: the repository and the version typed so far.
#[derive(Clone, Default)]
struct Confirm {
    repo: Option<&'static str>,
    version: String,
}

/// A titled box: a hairline frame with a small caps heading, for the Maintainer group.
fn panel(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    let t = Tokens::get(ui.ctx());
    crate::boxes::surface(&t).inner_margin(crate::density::box_margin(ui)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        widgets::hud(ui, title, t.faint);
        ui.add_space(8.0);
        body(ui);
    });
    ui.add_space(14.0);
}

pub(crate) fn settings_maintainer(ui: &mut Ui, host: &mut dyn Host) {
    let Some(maintainer) = host.maintainer() else { return };
    let view = maintainer.view();
    if view.account == Account::Unavailable {
        return;
    }
    let mut actions = Vec::new();
    panel(ui, "Maintainer", |ui| draw(ui, &view, &mut actions));
    let busy = matches!(view.account, Account::Starting | Account::Waiting { .. } | Account::Verifying)
        || view
            .repos
            .iter()
            .any(|r| r.loading || [&r.check_run, &r.prepare_run, &r.release_run].into_iter().flatten().any(|run| run.state() == RunState::Running));
    if busy {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
    }
    // Ask again while jobs run, so each button moves on to its next step by itself.
    let poll_id = egui::Id::unique("maintainer-last-poll");
    let now = ui.input(|i| i.time);
    let last: f64 = ui.data(|d| d.get_temp(poll_id)).unwrap_or(now);
    let due = now - last >= POLL_S;
    if due {
        for (repo, state) in REPOS.iter().zip(&view.repos) {
            if !state.loading && matches!(next_step(repo, state), Step::Checking | Step::Updating | Step::Publishing) {
                actions.push(Action::Reload(repo.repo));
            }
        }
    }
    ui.data_mut(|d| d.insert_temp(poll_id, if due { now } else { last }));
    for action in actions {
        maintainer.act(action);
    }
}

fn draw(ui: &mut Ui, view: &View, actions: &mut Vec<Action>) {
    let t = Tokens::get(ui.ctx());
    if let Some((text, failed)) = &view.message {
        ui.label(RichText::new(text).color(if *failed { t.bad } else { t.good }));
        ui.add_space(6.0);
    }
    match &view.account {
        Account::Unavailable => {}
        Account::SignedOut => {
            ui.label(RichText::new("For the people who maintain the FlowApps repositories.").color(t.muted));
            ui.add_space(6.0);
            if widgets::button(ui, "Maintainer sign-in", Kind::Secondary, 0.0).clicked() {
                actions.push(Action::SignIn);
            }
        }
        Account::Starting | Account::Verifying => {
            ui.horizontal(|ui| {
                crate::widgets::busy_spinner(ui, None, None);
                ui.label(RichText::new("Talking to GitHub…").color(t.muted));
            });
        }
        Account::Waiting { user_code, .. } => {
            ui.label(RichText::new("Enter this code on GitHub to sign in:").color(t.muted));
            ui.label(RichText::new(user_code).monospace().size(22.0).strong());
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if widgets::button(ui, "Copy code and open GitHub", Kind::Primary, 0.0).clicked() {
                    ui.ctx().copy_text(user_code.clone());
                    widgets::open_external_link(ui.ctx(), DEVICE_PAGE);
                }
                if widgets::button(ui, "Cancel", Kind::Secondary, 0.0).clicked() {
                    actions.push(Action::CancelSignIn);
                }
            });
        }
        Account::SignedIn { login, can_write } => {
            if login.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    if widgets::button(ui, "Try again", Kind::Secondary, 0.0).clicked() {
                        actions.push(Action::Refresh);
                    }
                    if widgets::button(ui, "Sign out", Kind::Secondary, 0.0).clicked() {
                        actions.push(Action::SignOut);
                    }
                });
                return;
            }
            ui.label(RichText::new(format!("Signed in to GitHub as {login}.")).color(t.muted));
            if !can_write {
                ui.label(RichText::new("This account can't push to the FlowApps repositories, so there's nothing to run.").color(t.muted));
                ui.add_space(6.0);
                if widgets::button(ui, "Sign out", Kind::Secondary, 0.0).clicked() {
                    actions.push(Action::SignOut);
                }
                return;
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if widgets::button(ui, "Check all apps", Kind::Primary, 0.0).on_hover_text("Run every app's upstream check now").clicked() {
                    actions.push(Action::CheckAll);
                }
                if widgets::button(ui, "Fix all with NVIDIA", Kind::Secondary, 0.0)
                    .on_hover_text("Run the update again for every app that failed, with NVIDIA fixing what fails")
                    .clicked()
                {
                    actions.push(Action::FixAll(Fixer::Nvidia));
                }
                if widgets::button(ui, "Fix all with Claude", Kind::Secondary, 0.0)
                    .on_hover_text("Run the update again for every app that failed, with Claude fixing what fails (uses your Claude plan)")
                    .clicked()
                {
                    actions.push(Action::FixAll(Fixer::Claude));
                }
                if widgets::button(ui, "Refresh", Kind::Secondary, 0.0).clicked() {
                    actions.push(Action::Refresh);
                }
                if widgets::button(ui, "Sign out", Kind::Secondary, 0.0).clicked() {
                    actions.push(Action::SignOut);
                }
            });
            ui.add_space(4.0);
            model_picker(ui, view, actions);
            ui.add_space(4.0);
            ui.label(RichText::new("Update brings in the original project's changes, tests them and publishes. It also runs weekly.").color(t.muted));
            ui.add_space(4.0);
            for (repo, state) in REPOS.iter().zip(&view.repos) {
                ui.separator();
                repo_row(ui, repo, state, actions);
            }
        }
    }
}

/// A model picked in the list but not saved yet.
#[derive(Clone)]
struct Pending(Option<String>);

/// The NVIDIA model that fixes updates: pick one from NVIDIA's list (with a search box) and save it
/// for every app.
fn model_picker(ui: &mut Ui, view: &View, actions: &mut Vec<Action>) {
    const AUTO: &str = "Automatic (recommended)";
    let id = egui::Id::new("maintainer-nim-pick");
    let query_id = egui::Id::new("maintainer-nim-search");
    let saved = view.nim_model.clone();
    // Until something is picked, the saved model shows (it loads after sign-in).
    let pending: Option<Pending> = ui.data(|d| d.get_temp(id));
    let mut pick: Option<String> = pending.map(|p| p.0).unwrap_or_else(|| saved.clone());
    ui.horizontal_wrapped(|ui| {
        ui.label("NVIDIA model");
        let shown = pick.clone().unwrap_or_else(|| AUTO.to_string());
        egui::ComboBox::from_id_salt("maintainer-nim-model").selected_text(shown).width(280.0).show_ui(ui, |ui| {
            let mut query: String = ui.data(|d| d.get_temp(query_id)).unwrap_or_default();
            let search = ui.add(egui::TextEdit::singleline(&mut query).hint_text("Search models").desired_width(260.0));
            if !search.has_focus() && query.is_empty() {
                search.request_focus();
            }
            ui.data_mut(|d| d.insert_temp(query_id, query.clone()));
            let needle = query.trim().to_lowercase();
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                if needle.is_empty() {
                    ui.selectable_value(&mut pick, None, AUTO);
                }
                // A saved model NVIDIA no longer lists stays selectable so it isn't lost silently.
                let mut names: Vec<&String> = view.nim_models.iter().collect();
                if let Some(s) = saved.as_ref().filter(|s| !view.nim_models.contains(s)) {
                    names.push(s);
                }
                let mut shown_any = needle.is_empty();
                for m in names.into_iter().filter(|m| m.to_lowercase().contains(&needle)) {
                    shown_any = true;
                    ui.selectable_value(&mut pick, Some(m.clone()), m);
                }
                if !shown_any {
                    ui.label(RichText::new("No model matches.").weak());
                }
            });
        });
        let changed = pick != saved;
        if ui
            .add_enabled_ui(changed, |ui| widgets::button(ui, "Save", Kind::Primary, 0.0))
            .inner
            .on_hover_text("Use this model for every app's updates")
            .clicked()
        {
            actions.push(Action::SetModel(pick.clone()));
        }
    });
    ui.data_mut(|d| {
        if pick == saved {
            d.remove::<Pending>(id);
        } else {
            d.insert_temp(id, Pending(pick));
        }
    });
    ui.label(
        RichText::new("Automatic tries NVIDIA's best coding models in turn. A model you pick is used on its own.")
            .color(ui.visuals().weak_text_color())
            .small(),
    );
}

/// The line beside a repository's button: where it stands, and a page with the details.
fn status<'a>(t: &Tokens, step: Step, state: &'a RepoState) -> (String, egui::Color32, Option<&'a str>) {
    let run = |run: &'a Option<Run>| run.as_ref().map(|r| r.url.as_str());
    let issue = state.issue.as_ref().map(|i| i.url.as_str());
    let changes = || match state.issue.as_ref().and_then(|i| new_commits(&i.title)) {
        Some(1) => "1 new change".to_string(),
        Some(n) => format!("{n} new changes"),
        None => "New changes".to_string(),
    };
    let checked = state.check_run.as_ref().and_then(|r| r.created_at.get(..10)).map(|d| format!(" · checked {d}")).unwrap_or_default();
    match step {
        Step::Checking => ("Looking for new changes…".into(), t.warn, run(&state.check_run)),
        Step::Updating => {
            let ai = match state.prepare_run.as_ref().map(|r| r.title.as_str()) {
                Some(title) if title.contains("(claude)") => "Claude fixes anything that fails",
                _ => "NVIDIA fixes anything that fails",
            };
            (format!("Merging and testing; {ai}. This can take an hour or more."), t.warn, run(&state.prepare_run))
        }
        Step::Publishing => ("Building the new release…".into(), t.warn, run(&state.release_run)),
        Step::Update { failed: false } => (format!("{} to bring in", changes()), t.warn, issue),
        Step::Update { failed: true } => {
            (format!("{} to bring in. The last try didn't finish, so nothing changed.", changes()), t.bad, run(&state.prepare_run))
        }
        Step::Release => ("The last publish failed.".into(), t.bad, run(&state.release_run)),
        Step::Check(Standing::UpToDate) => (format!("Up to date{checked}"), t.muted, None),
        Step::Check(Standing::Updated) => ("Updated".into(), t.good, run(&state.prepare_run)),
        Step::Check(Standing::CheckFailed) => ("The last check didn't finish.".into(), t.bad, run(&state.check_run)),
        Step::Check(Standing::ByHand) => ("Newer parts are available; these are updated by hand.".into(), t.warn, issue),
    }
}

fn repo_row(ui: &mut Ui, repo: &'static Repo, state: &RepoState, actions: &mut Vec<Action>) {
    let t = Tokens::get(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(repo.name).strong());
        widgets::hud_link(ui, "GitHub", &repo.web());
        if state.loading {
            crate::widgets::busy_spinner(ui, None, None);
        }
    });
    if let Some(error) = &state.error {
        ui.label(RichText::new(error).color(t.bad));
        return;
    }
    if !state.loaded {
        return;
    }
    if repo.check.is_none() {
        ui.label(RichText::new("No upstream to follow.").color(t.muted));
        return;
    }

    let confirm_id = egui::Id::unique("maintainer-release-confirm");
    let mut confirm: Confirm = ui.data(|d| d.get_temp(confirm_id)).unwrap_or_default();
    let confirming = confirm.repo == Some(repo.repo);
    let step = next_step(repo, state);
    let (text, color, url) = status(&t, step, state);
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        let busy = |ui: &mut Ui, label: &str| {
            ui.add_enabled_ui(false, |ui| widgets::button(ui, label, Kind::Secondary, 0.0));
        };
        match step {
            Step::Checking => busy(ui, "Checking…"),
            Step::Updating => busy(ui, "Updating…"),
            Step::Publishing => busy(ui, "Publishing…"),
            Step::Update { .. } => {
                if widgets::button(ui, "Update", Kind::Primary, 0.0).on_hover_text("Merge the new changes, test them and publish").clicked() {
                    actions.push(Action::Prepare(repo.repo));
                }
            }
            Step::Release => {
                if !confirming && widgets::button(ui, "Release", Kind::Primary, 0.0).on_hover_text("Publish what is on GitHub now").clicked() {
                    if repo.release == Some(Release::Tag) {
                        widgets::open_external_link(ui.ctx(), &format!("{}/releases/new", repo.web()));
                    } else {
                        confirm = Confirm { repo: Some(repo.repo), version: String::new() };
                    }
                }
            }
            Step::Check(_) => {
                if widgets::button(ui, "Check", Kind::Secondary, 0.0).on_hover_text("Look for new upstream changes").clicked() {
                    actions.push(Action::Check(repo.repo));
                }
            }
        }
        ui.label(RichText::new(text).color(color));
        if let Some(url) = url {
            widgets::hud_link(ui, "Details", url);
        }
    });
    if matches!(step, Step::Update { failed: true }) {
        ui.add_space(2.0);
        if let Some(failure) = &state.failure {
            for line in &failure.lines {
                ui.label(RichText::new(line).color(t.muted).small());
            }
            ui.add_space(2.0);
        }
        ui.horizontal_wrapped(|ui| {
            if widgets::button(ui, "Fix with NVIDIA", Kind::Secondary, 0.0)
                .on_hover_text("Run the update again and let NVIDIA fix what fails. Free.")
                .clicked()
            {
                actions.push(Action::Fix { repo: repo.repo, fixer: Fixer::Nvidia });
            }
            if widgets::button(ui, "Fix with Claude", Kind::Secondary, 0.0)
                .on_hover_text("Run the update again and let Claude fix what fails. Uses your Claude plan.")
                .clicked()
            {
                actions.push(Action::Fix { repo: repo.repo, fixer: Fixer::Claude });
            }
        });
        if let Some(failure) = state.failure.as_ref().filter(|f| !f.tests.is_empty()) {
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                if widgets::button(ui, "Skip and update", Kind::Secondary, 0.0)
                    .on_hover_text("Skip these tests for this update only. The next update runs them again.")
                    .clicked()
                {
                    actions.push(Action::SkipAndUpdate { repo: repo.repo, tests: failure.tests.clone() });
                }
                ui.label(RichText::new("Skips the failing tests for this update only.").color(t.muted).small());
            });
        }
    }
    if confirming {
        let needs_version = matches!(repo.release, Some(Release::WorkflowWithVersion { .. }));
        ui.add_space(4.0);
        ui.label(RichText::new(format!("Publish a new {} release for everyone?", repo.name)).color(t.warn));
        if needs_version {
            ui.horizontal(|ui| {
                let label = ui.label("Version");
                ui.add(egui::TextEdit::singleline(&mut confirm.version).hint_text("1.2.3").desired_width(120.0)).labelled_by(label.id);
            });
        }
        let ready = !needs_version || flowapps_launcher_core::maintainer::valid_version(&confirm.version);
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled_ui(ready, |ui| widgets::button(ui, "Release now", Kind::Danger, 0.0)).inner.clicked() {
                let version = needs_version.then(|| confirm.version.trim().to_string());
                actions.push(Action::Release { repo: repo.repo, version });
                confirm = Confirm::default();
            }
            if widgets::button(ui, "Cancel", Kind::Secondary, 0.0).clicked() {
                confirm = Confirm::default();
            }
        });
    }
    ui.data_mut(|d| d.insert_temp(confirm_id, confirm));
}
