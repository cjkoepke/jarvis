use crate::git::outgoing::{Outgoing, PushedRef};
use crate::git::{self, repo::Repo};
use crate::paths::Env;
use crate::review::fixes::{self, Fixing};
use crate::review::refused::RefusedPushes;
use crate::review::reviewer::{self, Request};
use crate::review::transcript::Transcript;
use crate::review::verdict::{self, Verdict};
use crate::settings::{ReviewSettings, Settings};
use crate::standards::Standards;
use crate::ui::{message, Tone};
use anyhow::{Context, Result};
use std::collections::HashSet;
use std::io::Read;
use std::process::ExitCode;

const PUSHER_FIXES: &str = "Fix the findings above, commit, and push again.";
const REVIEWER_FIXED_NOTHING: &str =
    "The reviewer reported fixes but committed none on top of the pushed commits. Check the working tree, commit, and push again.";

struct Push {
    remote: String,
    remote_url: String,
    refs: Vec<PushedRef>,
}

struct Refusal<'a> {
    refs: Vec<&'a PushedRef>,
    next_step: String,
    transcript: Transcript,
}

struct Asked {
    /// An error when the review was started and brought no verdict.
    verdict: Result<Verdict>,
    fixing: Fixing,
    transcript: Transcript,
}

pub fn run(env: &Env, git_args: &[String]) -> ExitCode {
    let push = match Push::read(git_args) {
        Ok(push) => push,
        Err(error) => {
            review_skipped(&error);
            return ExitCode::SUCCESS;
        }
    };
    let mut refused = RefusedPushes::load(env);
    let recorded = refused.clone();

    let refusal = review(env, &push, &refused).unwrap_or_else(|error| {
        review_skipped(&error);
        None
    });
    match &refusal {
        Some(refusal) => refusal.refs.iter().for_each(|pushed| refused.remember(&push.remote_url, pushed)),
        None => push.refs.iter().for_each(|pushed| refused.forget(&push.remote_url, pushed)),
    }
    if refused != recorded {
        if let Err(error) = refused.save(env) {
            message::review_verdict(Tone::Caution, &format!("{error:#}"));
        }
    }

    let Some(refusal) = refusal else {
        return ExitCode::SUCCESS;
    };
    let next_step = format!("push refused. {} That push goes out without another review.", refusal.next_step);
    message::review_verdict(Tone::Bad, &next_step);
    review_kept(&refusal.transcript);
    ExitCode::FAILURE
}

impl Push {
    fn read(git_args: &[String]) -> Result<Push> {
        let remote = git_args.first().context("git named no remote")?;
        let mut refs_being_pushed = String::new();
        std::io::stdin().read_to_string(&mut refs_being_pushed)?;
        Ok(Push {
            remote: remote.clone(),
            remote_url: git_args.get(1).unwrap_or(remote).clone(),
            refs: refs_being_pushed.lines().filter_map(PushedRef::parse).collect(),
        })
    }

    /// Git hands a hook a URL in place of a name for a push to a URL, and the URL as it was typed
    /// where `insteadOf` rewrote it. So only a name git has a remote for is one.
    fn remote_name(&self) -> Option<&str> {
        let configured = git::run(&["remote"]).ok()?;
        configured.lines().any(|name| name == self.remote).then_some(self.remote.as_str())
    }
}

fn review_skipped(error: &anyhow::Error) {
    message::review_verdict(Tone::Caution, &format!("review skipped ({error:#}). The push continues."));
}

fn review_kept(transcript: &Transcript) {
    let kept = format!("the whole review is kept in {}", transcript.dir().display());
    message::review_verdict(Tone::Muted, &kept);
}

fn why_unfixed(fixing: Fixing) -> String {
    let ruled_out_by = match fixing {
        Fixing::Allowed => return "The reviewer was allowed to fix and left these unfixed.".to_string(),
        Fixing::SwitchedOff => "`review.fix` is off",
        Fixing::SeveralRefs => "the push sends more than one ref",
        Fixing::RefNotCheckedOut => "the pushed ref is not the checked-out branch",
        Fixing::UncommittedEdits => "tracked files have uncommitted edits",
        Fixing::ReadOnlyAgent => "it may only read this repository, which `jarvis repo audit` explains",
    };
    format!("The reviewer could not fix: {ruled_out_by}.")
}

