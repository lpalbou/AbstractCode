//! This computer's gateway: its local terminal credential.
//!
//! A gateway keeps, in its own data folder, `auth/local-terminal.json`:
//! `{"schema": 1, "token": "aglocal_…", "url": "http://127.0.0.1:<port>",
//! "acts_as": {"tenant_id", "user_id"}}`, readable by its own OS account
//! only. The gateway accepts that token from a loopback peer only, acting as
//! the account `acts_as` names (the built-in admin). The local gateway
//! pointer (`~/.abstractframework/gateway.json`) names the data folder, so a
//! plain `abstractcode` on the gateway's computer, under the gateway's OS
//! account, works with no sign-in step (`config::resolve_gateway_token`
//! places it after a saved sign-in and before a token variable left in the
//! shell). The token is never written to the sign-in store and never
//! printed.
//!
//! Every check is structural, and runs on the OPENED file (the pointer
//! reader's open: no final symlink followed, no blocking on a FIFO):
//! - a regular file, not a symbolic link;
//! - POSIX: owned by the current user, with no group or other permission
//!   bit (a credential another account could read is not this account's);
//! - at most [`MAX_CREDENTIAL_BYTES`], a JSON object, `schema` 1, a
//!   non-empty `token`;
//! - its `url` equals the URL in force, both trimmed and without a trailing
//!   slash, compared as text and nothing else.
//!
//! Before the token is sent, the gateway at the URL proves it holds it
//! ([`prove_holder`]): another OS account listening on the pointer's port
//! while the gateway is down would otherwise receive it. Any outcome but a
//! correct proof leaves the token unsent.
//!
//! Windows has no owner id or mode bits through std: there the file must be
//! a regular file that is not a symbolic link, in the data folder the
//! pointer (in this account's profile) names. Its owner and ACL are not
//! checked; the folder's default per-user ACL is what keeps another
//! account out.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::gateway_pointer::{open_pointer, OpenError};

/// The schema this reader knows.
pub const LOCAL_CREDENTIAL_SCHEMA: u64 = 1;

/// The largest credential file this reader opens (a few hundred bytes in
/// practice; a config-file bound, not a model-input cap).
pub const MAX_CREDENTIAL_BYTES: u64 = 64 * 1024;

/// `<data dir>/auth/local-terminal.json`.
pub fn credential_path(data_dir: &Path) -> PathBuf {
    data_dir.join("auth").join("local-terminal.json")
}

/// A believed local terminal credential.
#[derive(Clone, PartialEq, Eq)]
pub struct LocalCredential {
    pub token: String,
    /// The file's `url`, exactly as written (the proof binds it).
    pub url: String,
    /// The account it acts as (`acts_as.user_id`; empty when the file
    /// names none).
    pub user_id: String,
    pub tenant_id: String,
    pub path: PathBuf,
}

