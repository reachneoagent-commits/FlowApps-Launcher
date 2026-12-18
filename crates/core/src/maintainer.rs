//! Settings → Maintainer: keeping the FlowApps forks in step with the projects they came from.
//!
//! After signing in to GitHub with an account that can push to the FlowApps repositories, the
//! maintainer sees each app's upstream status and can run its **Upstream check**, **Upstream
//! prepare** and release workflows (see `docs/UPSTREAM.md` in each repository). Everyone else's
//! launcher shows nothing: GitHub refuses those calls without write access anyway.
//!
//! This module is pure and wasm-safe: the list of repositories, what the UI shows and the parsing
//! of GitHub's answers. The desktop backend does the HTTP and keeps the token in the system
//! keychain.

use serde_json::Value;

/// The GitHub organisation that hosts the FlowApps repositories.
pub const ORG: &str = "reachneoagent-commits";
/// Write access to this repository is what makes an account a maintainer.
pub const ACCESS_REPO: &str = "reachneoagent-commits/FlowApps-Launcher";
/// The GitHub OAuth App (or GitHub App) that the device-code sign-in uses. A client ID is not a
/// secret: it is the "FlowApps Launcher Maintainer" OAuth App of reachneoagent-commits, with
/// device flow on. A build can point at another app with `FLOWAPPS_LAUNCHER_GITHUB_CLIENT_ID`;
/// set it empty to leave the Maintainer section out.
pub const CLIENT_ID: &str = match option_env!("FLOWAPPS_LAUNCHER_GITHUB_CLIENT_ID") {
    Some(id) => id,
    None => "Ov23liRU7wiG9wvCthY9",
};
/// OAuth scope: running workflows and reading issues and pull requests of private repositories.
/// Ignored when [`CLIENT_ID`] is a GitHub App, whose own permissions apply instead.
pub const SCOPE: &str = "repo";
/// The only page the sign-in sends the person to.
pub const DEVICE_PAGE: &str = "https://github.com/login/device";
/// The prefix of the branches `upstream.py prepare` pushes.
pub const SYNC_BRANCH_PREFIX: &str = "upstream-sync/";

/// How an app is released.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    /// Run this workflow; it publishes the version in the repository.
    Workflow(&'static str),
    /// Run this workflow with the version to publish in the named input.
    WorkflowWithVersion { file: &'static str, input: &'static str },
    /// Pushing a `v*` tag releases: the launcher opens GitHub's new-release page.
    Tag,
}

/// One maintained repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repo {
    pub name: &'static str,
    /// `owner/name`.
    pub repo: &'static str,
    /// The weekly upstream check workflow, where the app has an upstream.
    pub check: Option<&'static str>,
    /// The on-demand prepare workflow.
    pub prepare: Option<&'static str>,
    pub release: Option<Release>,
}

impl Repo {
    pub fn web(&self) -> String {
        format!("https://github.com/{}", self.repo)
    }
}

const CHECK: Option<&str> = Some("upstream-check.yml");
const PREPARE: Option<&str> = Some("upstream-prepare.yml");