fn review<'a>(env: &Env, push: &'a Push, refused: &RefusedPushes) -> Result<Option<Refusal<'a>>> {
    let settings = Settings::load(&env.settings_file())?.review;
    if !settings.enabled {
        return Ok(None);
    }
    let remote_name = push.remote_name();
    let mut unreviewed = Vec::new();
    let mut commits: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    let mut some_were_refused_before = false;
    for pushed in &push.refs {
        if pushed.deletes_the_ref() {
            continue;
        }
        let ref_commits = pushed.outgoing_commits(remote_name)?;
        if ref_commits.is_empty() {
            continue;
        }
        if refused.holds(&push.remote_url, pushed) {
            some_were_refused_before = true;
        } else {
            unreviewed.push(pushed);
            for commit in ref_commits {
                if seen.insert(commit.clone()) {
                    commits.push(commit);
                }
            }
        }
    }

    if unreviewed.is_empty() {
        if some_were_refused_before {
            message::review_verdict(Tone::Muted, "already reviewed once, so this push goes out without another review.");
        }
        return Ok(None);
    }

    let mut pushed_tips: Vec<String> = Vec::new();
    for pushed in &unreviewed {
        if !pushed_tips.contains(&pushed.local_sha) {
            pushed_tips.push(pushed.local_sha.clone());
        }
    }
    let outgoing = Outgoing {
        remote_name: remote_name.map(str::to_string),
        refs: unreviewed.iter().map(|pushed| pushed.remote_ref.clone()).collect(),
        pushed_tips,
        commits,
    };
    let asked = ask_reviewer(env, &settings, &unreviewed, &outgoing)?;
    let fix_commits = if asked.fixing.is_allowed() {
        fixes::commits_on_top_of(&outgoing).unwrap_or(0)
    } else {
        0
    };
    if asked.fixing.is_allowed() && fixes::has_uncommitted_edits().unwrap_or(false) {
        message::review_verdict(
            Tone::Caution,
            "the reviewer left uncommitted edits in the working tree; check them with `git status`.",
        );
    }
    let next_step = match asked.verdict {
        Ok(Verdict::Pass) => {
            fixes_this_push_leaves_behind(fix_commits);
            return Ok(None);
        }
        Ok(Verdict::Fail) if fix_commits > 0 => format!(
            "The reviewer fixed some findings in {} and left the rest unfixed. Fix the remaining findings above, commit, and push again.",
            counted(fix_commits)
        ),
        Ok(Verdict::Fixed) if fix_commits > 0 => format!(
            "The reviewer fixed the findings above in {}. Push again to send {}.",
            counted(fix_commits),
            if fix_commits == 1 { "it" } else { "them" }
        ),
        Ok(Verdict::Fixed) if asked.fixing.is_allowed() => REVIEWER_FIXED_NOTHING.to_string(),
        Ok(Verdict::Fail | Verdict::Fixed) => format!("{} {PUSHER_FIXES}", why_unfixed(asked.fixing)),
        Err(error) => {
            review_skipped(&error);
            fixes_this_push_leaves_behind(fix_commits);
            review_kept(&asked.transcript);
            return Ok(None);
        }
    };
    Ok(Some(Refusal {
        refs: unreviewed,
        next_step,
        transcript: asked.transcript,
    }))
}

fn counted(commits: usize) -> String {
    if commits == 1 {
        "1 commit".to_string()
    } else {
        format!("{commits} commits")
    }
}

/// A push that is let through sends the commits git was given, not what the reviewer added since.
fn fixes_this_push_leaves_behind(fix_commits: usize) {
    if fix_commits > 0 {
        let left_behind = format!(
            "the reviewer added {} on top that this push does not send; check with `git log`.",
            counted(fix_commits)
        );
        message::review_verdict(Tone::Caution, &left_behind);
    }
}

fn ask_reviewer(env: &Env, settings: &ReviewSettings, unreviewed: &[&PushedRef], outgoing: &Outgoing) -> Result<Asked> {
    let standards = Standards::load(&env.installed_standards_dir())?;
    let repo = Repo::current()?;
    let mut reviewer = reviewer::choose(&standards, settings)?;
    let agent_may_write = reviewer.agent.fixing_run_may_write(env, &repo);
    reviewer.fixing = Fixing::decide(settings, unreviewed, agent_may_write)?;
    let transcript = Transcript::start(env)?;
    message::review_verdict(
        Tone::Muted,
        &format!("{reviewer} is reviewing the outgoing commits. This can take a few minutes."),
    );

    let request = Request {
        env,
        repo: &repo,
        outgoing,
        transcript: &transcript,
    };
    let verdict = reviewer::ask(&reviewer, &request).and_then(|reply| show_review(&reply));
    Ok(Asked {
        verdict,
        fixing: reviewer.fixing,
        transcript,
    })
}

fn show_review(reply: &str) -> Result<Verdict> {
    let review = verdict::parse(reply).context("the reviewer gave no verdict")?;
    message::review_findings(&review.findings);
    if let Verdict::Pass = review.verdict {
        message::review_verdict(Tone::Good, "review passed.");
    }
    Ok(review.verdict)
}