impl std::fmt::Debug for LocalCredential {
    // The token is never printed, not even in a test failure.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalCredential")
            .field("user_id", &self.user_id)
            .field("tenant_id", &self.tenant_id)
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

/// Read and check the credential of the gateway whose data folder is
/// `data_dir`, for `url_in_force`. `Err` = one plain sentence saying why it
/// is not used.
pub fn read_credential(data_dir: &Path, url_in_force: &str) -> Result<LocalCredential, String> {
    #[cfg(unix)]
    let uid = crate::gateway_pointer::current_uid();
    #[cfg(not(unix))]
    let uid = 0;
    read_credential_as(&credential_path(data_dir), uid, url_in_force)
}

/// [`read_credential`] of the file at `path` for a given current uid
/// (tests use a foreign one).
pub fn read_credential_as(
    path: &Path,
    uid: u32,
    url_in_force: &str,
) -> Result<LocalCredential, String> {
    let refused = |reason: String| Err(format!("{}: {reason}", path.display()));
    let mut file = match open_pointer(path) {
        Ok(f) => f,
        Err(OpenError::Missing) => {
            return refused("this computer's gateway has not written it".into())
        }
        Err(OpenError::Symlink) => return refused("it is a symbolic link".into()),
        Err(OpenError::Other(e)) => return refused(format!("cannot read it ({e})")),
    };
    let meta = match file.metadata() {
        Ok(m) => m,
        Err(e) => return refused(format!("cannot read it ({e})")),
    };
    if !meta.file_type().is_file() {
        return refused("it is not a regular file".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.uid() != uid {
            return refused("it belongs to another user".into());
        }
        if meta.mode() & 0o077 != 0 {
            return refused(format!(
                "other users can open it (mode {:o})",
                meta.mode() & 0o777
            ));
        }
    }
    #[cfg(not(unix))]
    let _ = uid;
    let mut raw = String::new();
    if let Err(e) = (&mut file)
        .take(MAX_CREDENTIAL_BYTES + 1)
        .read_to_string(&mut raw)
    {
        return refused(format!("cannot read it ({e})"));
    }
    if raw.len() as u64 > MAX_CREDENTIAL_BYTES {
        return refused(format!(
            "it is larger than the {} KiB this file may be",
            MAX_CREDENTIAL_BYTES / 1024
        ));
    }
    let data: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => return refused(format!("it is not valid JSON ({e})")),
    };
    let Some(obj) = data.as_object() else {
        return refused("it is not a JSON object".into());
    };
    if obj.get("schema").and_then(Value::as_f64) != Some(LOCAL_CREDENTIAL_SCHEMA as f64) {
        let got = obj.get("schema").cloned().unwrap_or(Value::Null);
        return refused(format!(
            "unknown schema {got} (this reader knows {LOCAL_CREDENTIAL_SCHEMA})"
        ));
    }
    let token = obj
        .get("token")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if token.is_empty() {
        return refused("it holds no token".into());
    }
    let norm = |u: &str| u.trim().trim_end_matches('/').to_string();
    let url = obj.get("url").and_then(Value::as_str).map(norm);
    if url.as_deref() != Some(norm(url_in_force).as_str()) {
        return refused(format!(
            "it is for {}, not for {}",
            url.unwrap_or_else(|| "no address".into()),
            norm(url_in_force)
        ));
    }
    let acts_as = obj.get("acts_as");
    let field = |k: &str| {
        acts_as
            .and_then(|a| a.get(k))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let raw_url = obj
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    Ok(LocalCredential {
        token: token.to_string(),
        url: raw_url,
        user_id: field("user_id"),
        tenant_id: field("tenant_id"),
        path: path.to_path_buf(),
    })
}

/// The proof's domain separator (both halves of the contract).
pub const PROOF_CONTEXT: &str = "abstractgateway.local-terminal.v1";

/// Why this computer's gateway credential was not sent after the file
/// passed its checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProofFailure {
    /// Nothing answers at the URL (nothing was sent).
    NotRunning(String),
    /// Something answered, but not with a correct proof.
    NotProven(String),
}

impl std::fmt::Display for ProofFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProofFailure::NotRunning(url) => write!(
                f,
                "this computer's gateway is not running at {url} (nothing was sent)"
            ),
            ProofFailure::NotProven(why) => write!(
                f,
                "this computer's gateway did not prove it holds the sign-in ({why}); its token was not sent"
            ),
        }
    }
}

/// A fresh nonce: 32 bytes from the OS random source, base64url without
/// padding (43 characters).
pub fn fresh_nonce() -> Result<String, String> {
    use ring::rand::SecureRandom;
    let mut bytes = [0u8; 32];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "the system's random source failed".to_string())?;
    Ok(crate::voice_host::b64_encode(&bytes)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_"))
}

/// The proof message: the context, the file's `url` and the nonce, one per
/// line.
pub fn proof_message(file_url: &str, nonce: &str) -> String {
    format!("{PROOF_CONTEXT}\n{file_url}\n{nonce}")
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    text.trim()
        .as_bytes()
        .chunks(2)
        .map(|pair| match pair {
            [hi, lo] => u8::from_str_radix(std::str::from_utf8(&[*hi, *lo]).ok()?, 16).ok(),
            _ => None,
        })
        .collect()
}

/// Whether `proof_hex` is HMAC-SHA-256(key = the token, message =
/// [`proof_message`]), compared in constant time (`ring::hmac::verify`).
pub fn proof_is_valid(local: &LocalCredential, nonce: &str, proof_hex: &str) -> bool {
    let Some(tag) = hex_decode(proof_hex) else {
        return false;
    };
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, local.token.as_bytes());
    ring::hmac::verify(&key, proof_message(&local.url, nonce).as_bytes(), &tag).is_ok()
}

