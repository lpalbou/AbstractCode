//! Signing in: this computer's gateway by default, `login --account` (a
//! password sign-in that saves a gateway session), and `logout`.
//!
//! Every test runs against a fake gateway on loopback that records each
//! request's method, path and auth headers, over a scratch HOME and an
//! environment with every gateway variable removed. Nothing here reads a
//! real credential file or reaches a real gateway.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use abstractcode::gateway::{Credential, GatewayClient};

const SESSION: &str = "agws_sid123.sig456";
const CSRF: &str = "agcsrf_abc";
const LOCAL_TOKEN: &str = "aglocal_testtoken";

/// One recorded request: method, path, and its headers (names lowercased).
#[derive(Clone, Debug)]
struct Seen {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: String,
}

impl Seen {
    fn h(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

#[derive(Clone, PartialEq)]
enum Mode {
    /// Accepts the session (writes only with its CSRF token) and the local
    /// token, and proves it holds the local token; refuses everything else.
    Accepting,
    /// The session has ended: every credential is refused.
    Ended,
    /// Accepts like `Accepting`, but answers the local proof wrongly.
    WrongProof,
    /// Accepts like `Accepting`, but has no proof route (404).
    NoProofRoute,
    /// Accepts like `Accepting`, but its proof answer is not JSON.
    GarbageProof,
    /// Answers EVERY request with a 302 to this URL.
    RedirectTo(String),
}

/// A recording fake gateway. Returns its URL and what it saw.
fn fake_gateway(mode: Mode) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", l.local_addr().unwrap());
    let own = url.clone();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for sock in l.incoming() {
            let Ok(mut sock) = sock else { continue };
            let mut reader = BufReader::new(sock.try_clone().unwrap());
            let mut first = String::new();
            if reader.read_line(&mut first).unwrap_or(0) == 0 {
                continue;
            }
            let mut headers = HashMap::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some((k, v)) = line.split_once(':') {
                    headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
                }
            }
            let len: usize = headers
                .get("content-length")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let mut body = vec![0u8; len];
            let _ = reader.read_exact(&mut body);
            let body = String::from_utf8_lossy(&body).to_string();
            let mut parts = first.split_whitespace();
            let method = parts.next().unwrap_or("").to_string();
            let path = parts.next().unwrap_or("").to_string();
            let s = Seen {
                method: method.clone(),
                path: path.clone(),
                headers,
                body: body.clone(),
            };
            log.lock().unwrap().push(s.clone());
            let (status, extra, ctype, payload) = answer(&mode, &own, &s, &body);
            let _ = write!(
                sock,
                "HTTP/1.1 {status}\r\n{extra}Content-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
        }
    });
    (url, seen)
}