/// Every repository the Maintainer section lists, the launcher first.
pub const REPOS: &[Repo] = &[
    Repo { name: "FlowApps Launcher", repo: ACCESS_REPO, check: CHECK, prepare: PREPARE, release: Some(Release::Workflow("release.yml")) },
    Repo {
        name: "Gramflow",
        repo: "reachneoagent-commits/gramflow",
        check: Some("upstream-watch.yml"),
        prepare: Some("upstream-merge.yml"),
        release: Some(Release::Workflow("gramflow-release.yml")),
    },
    Repo { name: "Voxflow", repo: "reachneoagent-commits/voxflow", check: CHECK, prepare: PREPARE, release: Some(Release::Workflow("release.yml")) },
    Repo {
        name: "Mailflow",
        repo: "reachneoagent-commits/mailflow",
        check: CHECK,
        prepare: PREPARE,
        release: Some(Release::Workflow("release.yml")),
    },
    Repo {
        name: "Buildflow",
        repo: "reachneoagent-commits/buildflow",
        check: CHECK,
        prepare: PREPARE,
        release: Some(Release::Workflow("release.yml")),
    },
    Repo {
        name: "Cleanflow",
        repo: "reachneoagent-commits/cleanflow",
        check: Some("cleanflow-upstream-check.yml"),
        // Engine merges are done by hand: see docs/CLEANFLOW.md in the repo.
        prepare: None,
        release: Some(Release::Workflow("cleanflow-release.yml")),
    },
    Repo {
        name: "Writeflow",
        repo: "reachneoagent-commits/writeflow",
        check: CHECK,
        // Its notice lists reference pattern lists that a person reads; its main upstream is merged by running "Upstream prepare" in Actions.
        prepare: None,
        release: Some(Release::WorkflowWithVersion { file: "release-app.yml", input: "version" }),
    },
    Repo {
        name: "VPNFlow",
        repo: "reachneoagent-commits/vpnflow",
        check: CHECK,
        prepare: PREPARE,
        release: Some(Release::WorkflowWithVersion { file: "release-desktop.yml", input: "confirm_version" }),
    },
    Repo {
        name: "Irisflow",
        repo: "reachneoagent-commits/irisflow",
        // Not a fork: the check reports newer LiveKit releases; updates come as Dependabot PRs.
        check: CHECK,
        prepare: None,
        release: Some(Release::WorkflowWithVersion { file: "release-app.yml", input: "version" }),
    },
    Repo { name: "Wordflow", repo: "reachneoagent-commits/wordflow", check: CHECK, prepare: PREPARE, release: Some(Release::Tag) },
    Repo { name: "Excelflow", repo: "reachneoagent-commits/excelflow", check: CHECK, prepare: PREPARE, release: Some(Release::Tag) },
    Repo { name: "PDFflow", repo: "reachneoagent-commits/pdfflow", check: CHECK, prepare: PREPARE, release: Some(Release::Tag) },
    Repo { name: "Slideflow", repo: "reachneoagent-commits/slideflow", check: CHECK, prepare: PREPARE, release: Some(Release::Tag) },
    Repo { name: "TVflow", repo: "reachneoagent-commits/tvflow", check: None, prepare: None, release: None },
];

pub fn find(repo: &str) -> Option<&'static Repo> {
    REPOS.iter().find(|r| r.repo == repo)
}

/// The GitHub account the launcher is signed in with.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Account {
    /// No sign-in in this build or on this system (no client ID, no keychain).
    #[default]
    Unavailable,
    SignedOut,
    /// Asking GitHub for a code.
    Starting,
    /// Waiting for the person to enter `user_code` at [`DEVICE_PAGE`].
    Waiting {
        user_code: String,
        expires_at: i64,
    },
    /// Checking the saved or new token.
    Verifying,
    SignedIn {
        login: String,
        can_write: bool,
    },
}

/// A workflow run, as shown next to an app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// `queued`, `in_progress`, `completed`…
    pub status: String,
    /// `success`, `failure`, `cancelled`… once completed.
    pub conclusion: Option<String>,
    pub url: String,
    /// RFC 3339.
    pub created_at: String,
    /// The run's title; an update names the AI that fixes it, e.g. `Upstream prepare (nvidia)`.
    pub title: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    Running,
    Succeeded,
    Failed,
}

impl Run {
    pub fn state(&self) -> RunState {
        if self.status != "completed" {
            RunState::Running
        } else if matches!(self.conclusion.as_deref(), Some("success" | "skipped" | "neutral")) {
            RunState::Succeeded
        } else {
            RunState::Failed
        }
    }
}

/// A titled GitHub page: the open upstream-update issue, the open sync pull request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub title: String,
    pub url: String,
}

