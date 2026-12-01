//! **Brave's "captcha" is a proof of work, not a human test.**
//!
//! A burst gets a 429 whose page carries a `challengeSet`: a hundred tokens,
//! each to be paired with a salt whose Argon2id hash starts with `zero_count`
//! hex zeros. A browser solves it in a worker with no human input, then trades
//! the solutions for blind-signed Privacy Pass tokens (Brave's own
//! `challenge-bypass-ristretto`, v1 scheme). Each token becomes the
//! `__Secure-token#brave-search-captcha` cookie, and the SERP serves again.
//! Measured 2026-12-01: 100 solutions in ~350 ms, 30 tokens per solve.
//!
//! Treating that page as a wall cost an hour of breaker per hit — Brave, one of
//! the few independent indexes, was out of rotation most of the time.
//!
//! Concurrency: callers reach this only through Brave's engine lock (one
//! fetch per engine fleet-wide) and its in-process permit, so the wallet file
//! is never read-modified-written by two fetches at once.

use super::*;
use challenge_bypass_ristretto::voprf::{
    BatchDLEQProof, BlindedToken, PublicKey, SignedToken, Token,
};
use sha2::Sha512;

const ORIGIN: &str = "https://search.brave.com";
const COOKIE: &str = "__Secure-token#brave-search-captcha";
/// What the browser signs with each token's derived key (the worker's `G`).
const MESSAGE: &[u8] = b"brave-search-captcha";
/// The browser's cookie max-age; tokens are not trusted past it.
const TOKEN_TTL_SECS: u64 = 172_800;

/// Fetch a Brave SERP, solving the proof-of-work challenge when it shows up.
/// `None` only when nothing came back or a non-challenge refusal; a challenge
/// we could NOT solve returns its page, so the caller types it `Challenge`.
pub(super) fn fetch(url: &str) -> Option<String> {
    let now = crate::platform::now_unix_secs();
    let mut wallet = Wallet::load(now);
    let mut tried_mint = false;
    loop {
        let cookie = wallet.current.as_ref().map(|t| format!("{COOKIE}={t}"));
        let (status, body) = crate::web_fetch::serp_exchange(url, cookie.as_deref(), None)?;
        let Some(ch) = Challenge::parse(&body) else {
            wallet.save();
            return (200..300).contains(&status).then_some(body);
        };
        // The token in use is spent (or there was none): take the next one,
        // and mint a fresh batch only when the wallet is empty — once.
        wallet.current = wallet.spare.pop();
        if wallet.current.is_none() && !tried_mint {
            tried_mint = true;
            if let Some(tokens) = mint(&ch, now) {
                wallet.spare = tokens;
                wallet.minted = now;
                wallet.current = wallet.spare.pop();
            }
        }
        if wallet.current.is_none() {
            wallet.save();
            return Some(body);
        }
    }
}

/// The tokens on disk: the cookie value in use, and the unused ones.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Wallet {
    current: Option<String>,
    spare: Vec<String>,
    minted: u64,
}

impl Wallet {
    fn path() -> std::path::PathBuf {
        health_path().with_file_name("brave-captcha-tokens.json")
    }

    fn load(now: u64) -> Self {
        let w: Wallet = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if now.saturating_sub(w.minted) >= TOKEN_TTL_SECS {
            return Wallet::default();
        }
        w
    }

