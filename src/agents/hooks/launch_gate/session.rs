use super::tiers::Tier;
use anyhow::{Context, Result};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::ops::ControlFlow;
use std::path::Path;

const CHUNK_SIZE: usize = 64 * 1024;

/// What a session's log says about the launch being asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Pick {
    Made,
    NotMade,
    /// Nobody an agent could ask has written in the session, as in a run started by a script.
    NoOwner,
}

/// What the owner has said so far.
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

    pub fn pick(&self) -> Pick {
        match (self.owner_has_written, self.tier_is_picked) {
            (_, true) => Pick::Made,
            (true, false) => Pick::NotMade,
            (false, false) => Pick::NoOwner,
        }
    }
}

/// Reads `log` from the top, reusing one buffer, and stops on the first `ControlFlow::Break`.
pub fn find_line_from_start<T>(log: &Path, mut visit: impl FnMut(&str) -> ControlFlow<T>) -> Result<Option<T>> {
    let reading = || format!("reading {}", log.display());
    let mut reader = BufReader::new(File::open(log).with_context(reading)?);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if reader.read_until(b'\n', &mut buf).with_context(reading)? == 0 {
            return Ok(None);
        }
        let line = trim_line_end(&buf);
        if let Ok(line) = std::str::from_utf8(line) {
            if let ControlFlow::Break(found) = visit(line) {
                return Ok(Some(found));
            }
        }
    }
}

/// Reads `log` backward from EOF in fixed chunks and stops on the first `ControlFlow::Break`.
pub fn find_line_from_end<T>(log: &Path, visit: impl FnMut(&str) -> ControlFlow<T>) -> Result<Option<T>> {
    find_line_from_end_chunked(log, CHUNK_SIZE, visit)
}

fn find_line_from_end_chunked<T>(log: &Path, chunk_size: usize, mut visit: impl FnMut(&str) -> ControlFlow<T>) -> Result<Option<T>> {
    let reading = || format!("reading {}", log.display());
    let mut file = File::open(log).with_context(reading)?;
    let mut remaining = file.metadata().with_context(reading)?.len();
    let mut chunk = vec![0u8; chunk_size];
    let mut reversed_suffix = Vec::new();
    let mut at_eof = true;

    while remaining > 0 {
        let read_len = usize::try_from(remaining.min(chunk_size as u64)).unwrap_or(chunk_size);
        remaining -= read_len as u64;
        file.seek(SeekFrom::Start(remaining)).with_context(reading)?;
        file.read_exact(&mut chunk[..read_len]).with_context(reading)?;
        let mut prefix = &chunk[..read_len];

        while let Some(newline) = prefix.iter().rposition(|&byte| byte == b'\n') {
            let tail = &prefix[newline + 1..];
            if !at_eof || !tail.is_empty() || !reversed_suffix.is_empty() {
                if let ControlFlow::Break(found) = finish_line(tail, &mut reversed_suffix, &mut visit) {
                    return Ok(Some(found));
                }
            }
            at_eof = false;
            prefix = &prefix[..newline];
        }
        if remaining == 0 {
            if let ControlFlow::Break(found) = finish_line(prefix, &mut reversed_suffix, &mut visit) {
                return Ok(Some(found));
            }
        } else {
            reversed_suffix.extend(prefix.iter().rev());
        }
    }
    Ok(None)
}

fn finish_line<T>(prefix: &[u8], reversed_suffix: &mut Vec<u8>, visit: &mut impl FnMut(&str) -> ControlFlow<T>) -> ControlFlow<T> {
    if reversed_suffix.is_empty() {
        return emit_line(prefix, visit);
    }
    reversed_suffix.extend(prefix.iter().rev());
    reversed_suffix.reverse();
    let result = emit_line(reversed_suffix, visit);
    reversed_suffix.clear();
    result
}

fn emit_line<T>(bytes: &[u8], visit: &mut impl FnMut(&str) -> ControlFlow<T>) -> ControlFlow<T> {
    match std::str::from_utf8(trim_line_end(bytes)) {
        Ok(line) => visit(line),
        Err(_) => ControlFlow::Continue(()),
    }
}

fn trim_line_end(bytes: &[u8]) -> &[u8] {
    let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    bytes.strip_suffix(b"\r").unwrap_or(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn backward_scan_matches_reverse_line_order_across_chunk_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("log.jsonl");
        let cases = [
            ("", vec![]),
            ("\n", vec![""]),
            ("single", vec!["single"]),
            ("a\nb\n", vec!["b", "a"]),
            ("ab\n\ncd", vec!["cd", "", "ab"]),
            (
                "first\nsecond_longer_than_chunk\nthird\n",
                vec!["third", "second_longer_than_chunk", "first"],
            ),
        ];

        for (contents, expected) in cases {
            fs::write(&file, contents).unwrap();
            for chunk_size in [1, 3, 4, 8, 64] {
                let mut seen = Vec::new();
                find_line_from_end_chunked(&file, chunk_size, |line| {
                    seen.push(line.to_string());
                    ControlFlow::<()>::Continue(())
                })
                .unwrap();
                assert_eq!(seen, expected, "contents={contents:?} chunk_size={chunk_size}");
            }
        }
    }
}