/// What the Maintainer section knows about one repository.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct RepoState {
    pub loaded: bool,
    pub loading: bool,
    pub default_branch: Option<String>,
    /// The open `upstream-update` issue: upstream has moved.
    pub issue: Option<Link>,
    /// The open pull request from an `upstream-sync/…` branch.
    pub sync_pr: Option<Link>,
    pub check_run: Option<Run>,
    pub prepare_run: Option<Run>,
    pub release_run: Option<Run>,
    /// When the newest release was published (RFC 3339). A failed run older than this is history:
    /// the app was published some other way since.
    pub published_at: Option<String>,
    /// Why the last update stopped, from the open `upstream-failure` issue.
    pub failure: Option<Failure>,
    pub error: Option<String>,
}

/// Why an update stopped, as the update run wrote it.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Failure {
    /// The short explanation, one line each.
    pub lines: Vec<String>,
    /// The tests that failed, by name; empty when the code didn't build.
    pub tests: Vec<String>,
}

/// A test name the update run can skip: letters, digits, `_` and `::` only.
pub fn valid_test_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 200 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':')
}

/// The newest `upstream-failure` issue from `GET /repos/{repo}/issues`.
pub fn parse_failure(text: &str) -> Option<Failure> {
    let v: Value = serde_json::from_str(text).ok()?;
    let issue = v.as_array()?.iter().find(|i| i.get("pull_request").is_none())?;
    let body = str_field(issue, "body")?;
    let mut out = Failure::default();
    for line in body.lines() {
        let line = line.trim();
        if let Some(json) = line.strip_prefix("<!--flowapps-failure ").and_then(|l| l.strip_suffix("-->")) {
            if let Ok(m) = serde_json::from_str::<Value>(json.trim()) {
                out.tests = m
                    .get("tests")
                    .and_then(Value::as_array)
                    .map(|t| t.iter().filter_map(Value::as_str).filter(|n| valid_test_name(n)).take(50).map(String::from).collect())
                    .unwrap_or_default();
            }
        } else if !line.is_empty() && !line.starts_with("Run:") {
            out.lines.push(clean(&line.replace('`', ""), 200));
        }
    }
    out.lines.truncate(12);
    (!out.lines.is_empty()).then_some(out)
}

/// The body of `PUT /repos/{repo}/contents/rebrand/upstream.json` that lists `tests` as skipped for
/// the next update, from the file's current `GET` answer. The update run clears the list once it ships.
pub fn skip_update_body(contents: &str, tests: &[String], branch: &str) -> Option<String> {
    use base64::Engine;
    let engine = base64::engine::general_purpose::STANDARD;
    let v: Value = serde_json::from_str(contents).ok()?;
    let sha = str_field(&v, "sha")?;
    let raw: String = str_field(&v, "content")?.chars().filter(|c| !c.is_whitespace()).collect();
    let mut config: Value = serde_json::from_slice(&engine.decode(raw).ok()?).ok()?;
    if tests.is_empty() || !tests.iter().all(|t| valid_test_name(t)) {
        return None;
    }
    config.as_object_mut()?.insert("skip".into(), Value::from(tests.to_vec()));
    let text = serde_json::to_string_pretty(&config).ok()? + "\n";
    Some(
        serde_json::json!({
            "message": "ci: skip the failing tests for the next upstream update (chosen in the launcher)",
            "content": engine.encode(text),
            "sha": sha,
            "branch": branch,
        })
        .to_string(),
    )
}

