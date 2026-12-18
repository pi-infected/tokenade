// The tests of `search::brave_captcha`.
//
// Spliced by `include!` from `brave_captcha.rs`: the same module, so the same
// private access. The network is replaced by a fake Brave — a SERP that
// challenges, a key endpoint and a Privacy Pass issuer that really signs —
// handed to `fetch_with` as its transport.

#[cfg(test)]
mod tests {
    use super::*;
    use challenge_bypass_ristretto::voprf::{SigningKey, TokenPreimage, VerificationSignature};

    /// A challenge cheap enough to solve in a test: no leading zero asked,
    /// one pass over 8 KiB.
    const PAGE: &str = r#"x,{data:{challengeSet:{set_token:"st1",tokens:["aa","bb"],zero_count:0,hash_function_params:{iterations:1,memory_size:8,hash_length:16,parallelism:1},solution_limit:5}}}"#;
    const SERP: &str = "https://search.brave.com/search?q=borrow+checker";
    const RESULTS: &str = "<html>results</html>";

    fn isolated(label: &str) -> (crate::platform::ScopedEnv, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "tokenade-brave-captcha-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut env = crate::platform::ScopedEnv::new();
        env.set("TOKENADE_WEBSEARCH_STATE_DIR", &dir);
        (env, dir)
    }

    fn wallet_on_disk() -> Wallet {
        serde_json::from_str(&std::fs::read_to_string(Wallet::path()).unwrap()).unwrap()
    }

    /// Brave, as far as the solver can tell.
    struct FakeBrave {
        key: SigningKey,
        /// Keys published beside the one in force: an older one and one not
        /// in force yet. Picking either yields tokens the SERP refuses.
        decoy: SigningKey,
        keys_status: u16,
        pow_status: u16,
        /// What the issuer does to its batch proof: `None` keeps it honest.
        proof_override: Option<String>,
        revoked: Vec<String>,
        calls: Vec<String>,
    }

    impl FakeBrave {
        fn new() -> Self {
            let mut rng = rand08::rngs::OsRng;
            FakeBrave {
                key: SigningKey::random(&mut rng),
                decoy: SigningKey::random(&mut rng),
                keys_status: 200,
                pow_status: 200,
                proof_override: None,
                revoked: Vec::new(),
                calls: Vec::new(),
            }
        }

        fn exchange(&mut self, url: &str, cookie: Option<&str>, post: Option<&str>) -> Option<(u16, String)> {
            if url.ends_with("/api/tokens/keys") {
                self.calls.push("keys".into());
                let decoy = self.decoy.public_key.encode_base64();
                let body = serde_json::json!({
                    "keys": [
                        { "key_id": "2000-01-01", "public_key": decoy },
                        { "key_id": "2026-01-01", "public_key": self.key.public_key.encode_base64() },
                        { "key_id": "2999-01-01", "public_key": decoy },
                    ],
                    "tokens_per_challenge": 3,
                });
                return Some((self.keys_status, body.to_string()));
            }
            if url.contains("/api/captcha/pow") {
                self.calls.push("pow".into());
                let req: serde_json::Value = serde_json::from_str(post?).ok()?;
                assert_eq!(req["set_token"], "st1");
                assert_eq!(req["key_id"], "2026-01-01");
                let sol = req["solutions"].as_object().unwrap();
                assert!(sol.contains_key("aa") && sol.contains_key("bb"), "{req}");
                let blinded: Vec<BlindedToken> = req["blinded_messages"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|b| BlindedToken::decode_base64(b.as_str().unwrap()).unwrap())
                    .collect();
                let signed: Vec<SignedToken> =
                    blinded.iter().map(|b| self.key.sign(b).unwrap()).collect();
                let proof = BatchDLEQProof::new::<Sha512, _>(
                    &mut rand08::rngs::OsRng,
                    &blinded,
                    &signed,
                    &self.key,
                )
                .unwrap();
                let body = serde_json::json!({
                    "signed_tokens": signed.iter().map(SignedToken::encode_base64).collect::<Vec<_>>(),
                    "batch_proof": self.proof_override.clone().unwrap_or_else(|| proof.encode_base64()),
                });
                return Some((self.pow_status, body.to_string()));
            }
            match cookie {
                Some(c) if self.accepts(c) => {
                    self.calls.push("serp+token".into());
                    Some((200, RESULTS.into()))
                }
                _ => {
                    self.calls.push("serp->challenge".into());
                    Some((429, PAGE.into()))
                }
            }
        }

        /// A cookie Brave would honour: signed by the key in force, the MAC
        /// over [`MESSAGE`] made with the token's derived key, not revoked.
        fn accepts(&self, cookie: &str) -> bool {
            if self.revoked.iter().any(|r| r == cookie) {
                return false;
            }
            let Some(v) = cookie.strip_prefix(&format!("{COOKIE}=")) else {
                return false;
            };
            let parts: Vec<&str> = v.split(',').collect();
            let [key_id, t, sig] = parts[..] else {
                return false;
            };
            let (Ok(t), Ok(sig)) = (
                TokenPreimage::decode_base64(t),
                VerificationSignature::decode_base64(sig),
            ) else {
                return false;
            };
            key_id == "2026-01-01"
                && self
                    .key
                    .rederive_unblinded_token(&t)
                    .derive_verification_key::<Sha512>()
                    .verify::<hmac::Hmac<Sha512>>(&sig, MESSAGE)
        }
    }

