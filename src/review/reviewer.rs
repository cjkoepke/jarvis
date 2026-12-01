use super::fixes::Fixing;
use super::transcript::{Subject, Transcript};
use crate::agents::{self, Agent, ReviewRun};
use crate::files::find_on_path;
use crate::git::{outgoing::Outgoing, repo::Repo};
use crate::paths::Env;
use crate::process;
use crate::settings::ReviewSettings;
use crate::standards::{Skill, Standards};
use anyhow::{bail, Context, Result};
use std::fmt;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::Duration;

const TIME_LIMIT: Duration = Duration::from_secs(600);

const REVIEW_SKILL: &str = "review";
const STANDARDS_VARIABLE: &str = "JARVIS_STANDARDS";
const COMMITS_VARIABLE: &str = "JARVIS_PUSH_COMMITS";
const COMMIT_FILE_VARIABLE: &str = "JARVIS_PUSH_COMMIT_FILE";
const FIX_VARIABLE: &str = "JARVIS_REVIEW_FIX";
pub const REVIEWING_VARIABLE: &str = "JARVIS_REVIEWING";

pub struct Reviewer<'a> {
    pub agent: &'static dyn Agent,
    pub model: Option<&'a str>,
    pub fixing: Fixing,
    core: &'a str,
    skill: &'a Skill,
}

pub struct Request<'a> {
    pub env: &'a Env,
    pub repo: &'a Repo,
    pub outgoing: &'a Outgoing,
    pub transcript: &'a Transcript,
}

impl fmt::Display for Reviewer<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self.model {
            Some(model) => write!(formatter, "{} on {model}", self.agent.display_name()),
            None => write!(formatter, "{} on its default model", self.agent.display_name()),
        }
    }
}

pub fn choose<'a>(standards: &'a Standards, settings: &'a ReviewSettings) -> Result<Reviewer<'a>> {
    let agent = agents::by_id(&settings.agent).with_context(|| format!("unknown review agent `{}`", settings.agent))?;
    if find_on_path(agent.executable_name()).is_none() {
        bail!("`{}` is not on PATH", agent.executable_name());
    }
    let skill = standards
        .skills
        .iter()
        .find(|skill| skill.name == REVIEW_SKILL)
        .with_context(|| format!("the standards have no `{REVIEW_SKILL}` skill"))?;
    Ok(Reviewer {
        agent,
        model: settings.model.as_deref(),
        fixing: Fixing::SwitchedOff,
        core: &standards.core,
        skill,
    })
}

pub fn ask(reviewer: &Reviewer, request: &Request) -> Result<String> {
    let Request {
        env,
        repo,
        outgoing,
        transcript,
    } = *request;
    let agent = reviewer.agent;
    let may_fix = reviewer.fixing.is_allowed();
    transcript.record(&Subject {
        repository: &repo.root,
        remote: outgoing.remote_name.as_deref(),
        refs: &outgoing.refs,
        commits: &outgoing.commits,
        agent: agent.id(),
        model: reviewer.model,
        fixing: reviewer.fixing,
    })?;
    let skill_file = reviewer.skill.file();
    let skill = fs::read_to_string(&skill_file).with_context(|| format!("reading {}", skill_file.display()))?;
    fs::write(transcript.prompt_file(), format!("{}\n\n{skill}", reviewer.core))?;

    let standards_dir = env.installed_standards_dir();
    let commits = outgoing.commits.join(" ");
    let commit_file = large_commit_list(&commits, transcript.dir())?;
    let run = ReviewRun {
        env,
        standards_dir: &standards_dir,
        commit_file: commit_file.as_deref(),
        repo,
        model: reviewer.model,
    };
    let mut command = if may_fix {
        repo.start_signing_agent();
        agent.fixing_review_command(&run)
    } else {
        agent.review_command(&run)
    };
    command
        .env("HOME", &env.home)
        .env(REVIEWING_VARIABLE, "1")
        .env(STANDARDS_VARIABLE, &standards_dir)
        .env(FIX_VARIABLE, may_fix.to_string())
        .stdin(File::open(transcript.prompt_file())?)
        .stdout(File::create(transcript.reply_file())?)
        .stderr(File::create(transcript.errors_file())?);
    if let Some(file) = commit_file {
        command.env_remove(COMMITS_VARIABLE).env(COMMIT_FILE_VARIABLE, file);
    } else {
        command.env(COMMITS_VARIABLE, commits).env_remove(COMMIT_FILE_VARIABLE);
    }
    let mut child = process::spawn(&mut command).with_context(|| format!("starting {}", agent.display_name()))?;

    let status = process::wait_within(&mut child, TIME_LIMIT)?
        .with_context(|| format!("the reviewer took longer than {} minutes", TIME_LIMIT.as_secs() / 60))?;
    let reply = agent.conclude_review(env, &transcript.reply_file());
    if !status.success() {
        let errors = fs::read_to_string(transcript.errors_file()).unwrap_or_default();
        let last_error = errors.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or_default();
        bail!("{} stopped with {status}: {last_error}", agent.display_name());
    }
    reply
}

fn large_commit_list(commits: &str, dir: &Path) -> Result<Option<PathBuf>> {
    const INLINE_LIMIT: usize = 16 * 1024;
    if commits.len() <= INLINE_LIMIT {
        return Ok(None);
    }
    let file = dir.join("commits.txt");
    fs::write(&file, commits.replace(' ', "\n") + "\n")?;
    Ok(Some(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_commit_list_too_long_for_a_variable_goes_to_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let commit = "0123456789abcdef0123456789abcdef01234567";
        let few = [commit; 3].join(" ");
        let many = [commit; 500].join(" ");

        assert_eq!(large_commit_list(&few, dir.path()).unwrap(), None);
        let file = large_commit_list(&many, dir.path()).unwrap().unwrap();
        let listed = fs::read_to_string(file).unwrap();
        assert_eq!(listed.lines().count(), 500);
        assert!(listed.lines().all(|line| line == commit));
    }
}