/// Everything the Maintainer section draws.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct View {
    pub account: Account,
    /// In the order of [`REPOS`].
    pub repos: Vec<RepoState>,
    /// The last thing that happened, and whether it was a failure.
    pub message: Option<(String, bool)>,
    /// The NVIDIA model saved for updates (the `NIM_MODEL` variable), if one was chosen.
    pub nim_model: Option<String>,
    /// The NVIDIA models that can be chosen, once loaded.
    pub nim_models: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    SignIn,
    CancelSignIn,
    SignOut,
    /// Reload every repository's status.
    Refresh,
    /// Reload one repository's status.
    Reload(&'static str),
    /// Run one repository's upstream check.
    Check(&'static str),
    /// Run every repository's upstream check.
    CheckAll,
    /// Run one repository's upstream prepare.
    Prepare(&'static str),
    /// Save this NVIDIA model for every app's updates; `None` goes back to automatic.
    SetModel(Option<String>),
    /// Run the update again with this AI fixing what it finds.
    Fix {
        repo: &'static str,
        fixer: Fixer,
    },
    /// Run the update again for every app whose last try failed, with this AI.
    FixAll(Fixer),
    /// Skip these failing tests for the next update only, then run the update.
    SkipAndUpdate {
        repo: &'static str,
        tests: Vec<String>,
    },
    /// Run one repository's release workflow, with the version where it asks for one.
    Release {
        repo: &'static str,
        version: Option<String>,
    },
}

/// The models NVIDIA lists that can chat and call tools, sorted. Embedding, safety and the like are left out.
pub fn parse_models(body: &str) -> Vec<String> {
    const NOT: [&str; 14] = [
        "embed",
        "safety",
        "guard",
        "clip",
        "detector",
        "pii",
        "translate",
        "retriev",
        "topic-control",
        "decider",
        "calibration",
        "cosmos",
        "vlm",
        "starcoder",
    ];
    let Ok(v) = serde_json::from_str::<Value>(body) else { return Vec::new() };
    let mut ids: Vec<String> = v
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| m.get("id").and_then(Value::as_str))
        .filter(|id| valid_model(id) && !NOT.iter().any(|n| id.contains(n)))
        .map(str::to_string)
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// A model name as NVIDIA writes it, `maker/name`: safe to hand to the update workflow.
pub fn valid_model(id: &str) -> bool {
    (3..=80).contains(&id.len()) && id.contains('/') && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '/'))
}

/// The AI that fixes conflicts and failures in an update. The workflow reads it as its `fixer` input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixer {
    Nvidia,
    Claude,
}

impl Fixer {
    pub fn input(self) -> &'static str {
        match self {
            Fixer::Nvidia => "nvidia",
            Fixer::Claude => "claude",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Fixer::Nvidia => "NVIDIA",
            Fixer::Claude => "Claude",
        }
    }
}

/// The Maintainer service a desktop host offers. Quick to call: work happens on other threads.
pub trait Maintainer {
    /// Starts loading the saved sign-in the first time it's asked.
    fn view(&mut self) -> View;
    fn act(&mut self, action: Action);
}

/// What a repository is doing, or what to do with it next. Each one shows a single button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Checking,
    Updating,
    Publishing,
    /// Upstream has changes to bring in; `failed` when the last try didn't finish.
    Update {
        failed: bool,
    },
    /// The last publish failed.
    Release,
    /// Nothing to do but look again.
    Check(Standing),
}

/// How a repository stands when there is nothing to bring in or publish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    UpToDate,
    /// Updated since the last check, whose notice is therefore out of date.
    Updated,
    CheckFailed,
    /// Upstream moved, but this app has no automatic update.
    ByHand,
}

/// The step a repository is at. Dates are GitHub's RFC 3339, which sort as text.
pub fn next_step(repo: &Repo, state: &RepoState) -> Step {
    let is = |run: &Option<Run>, wanted: RunState| run.as_ref().is_some_and(|r| r.state() == wanted);
    let when = |run: &Option<Run>| run.as_ref().map(|r| r.created_at.clone()).unwrap_or_default();
    if is(&state.release_run, RunState::Running) {
        return Step::Publishing;
    }
    if is(&state.prepare_run, RunState::Running) {
        return Step::Updating;
    }
    if is(&state.check_run, RunState::Running) {
        return Step::Checking;
    }
    let current = |run: &Option<Run>| state.published_at.as_ref().is_none_or(|p| *p <= when(run));
    if is(&state.release_run, RunState::Failed) && current(&state.release_run) && when(&state.release_run) >= when(&state.prepare_run) {
        return Step::Release;
    }
    let updated = is(&state.prepare_run, RunState::Succeeded) && when(&state.prepare_run) > when(&state.check_run);
    if state.issue.is_some() && !updated {
        return if repo.prepare.is_some() {
            Step::Update { failed: is(&state.prepare_run, RunState::Failed) && current(&state.prepare_run) }
        } else {
            Step::Check(Standing::ByHand)
        };
    }
    Step::Check(if is(&state.check_run, RunState::Failed) {
        Standing::CheckFailed
    } else if updated {
        Standing::Updated
    } else {
        Standing::UpToDate
    })
}