    /// The 429 challenge is solved, the solutions traded for tokens signed by
    /// the key in force, and the first token, sent as the cookie, gets the
    /// results. The rest wait in the wallet: a later challenge spends the next
    /// one without solving anything.
    #[test]
    fn a_challenge_is_solved_once_and_its_tokens_carry_the_next_searches() {
        let (_env, dir) = isolated("solve");
        let mut brave = FakeBrave::new();
        let got = fetch_with(SERP, &mut |u, c, p| brave.exchange(u, c, p));
        assert_eq!(got.as_deref(), Some(RESULTS));
        assert_eq!(brave.calls, ["serp->challenge", "keys", "pow", "serp+token"]);
        let w = wallet_on_disk();
        let current = w.current.clone().expect("the token in use is kept");
        assert_eq!(w.spare.len(), 2);
        assert!(crate::platform::now_unix_secs().saturating_sub(w.minted) < 60);

        // The token in use is challenged again: the next one is taken from the
        // wallet, no new proof of work.
        brave.calls.clear();
        brave.revoked.push(format!("{COOKIE}={current}"));
        let got = fetch_with(SERP, &mut |u, c, p| brave.exchange(u, c, p));
        assert_eq!(got.as_deref(), Some(RESULTS));
        assert_eq!(brave.calls, ["serp->challenge", "serp+token"]);
        assert_eq!(wallet_on_disk().spare.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// When the tokens cannot be had — the key endpoint or the issuer
    /// refuses — the challenge page itself is returned (the caller types it
    /// `Challenge`), after ONE attempt to mint, and no token is stored.
    #[test]
    fn an_unminted_challenge_is_returned_as_the_page_after_one_attempt() {
        let (_env, dir) = isolated("unminted");
        // A proof made by ANOTHER key: well-formed, and it does not verify.
        let forged = {
            let mut rng = rand08::rngs::OsRng;
            let other = SigningKey::random(&mut rng);
            let b = Token::random::<Sha512, _>(&mut rng).blind();
            let s = other.sign(&b).unwrap();
            BatchDLEQProof::new::<Sha512, _>(&mut rng, &[b], &[s], &other)
                .unwrap()
                .encode_base64()
        };
        for (keys_status, pow_status, proof) in [
            (500, 200, None),
            (200, 403, None),
            (200, 200, Some("not base64 at all".to_string())),
            (200, 200, Some(forged)),
        ] {
            let mut brave = FakeBrave::new();
            brave.keys_status = keys_status;
            brave.pow_status = pow_status;
            brave.proof_override = proof;
            let got = fetch_with(SERP, &mut |u, c, p| brave.exchange(u, c, p));
            assert_eq!(got.as_deref(), Some(PAGE));
            assert_eq!(brave.calls.iter().filter(|c| *c == "keys").count(), 1);
            // No token, no retry: the SERP was asked once.
            assert_eq!(brave.calls.iter().filter(|c| c.starts_with("serp")).count(), 1);
            let w = wallet_on_disk();
            assert!(w.current.is_none() && w.spare.is_empty());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A refusal that carries no challenge is not a page to read; a page
    /// that came back 200 is the answer.
    #[test]
    fn a_plain_refusal_is_none_and_a_served_page_is_the_answer() {
        let (_env, dir) = isolated("plain");
        assert_eq!(fetch_with(SERP, &mut |_, _, _| Some((503, "busy".into()))), None);
        assert_eq!(fetch_with(SERP, &mut |_, _, _| None), None);
        assert_eq!(
            fetch_with(SERP, &mut |_, _, _| Some((200, RESULTS.into()))).as_deref(),
            Some(RESULTS)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Tokens older than the browser's cookie max-age are not trusted.
    #[test]
    fn a_wallet_past_the_token_lifetime_is_dropped() {
        let (_env, dir) = isolated("ttl");
        let now = 2_000_000_000;
        let w = Wallet {
            current: Some("k,t,s".into()),
            spare: vec!["k,t2,s2".into()],
            minted: now - TOKEN_TTL_SECS + 10,
        };
        w.save();
        let fresh = Wallet::load(now);
        assert_eq!(fresh.current.as_deref(), Some("k,t,s"));
        assert_eq!(fresh.spare.len(), 1);
        let stale = Wallet::load(now + 10);
        assert!(stale.current.is_none() && stale.spare.is_empty());
        // A wallet path that cannot be replaced leaves no temp file behind.
        let _ = std::fs::remove_file(Wallet::path());
        std::fs::create_dir_all(Wallet::path().join("occupied")).unwrap();
        w.save();
        let leftovers = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .count();
        assert_eq!(leftovers, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
