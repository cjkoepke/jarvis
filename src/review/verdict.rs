const PASS: &str = "VERDICT: PASS";
const FIXED: &str = "VERDICT: FIXED";
const FAIL: &str = "VERDICT: FAIL";
const LINE_WRAPPERS: [char; 9] = ['*', '_', '`', '#', '.', '-', '>', ' ', '\t'];

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Pass,
    Fixed,
    Fail,
}

pub struct Review {
    pub verdict: Verdict,
    pub findings: String,
}

/// Reads the verdict off the last line. A verdict that refuses the push counts wherever the line
/// says it, so wording around it never lets a refused push out. A pass has to stand alone. A
/// last line that says more than its verdict stays among the findings.
pub fn parse(reply: &str) -> Option<Review> {
    let reply = reply.trim();
    let (above, last_line) = reply.rsplit_once('\n').unwrap_or(("", reply));
    let alone_on_the_line = last_line.trim_matches(LINE_WRAPPERS);
    let verdict = if last_line.contains(FAIL) {
        Verdict::Fail
    } else if last_line.contains(FIXED) {
        Verdict::Fixed
    } else if alone_on_the_line == PASS {
        Verdict::Pass
    } else {
        return None;
    };
    let findings = if [PASS, FIXED, FAIL].contains(&alone_on_the_line) {
        above
    } else {
        reply
    };
    Some(Review {
        verdict,
        findings: findings.trim().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_verdict_is_read_from_the_last_line_only() {
        let failed = parse("src/a.rs:3 explains the code\n\n**VERDICT: FAIL**\n").unwrap();
        assert_eq!(failed.verdict, Verdict::Fail);
        assert_eq!(failed.findings, "src/a.rs:3 explains the code");

        assert_eq!(parse("VERDICT: PASS").unwrap().verdict, Verdict::Pass);
        assert_eq!(parse("`VERDICT: PASS`.").unwrap().verdict, Verdict::Pass);
        assert_eq!(parse("src/a.rs:3 reworded\nVERDICT: FIXED").unwrap().verdict, Verdict::Fixed);
        assert!(parse("VERDICT: PASS\nbut on reflection there is a problem").is_none());
        assert_eq!(parse("Cannot emit VERDICT: PASS — VERDICT: FAIL").unwrap().verdict, Verdict::Fail);
        assert_eq!(parse("- VERDICT: FAIL (2 violations)").unwrap().verdict, Verdict::Fail);
        assert_eq!(
            parse("src/a.rs:3 explains the code. VERDICT: FAIL").unwrap().findings,
            "src/a.rs:3 explains the code. VERDICT: FAIL"
        );
        assert_eq!(parse("VERDICT: FIXED in 1 commit").unwrap().verdict, Verdict::Fixed);
        assert_eq!(parse("> VERDICT: PASS").unwrap().verdict, Verdict::Pass);
        assert!(parse("VERDICT: PASS, apart from src/a.rs:3").is_none());
        assert!(parse("").is_none());
    }
}