    fn save(&self) {
        let p = Self::path();
        let Ok(s) = serde_json::to_string(self) else {
            return;
        };
        let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
        if std::fs::write(&tmp, s).is_ok() && std::fs::rename(&tmp, &p).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

/// The `challengeSet` a 429 page embeds as a JS object literal (not JSON).
#[derive(Debug, PartialEq)]
pub(crate) struct Challenge {
    set_token: String,
    tokens: Vec<String>,
    zero_count: usize,
    iterations: u32,
    memory_kib: u32,
    hash_len: usize,
    parallelism: u32,
    solution_limit: u32,
}

impl Challenge {
    pub(crate) fn parse(body: &str) -> Option<Self> {
        let cs = &body[body.find("challengeSet:{")?..];
        let num = |key: &str| -> Option<u32> {
            let at = cs.find(&format!("{key}:"))? + key.len() + 1;
            let digits: String = cs[at..].chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        };
        let set_token = {
            let at = cs.find("set_token:\"")? + "set_token:\"".len();
            cs[at..at + cs[at..].find('"')?].to_string()
        };
        let tokens: Vec<String> = {
            let at = cs.find("tokens:[")? + "tokens:[".len();
            cs[at..at + cs[at..].find(']')?]
                .split(',')
                .map(|t| t.trim().trim_matches('"').to_string())
                .filter(|t| !t.is_empty())
                .collect()
        };
        let ch = Challenge {
            set_token,
            tokens,
            zero_count: num("zero_count")? as usize,
            iterations: num("iterations")?,
            memory_kib: num("memory_size")?,
            hash_len: num("hash_length")? as usize,
            parallelism: num("parallelism")?,
            solution_limit: num("solution_limit")?,
        };
        // Refuse a challenge we cannot afford rather than burn the agent's
        // wait on it: today's is 100 × ~16 hashes of 512 KiB.
        let affordable = !ch.tokens.is_empty()
            && ch.tokens.len() <= 200
            && ch.zero_count <= 3
            && ch.iterations <= 8
            && ch.memory_kib <= 16 * 1024
            && ch.parallelism <= 4
            && (4..=64).contains(&ch.hash_len);
        affordable.then_some(ch)
    }

    /// One salt per token: `argon2id(password = token, salt = 16 random
    /// bytes as hex text)` whose hex digest starts with `zero_count` zeros.
    pub(crate) fn solve(&self) -> Option<serde_json::Map<String, serde_json::Value>> {
        let params = argon2::Params::new(
            self.memory_kib,
            self.iterations,
            self.parallelism,
            Some(self.hash_len),
        )
        .ok()?;
        let a2 = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
        let mut out = vec![0u8; self.hash_len];
        let mut solutions = serde_json::Map::new();
        for token in &self.tokens {
            let salt = (0..self.solution_limit).find_map(|_| {
                let salt = hex::encode(rand08::random::<[u8; 16]>());
                a2.hash_password_into(token.as_bytes(), salt.as_bytes(), &mut out)
                    .ok()?;
                hex::encode(&out)
                    .starts_with(&"0".repeat(self.zero_count))
                    .then_some(salt)
            })?;
            solutions.insert(token.clone(), salt.into());
        }
        Some(solutions)
    }
}

/// Solve the challenge and trade it for signed tokens, returned as ready cookie
/// values (`key_id,preimage,signature`).
fn mint(ch: &Challenge, now: u64) -> Option<Vec<String>> {
    let started = std::time::Instant::now();
    let solutions = ch.solve()?;
    let taken_time = started.elapsed().as_millis() as u64;

    let (st, keys) =
        crate::web_fetch::serp_exchange(&format!("{ORIGIN}/api/tokens/keys"), None, None)?;
    if st != 200 {
        return None;
    }
    let keys: serde_json::Value = serde_json::from_str(&keys).ok()?;
    // Keys are named by the day they start; the newest already in force wins.
    let today = utc_date(now);
    let key = keys["keys"]
        .as_array()?
        .iter()
        .filter_map(|k| Some((k["key_id"].as_str()?, k["public_key"].as_str()?)))
        .filter(|(id, _)| *id <= today.as_str())
        .max_by_key(|(id, _)| *id)?;
    let (key_id, public_key) = (key.0.to_string(), PublicKey::decode_base64(key.1).ok()?);
    let n = keys["tokens_per_challenge"]
        .as_u64()
        .unwrap_or(30)
        .clamp(1, 100) as usize;

    let mut rng = rand08::rngs::OsRng;
    let tokens: Vec<Token> = (0..n)
        .map(|_| Token::random::<Sha512, _>(&mut rng))
        .collect();
    let blinded: Vec<BlindedToken> = tokens.iter().map(Token::blind).collect();
    let body = serde_json::json!({
        "set_token": ch.set_token,
        "solutions": solutions,
        "taken_time": taken_time,
        "blinded_messages": blinded.iter().map(BlindedToken::encode_base64).collect::<Vec<_>>(),
        "key_id": key_id,
    });
    let (st, resp) = crate::web_fetch::serp_exchange(
        &format!("{ORIGIN}/api/captcha/pow?brave=0"),
        None,
        Some(&body.to_string()),
    )?;
    if st != 200 {
        return None;
    }
    let resp: serde_json::Value = serde_json::from_str(&resp).ok()?;
    let signed = resp["signed_tokens"]
        .as_array()?
        .iter()
        .map(|s| SignedToken::decode_base64(s.as_str()?).ok())
        .collect::<Option<Vec<_>>>()?;
    let proof = BatchDLEQProof::decode_base64(resp["batch_proof"].as_str()?).ok()?;
    let unblinded = proof
        .verify_and_unblind::<Sha512, _>(&tokens, &blinded, &signed, &public_key)
        .ok()?;
    crate::debug_log::log(
        "search",
        "brave_captcha_solved",
        serde_json::json!({ "tokens": unblinded.len(), "pow_ms": taken_time }),
    );
    Some(
        unblinded
            .iter()
            .map(|u| {
                let sig = u
                    .derive_verification_key::<Sha512>()
                    .sign::<hmac::Hmac<Sha512>>(MESSAGE);
                format!("{key_id},{},{}", u.t.encode_base64(), sig.encode_base64())
            })
            .collect(),
    )
}

/// `YYYY-MM-DD` (UTC) for a unix timestamp — civil-from-days, no date crate.
pub(crate) fn utc_date(secs: u64) -> String {
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}
