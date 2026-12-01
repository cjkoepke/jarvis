use super::checks::subject;
use super::{claude_repo_trust, json_config, Agent};
use crate::check::requirement::{Remedy, Requirement};
use crate::git::repo::Repo;
use crate::paths::Env;
use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const FIXING_RULES: [&str; 5] = [
    "Edit(/**)",
    "Bash(git status *)",
    "Bash(git add *)",
    "Bash(git commit *)",
    "Bash(git restore *)",
];

/// Rules an earlier `repo init` wrote that no review needs any more.
const RETIRED_RULES: [&str; 1] = ["Bash(sed *)"];

const PERMISSIONS: &str = "permissions";
const ALLOWED: &str = "allow";
const DENIED: &str = "deny";

const EDITING_TOOLS: [&str; 3] = ["Edit", "Write", "MultiEdit"];
/// The paths of an edit rule that reach every file of whichever repository a session runs in.
/// Claude Code reads empty brackets as it reads none.
const EVERY_FILE: [&str; 8] = ["", "*", "**", "**/*", "./**", "/**", "/**/*", "//**"];

pub fn fixing_requirements<'a>(agent: &dyn Agent, env: &'a Env, repo: &'a Repo) -> Vec<Requirement<'a>> {
    let mut requirements = vec![trust_requirement(agent, env, repo), permissions_requirement(agent, env, repo)];
    requirements.extend(retired_rules_requirement(agent, repo));
    requirements
}

/// The person's own settings apply in every repository. The repository's only apply once it is
/// trusted.
pub fn may_write(env: &Env, repo: &Repo) -> bool {
    let [in_the_repo, local, own] = settings_read_for(env, repo);
    let of_the_repo = if claude_repo_trust::is_trusted(env, repo).unwrap_or(false) {
        vec![EditRules::of(&in_the_repo), EditRules::of(&local)]
    } else {
        Vec::new()
    };
    editing_is_allowed(&EditRules::of(&own), &of_the_repo)
}

#[derive(PartialEq)]
enum Reach {
    EveryFile,
    SomeFiles,
}

#[derive(Default)]
struct EditRules {
    allowed: Vec<Reach>,
    denied: Vec<Reach>,
}

impl EditRules {
    /// A settings file that cannot be read grants nothing and denies nothing.
    fn of(settings_file: &Path) -> EditRules {
        let reaches = |list| -> Vec<Reach> {
            let rules = rules_in(settings_file, list).unwrap_or_default();
            rules.iter().filter_map(Value::as_str).filter_map(reach_of_edit_rule).collect()
        };
        EditRules {
            allowed: reaches(ALLOWED),
            denied: reaches(DENIED),
        }
    }
}

/// A rule of the person's own is written for every repository, so it only counts here when it
/// reaches every file. A rule of the repository's is about this repository whatever its path. A
/// rule that denies every file overrides both.
fn editing_is_allowed(own: &EditRules, of_the_repo: &[EditRules]) -> bool {
    let denied = of_the_repo
        .iter()
        .chain([own])
        .any(|rules| rules.denied.contains(&Reach::EveryFile));
    let allowed = own.allowed.contains(&Reach::EveryFile) || of_the_repo.iter().any(|rules| !rules.allowed.is_empty());
    allowed && !denied
}

/// How far a rule lets a tool that writes files reach. Nothing for a rule about another tool.
fn reach_of_edit_rule(rule: &str) -> Option<Reach> {
    if rule == "*" {
        return Some(Reach::EveryFile);
    }
    let (tool, path) = match rule.split_once('(') {
        Some((tool, path)) => (tool, Some(path.strip_suffix(')')?)),
        None => (rule, None),
    };
    if !EDITING_TOOLS.contains(&tool) {
        return None;
    }
    let reaches_every_file = path.is_none_or(|path| EVERY_FILE.contains(&path));
    Some(if reaches_every_file { Reach::EveryFile } else { Reach::SomeFiles })
}

