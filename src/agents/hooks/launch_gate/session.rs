use super::tiers::Tier;
use anyhow::{Context, Result};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

/// What a session's log says about the launch being asked for.
pub enum Pick {
    Made,
    NotMade,
    /// Nobody an agent could ask has written in the session, as in a run started by a script.
    NoOwner,
}

/// What the owner has said so far, as an agent's reader follows its session log from the top.
#[derive(Default)]
pub struct Session {
    owner_has_written: bool,
    tier_is_picked: bool,
}

impl Session {
    /// A message the owner typed ends the pick before it, and makes one when it names a tier.
    pub fn owner_wrote(&mut self, message: &str, tiers: &[Tier]) {
        self.owner_has_written = true;
        self.tier_is_picked = tiers.iter().any(|tier| tier.is_picked_by(message));
    }

    /// An answer to a question the agent asked leaves an earlier pick standing.
    pub fn owner_answered(&mut self, with_a_tier: bool) {
        self.tier_is_picked |= with_a_tier;
    }

    pub fn pick(&self) -> Pick {
        match (self.owner_has_written, self.tier_is_picked) {
            (_, true) => Pick::Made,
            (true, false) => Pick::NotMade,
            (false, false) => Pick::NoOwner,
        }
    }
}

/// Hands `read` each line of a session log. A line that is not text is left out: the agent may
/// be half-way through writing it.
pub fn each_line(log: &Path, mut read: impl FnMut(&str)) -> Result<()> {
    let reading = || format!("reading {}", log.display());
    let file = File::open(log).with_context(reading)?;
    for line in BufReader::new(file).split(b'\n') {
        if let Ok(line) = String::from_utf8(line.with_context(reading)?) {
            read(&line);
        }
    }
    Ok(())
}