/// The number of new commits an upstream-update issue's title reports.
pub fn new_commits(title: &str) -> Option<u32> {
    let before = title.split(" new commit").next().filter(|b| b.len() < title.len())?;
    before.rsplit(' ').next()?.parse().ok()
}

// ---- GitHub's answers. All of it is untrusted. ----

/// GitHub's answer to the device-code request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub interval: u64,
    pub expires_in: i64,
}

fn str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_string)
}

/// A short, printable piece of untrusted text.
fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect()
}

/// Only GitHub's own web pages are kept as links.
fn github_page(url: Option<String>) -> Option<String> {
    url.filter(|u| u.starts_with("https://github.com/") && crate::release::safe_web_link(u))
}

pub fn parse_device_code(text: &str) -> Result<DeviceCode, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("unreadable answer from GitHub ({e})"))?;
    if let Some(error) = str_field(&v, "error") {
        return Err(clean(&str_field(&v, "error_description").unwrap_or(error), 200));
    }
    let device_code = str_field(&v, "device_code").filter(|c| !c.is_empty() && c.len() <= 200).ok_or("GitHub sent no device code")?;
    let user_code = str_field(&v, "user_code")
        .filter(|c| !c.is_empty() && c.len() <= 20 && c.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        .ok_or("GitHub sent no sign-in code")?;
    let interval = v.get("interval").and_then(Value::as_u64).unwrap_or(5).clamp(1, 60);
    let expires_in = v.get("expires_in").and_then(Value::as_i64).unwrap_or(900).clamp(60, 3600);
    Ok(DeviceCode { device_code, user_code, interval, expires_in })
}

/// One poll of the device-code token endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TokenPoll {
    Token(String),
    Pending,
    SlowDown,
    Expired,
    Denied,
    Failed(String),
}

pub fn parse_token_poll(text: &str) -> TokenPoll {
    let Ok(v) = serde_json::from_str::<Value>(text) else { return TokenPoll::Failed("unreadable answer from GitHub".into()) };
    if let Some(token) = str_field(&v, "access_token").filter(|t| !t.is_empty() && t.len() <= 500 && t.chars().all(|c| c.is_ascii_graphic())) {
        return TokenPoll::Token(token);
    }
    match str_field(&v, "error").as_deref() {
        Some("authorization_pending") => TokenPoll::Pending,
        Some("slow_down") => TokenPoll::SlowDown,
        Some("expired_token") => TokenPoll::Expired,
        Some("access_denied") => TokenPoll::Denied,
        Some(other) => TokenPoll::Failed(clean(&str_field(&v, "error_description").unwrap_or_else(|| other.to_string()), 200)),
        None => TokenPoll::Failed("GitHub sent no token".into()),
    }
}