/// HMAC-SHA-256(token, "abstractgateway.local-terminal.v1\n" + url + "\n" + nonce), hex.
fn proof_for(token: &str, url: &str, nonce: &str) -> String {
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, token.as_bytes());
    let msg = format!("abstractgateway.local-terminal.v1\n{url}\n{nonce}");
    ring::hmac::sign(&key, msg.as_bytes())
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn answer(
    mode: &Mode,
    own_url: &str,
    s: &Seen,
    body: &str,
) -> (&'static str, String, &'static str, String) {
    let json = "application/json";
    if let Mode::RedirectTo(to) = mode {
        return (
            "302 Found",
            format!("Location: {to}{}\r\n", s.path),
            json,
            "{}".into(),
        );
    }
    if s.method == "POST" && s.path == "/api/gateway/local-terminal/proof" {
        let nonce = serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .and_then(|v| v["nonce"].as_str().map(str::to_string))
            .unwrap_or_default();
        return match mode {
            Mode::NoProofRoute => (
                "404 Not Found",
                String::new(),
                json,
                r#"{"detail":"Not Found"}"#.into(),
            ),
            Mode::GarbageProof => (
                "200 OK",
                String::new(),
                json,
                "<html>not a proof</html>".into(),
            ),
            Mode::WrongProof => (
                "200 OK",
                String::new(),
                json,
                format!(
                    r#"{{"proof":"{}"}}"#,
                    proof_for("aglocal_other", own_url, &nonce)
                ),
            ),
            _ => (
                "200 OK",
                String::new(),
                json,
                format!(
                    r#"{{"proof":"{}"}}"#,
                    proof_for(LOCAL_TOKEN, own_url, &nonce)
                ),
            ),
        };
    }
    if s.method == "POST" && s.path == "/api/gateway/session/login" {
        if body.contains("\"password\":\"right-password\"")
            && body.contains("\"user_id\":\"laurent\"")
        {
            return (
                "200 OK",
                format!(
                    "Set-Cookie: abstractgateway_session={SESSION}; HttpOnly; Max-Age=2592000; Path=/; SameSite=lax\r\nSet-Cookie: abstractgateway_csrf={CSRF}; Max-Age=2592000; Path=/; SameSite=lax\r\n"
                ),
                json,
                r#"{"ok":true,"principal":{"user_id":"laurent","tenant_id":"default"},"session":{"expires_at":"2026-12-29T10:00:00+00:00"}}"#.into(),
            );
        }
        return (
            "401 Unauthorized",
            String::new(),
            json,
            r#"{"detail":{"reason_code":"password_refused","message":"That account and password don't match."}}"#.into(),
        );
    }
    let write = matches!(s.method.as_str(), "POST" | "PUT" | "PATCH" | "DELETE");
    let session_ok = s.h("x-abstractgateway-session") == Some(SESSION)
        && (!write || s.h("x-abstractgateway-csrf") == Some(CSRF));
    let local_ok = s.h("authorization") == Some(&format!("Bearer {LOCAL_TOKEN}"));
    if *mode == Mode::Ended || !(session_ok || local_ok) {
        return (
            "401 Unauthorized",
            String::new(),
            json,
            r#"{"detail":"Unauthorized"}"#.into(),
        );
    }
    if s.path.contains("/stream") {
        return (
            "200 OK",
            String::new(),
            "text/event-stream",
            "event: done\ndata: {}\n\n".into(),
        );
    }
    if s.path.starts_with("/api/gateway/attachments/upload") {
        return (
            "200 OK",
            String::new(),
            json,
            r#"{"artifact":{"$artifact":"a1","artifact_id":"a1"}}"#.into(),
        );
    }
    (
        "200 OK",
        String::new(),
        json,
        r#"{"ok":true,"deleted":true,"items":[],"entities":[]}"#.into(),
    )
}