/// Ask the gateway at `url_in_force` to prove it holds `local`'s token:
/// `POST /api/gateway/local-terminal/proof {"nonce"}` with NO credential;
/// `Ok` only for `{"proof": <hex>}` equal to the HMAC this client computes.
/// A refusal, a 404 (a gateway without the route), a redirect (never
/// followed), a timeout or a malformed answer is a [`ProofFailure`]. The
/// token itself is never sent here.
pub fn prove_holder(url_in_force: &str, local: &LocalCredential) -> Result<(), ProofFailure> {
    let url = url_in_force.trim().trim_end_matches('/');
    let nonce = fresh_nonce().map_err(ProofFailure::NotProven)?;
    // #[WARNING:TIMEOUT] A loopback gateway answers this in milliseconds;
    // the bound only keeps a wedged listener from holding the launch. Past
    // it, the token is simply not sent (the launch goes on unsigned).
    let agent = crate::gateway::agent_builder()
        .timeout_connect(std::time::Duration::from_secs(3))
        .timeout_read(std::time::Duration::from_secs(10))
        .timeout_write(std::time::Duration::from_secs(10))
        .build();
    let answer = agent
        .post(&format!("{url}/api/gateway/local-terminal/proof"))
        .set("Accept", "application/json")
        .set("Content-Type", "application/json")
        .send_string(&serde_json::json!({ "nonce": nonce }).to_string());
    let resp = match answer {
        Ok(r) => r,
        Err(e) => {
            let e = crate::gateway::err_from_ureq("/local-terminal/proof", e);
            return Err(if e.is_gone() {
                ProofFailure::NotRunning(url.to_string())
            } else {
                ProofFailure::NotProven(e.to_string())
            });
        }
    };
    let body = resp
        .into_string()
        .map_err(|e| ProofFailure::NotProven(format!("its answer could not be read: {e}")))?;
    let proof = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| v.get("proof").and_then(Value::as_str).map(str::to_string))
        .ok_or_else(|| ProofFailure::NotProven("its answer holds no proof".into()))?;
    if proof_is_valid(local, &nonce, &proof) {
        Ok(())
    } else {
        Err(ProofFailure::NotProven("the proof is wrong".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local() -> LocalCredential {
        LocalCredential {
            token: "aglocal_x".into(),
            url: "http://127.0.0.1:8123".into(),
            user_id: "admin".into(),
            tenant_id: "default".into(),
            path: "/d/auth/local-terminal.json".into(),
        }
    }

    fn hmac_hex(token: &str, msg: &str) -> String {
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, token.as_bytes());
        ring::hmac::sign(&key, msg.as_bytes())
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn a_nonce_is_43_base64url_characters_and_never_repeats() {
        let a = fresh_nonce().unwrap();
        let b = fresh_nonce().unwrap();
        assert_eq!(a.len(), 43, "{a}");
        assert!(a
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        assert_ne!(a, b);
    }

    /// The proof binds the token, the file's exact `url` and the nonce.
    #[test]
    fn only_the_hmac_of_this_token_url_and_nonce_is_a_proof() {
        let l = local();
        let msg = "abstractgateway.local-terminal.v1\nhttp://127.0.0.1:8123\nN1";
        let right = hmac_hex("aglocal_x", msg);
        assert!(proof_is_valid(&l, "N1", &right));
        assert!(proof_is_valid(&l, "N1", &right.to_uppercase()));
        assert!(!proof_is_valid(&l, "N2", &right), "another nonce");
        assert!(!proof_is_valid(&l, "N1", &hmac_hex("aglocal_other", msg)));
        assert!(!proof_is_valid(
            &l,
            "N1",
            &hmac_hex(
                "aglocal_x",
                "abstractgateway.local-terminal.v1\nhttp://127.0.0.1:8123/\nN1"
            )
        ));
        for junk in ["", "zz", "abc", &right[..62]] {
            assert!(!proof_is_valid(&l, "N1", junk), "{junk:?}");
        }
    }
}