/// The login from `GET /user`.
pub fn parse_login(text: &str) -> Option<String> {
    let v: Value = serde_json::from_str(text).ok()?;
    str_field(&v, "login").filter(|l| !l.is_empty() && l.len() <= 39 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

/// From `GET /repos/{repo}`: whether this account can push, and the default branch.
pub fn parse_repo(text: &str) -> (bool, Option<String>) {
    let Ok(v) = serde_json::from_str::<Value>(text) else { return (false, None) };
    let push = v.pointer("/permissions/push").and_then(Value::as_bool).unwrap_or(false);
    let branch = str_field(&v, "default_branch").filter(|b| !b.is_empty() && b.len() <= 100 && !b.chars().any(|c| c.is_control() || c == ' '));
    (push, branch)
}

/// The newest run from `GET /repos/{repo}/actions/workflows/{file}/runs`.
pub fn parse_latest_run(text: &str) -> Option<Run> {
    let v: Value = serde_json::from_str(text).ok()?;
    let run = v.get("workflow_runs")?.as_array()?.first()?;
    Some(Run {
        status: clean(&str_field(run, "status")?, 30),
        conclusion: str_field(run, "conclusion").map(|c| clean(&c, 30)),
        url: github_page(str_field(run, "html_url"))?,
        created_at: clean(&str_field(run, "created_at").unwrap_or_default(), 40),
        title: clean(&str_field(run, "display_title").unwrap_or_default(), 80),
    })
}

/// `published_at` from `GET /repos/{repo}/releases/latest`.
pub fn parse_published(text: &str) -> Option<String> {
    let v: Value = serde_json::from_str(text).ok()?;
    str_field(&v, "published_at").map(|d| clean(&d, 40))
}

/// The first open issue (not pull request) from `GET /repos/{repo}/issues`.
pub fn parse_issue(text: &str) -> Option<Link> {
    let v: Value = serde_json::from_str(text).ok()?;
    v.as_array()?
        .iter()
        .filter(|i| i.get("pull_request").is_none())
        .find_map(|i| Some(Link { title: clean(&str_field(i, "title")?, 200), url: github_page(str_field(i, "html_url"))? }))
}

/// The open pull request from an `upstream-sync/…` branch in `GET /repos/{repo}/pulls`.
pub fn parse_sync_pr(text: &str) -> Option<Link> {
    let v: Value = serde_json::from_str(text).ok()?;
    v.as_array()?.iter().find_map(|p| {
        let head = p.pointer("/head/ref").and_then(Value::as_str)?;
        if !head.starts_with(SYNC_BRANCH_PREFIX) {
            return None;
        }
        Some(Link { title: clean(&str_field(p, "title")?, 200), url: github_page(str_field(p, "html_url"))? })
    })
}

/// The body of a workflow dispatch.
pub fn dispatch_body(branch: &str, inputs: &[(&str, &str)]) -> String {
    let inputs: serde_json::Map<String, Value> = inputs.iter().map(|(k, v)| ((*k).to_string(), Value::String((*v).to_string()))).collect();
    serde_json::json!({ "ref": branch, "inputs": inputs }).to_string()
}

/// A version someone typed for a release: digits and dots, optionally a `-pre` part.
pub fn valid_version(v: &str) -> bool {
    let v = v.trim();
    !v.is_empty()
        && v.len() <= 40
        && v.chars().next().is_some_and(|c| c.is_ascii_digit())
        && v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_step_at_a_time_from_check_to_update_to_check() {
        let repo = &REPOS[2];
        let run = |conclusion: Option<&str>, at: &str| {
            Some(Run {
                status: if conclusion.is_some() { "completed" } else { "in_progress" }.into(),
                conclusion: conclusion.map(Into::into),
                url: "https://github.com/o/r".into(),
                created_at: at.into(),
                title: String::new(),
            })
        };
        let mut state = RepoState { loaded: true, check_run: run(Some("success"), "1"), ..RepoState::default() };
        assert_eq!(next_step(repo, &state), Step::Check(Standing::UpToDate));
        state.issue = Some(Link { title: "Upstream update available: 2194 new commit(s), up to d63".into(), url: String::new() });
        assert_eq!(next_step(repo, &state), Step::Update { failed: false });
        state.prepare_run = run(None, "2");
        assert_eq!(next_step(repo, &state), Step::Updating);
        state.release_run = run(None, "3");
        assert_eq!(next_step(repo, &state), Step::Publishing);
        state.prepare_run = run(Some("success"), "2");
        state.release_run = run(Some("success"), "3");
        assert_eq!(next_step(repo, &state), Step::Check(Standing::Updated), "the old notice no longer counts");
        state.release_run = run(Some("failure"), "3");
        assert_eq!(next_step(repo, &state), Step::Release);
        state.release_run = None;
        state.prepare_run = run(Some("failure"), "4");
        assert_eq!(next_step(repo, &state), Step::Update { failed: true });
        state.published_at = Some("5".into());
        assert_eq!(next_step(repo, &state), Step::Update { failed: false }, "a failure older than the newest release is history");
        state.published_at = None;
        state.issue = None;
        assert_eq!(next_step(repo, &state), Step::Check(Standing::UpToDate), "an old failure with nothing pending is not shown");
        state.release_run = run(Some("failure"), "3");
        state.published_at = Some("4".into());
        assert_eq!(next_step(repo, &state), Step::Check(Standing::UpToDate), "a failed publish that was redone by hand is history");
    }

    #[test]
    fn a_failure_notice_names_the_tests_and_a_skip_is_one_commit() {
        let issue = serde_json::json!([{ "body": "2 tests failed after the update was merged:\n- `a::b`: oops\n- `c`\n\nRun: https://github.com/o/r/actions/runs/1\n\n<!--flowapps-failure {\"tests\": [\"a::b\", \"c\", \"bad name; rm\"], \"built\": true}-->\n" }]).to_string();
        let f = parse_failure(&issue).unwrap();
        assert_eq!(f.tests, ["a::b", "c"], "a name that isn't a plain test name is dropped");
        assert_eq!(f.lines.len(), 3);
        assert!(f.lines.iter().all(|l| !l.contains("Run:") && !l.contains("flowapps")));
        assert!(parse_failure(r#"[{"pull_request":{},"body":"x"}]"#).is_none());
        use base64::Engine;
        let engine = base64::engine::general_purpose::STANDARD;
        let file = serde_json::json!({ "sha": "abc", "content": engine.encode("{\n  \"repo\": \"o/r\"\n}\n") }).to_string();
        let body: Value = serde_json::from_str(&skip_update_body(&file, &f.tests, "main").unwrap()).unwrap();
        assert_eq!(body["sha"], "abc");
        assert_eq!(body["branch"], "main");
        let written = String::from_utf8(engine.decode(body["content"].as_str().unwrap()).unwrap()).unwrap();
        let config: Value = serde_json::from_str(&written).unwrap();
        assert_eq!(config["skip"], serde_json::json!(["a::b", "c"]));
        assert_eq!(config["repo"], "o/r");
        assert!(skip_update_body(&file, &["x y".to_string()], "main").is_none());
        assert!(skip_update_body(&file, &[], "main").is_none());
    }

    #[test]
    fn the_commit_count_comes_from_the_issue_title() {
        assert_eq!(new_commits("Upstream update available: 2194 new commit(s), up to d63"), Some(2194));
        assert_eq!(new_commits("LiveKit update available"), None);
    }

    #[test]
    fn every_repo_is_in_the_org_and_listed_once() {
        for (i, r) in REPOS.iter().enumerate() {
            assert!(r.repo.starts_with(&format!("{ORG}/")), "{}", r.repo);
            assert!(REPOS[i + 1..].iter().all(|o| o.repo != r.repo), "{} twice", r.repo);
            assert!(r.prepare.is_none() || r.check.is_some(), "{} prepares without a check", r.repo);
        }
        assert_eq!(REPOS[0].repo, ACCESS_REPO);
    }

    #[test]
    fn device_code_is_read_and_bounded() {
        let code = parse_device_code(
            r#"{"device_code":"abc","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":5}"#,
        )
        .unwrap();
        assert_eq!(code, DeviceCode { device_code: "abc".into(), user_code: "WDJB-MJHT".into(), interval: 5, expires_in: 900 });
        assert!(parse_device_code(r#"{"device_code":"abc","user_code":"<script>"}"#).is_err());
        assert_eq!(
            parse_device_code(r#"{"error":"unauthorized_client","error_description":"Device flow is off"}"#).unwrap_err(),
            "Device flow is off"
        );
    }

    #[test]
    fn token_polls_are_told_apart() {
        assert_eq!(parse_token_poll(r#"{"access_token":"gho_x","token_type":"bearer"}"#), TokenPoll::Token("gho_x".into()));
        assert_eq!(parse_token_poll(r#"{"error":"authorization_pending"}"#), TokenPoll::Pending);
        assert_eq!(parse_token_poll(r#"{"error":"slow_down","interval":10}"#), TokenPoll::SlowDown);
        assert_eq!(parse_token_poll(r#"{"error":"expired_token"}"#), TokenPoll::Expired);
        assert_eq!(parse_token_poll(r#"{"error":"access_denied"}"#), TokenPoll::Denied);
        assert!(matches!(parse_token_poll("nope"), TokenPoll::Failed(_)));
        assert!(matches!(parse_token_poll(r#"{"access_token":"has space"}"#), TokenPoll::Failed(_)));
    }

    #[test]
    fn repo_permission_and_branch() {
        assert_eq!(parse_repo(r#"{"default_branch":"main","permissions":{"admin":false,"push":true}}"#), (true, Some("main".into())));
        assert_eq!(parse_repo(r#"{"default_branch":"main","permissions":{"push":false}}"#), (false, Some("main".into())));
        assert_eq!(parse_repo(r#"{"default_branch":"main"}"#), (false, Some("main".into())));
        assert_eq!(parse_login(r#"{"login":"octo-cat"}"#), Some("octo-cat".into()));
        assert_eq!(parse_login(r#"{"login":"no way"}"#), None);
    }

    #[test]
    fn runs_issues_and_pulls_keep_only_github_pages() {
        let run = parse_latest_run(
            r#"{"workflow_runs":[{"status":"completed","conclusion":"failure","html_url":"https://github.com/o/r/actions/runs/1","created_at":"2026-11-27T10:00:00Z"}]}"#,
        )
        .unwrap();
        assert_eq!(run.state(), RunState::Failed);
        assert!(parse_latest_run(r#"{"workflow_runs":[]}"#).is_none());
        assert!(parse_latest_run(r#"{"workflow_runs":[{"status":"queued","html_url":"https://evil.example/x"}]}"#).is_none());
        let queued = parse_latest_run(r#"{"workflow_runs":[{"status":"queued","html_url":"https://github.com/o/r/actions/runs/2"}]}"#).unwrap();
        assert_eq!(queued.state(), RunState::Running);

        let issues = r#"[{"title":"PR","html_url":"https://github.com/o/r/pull/3","pull_request":{}},{"title":"Upstream moved","html_url":"https://github.com/o/r/issues/4"}]"#;
        assert_eq!(parse_issue(issues), Some(Link { title: "Upstream moved".into(), url: "https://github.com/o/r/issues/4".into() }));
        assert_eq!(parse_issue("[]"), None);

        let pulls = r#"[{"title":"other","html_url":"https://github.com/o/r/pull/1","head":{"ref":"feature"}},
                        {"title":"chore: merge upstream","html_url":"https://github.com/o/r/pull/2","head":{"ref":"upstream-sync/2026-11-27"}}]"#;
        assert_eq!(parse_sync_pr(pulls).unwrap().url, "https://github.com/o/r/pull/2");
    }

    #[test]
    fn fixer_inputs_are_what_the_workflow_accepts() {
        assert_eq!(Fixer::Nvidia.input(), "nvidia");
        assert_eq!(dispatch_body("main", &[("fixer", Fixer::Claude.input())]), r#"{"inputs":{"fixer":"claude"},"ref":"main"}"#);
    }

    #[test]
    fn model_lists_keep_only_chat_models() {
        let body = r#"{"data":[{"id":"nvidia/nv-embedqa-mistral-7b-v2"},{"id":"moonshotai/kimi-k3.1-pro"},{"id":"bad id"},{"id":"nvidia/nemotron-3.5-content-safety"},{"id":"z-ai/glm-5.3-flash"}]}"#;
        assert_eq!(parse_models(body), vec!["moonshotai/kimi-k3.1-pro", "z-ai/glm-5.3-flash"]);
        assert!(!valid_model("x; rm -rf"));
    }

    #[test]
    fn dispatch_bodies_and_versions() {
        assert_eq!(dispatch_body("main", &[]), r#"{"inputs":{},"ref":"main"}"#);
        assert_eq!(dispatch_body("main", &[("version", "1.2.3")]), r#"{"inputs":{"version":"1.2.3"},"ref":"main"}"#);
        assert!(valid_version("0.3.2") && valid_version("1.0.0-rc.1"));
        assert!(!valid_version("") && !valid_version("v1") && !valid_version("1 2") && !valid_version("1;rm"));
    }
}