fn scratch(tag: &str) -> PathBuf {
    let home = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("session-sign-in-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    home
}

/// Run the binary with `args` over a scratch `home` and no gateway variable.
fn run(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_abstractcode"))
        .args(args)
        .env("HOME", home)
        .env_remove("ABSTRACTCODE_PREFS_FILE")
        .env_remove("ABSTRACTCODE_GATEWAY_CONNECTION_FILE")
        .env_remove("ABSTRACTCODE_GATEWAY_URL")
        .env_remove("ABSTRACTFLOW_GATEWAY_URL")
        .env_remove("ABSTRACTGATEWAY_URL")
        .env_remove("ABSTRACTCODE_GATEWAY_TOKEN")
        .env_remove("ABSTRACTGATEWAY_AUTH_TOKEN")
        .env_remove("ABSTRACTFLOW_GATEWAY_AUTH_TOKEN")
        .output()
        .expect("run abstractcode")
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn store_of(home: &Path) -> String {
    std::fs::read_to_string(home.join(".abstractcode").join("gateway.json")).unwrap_or_default()
}

/// A scratch home with a local gateway pointer naming `url` and a data
/// folder holding this computer's gateway credential for `cred_url`.
#[cfg(unix)]
fn local_gateway_home(tag: &str, url: &str, cred_url: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let home = scratch(tag);
    let data = home.join("gw-data");
    let auth = data.join("auth");
    std::fs::create_dir_all(&auth).unwrap();
    let cred = auth.join("local-terminal.json");
    std::fs::write(
        &cred,
        format!(
            r#"{{"schema":1,"token":"{LOCAL_TOKEN}","url":"{cred_url}","acts_as":{{"tenant_id":"default","user_id":"admin"}}}}"#
        ),
    )
    .unwrap();
    std::fs::set_permissions(&cred, std::fs::Permissions::from_mode(0o600)).unwrap();
    let pointer = home.join(".abstractframework").join("gateway.json");
    std::fs::create_dir_all(pointer.parent().unwrap()).unwrap();
    std::fs::write(
        &pointer,
        format!(
            r#"{{"schema":1,"url":"{url}","data_dir":"{}"}}"#,
            data.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&pointer, std::fs::Permissions::from_mode(0o600)).unwrap();
    home
}

/// With a session, EVERY request family this client makes carries the
/// session and its CSRF token, and none an `Authorization` header: JSON
/// reads and writes, the multipart upload, both event streams, and the
/// entity, automation and voice clients (each builds its own requests).
#[test]
fn every_request_family_carries_the_session_and_no_authorization() {
    let (url, seen) = fake_gateway(Mode::Accepting);
    let client = GatewayClient::with_credential(
        &url,
        Some(Credential::Session {
            session: SESSION.into(),
            csrf: CSRF.into(),
        }),
    );
    client.ping().expect("GET ping");
    client
        .upload_attachment("s1", "a.txt", b"hello")
        .expect("multipart upload");
    let stop = Arc::new(AtomicBool::new(false));
    client
        .stream_ledger("r1", 0, &stop, |_| {}, |_| {}, |_| {}, |_| {})
        .expect("ledger stream");
    client
        .stream_my_events(0, || false, |_| {})
        .expect("events stream");
    abstractcode::gateway::entities::EntityClient::from_gateway(&client)
        .list_entities()
        .expect("entity client");
    let automations = abstractcode::gateway::automations::AutomationClient::from_gateway(&client);
    automations
        .send(&abstractcode::automations::Request {
            method: "POST",
            path: "/api/gateway/automations/a1/pause".into(),
            body: Some(serde_json::json!({})),
        })
        .expect("automation write");
    let _ = abstractcode::voice::VoiceGateway::new(&client).defaults();
    assert!(client.session_logout().expect("POST logout"));
    let seen = seen.lock().unwrap().clone();
    let paths: Vec<String> = seen
        .iter()
        .map(|s| format!("{} {}", s.method, s.path))
        .collect();
    for want in [
        "GET /api/gateway/ping",
        "POST /api/gateway/attachments/upload",
        "GET /api/gateway/runs/r1/ledger/stream",
        "GET /api/gateway/me/events/stream",
        "GET /api/gateway/entities",
        "POST /api/gateway/automations/a1/pause",
        "GET /api/gateway/voice/defaults",
        "POST /api/gateway/session/logout",
    ] {
        assert!(
            paths.iter().any(|p| p.starts_with(want)),
            "{want} not made: {paths:?}"
        );
    }
    for s in &seen {
        assert_eq!(s.h("x-abstractgateway-session"), Some(SESSION), "{s:?}");
        assert_eq!(s.h("x-abstractgateway-csrf"), Some(CSRF), "{s:?}");
        assert_eq!(s.h("authorization"), None, "{s:?}");
    }
}

/// `login --account` with the right password saves a session (kind
/// "session", the account, its end; never the password), later requests
/// carry the session and no `Authorization`, and `logout` ends it on the
/// gateway and removes it.
#[test]
fn login_with_an_account_saves_a_session_that_logout_ends() {
    let (url, seen) = fake_gateway(Mode::Accepting);
    let home = scratch("login");
    let o = run(
        &home,
        &[
            "login",
            "--gateway-url",
            &url,
            "--account",
            "laurent",
            "--password",
            "right-password",
        ],
    );
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("✓ signed in to"), "{}", text(&o));
    assert!(
        text(&o).contains("as laurent, until 2026-12-29"),
        "{}",
        text(&o)
    );
    assert!(
        !text(&o).contains("right-password"),
        "never echoed: {}",
        text(&o)
    );
    let store = store_of(&home);
    let v: serde_json::Value = serde_json::from_str(&store).unwrap();
    assert_eq!(v["kind"], "session");
    assert_eq!(v["session"], SESSION);
    assert_eq!(v["csrf"], CSRF);
    assert_eq!(v["account"], "laurent");
    assert_eq!(v["expires_at"], "2026-12-29T10:00:00+00:00");
    assert!(
        v.get("token").is_none(),
        "a session is not a token: {store}"
    );
    assert!(!store.contains("right-password"), "{store}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(home.join(".abstractcode/gateway.json"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    seen.lock().unwrap().clear();
    let o = run(&home, &["doctor", "--gateway-url", &url]);
    let out = text(&o);
    assert!(
        out.contains("signed in as laurent with a password"),
        "{out}"
    );
    assert!(out.contains("[2/3] authentication ✓"), "{out}");
    let authed: Vec<Seen> = seen
        .lock()
        .unwrap()
        .iter()
        .filter(|s| s.h("x-abstractgateway-session").is_some())
        .cloned()
        .collect();
    assert!(!authed.is_empty(), "{out}");
    for s in seen.lock().unwrap().iter() {
        assert_eq!(s.h("authorization"), None, "{s:?}");
    }

    seen.lock().unwrap().clear();
    let o = run(&home, &["logout", "--gateway-url", &url]);
    let out = text(&o);
    assert!(o.status.success(), "{out}");
    assert!(out.contains("the session of laurent is ended"), "{out}");
    assert!(out.contains("the saved sign-in is removed"), "{out}");
    let logout: Vec<Seen> = seen
        .lock()
        .unwrap()
        .iter()
        .filter(|s| s.path == "/api/gateway/session/logout")
        .cloned()
        .collect();
    assert_eq!(logout.len(), 1, "{out}");
    assert_eq!(logout[0].h("x-abstractgateway-session"), Some(SESSION));
    assert_eq!(logout[0].h("x-abstractgateway-csrf"), Some(CSRF));
    assert!(!store_of(&home).contains(SESSION), "{}", store_of(&home));
}

#[test]
fn a_wrong_password_says_the_gateways_words_and_saves_nothing() {
    let (url, _seen) = fake_gateway(Mode::Accepting);
    let home = scratch("wrong");
    let o = run(
        &home,
        &[
            "login",
            "--gateway-url",
            &url,
            "--account",
            "laurent",
            "--password",
            "wrong-one",
        ],
    );
    let out = text(&o);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(
        out.contains("That account and password don't match."),
        "{out}"
    );
    assert!(out.contains("Nothing saved."), "{out}");
    assert!(!out.contains("wrong-one"), "{out}");
    assert!(store_of(&home).is_empty(), "{}", store_of(&home));
}

/// A saved session the gateway has ended: the launch says so in plain
/// words (no status code) and how to sign in again.
#[test]
fn an_ended_session_says_the_sign_in_has_ended() {
    let (url, _seen) = fake_gateway(Mode::Ended);
    let home = scratch("ended");
    let store = home.join(".abstractcode").join("gateway.json");
    std::fs::create_dir_all(store.parent().unwrap()).unwrap();
    std::fs::write(
        &store,
        format!(
            r#"{{"kind":"session","session":"{SESSION}","csrf":"{CSRF}","account":"laurent","base_url":"{url}"}}"#
        ),
    )
    .unwrap();
    let o = run(&home, &["--gateway-url", &url, "--animation", "off"]);
    let err = String::from_utf8_lossy(&o.stderr).to_string();
    assert_eq!(o.status.code(), Some(1), "{err}");
    assert!(
        err.contains(&format!(
            "abstractcode: your sign-in to {url} as laurent has ended"
        )),
        "{err}"
    );
    assert!(!err.contains("HTTP 401"), "{err}");
    assert!(err.contains("  abstractcode login --gateway-url"), "{err}");
    assert!(err.contains("--account laurent"), "{err}");
    assert!(!err.contains("tui-command"), "{err}");
}

/// On the gateway's computer, with no sign-in at all: the launch, `doctor`
/// and `exec` send this computer's gateway token, to the pointer's URL
/// only, and `doctor` names it.
#[cfg(unix)]
#[test]
fn with_no_sign_in_this_computers_gateway_signs_the_launch_in() {
    let (url, seen) = fake_gateway(Mode::Accepting);
    let home = local_gateway_home("local", &url, &url);
    let o = run(&home, &["--animation", "off"]);
    let err = String::from_utf8_lossy(&o.stderr).to_string();
    // Signed in: the preflight passes and the launch stops at the tty check.
    assert!(!err.contains("not signed in"), "{err}");
    assert!(err.contains("needs an interactive terminal"), "{err}");
    let o = run(&home, &["doctor"]);
    let out = text(&o);
    assert!(out.contains("this computer's gateway, as admin"), "{out}");
    assert!(out.contains("[2/3] authentication ✓"), "{out}");
    let bearer: Vec<String> = seen
        .lock()
        .unwrap()
        .iter()
        .filter_map(|s| s.h("authorization").map(str::to_string))
        .collect();
    assert!(!bearer.is_empty());
    assert!(
        bearer.iter().all(|b| b == &format!("Bearer {LOCAL_TOKEN}")),
        "{bearer:?}"
    );
    assert!(!store_of(&home).contains(LOCAL_TOKEN), "never saved");
    assert!(!out.contains(LOCAL_TOKEN), "never printed: {out}");

    // Another address (a flag) never receives it, even another loopback one.
    let (other, other_seen) = fake_gateway(Mode::Accepting);
    for argv in [
        vec!["--animation", "off", "--gateway-url", other.as_str()],
        vec!["doctor", "--gateway-url", other.as_str()],
    ] {
        let o = run(&home, &argv);
        let out = text(&o);
        assert!(
            other_seen
                .lock()
                .unwrap()
                .iter()
                .all(|s| s.h("authorization").is_none()),
            "{argv:?}: {out}"
        );
        if argv[0] == "doctor" {
            assert!(
                out.contains(
                    "This computer's gateway: not used (the gateway's address came from flag"
                ),
                "{out}"
            );
        } else {
            assert!(out.contains("not signed in"), "{out}");
            assert!(!out.contains("tui-command"), "{out}");
        }
    }
}

/// A credential for another address is not used, and the launch says
/// which check failed.
#[cfg(unix)]
#[test]
fn a_local_credential_for_another_address_is_not_used_and_the_message_says_why() {
    let (url, seen) = fake_gateway(Mode::Accepting);
    let home = local_gateway_home("other-url", &url, "http://127.0.0.1:1");
    let o = run(&home, &["--animation", "off"]);
    let err = String::from_utf8_lossy(&o.stderr).to_string();
    assert_eq!(o.status.code(), Some(1), "{err}");
    assert!(
        err.contains("This computer's gateway sign-in was not used:")
            && err.contains("it is for http://127.0.0.1:1, not for"),
        "{err}"
    );
    assert!(seen
        .lock()
        .unwrap()
        .iter()
        .all(|s| s.h("authorization").is_none()));
}

/// `login` with nothing handed never saves this computer's gateway token
/// (a gateway answering without asking for a token gets an empty sign-in).
#[cfg(unix)]
#[test]
fn login_never_saves_this_computers_gateway_token() {
    let (url, seen) = fake_gateway(Mode::Accepting);
    let home = local_gateway_home("login-local", &url, &url);
    let o = run(&home, &["login"]);
    let out = text(&o);
    assert!(
        !store_of(&home).contains(LOCAL_TOKEN),
        "{}",
        store_of(&home)
    );
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .all(|s| s.h("authorization").is_none()),
        "{out}"
    );
    // `logout` then says this computer's gateway applies again.
    let o = run(&home, &["logout"]);
    let out = text(&o);
    assert!(
        out.contains("abstractcode now signs in through this computer's gateway, as admin"),
        "{out}"
    );
}

/// The token must appear in no request at all: no header, no body.
fn token_never_sent(seen: &Arc<Mutex<Vec<Seen>>>) -> bool {
    seen.lock().unwrap().iter().all(|s| {
        !s.body.contains(LOCAL_TOKEN) && s.headers.values().all(|v| !v.contains(LOCAL_TOKEN))
    })
}

/// Review (2): before the local sign-in is sent, the gateway proves it
/// holds it. A right proof → the token is sent after it; a wrong proof, no
/// proof route, a redirect, a malformed answer → the token reaches no
/// request at all, and `doctor` says the gateway did not prove it.
#[cfg(unix)]
#[test]
fn the_local_sign_in_is_sent_only_after_the_gateway_proves_it_holds_it() {
    let (url, seen) = fake_gateway(Mode::Accepting);
    let home = local_gateway_home("proof-ok", &url, &url);
    let o = run(&home, &["doctor"]);
    assert!(text(&o).contains("[2/3] authentication ✓"), "{}", text(&o));
    let log = seen.lock().unwrap().clone();
    let first_bearer = log
        .iter()
        .position(|s| s.h("authorization").is_some())
        .expect("token sent after the proof");
    let proof = log
        .iter()
        .position(|s| s.path == "/api/gateway/local-terminal/proof")
        .expect("proof asked");
    assert!(proof < first_bearer, "the proof comes first: {log:?}");
    assert_eq!(log[proof].h("authorization"), None);
    assert_eq!(log[proof].h("x-abstractgateway-session"), None);

    let (elsewhere, elsewhere_seen) = fake_gateway(Mode::Accepting);
    for (tag, mode, why) in [
        ("wrong", Mode::WrongProof, "the proof is wrong"),
        ("missing", Mode::NoProofRoute, "gateway HTTP 404"),
        ("garbage", Mode::GarbageProof, "its answer holds no proof"),
        (
            "redirect",
            Mode::RedirectTo(elsewhere.clone()),
            "answered with a redirect to",
        ),
    ] {
        let (url, seen) = fake_gateway(mode);
        let home = local_gateway_home(&format!("proof-{tag}"), &url, &url);
        let o = run(&home, &["doctor"]);
        let out = text(&o);
        assert!(token_never_sent(&seen), "{tag}: {:?}", seen.lock().unwrap());
        assert!(
            out.contains("this computer's gateway did not prove it holds the sign-in"),
            "{tag}: {out}"
        );
        assert!(out.contains(why), "{tag}: {out}");
        let o = run(&home, &["--animation", "off"]);
        assert!(token_never_sent(&seen), "{tag} launch");
        if tag != "redirect" {
            let err = String::from_utf8_lossy(&o.stderr).to_string();
            assert!(
                err.contains("This computer's gateway sign-in was not used: this computer's gateway did not prove it holds the sign-in"),
                "{tag}: {err}"
            );
        }
    }
    assert!(
        elsewhere_seen.lock().unwrap().is_empty(),
        "a redirect target receives nothing: {:?}",
        elsewhere_seen.lock().unwrap()
    );
}

/// The nonce is fresh for every launch.
#[cfg(unix)]
#[test]
fn the_proof_nonce_differs_between_launches() {
    let (url, seen) = fake_gateway(Mode::Accepting);
    let home = local_gateway_home("nonce", &url, &url);
    run(&home, &["doctor"]);
    run(&home, &["doctor"]);
    let nonces: Vec<String> = seen
        .lock()
        .unwrap()
        .iter()
        .filter(|s| s.path == "/api/gateway/local-terminal/proof")
        .map(|s| {
            serde_json::from_str::<serde_json::Value>(&s.body).unwrap()["nonce"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    assert_eq!(nonces.len(), 2, "{nonces:?}");
    assert_ne!(nonces[0], nonces[1]);
    assert!(nonces.iter().all(|n| n.len() == 43), "{nonces:?}");
}

/// Review (1): a redirect is never followed — for a session, a token or
/// the local sign-in, the second host receives NO request at all — and the
/// refusal says so in plain words.
#[cfg(unix)]
#[test]
fn a_redirect_is_never_followed_and_the_second_host_receives_nothing() {
    let (target, target_seen) = fake_gateway(Mode::Accepting);
    let (url, _seen) = fake_gateway(Mode::RedirectTo(target.clone()));
    for credential in [
        Some(Credential::Session {
            session: SESSION.into(),
            csrf: CSRF.into(),
        }),
        Some(Credential::Bearer("agw_token".into())),
    ] {
        let client = GatewayClient::with_credential(&url, credential);
        let e = client.ping().unwrap_err();
        assert_eq!(e.status, Some(302), "{e}");
        assert!(
            e.message.contains(&format!(
                "the gateway at {url} answered with a redirect to {}; AbstractCode does not follow it",
                target.trim_start_matches("http://")
            )),
            "{e}"
        );
        assert!(client.session_logout().is_err());
        let up = client.upload_attachment("s", "a.txt", b"x");
        assert!(up.is_err());
        let _ =
            abstractcode::gateway::entities::EntityClient::from_gateway(&client).list_entities();
        let _ = abstractcode::gateway::automations::AutomationClient::from_gateway(&client)
            .send(&abstractcode::gateway::automations::email_status_request());
        let _ = abstractcode::voice::VoiceGateway::new(&client).defaults();
    }
    let home = local_gateway_home("redirect", &url, &url);
    let o = run(&home, &["--animation", "off"]);
    let _ = o;
    assert!(
        target_seen.lock().unwrap().is_empty(),
        "the redirect target received: {:?}",
        target_seen.lock().unwrap()
    );
}

/// Review (4): `logout` ends a session on the gateway it was saved for,
/// whatever `--gateway-url` it is given, and says which.
#[test]
fn logout_ends_the_session_where_it_was_saved_whatever_url_is_given() {
    let (url, seen) = fake_gateway(Mode::Accepting);
    let (other, other_seen) = fake_gateway(Mode::Accepting);
    let home = scratch("logout-other");
    let o = run(
        &home,
        &[
            "login",
            "--gateway-url",
            &url,
            "--account",
            "laurent",
            "--password",
            "right-password",
        ],
    );
    assert!(o.status.success(), "{}", text(&o));
    seen.lock().unwrap().clear();
    let o = run(&home, &["logout", "--gateway-url", &other]);
    let out = text(&o);
    assert!(
        out.contains(&format!("the session of laurent is ended on {url}")),
        "{out}"
    );
    assert_eq!(
        seen.lock()
            .unwrap()
            .iter()
            .filter(|s| s.path == "/api/gateway/session/logout")
            .count(),
        1,
        "{out}"
    );
    assert!(other_seen.lock().unwrap().is_empty(), "{out}");
}

/// Review (3): a password or a token about to travel over plain http to
/// another computer gets one warning line; loopback and https get none.
#[test]
fn a_sign_in_over_plain_http_to_another_computer_is_warned_about() {
    let home = scratch("http-warn");
    // Nothing listens there: the warning comes before anything is sent.
    let o = run(
        &home,
        &[
            "login",
            "--gateway-url",
            "http://192.0.2.1:9",
            "--token",
            "agw_x",
        ],
    );
    let out = text(&o);
    assert_eq!(
        out.matches("note: this sign-in travels unencrypted on the network to 192.0.2.1:9; an https:// address protects it.").count(),
        1,
        "{out}"
    );
    let (url, _seen) = fake_gateway(Mode::Accepting);
    let o = run(
        &home,
        &[
            "login",
            "--gateway-url",
            &url,
            "--account",
            "laurent",
            "--password",
            "right-password",
        ],
    );
    assert!(!text(&o).contains("travels unencrypted"), "{}", text(&o));
}
