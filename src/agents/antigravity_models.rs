use super::antigravity::EXECUTABLE;
use super::ReviewModel;
use crate::paths::Env;
use crate::process;
use std::io::{Read, Seek};
use std::process::{Command, Stdio};
use std::time::Duration;

const TIME_LIMIT: Duration = Duration::from_secs(10);

/// The models Antigravity offers in its own `/model` picker, in the same order. It keeps no
/// catalog on disk: `agy models` fetches the list for the signed-in account.
pub fn offered(env: &Env) -> Vec<ReviewModel> {
    listing(env).map(|listing| parse(&listing)).unwrap_or_default()
}

fn listing(env: &Env) -> Option<String> {
    let mut catalog = tempfile::tempfile().ok()?;
    let mut command = Command::new(EXECUTABLE);
    command
        .arg("models")
        .env("HOME", &env.home)
        .stdin(Stdio::null())
        .stdout(catalog.try_clone().ok()?)
        .stderr(Stdio::null());
    let mut fetching = process::spawn(&mut command).ok()?;
    let status = process::wait_within(&mut fetching, TIME_LIMIT).ok()??;
    if !status.success() {
        return None;
    }
    let mut output = String::new();
    catalog.rewind().ok()?;
    catalog.read_to_string(&mut output).ok()?;
    Some(output)
}

/// One model a line: the name `--model` takes, a tab, and the label the picker shows.
fn parse(listing: &str) -> Vec<ReviewModel> {
    listing
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .filter_map(|(name, label)| {
            let name = name.trim();
            (!name.is_empty()).then(|| ReviewModel {
                name: name.to_string(),
                about: label.trim().to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_each_listed_model_by_the_name_the_model_flag_takes() {
        let listing =
            "gemini-4-neon-high\tGemini 4 Neon (High)\nnot a model line\n\tmissing name\nclaude-opus-5-5-low\tClaude Opus 5.5 (Low)\n";

        let names: Vec<String> = parse(listing).into_iter().map(|model| model.name).collect();

        assert_eq!(names, ["gemini-4-neon-high", "claude-opus-5-5-low"]);
    }
}
