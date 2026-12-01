use crate::files;
use crate::git::outgoing::PushedRef;
use crate::paths::Env;
use crate::ui::message;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;

const MAX_ENTRIES: usize = 100;

#[derive(Serialize, Deserialize, Clone, PartialEq)]
struct Entry {
    tip: String,
    recorded_at: u64,
}

/// The pushes a review refused, keyed by a hash of the remote and ref so URL credentials are
/// never written to disk.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
#[serde(transparent)]
pub struct RefusedPushes {
    remote_tip_by_ref: BTreeMap<String, Entry>,
}

impl RefusedPushes {
    /// A missing or unreadable file means no push was refused.
    pub fn load(env: &Env) -> RefusedPushes {
        let text = fs::read_to_string(env.refused_pushes_file()).unwrap_or_default();
        if let Ok(current) = serde_json::from_str(&text) {
            return current;
        }
        let mut migrated = Self::default();
        if let Ok(legacy) = serde_json::from_str::<BTreeMap<String, String>>(&text) {
            for (remote_and_ref, tip) in legacy {
                if let Some((remote, reference)) = remote_and_ref.rsplit_once(' ') {
                    migrated.insert(key(remote, reference), tip);
                }
            }
            if let Err(error) = migrated.save(env) {
                message::note(&format!("{error:#}"));
            }
        }
        migrated
    }

    pub fn save(&self, env: &Env) -> Result<()> {
        let text = serde_json::to_string_pretty(self)? + "\n";
        files::replace(&env.refused_pushes_file(), &text).context("recording the refused push")
    }

    /// Whether this ref was refused and its remote has not moved since.
    pub fn holds(&self, remote_url: &str, pushed: &PushedRef) -> bool {
        self.remote_tip_by_ref
            .get(&key(remote_url, &pushed.remote_ref))
            .is_some_and(|entry| entry.tip == pushed.remote_sha)
    }

    pub fn remember(&mut self, remote_url: &str, pushed: &PushedRef) {
        self.insert(key(remote_url, &pushed.remote_ref), pushed.remote_sha.clone());
    }

    fn insert(&mut self, key: String, tip: String) {
        let newest = self.remote_tip_by_ref.values().map(|entry| entry.recorded_at).max().unwrap_or(0);
        self.remote_tip_by_ref.insert(
            key,
            Entry {
                tip,
                recorded_at: newest.saturating_add(1),
            },
        );
        self.prune(MAX_ENTRIES);
    }

    pub fn forget(&mut self, remote_url: &str, pushed: &PushedRef) {
        self.remote_tip_by_ref.remove(&key(remote_url, &pushed.remote_ref));
    }

    fn prune(&mut self, limit: usize) {
        while self.remote_tip_by_ref.len() > limit {
            let Some(oldest) = self
                .remote_tip_by_ref
                .iter()
                .min_by_key(|(_, entry)| entry.recorded_at)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            self.remote_tip_by_ref.remove(&oldest);
        }
    }
}

fn key(remote_url: &str, reference: &str) -> String {
    let scrubbed = strip_url_userinfo(remote_url);
    sha256_hex(format!("{scrubbed}\0{reference}").as_bytes())
}

fn strip_url_userinfo(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    match authority.rsplit_once('@') {
        Some((_, host)) => format!("{scheme}://{host}{tail}"),
        None => url.to_string(),
    }
}

fn sha256_hex(input: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be,
        0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa,
        0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85,
        0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3,
        0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f,
        0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut padded = input.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&((input.len() as u64) * 8).to_be_bytes());

    for block in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, &word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, delta) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    state.iter().map(|word| format!("{word:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pushed_to_main(remote_sha: &str) -> PushedRef {
        PushedRef {
            local_ref: "refs/heads/main".to_string(),
            local_sha: "local".to_string(),
            remote_ref: "refs/heads/main".to_string(),
            remote_sha: remote_sha.to_string(),
        }
    }

    #[test]
    fn a_refusal_holds_only_for_the_same_remote_and_until_its_ref_moves() {
        let mut refused = RefusedPushes::default();
        refused.remember("origin-url", &pushed_to_main("tip"));

        assert!(refused.holds("origin-url", &pushed_to_main("tip")));
        assert!(!refused.holds("origin-url", &pushed_to_main("newer-tip")));
        assert!(!refused.holds("other-url", &pushed_to_main("tip")));

        refused.forget("origin-url", &pushed_to_main("tip"));
        assert!(!refused.holds("origin-url", &pushed_to_main("tip")));
    }

    #[test]
    fn url_credentials_are_not_persisted_and_token_rotation_keeps_the_refusal() {
        let mut refused = RefusedPushes::default();
        refused.remember("https://user:ghp_secret1@github.com/org/repo.git", &pushed_to_main("tip"));

        let serialized = serde_json::to_string(&refused).unwrap();
        assert!(!serialized.contains("ghp_secret1"));
        assert!(!serialized.contains("github.com"));
        assert!(refused.holds("https://user:ghp_secret2@github.com/org/repo.git", &pushed_to_main("tip")));
    }

    #[test]
    fn a_legacy_refusal_survives_an_upgrade_without_leaving_its_url_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let env = Env::new(Some(dir.path().into())).unwrap();
        fs::create_dir(env.jarvis_dir()).unwrap();
        fs::write(
            env.refused_pushes_file(),
            r#"{"https://token@example.com/repo refs/heads/main":"tip"}"#,
        )
        .unwrap();

        assert!(RefusedPushes::load(&env).holds("https://example.com/repo", &pushed_to_main("tip")));
        assert!(!fs::read_to_string(env.refused_pushes_file()).unwrap().contains("token"));
        assert!(RefusedPushes::load(&env).holds("https://example.com/repo", &pushed_to_main("tip")));
    }

    #[test]
    fn keys_are_sha256_digests() {
        let two_blocks = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";

        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(two_blocks),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn oldest_refusals_are_pruned_at_the_limit() {
        let mut refused = RefusedPushes::default();
        refused.remember("https://example.com/a.git", &pushed_to_main("tip"));
        refused.remember("https://example.com/b.git", &pushed_to_main("tip"));
        refused.remember("https://example.com/c.git", &pushed_to_main("tip"));
        refused.prune(2);

        assert!(!refused.holds("https://example.com/a.git", &pushed_to_main("tip")));
        assert!(refused.holds("https://example.com/b.git", &pushed_to_main("tip")));
        assert!(refused.holds("https://example.com/c.git", &pushed_to_main("tip")));
    }
}