fn trust_requirement<'a>(agent: &dyn Agent, env: &'a Env, repo: &'a Repo) -> Requirement<'a> {
    let trust = subject(agent, "trust");
    let folder = claude_repo_trust::folder(repo);
    let file = claude_repo_trust::file(env);
    match claude_repo_trust::is_trusted(env, repo) {
        Ok(true) => trust.ok(format!("{} is trusted in {}", folder.display(), file.display())).into(),
        Ok(false) => trust
            .fail(format!(
                "{} is not trusted in {}, so its permission rules are ignored; run `jarvis repo init`",
                folder.display(),
                file.display()
            ))
            .remedied_by(Remedy {
                subject: agent.id(),
                summary: format!("trust for {} in {}", folder.display(), file.display()),
                grants_trust: true,
                change: Box::new(|| claude_repo_trust::trust(env, repo)),
            }),
        Err(error) => trust.fail(format!("{error:#}; repair that file")).into(),
    }
}

fn permissions_requirement<'a>(agent: &dyn Agent, env: &'a Env, repo: &'a Repo) -> Requirement<'a> {
    let permissions = subject(agent, "permissions");
    let mut allowed = Vec::new();
    for settings_file in settings_read_for(env, repo) {
        match rules_in(&settings_file, ALLOWED) {
            Ok(rules) => allowed.extend(rules),
            Err(error) => return permissions.fail(format!("{error:#}; repair that file")).into(),
        }
    }
    let not_allowed = fixing_rules_missing_from(&allowed);
    if not_allowed.is_empty() {
        return permissions.ok("the reviewer may edit and commit").into();
    }
    let settings_file = repo_settings(repo);
    permissions
        .fail(format!(
            "{} not allowed in {}; run `jarvis repo init`",
            not_allowed.join(", "),
            settings_file.display()
        ))
        .remedied_by(Remedy {
            subject: agent.id(),
            summary: format!("rules to edit and commit in {}", settings_file.display()),
            grants_trust: false,
            change: Box::new(move || add_fixing_rules(&settings_file)),
        })
}

/// A rule jarvis once wrote stays until the person agrees to drop it: nothing tells it from one
/// they added themselves.
fn retired_rules_requirement<'a>(agent: &dyn Agent, repo: &'a Repo) -> Option<Requirement<'a>> {
    let settings_file = repo_settings(repo);
    let allowed = rules_in(&settings_file, ALLOWED).ok()?;
    let left_over: Vec<&str> = RETIRED_RULES
        .into_iter()
        .filter(|rule| allowed.iter().any(|allowed| allowed == rule))
        .collect();
    if left_over.is_empty() {
        return None;
    }
    let rules = left_over.join(", ");
    let check = subject(agent, "retired rules").warn(format!(
        "{rules} in {} came from an earlier `jarvis repo init` and no review needs it; `jarvis repo audit` offers to remove it",
        settings_file.display()
    ));
    Some(check.remedied_by(Remedy {
        subject: agent.id(),
        summary: format!("{rules} removed from {}", settings_file.display()),
        grants_trust: false,
        change: Box::new(move || remove_retired_rules(&settings_file)),
    }))
}

fn repo_settings(repo: &Repo) -> PathBuf {
    repo.root.join(".claude/settings.json")
}

fn settings_read_for(env: &Env, repo: &Repo) -> [PathBuf; 3] {
    [
        repo_settings(repo),
        repo.root.join(".claude/settings.local.json"),
        env.home.join(".claude/settings.json"),
    ]
}

fn rules_in(settings_file: &Path, list: &str) -> Result<Vec<Value>> {
    let settings = json_config::read(settings_file)?;
    let rules = settings.get(PERMISSIONS).and_then(|permissions| permissions.get(list));
    Ok(rules.and_then(Value::as_array).cloned().unwrap_or_default())
}

