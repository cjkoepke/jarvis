use crate::git;
use anyhow::Result;

pub struct PushedRef {
    pub local_ref: String,
    pub local_sha: String,
    pub remote_ref: String,
    pub remote_sha: String,
}

impl PushedRef {
    pub fn parse(stdin_line: &str) -> Option<PushedRef> {
        let fields: Vec<&str> = stdin_line.split_whitespace().collect();
        let [local_ref, local_sha, remote_ref, remote_sha] = fields[..] else {
            return None;
        };
        Some(PushedRef {
            local_ref: local_ref.to_string(),
            local_sha: local_sha.to_string(),
            remote_ref: remote_ref.to_string(),
            remote_sha: remote_sha.to_string(),
        })
    }

    pub fn deletes_the_ref(&self) -> bool {
        is_no_commit(&self.local_sha)
    }

    /// The commits this ref sends that the remote lacks, newest first. A ref that is new on a
    /// remote given as a URL names nothing that remote has, so every remote's refs stand in.
    pub fn outgoing_commits(&self, remote_name: Option<&str>) -> Result<Vec<String>> {
        let mut on_the_remote: Vec<String> = remote_name.map(|name| format!("--remotes={name}")).into_iter().collect();
        if !is_no_commit(&self.remote_sha) && commit_exists(&self.remote_sha) {
            on_the_remote.push(self.remote_sha.clone());
        }
        if on_the_remote.is_empty() {
            on_the_remote.push("--remotes".to_string());
        }
        let mut args = vec!["rev-list", self.local_sha.as_str(), "--not"];
        args.extend(on_the_remote.iter().map(String::as_str));
        let commits = git::run(&args)?;
        Ok(commits.lines().filter(|line| !line.is_empty()).map(str::to_string).collect())
    }
}

/// The pushed refs that have commits the remote lacks, their tips, and the exact outgoing commits.
pub struct Outgoing {
    /// `None` for a push to a URL, which names no configured remote.
    pub remote_name: Option<String>,
    pub refs: Vec<String>,
    pub pushed_tips: Vec<String>,
    pub commits: Vec<String>,
}

fn commit_exists(sha: &str) -> bool {
    git::run(&["cat-file", "-e", &format!("{sha}^{{commit}}")]).is_ok()
}

fn is_no_commit(sha: &str) -> bool {
    sha.bytes().all(|byte| byte == b'0')
}
