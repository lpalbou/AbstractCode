//! This computer's gateway sign-in is sent only while the gateway at its
//! address has proven it holds it — at launch, and again after every lost
//! connection (`gateway::LocalGate`): a gateway that went away (a
//! self-update, a restart) may come back as an impostor on the same port.
//!
//! One test, in its own binary on purpose: the lost-connection count is
//! process-wide, so no other test may lose connections in between (the
//! "no proof on the normal path" step counts proof requests exactly).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use abstractcode::gateway::{Credential, GatewayClient, GwErrorKind, LocalGate};
use abstractcode::local_gateway::LocalCredential;

const TOKEN: &str = "aglocal_gatetoken";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    /// The gateway: proves itself, accepts the token.
    Real,
    /// Gone: every connection is dropped unanswered.
    Down,
    /// Something else on the same port: a wrong proof, accepts anything.
    Impostor,
}

#[derive(Clone, Debug)]
struct Seen {
    path: String,
    headers: HashMap<String, String>,
    body: String,
}

fn hmac_hex(token: &str, msg: &str) -> String {
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, token.as_bytes());
    ring::hmac::sign(&key, msg.as_bytes())
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// One port whose occupant the test switches.
type Log = Arc<Mutex<Vec<Seen>>>;

fn switchable_gateway() -> (String, Arc<Mutex<Phase>>, Log) {
    let l = TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", l.local_addr().unwrap());
    let own = url.clone();
    let phase = Arc::new(Mutex::new(Phase::Real));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (p, log) = (phase.clone(), seen.clone());
    std::thread::spawn(move || {
        for sock in l.incoming() {
            let Ok(mut sock) = sock else { continue };
            let now = *p.lock().unwrap();
            if now == Phase::Down {
                drop(sock);
                continue;
            }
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
            let path = first.split_whitespace().nth(1).unwrap_or("").to_string();
            log.lock().unwrap().push(Seen {
                path: path.clone(),
                headers: headers.clone(),
                body: body.clone(),
            });
            let (ctype, payload) = if path == "/api/gateway/local-terminal/proof" {
                let nonce = serde_json::from_str::<serde_json::Value>(&body)
                    .ok()
                    .and_then(|v| v["nonce"].as_str().map(str::to_string))
                    .unwrap_or_default();
                let key = if now == Phase::Real {
                    TOKEN
                } else {
                    "aglocal_impostor"
                };
                let msg = format!("abstractgateway.local-terminal.v1\n{own}\n{nonce}");
                (
                    "application/json",
                    format!(r#"{{"proof":"{}"}}"#, hmac_hex(key, &msg)),
                )
            } else if path.contains("/ledger/stream") && path.contains("r-ends") {
                // A stream the gateway ends without `done` (it went away).
                ("text/event-stream", ": keep-alive\n\n".to_string())
            } else if path.contains("/stream") {
                ("text/event-stream", "event: done\ndata: {}\n\n".to_string())
            } else if path.starts_with("/api/gateway/attachments/upload") {
                (
                    "application/json",
                    r#"{"artifact":{"$artifact":"a1"}}"#.to_string(),
                )
            } else {
                ("application/json", r#"{"ok":true,"items":[]}"#.to_string())
            };
            let _ = write!(
                sock,
                "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                payload.len()
            );
        }
    });
    (url, phase, seen)
}

fn proofs(seen: &[Seen]) -> usize {
    seen.iter()
        .filter(|s| s.path == "/api/gateway/local-terminal/proof")
        .count()
}

fn carrying_the_token(seen: &[Seen]) -> Vec<String> {
    seen.iter()
        .filter(|s| {
            s.headers.contains_key("authorization")
                || s.body.contains(TOKEN)
                || s.headers.values().any(|v| v.contains(TOKEN))
        })
        .map(|s| s.path.clone())
        .collect()
}

/// Every request family, through the client's own lanes.
fn every_lane(client: &GatewayClient) {
    let _ = client.ping();
    let _ = client.upload_attachment("s1", "a.txt", b"x");
    let stop = Arc::new(AtomicBool::new(false));
    let _ = client.stream_ledger("r1", 0, &stop, |_| {}, |_| {}, |_| {}, |_| {});
    let _ = client.stream_my_events(0, || false, |_| {});
    let _ = abstractcode::gateway::entities::EntityClient::from_gateway(client).list_entities();
    let _ = abstractcode::gateway::automations::AutomationClient::from_gateway(client)
        .send(&abstractcode::gateway::automations::email_status_request());
    let _ = abstractcode::voice::VoiceGateway::new(client).defaults();
}

#[test]
fn the_local_sign_in_proves_again_after_every_lost_connection() {
    let (url, phase, seen) = switchable_gateway();
    let local = LocalCredential {
        token: TOKEN.into(),
        url: url.clone(),
        user_id: "admin".into(),
        tenant_id: "default".into(),
        path: "/d/auth/local-terminal.json".into(),
    };
    let client = GatewayClient::with_credential(
        &url,
        Some(Credential::Local(Arc::new(LocalGate::new(&url, local)))),
    );

    // Launch: one proof, then the token. The normal path: no more proofs.
    client.ping().expect("the real gateway proves itself");
    client.ping().expect("still proven");
    client.list_bundles().expect("still proven");
    {
        let log = seen.lock().unwrap();
        assert_eq!(proofs(&log), 1, "{log:?}");
        assert_eq!(log[0].path, "/api/gateway/local-terminal/proof");
        assert_eq!(carrying_the_token(&log).len(), 3, "{log:?}");
    }

    // (1) The gateway goes away, an impostor takes its port: after the lost
    // connection, the impostor is asked for the proof and receives the
    // token on NOTHING, from every lane.
    *phase.lock().unwrap() = Phase::Down;
    assert!(client.ping().is_err(), "the gateway is gone");
    *phase.lock().unwrap() = Phase::Impostor;
    seen.lock().unwrap().clear();
    let e = client.ping().unwrap_err();
    assert_eq!(e.kind, GwErrorKind::LocalUnproven, "{e}");
    assert_eq!(e.status, Some(401), "{e}");
    assert_eq!(
        e.compact_reason(),
        "this computer's gateway did not prove it holds the sign-in"
    );
    every_lane(&client);
    {
        let log = seen.lock().unwrap();
        assert!(
            proofs(&log) >= 1,
            "the impostor was asked to prove: {log:?}"
        );
        assert!(
            log.iter()
                .all(|s| s.path == "/api/gateway/local-terminal/proof"),
            "nothing but proof requests reached the impostor: {log:?}"
        );
        assert!(carrying_the_token(&log).is_empty(), "{log:?}");
    }

    // (2) The real gateway comes back: the next request proves again and
    // carries the token; the app carries on by itself.
    *phase.lock().unwrap() = Phase::Real;
    seen.lock().unwrap().clear();
    client.ping().expect("the real gateway proves itself again");
    {
        let log = seen.lock().unwrap();
        assert_eq!(log[0].path, "/api/gateway/local-terminal/proof", "{log:?}");
        assert_eq!(
            carrying_the_token(&log),
            vec!["/api/gateway/ping"],
            "{log:?}"
        );
    }

    // (3) A stream the gateway ends (it went away) is a lost connection:
    // the streams' reconnections go through the same gate.
    let stop = Arc::new(AtomicBool::new(false));
    let ended = client
        .stream_ledger("r-ends", 0, &stop, |_| {}, |_| {}, |_| {}, |_| {})
        .expect("the stream opens");
    assert!(!ended, "it ended without done");
    *phase.lock().unwrap() = Phase::Impostor;
    seen.lock().unwrap().clear();
    assert!(client
        .stream_ledger("r1", 0, &stop, |_| {}, |_| {}, |_| {}, |_| {})
        .is_err());
    assert!(client.stream_my_events(0, || false, |_| {}).is_err());
    {
        let log = seen.lock().unwrap();
        assert!(proofs(&log) >= 1, "{log:?}");
        assert!(carrying_the_token(&log).is_empty(), "{log:?}");
    }
    *phase.lock().unwrap() = Phase::Real;
    seen.lock().unwrap().clear();
    client
        .stream_ledger("r1", 0, &stop, |_| {}, |_| {}, |_| {}, |_| {})
        .expect("the real gateway's stream, proven again");
    let log = seen.lock().unwrap();
    assert_eq!(log[0].path, "/api/gateway/local-terminal/proof", "{log:?}");
    assert_eq!(carrying_the_token(&log).len(), 1, "{log:?}");
}