fn fixing_rules_missing_from(allowed: &[Value]) -> Vec<&'static str> {
    let is_allowed = |rule: &&str| allowed.iter().any(|allowed| allowed == rule);
    FIXING_RULES.into_iter().filter(|rule| !is_allowed(rule)).collect()
}

fn add_fixing_rules(settings_file: &Path) -> Result<()> {
    let mut settings = json_config::read(settings_file)?;
    let permissions = settings.entry(PERMISSIONS).or_insert_with(|| json!({}));
    let permissions = permissions
        .as_object_mut()
        .with_context(|| format!("`{PERMISSIONS}` in {} is not an object", settings_file.display()))?;
    let allowed = permissions.entry(ALLOWED).or_insert_with(|| json!([]));
    let allowed = allowed
        .as_array_mut()
        .with_context(|| format!("`{PERMISSIONS}.{ALLOWED}` in {} is not a list", settings_file.display()))?;

    let not_allowed = fixing_rules_missing_from(allowed);
    allowed.extend(not_allowed.into_iter().map(Value::from));
    json_config::write(settings_file, &settings)
}

fn remove_retired_rules(settings_file: &Path) -> Result<()> {
    let mut settings = json_config::read(settings_file)?;
    let allowed = settings.get_mut(PERMISSIONS).and_then(|permissions| permissions.get_mut(ALLOWED));
    if let Some(allowed) = allowed.and_then(Value::as_array_mut) {
        allowed.retain(|rule| !RETIRED_RULES.iter().any(|retired| rule == retired));
    }
    json_config::write(settings_file, &settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(allowed: &[&str], denied: &[&str]) -> EditRules {
        let reaches = |rules: &[&str]| rules.iter().filter_map(|rule| reach_of_edit_rule(rule)).collect();
        EditRules {
            allowed: reaches(allowed),
            denied: reaches(denied),
        }
    }

    #[test]
    fn a_retired_rule_is_only_reported_until_its_remedy_removes_it_alone() {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repo {
            root: dir.path().to_path_buf(),
            git_dirs: Vec::new(),
            signs_commits: false,
        };
        let settings_file = repo_settings(&repo);
        std::fs::create_dir_all(settings_file.parent().unwrap()).unwrap();
        std::fs::write(&settings_file, r#"{"permissions":{"allow":["Bash(ls *)","Bash(sed *)"]}}"#).unwrap();

        let reported = retired_rules_requirement(&crate::agents::claude::Claude, &repo).unwrap();
        assert!(reported.check.status == crate::check::Status::Warn);
        reported.remedy.unwrap().apply().unwrap();

        assert_eq!(rules_in(&settings_file, ALLOWED).unwrap(), [json!("Bash(ls *)")]);
        assert!(retired_rules_requirement(&crate::agents::claude::Claude, &repo).is_none());
    }

    #[test]
    fn a_rule_of_the_persons_own_only_counts_when_it_reaches_every_file() {
        let nothing = rules(&[], &[]);

        assert!(editing_is_allowed(&rules(&["Edit"], &[]), &[]));
        assert!(editing_is_allowed(&rules(&["Edit()"], &[]), &[]));
        assert!(editing_is_allowed(&rules(&["Bash(git add *)", "Write(/**)"], &[]), &[]));
        assert!(!editing_is_allowed(&rules(&["Edit(~/notes/**)", "Bash(sed *)"], &[]), &[]));
        assert!(editing_is_allowed(&nothing, &[rules(&["Edit(docs/**)"], &[])]));
        assert!(!editing_is_allowed(&rules(&["Edit"], &["Edit(/**)"]), &[]));
        assert!(!editing_is_allowed(&rules(&[], &["Edit"]), &[rules(&["Edit(/**)"], &[])]));
        assert!(editing_is_allowed(&rules(&["Edit"], &["Edit(secrets/**)"]), &[]));
    }
}
