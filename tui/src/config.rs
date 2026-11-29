//! Connection + preference resolution.
//!
//! Connection precedence, resolved in one place.
//! - The gateway URL: `--gateway-url`, then its environment alias, then the
//!   saved sign-in, then the local gateway pointer, then the default
//!   ([`resolve_gateway_url`]).
//! - The token: `--token`, then `ABSTRACTCODE_GATEWAY_TOKEN` (a token handed
//!   to this launch), then the saved sign-in (a token or a session) — only
//!   when the URL in force is the one it was saved for — then this
//!   computer's gateway (its local terminal credential, for the local
//!   gateway pointer's URL only), then `ABSTRACTGATEWAY_AUTH_TOKEN` /
//!   `ABSTRACTFLOW_GATEWAY_AUTH_TOKEN` (a token variable left in the shell),
//!   then none ([`resolve_gateway_token`]). `login` reads all three
//!   variables before the saved sign-in ([`resolve_login_token`]).
//!
//! `abstractcode doctor` prints WHICH source won, which is the antidote to
//! silently-swapped principals from a stale export.

use std::fs;
use std::path::PathBuf;

use serde_json::{json, Value};

pub const DEFAULT_GATEWAY_URL: &str = "http://127.0.0.1:8080";

/// A resolved value plus the human label of the source that provided it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub value: String,
    pub source: String,
    /// Which rung of the precedence provided the value.
    pub origin: UrlOrigin,
    /// A visible warning to show once (an ignored gateway pointer).
    pub warning: Option<String>,
    /// The data folder the local gateway pointer names, when the URL came
    /// from the pointer (where this computer's gateway keeps its local
    /// terminal credential, [`crate::local_gateway`]).
    pub pointer_data_dir: Option<PathBuf>,
}

/// Where a resolved gateway URL came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlOrigin {
    /// `--gateway-url` (or its alias `--gateway`).
    Flag,
    /// A legacy environment alias of the flag.
    Env,
    /// The saved login.
    Login,
    /// The local gateway pointer.
    Pointer,
    /// The built-in `http://127.0.0.1:8080`.
    Default,
}

impl Resolved {
    /// The URL `abstractcode login` may save: only one the user chose (the
    /// flag, its legacy environment alias, or the login already saved).
    /// A URL found through the pointer or the default is never saved: a
    /// saved login beats the pointer, so saving it would stop this client
    /// following the gateway to a new port.
    pub fn url_to_save(&self) -> Option<&str> {
        match self.origin {
            UrlOrigin::Flag | UrlOrigin::Env | UrlOrigin::Login => Some(&self.value),
            UrlOrigin::Pointer | UrlOrigin::Default => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Connection {
    pub base_url: String,
    /// What this client presents: a token or a session.
    pub credential: Option<crate::gateway::Credential>,
    /// Where `credential` came from: a refused one is named by its source.
    pub token_source: TokenSource,
    /// Why this computer's gateway credential was not used, when it was
    /// not (the not-signed-in message and `doctor` say it).
    pub local_note: Option<String>,
    /// Shown once at launch (an ignored gateway pointer).
    pub warning: Option<String>,
    /// The URL `abstractcode login` would save ([`Resolved::url_to_save`]):
    /// the sign-in instructions repeat it only when the user chose it.
    pub url_to_save: Option<String>,
}

fn trimmed_env(name: &str) -> Option<String> {
    match std::env::var(name) {
        Ok(v) => {
            let t = v.trim().to_string();
            if t.is_empty() {
                None
            } else {
                Some(t)
            }
        }
        Err(_) => None,
    }
}

/// The login store (`~/.abstractcode/gateway.json`), written by
/// `abstractcode login`.
pub fn login_store_path() -> PathBuf {
    if let Some(p) = trimmed_env("ABSTRACTCODE_GATEWAY_CONNECTION_FILE") {
        return PathBuf::from(p);
    }
    home_dir().join(".abstractcode").join("gateway.json")
}

/// Preferences owned by this app (theme, workflow, model, session):
/// `~/.abstractcode/prefs.json`, beside the login store.
///
/// Preferences used to live in `~/.abstractcode-tui/`, from when this client
/// shipped under that name. If only the old file exists, it is still read, so
/// an existing install keeps its theme and session on first launch after the
/// rename. Writes always go to the current path.
pub fn prefs_path() -> PathBuf {
    if let Some(p) = trimmed_env("ABSTRACTCODE_PREFS_FILE") {
        return PathBuf::from(p);
    }
    if let Some(p) = trimmed_env("ABSTRACTCODE_TUI_PREFS_FILE") {
        return PathBuf::from(p);
    }
    home_dir().join(".abstractcode").join("prefs.json")
}

/// The pre-rename preferences location, read only when [`prefs_path`] has no
/// file yet. Returns `None` once the current path exists.
pub fn legacy_prefs_path() -> Option<PathBuf> {
    // An explicit override means "use exactly this file". Falling back to the
    // legacy location under an override would defeat the isolation the
    // override exists to provide: the conformance harnesses point it at a
    // fresh path precisely so a run starts from defaults, and reading the
    // operator's old file there would silently hand those runs a saved
    // `tool_approval.accepted_tier` — auto-approving tools in a run the
    // harness believes is clean.
    if trimmed_env("ABSTRACTCODE_PREFS_FILE").is_some()
        || trimmed_env("ABSTRACTCODE_TUI_PREFS_FILE").is_some()
    {
        return None;
    }
    if prefs_path().exists() {
        return None;
    }
    let legacy = home_dir().join(".abstractcode-tui").join("prefs.json");
    legacy.exists().then_some(legacy)
}

pub fn home_dir() -> PathBuf {
    if let Some(h) = trimmed_env("HOME") {
        return PathBuf::from(h);
    }
    #[cfg(windows)]
    if let Some(h) = trimmed_env("USERPROFILE") {
        return PathBuf::from(h);
    }
    PathBuf::from(".")
}

fn read_json_file(path: &PathBuf) -> Option<Value> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str::<Value>(&raw).ok()
}

fn store_string(store: &Option<Value>, key: &str) -> Option<String> {
    let v = store.as_ref()?.get(key)?.as_str()?.trim().to_string();
    if v.is_empty() {
        None
    } else {
        Some(v)
    }
}

/// Resolve the gateway base URL -> (url, source label, warning).
///
/// One precedence for every AbstractFramework client: the launch flag, the
/// legacy environment, the saved login (except a saved
/// `http://127.0.0.1:8080`, the old built-in default, which the local gateway
/// pointer replaces), the pointer `~/.abstractframework/gateway.json`, then
/// `http://127.0.0.1:8080` (see `gateway_pointer`).
pub fn resolve_gateway_url(explicit: Option<&str>) -> Resolved {
    resolve_gateway_url_in(explicit, &home_dir())
}

/// `resolve_gateway_url` with an explicit home (tests).
pub fn resolve_gateway_url_in(explicit: Option<&str>, home: &std::path::Path) -> Resolved {
    resolve_gateway_url_with(explicit, home, &login_store_path(), &trimmed_env)
}

/// [`resolve_gateway_url`] over an explicit home, login store and
/// environment (tests).
pub(crate) fn resolve_gateway_url_with(
    explicit: Option<&str>,
    home: &std::path::Path,
    login_store: &std::path::Path,
    env: &dyn Fn(&str) -> Option<String>,
) -> Resolved {
    let done = |value: &str, source: String, origin: UrlOrigin| Resolved {
        value: value.trim().trim_end_matches('/').to_string(),
        source,
        origin,
        warning: None,
        pointer_data_dir: None,
    };
    if let Some(e) = explicit {
        if !e.trim().trim_end_matches('/').is_empty() {
            return done(e, "flag".into(), UrlOrigin::Flag);
        }
    }
    for name in [
        "ABSTRACTCODE_GATEWAY_URL",
        "ABSTRACTFLOW_GATEWAY_URL",
        "ABSTRACTGATEWAY_URL",
    ] {
        if let Some(v) = env(name) {
            return done(&v, format!("env {name}"), UrlOrigin::Env);
        }
    }
    let store = read_json_file(&login_store.to_path_buf());
    let saved = saved_url(&store);
    if let Some(v) = saved.as_deref().filter(|v| *v != DEFAULT_GATEWAY_URL) {
        return done(
            v,
            format!("login ({})", login_store.display()),
            UrlOrigin::Login,
        );
    }
    let path = crate::gateway_pointer::pointer_path(home);
    let (pointer, data_dir) = crate::gateway_pointer::read_pointer_with_data_dir(&path);
    let warning = match pointer {
        crate::gateway_pointer::Pointer::Found { url } => {
            let mut r = done(
                &url,
                format!("gateway pointer ({})", path.display()),
                UrlOrigin::Pointer,
            );
            r.pointer_data_dir = data_dir;
            return r;
        }
        crate::gateway_pointer::Pointer::Missing => None,
        crate::gateway_pointer::Pointer::Refused { warning } => Some(warning),
    };
    let mut r = match saved {
        Some(v) => done(
            &v,
            format!("login ({})", login_store.display()),
            UrlOrigin::Login,
        ),
        None => done(DEFAULT_GATEWAY_URL, "default".into(), UrlOrigin::Default),
    };
    r.warning = warning;
    r
}

/// The saved sign-in's URL, normalised as the resolver normalises every URL
/// (trimmed, no trailing slash).
fn saved_url(store: &Option<Value>) -> Option<String> {
    store_string(store, "base_url").map(|v| v.trim_end_matches('/').to_string())
}

/// A token handed to this launch: the gateway's "Open in Terminal" launcher
/// and the installer set it for one process.
pub(crate) const HANDED_TOKEN_ENV: &str = "ABSTRACTCODE_GATEWAY_TOKEN";

/// A token variable left in the shell (the gateway's names; ambient,
/// legacy; first set wins).
const AMBIENT_TOKEN_ENV_VARS: [&str; 2] = [
    "ABSTRACTGATEWAY_AUTH_TOKEN",
    "ABSTRACTFLOW_GATEWAY_AUTH_TOKEN",
];

/// Every environment alias of `--token`, in the order `login` reads them.
const TOKEN_ENV_VARS: [&str; 3] = [
    HANDED_TOKEN_ENV,
    AMBIENT_TOKEN_ENV_VARS[0],
    AMBIENT_TOKEN_ENV_VARS[1],
];

/// Where the token in force came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenSource {
    /// `--token`.
    Flag,
    /// The token saved by `abstractcode login --token` (the store's path).
    Login(PathBuf),
    /// The session saved by `abstractcode login --account` (the store's
    /// path, and the account it signed in).
    Session { path: PathBuf, account: String },
    /// This computer's gateway: its local terminal credential (the file,
    /// and the account it acts as).
    Local { path: PathBuf, account: String },
    /// A legacy environment variable (its name).
    Env(&'static str),
    /// No token.
    None,
}

impl TokenSource {
    /// The label `doctor` prints.
    pub fn label(&self) -> String {
        match self {
            TokenSource::Flag => "flag".into(),
            TokenSource::Login(path) => format!("login ({})", path.display()),
            TokenSource::Session { path, account } => format!(
                "login ({}): signed in as {account} with a password",
                path.display()
            ),
            TokenSource::Local { path, account } => {
                format!("this computer's gateway, as {account} ({})", path.display())
            }
            TokenSource::Env(name) => format!("env {name}"),
            TokenSource::None => "none".into(),
        }
    }
}

/// The saved sign-in's credential and source, only when the URL in force is
/// the one it was saved for: a saved token or session is never sent to
/// another gateway.
///
/// - The store holds a URL: the URL in force must equal it.
/// - The store holds no URL (the installer's shape: it signs this computer's
///   gateway in and keeps following the pointer), or holds
///   `http://127.0.0.1:8080`, the old built-in default the pointer replaces
///   (see [`resolve_gateway_url`]): the URL in force must come from the
///   pointer, the default or the store, never from a flag or the
///   environment (unless it equals the stored URL).
///
/// URLs are compared as text after the resolver's own normalisation
/// (trimmed, no trailing slash) and nothing else: `http://localhost:8080`
/// and `http://127.0.0.1:8080` differ, as do two spellings of one host.
///
/// The store's `kind` says what it holds, so a token and a session are
/// never confused: absent or `"token"` = `token`; `"session"` = `session`
/// plus its `csrf`; any other kind is not read.
fn saved_credential_for(
    url: &Resolved,
    login_store: &std::path::Path,
) -> Option<(crate::gateway::Credential, TokenSource)> {
    use crate::gateway::Credential;
    let store = read_json_file(&login_store.to_path_buf());
    let found = match store_string(&store, "kind").as_deref() {
        None | Some("token") => {
            let token = store_string(&store, "token")?;
            (
                Credential::Bearer(token),
                TokenSource::Login(login_store.to_path_buf()),
            )
        }
        Some("session") => {
            let session = store_string(&store, "session")?;
            let csrf = store_string(&store, "csrf")?;
            let account = store_string(&store, "account").unwrap_or_default();
            (
                Credential::Session { session, csrf },
                TokenSource::Session {
                    path: login_store.to_path_buf(),
                    account,
                },
            )
        }
        Some(_) => return None,
    };
    let applies = match saved_url(&store) {
        Some(saved) if url.value == saved => true,
        Some(saved) if saved != DEFAULT_GATEWAY_URL => false,
        _ => matches!(
            url.origin,
            UrlOrigin::Pointer | UrlOrigin::Default | UrlOrigin::Login
        ),
    };
    applies.then_some(found)
}

/// This computer's gateway credential for `url`, or why it cannot be used.
/// Looked for only when the URL in force came from the local gateway
/// pointer: a URL from a flag, the environment or a saved sign-in is
/// another choice, and gets nothing from here.
pub fn local_credential(url: &Resolved) -> Result<crate::local_gateway::LocalCredential, String> {
    if url.origin != UrlOrigin::Pointer {
        return Err(match url.origin {
            UrlOrigin::Default => {
                "this computer's gateway was not found: there is no local gateway pointer \
                 (~/.abstractframework/gateway.json) to name it"
                    .to_string()
            }
            _ => format!(
                "the gateway's address came from {}, so this computer's gateway sign-in is not used",
                url.source
            ),
        });
    }
    let Some(dir) = url.pointer_data_dir.as_deref() else {
        return Err("the local gateway pointer names no data folder".into());
    };
    crate::local_gateway::read_credential(dir, &url.value)
}

/// Resolve the credential for `url`, the URL in force -> (credential or
/// None, where it came from).
///
/// `--token`, then `ABSTRACTCODE_GATEWAY_TOKEN` (a token handed to this
/// launch), then the saved sign-in (`abstractcode login`, a token or a
/// session) when it was saved for this URL ([`saved_credential_for`]), then
/// this computer's gateway (its local terminal credential, only for the
/// pointer's URL: [`local_credential`]), then `ABSTRACTGATEWAY_AUTH_TOKEN` /
/// `ABSTRACTFLOW_GATEWAY_AUTH_TOKEN` (a token variable left in the shell:
/// ambient, legacy), then none. A token variable left in the shell never
/// overrides a saved sign-in, and a saved sign-in never goes to another
/// gateway.
pub fn resolve_gateway_token(
    explicit: Option<&str>,
    url: &Resolved,
) -> (Option<crate::gateway::Credential>, TokenSource) {
    let (credential, source, _) = resolve_gateway_token_noted(explicit, url);
    (credential, source)
}

/// [`resolve_gateway_token`] plus, when this computer's gateway credential
/// was not used, why (`doctor` and the not-signed-in message say it). The
/// local credential is used only after the gateway proved it holds it
/// ([`crate::local_gateway::prove_holder`], one request per resolution).
pub fn resolve_gateway_token_noted(
    explicit: Option<&str>,
    url: &Resolved,
) -> (
    Option<crate::gateway::Credential>,
    TokenSource,
    Option<String>,
) {
    resolve_gateway_token_proved(
        explicit,
        url,
        &login_store_path(),
        &trimmed_env,
        &|url, local| {
            crate::local_gateway::prove_holder(&url.value, local).map_err(|e| e.to_string())
        },
    )
}

/// The proof step of the local credential: `Ok` = send the token.
pub(crate) type ProveHolder<'a> =
    &'a dyn Fn(&Resolved, &crate::local_gateway::LocalCredential) -> Result<(), String>;

/// [`resolve_gateway_token`] over an explicit login store and environment,
/// with the proof step accepted (tests of the order and the file checks).
#[cfg(test)]
pub(crate) fn resolve_gateway_token_from(
    explicit: Option<&str>,
    url: &Resolved,
    login_store: &std::path::Path,
    env: &dyn Fn(&str) -> Option<String>,
) -> (Option<crate::gateway::Credential>, TokenSource) {
    let (credential, source, _) =
        resolve_gateway_token_proved(explicit, url, login_store, env, &|_, _| Ok(()));
    (credential, source)
}

/// The resolution itself, with the proof step given.
pub(crate) fn resolve_gateway_token_proved(
    explicit: Option<&str>,
    url: &Resolved,
    login_store: &std::path::Path,
    env: &dyn Fn(&str) -> Option<String>,
    prove: ProveHolder,
) -> (
    Option<crate::gateway::Credential>,
    TokenSource,
    Option<String>,
) {
    use crate::gateway::Credential;
    if let Some(t) = explicit.map(str::trim).filter(|t| !t.is_empty()) {
        return (
            Some(Credential::Bearer(t.to_string())),
            TokenSource::Flag,
            None,
        );
    }
    if let Some(v) = env(HANDED_TOKEN_ENV) {
        return (
            Some(Credential::Bearer(v)),
            TokenSource::Env(HANDED_TOKEN_ENV),
            None,
        );
    }
    if let Some((credential, source)) = saved_credential_for(url, login_store) {
        return (Some(credential), source, None);
    }
    let note = match local_credential(url) {
        Ok(local) => {
            let epoch = crate::gateway::current_connection_epoch();
            match prove(url, &local) {
                Ok(()) => {
                    let source = TokenSource::Local {
                        path: local.path.clone(),
                        account: local.user_id.clone(),
                    };
                    // Sent only through its gate: proven now, it proves again
                    // after any lost connection (`gateway::LocalGate`).
                    let gate = crate::gateway::LocalGate::proven_at(&url.value, local, epoch);
                    return (
                        Some(Credential::Local(std::sync::Arc::new(gate))),
                        source,
                        None,
                    );
                }
                Err(why) => why,
            }
        }
        Err(why) => why,
    };
    for name in AMBIENT_TOKEN_ENV_VARS {
        if let Some(v) = env(name) {
            return (
                Some(Credential::Bearer(v)),
                TokenSource::Env(name),
                Some(note),
            );
        }
    }
    (None, TokenSource::None, Some(note))
}

/// The token `abstractcode login --token` verifies against `url` and saves
/// -> (token or None, where it came from): the flag, then the environment
/// (all three variables), then the saved TOKEN (verified again) when it was
/// saved for this URL, then none. `login` WRITES the saved sign-in, so a
/// token it is handed replaces it: the installer hands the admin token
/// through `ABSTRACTCODE_GATEWAY_TOKEN` and must be able to replace a stale
/// one. The saved token is never verified against, nor saved under, another
/// gateway's URL; this computer's gateway credential is never saved.
pub fn resolve_login_token(
    explicit: Option<&str>,
    url: &Resolved,
) -> (Option<String>, TokenSource) {
    resolve_login_token_from(explicit, url, &login_store_path(), &trimmed_env)
}

/// [`resolve_login_token`] over an explicit login store and environment
/// (tests).
pub(crate) fn resolve_login_token_from(
    explicit: Option<&str>,
    url: &Resolved,
    login_store: &std::path::Path,
    env: &dyn Fn(&str) -> Option<String>,
) -> (Option<String>, TokenSource) {
    if let Some(t) = explicit.map(str::trim).filter(|t| !t.is_empty()) {
        return (Some(t.to_string()), TokenSource::Flag);
    }
    for name in TOKEN_ENV_VARS {
        if let Some(v) = env(name) {
            return (Some(v), TokenSource::Env(name));
        }
    }
    match saved_credential_for(url, login_store) {
        Some((crate::gateway::Credential::Bearer(t), source)) => (Some(t), source),
        _ => (None, TokenSource::None),
    }
}

/// The saved sign-in that applies to `url` (a token or a session), for
/// `login` (a bare `login` checks a saved session again) and `logout`.
pub fn saved_sign_in(url: &Resolved) -> Option<(crate::gateway::Credential, TokenSource)> {
    saved_credential_for(url, &login_store_path())
}

/// The saved session, wherever it is for, with the address it was saved
/// for: the stored URL, else (none stored) this computer's gateway as the
/// URL resolution finds it without a flag or the environment (the pointer,
/// else the default). `logout` ends a session THERE, whatever URL is given.
pub fn saved_session_and_its_gateway() -> Option<(crate::gateway::Credential, String, String)> {
    saved_session_and_its_gateway_in(&home_dir(), &login_store_path())
}

pub(crate) fn saved_session_and_its_gateway_in(
    home: &std::path::Path,
    login_store: &std::path::Path,
) -> Option<(crate::gateway::Credential, String, String)> {
    let store = read_json_file(&login_store.to_path_buf());
    if store_string(&store, "kind").as_deref() != Some("session") {
        return None;
    }
    let session = store_string(&store, "session")?;
    let csrf = store_string(&store, "csrf")?;
    let account = store_string(&store, "account").unwrap_or_default();
    let at = resolve_gateway_url_with(None, home, login_store, &|_| None).value;
    Some((
        crate::gateway::Credential::Session { session, csrf },
        account,
        at,
    ))
}

pub fn resolve_connection(url_flag: Option<&str>, token_flag: Option<&str>) -> Connection {
    let url = resolve_gateway_url(url_flag);
    let (credential, token_source, local_note) = resolve_gateway_token_noted(token_flag, &url);
    Connection {
        url_to_save: url.url_to_save().map(str::to_string),
        base_url: url.value,
        credential,
        token_source,
        local_note,
        warning: url.warning,
    }
}

/// Persist a verified login to the shared store (0600: the token is a
/// credential at rest). `base_url` is `None` when the user gave no URL
/// ([`Resolved::url_to_save`]): the store then keeps no URL and the client
/// keeps following the gateway pointer.
pub fn write_login(base_url: Option<&str>, token: Option<&str>) -> std::io::Result<PathBuf> {
    let path = login_store_path();
    write_login_to(&path, base_url, token)?;
    Ok(path)
}

/// [`write_login`] at an explicit path (tests). A token is saved with
/// `"kind": "token"`; no token (a gateway that asked for none, or a
/// sign-out) saves no kind and no credential.
pub(crate) fn write_login_to(
    path: &std::path::Path,
    base_url: Option<&str>,
    token: Option<&str>,
) -> std::io::Result<()> {
    let token = token.map(|t| t.trim()).filter(|t| !t.is_empty());
    let mut payload = json!({
        "token": token,
        "verified_at": now_iso_utc(),
    });
    if token.is_some() {
        payload["kind"] = json!("token");
    }
    write_store(path, base_url, payload)
}

/// Persist a session from `abstractcode login --account` (0600): `"kind":
/// "session"`, the session and its CSRF token, the account, and when the
/// gateway said it ends.
pub fn write_session_login(
    base_url: Option<&str>,
    grant: &crate::gateway::SessionGrant,
) -> std::io::Result<PathBuf> {
    let path = login_store_path();
    write_session_login_to(&path, base_url, grant)?;
    Ok(path)
}

/// [`write_session_login`] at an explicit path (tests).
pub(crate) fn write_session_login_to(
    path: &std::path::Path,
    base_url: Option<&str>,
    grant: &crate::gateway::SessionGrant,
) -> std::io::Result<()> {
    let payload = json!({
        "kind": "session",
        "session": grant.session,
        "csrf": grant.csrf,
        "account": grant.user_id,
        "expires_at": grant.expires_at,
        "verified_at": now_iso_utc(),
    });
    write_store(path, base_url, payload)
}

fn write_store(
    path: &std::path::Path,
    base_url: Option<&str>,
    mut payload: Value,
) -> std::io::Result<()> {
    let path = path.to_path_buf();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Some(url) = base_url {
        payload["base_url"] = json!(url.trim().trim_end_matches('/'));
    }
    // The store holds a credential at rest: created 0600 from the start,
    // never through a symlink (`write_private_atomically`).
    let text = format!(
        "{}\n",
        serde_json::to_string_pretty(&payload).unwrap_or_default()
    );
    write_private_atomically(&path, text.as_bytes())
}

/// Create a NEW file readable by its owner only: `O_CREAT|O_EXCL` at mode
/// 0600 (on Unix; `create_new` elsewhere). Never opens an existing path, so
/// never follows a symlink planted there.
pub(crate) fn create_private_new(path: &std::path::Path) -> std::io::Result<fs::File> {
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
}

/// Replace `path` with `bytes` as a private file: a fresh 0600 temporary
/// file in the same folder ([`create_private_new`]), written and fsynced,
/// then renamed over `path`. The rename replaces whatever is at `path` — a
/// symlink included — and never writes through it; readers see the old
/// file or the new one, never a partial one.
pub(crate) fn write_private_atomically(
    path: &std::path::Path,
    bytes: &[u8],
) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let tmp = dir.join(format!(".{name}.{}.tmp", mint_session_id()));
    let result = (|| {
        let mut f = create_private_new(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

pub fn now_iso_utc() -> String {
    // Seconds-precision ISO timestamp without pulling a time crate: derive
    // the civil date from the unix epoch (proleptic Gregorian).
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = secs / 86_400;
    let (y, m, d) = civil_from_days(days as i64);
    let rem = secs % 86_400;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Howard Hinnant's `civil_from_days` (public domain algorithm).
pub(crate) fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// ---------------------------------------------------------------------------
// Preferences (theme, workflow, provider/model, session, tools, skills)
// ---------------------------------------------------------------------------

/// How many sessions keep a tool-choice slot here — newest kept. This is
/// SESSION state that belongs on the gateway (operator ruling 2026-10-10);
/// it stays here only until the gateway can hold it. This client keeps NO list of
/// sessions: which conversations exist, and which is newest, is the
/// gateway's answer alone (operator ruling 2026-10-10: "there must be zero
/// local recent list").
pub const SESSION_SLOTS_MAX: usize = 15;

/// A session's remembered tools-modal configuration (operator ask
/// 2026-07-23: "those preferences should be sticky per session"). One slot per
/// session id, recency-ordered, capped. A session with no slot inherits
/// the global baseline (the top-level `tool_*`/`disabled_tools` fields)
/// on first use and then diverges independently.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionToolPrefs {
    /// The run's exact disabled tool names (empty = untouched = the
    /// workflow's own tool set decides).
    pub disabled_tools: Vec<String>,
    /// Per-tool approval pins `(name, "auto"|"ask")`.
    pub tool_overrides: Vec<(String, String)>,
    /// The accepted approval tier for this session.
    pub accepted_tier: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prefs {
    pub theme: Option<String>,
    pub bundle_id: Option<String>,
    pub flow_id: Option<String>,
    /// `"@default"` = the user chose "Gateway default" in `/workflow` (§D):
    /// the gateway decides which workflow runs, so a change on the gateway
    /// applies to the next new turn. `bundle_id`/`flow_id` are then `None`.
    /// `None` here with no `bundle_id` either (a fresh install) also means
    /// the gateway default; the explicit sentinel records the CHOICE.
    pub workflow: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    /// Reasoning effort override (first-citizen directive). Persisted as
    /// the TRIPLE (reasoning + the provider/model it was chosen under):
    /// a saved effort applies only under its own route — on load, a
    /// provider/model mismatch DROPS the reasoning (the coupling rule:
    /// "selecting a model enables picking the effort"; a stale effort
    /// riding onto a different model is the fabricated-selection class).
    pub reasoning: Option<String>,
    pub speculation: Option<Value>,
    pub reasoning_provider: Option<String>,
    pub reasoning_model: Option<String>,
    pub workspace_mode: Option<String>,
    /// Extra allowlisted root directories sent as
    /// `workspace_allowed_paths` with every run (used by the gateway in
    /// `workspace_or_allowed` mode; server policy may clamp them).
    pub workspace_allowed: Vec<String>,
    /// `send_local_workspace`: `auto` (default; this folder is sent only
    /// when the gateway is on this machine), `always` (a gateway that sees
    /// the same path, e.g. a shared mount), `never`. Stored as the word;
    /// `/workspace send` edits it.
    pub send_local_workspace: String,
    /// "Stream replies" (`/stream`): `gateway_default` (the default — no
    /// `_runtime.stream` is sent), `on`, `off`. Stored as the word; an
    /// unknown word reads as the default.
    pub stream_replies: crate::streaming::StreamReplies,
    pub show_details: Option<bool>,
    /// Launch animation on/off (`--animation`). `None` = never chosen,
    /// which reads as ON — the identity plays for a new install, and one
    /// `--animation off` turns it off for good. The engine's boot gate
    /// (tty, `NO_COLOR`, `TERM=dumb`, `ABSTRACTTUI_NO_SPLASH`) still
    /// applies on top: this preference can only ever say NO harder.
    pub animation: Option<bool>,
    /// PERSISTED permissions level (`tool_approval.accepted_tier` — the
    /// at-rest key deliberately keeps the pre-consolidation spelling: it
    /// is documented hand-editable for headless, and renaming the JSON
    /// key would break existing files for zero gain). Batches whose
    /// every call classifies at-or-below it auto-approve. One of
    /// "read" | "write" | "all"; empty/unknown reads as "read" (the
    /// strictest — see `tool_policy::Tier::parse_or_default`). Survives
    /// restarts BY DESIGN: a graded posture, not a blanket (the
    /// session-scoped /auto blanket is deleted — c5028).
    pub tool_accepted_tier: String,
    /// Per-tool pins (`tool_approval.overrides`): name → "auto" | "ask".
    /// A pin beats the tier in both directions (an explicit user act).
    pub tool_overrides: Vec<(String, String)>,
    /// Gateway tools the user switched OFF (`/tools`). A disabled-list (not
    /// an enabled-list) so newly published gateway tools default to ON.
    pub disabled_tools: Vec<String>,
    /// Gateway skills attached to every run (`/skills` -> input_data.skills).
    pub skills: Vec<String>,
    /// Per-session tools-modal config, most-recently-written first
    /// (`session_tool_prefs`): the disabled set + approval pins + tier
    /// persist keyed by session id (one slot per session, newest first),
    /// so each session remembers its own tool activation independently.
    pub session_tool_prefs: Vec<(String, SessionToolPrefs)>,
    /// `/goal` cycle budget sent as `input_data.max_cycles`
    /// (`goal_max_cycles`; 0 = unset, resolved to the default 8).
    pub goal_max_cycles: u32,
    /// OPERATOR-DECLARED model context window in tokens (CTX-0). 0 =
    /// not declared. Set by `/context <tokens>` (persisted) or
    /// `--max-tokens` (session only); drives the `ctx N/M (P%)` meter
    /// and rides runs as `_limits.max_tokens`. Always source-labeled
    /// "declared" — never a client-shipped capability table (the
    /// 2026-07-17 fabricated-selection class is the hard line).
    pub context_window: u64,
    /// `/iterations` — the iteration budget REQUESTED for new runs
    /// (`_limits.max_iterations`). `0` = request nothing and take the
    /// server's own, which is this client's default posture and what every
    /// other client gets. An explicit `--max-iterations` at launch overrides
    /// it for that session without rewriting the file.
    pub max_iterations: u32,
    /// Voice preferences (`/voice`), the kit's `VoiceClientPreferences`
    /// keys (`crate::voice::VoicePrefs`): an unset key = the gateway's
    /// default route; devices are this computer's. `None` = never set.
    pub voice: Option<Value>,
    /// Local opt-in companion presentation and interaction preferences.
    pub companion: Option<Value>,
    /// Where this Prefs persists. `None` = EPHEMERAL: `save()` is a no-op.
    /// Default-constructed prefs never touch the filesystem — a test
    /// harness building a UiCtx cannot pollute the operator's real file
    /// (live incident 2026-07-21: `cargo test` overwrote the user's saved
    /// theme/model through the default path).
    pub path: Option<PathBuf>,
}

impl Prefs {
    /// The stored `send_local_workspace` preference (default: auto).
    pub fn send_local_workspace(&self) -> crate::workspace_files::SendLocalWorkspace {
        crate::workspace_files::SendLocalWorkspace::parse(&self.send_local_workspace)
            .unwrap_or_default()
    }

    /// The saved workflow preference as `(bundle, flow)`; `(None, None)` =
    /// the gateway default (the `@default` sentinel, or nothing chosen yet).
    pub fn workflow_preference(&self) -> (Option<String>, Option<String>) {
        if self.uses_gateway_default_workflow() {
            return (None, None);
        }
        (self.bundle_id.clone(), self.flow_id.clone())
    }

    /// Whether the saved choice is "the gateway default".
    pub fn uses_gateway_default_workflow(&self) -> bool {
        self.workflow.as_deref().map(str::trim) == Some(crate::discovery::GATEWAY_DEFAULT_SENTINEL)
            || self.bundle_id.is_none()
    }

    /// Record "Gateway default" as the choice (the sentinel, never the id).
    pub fn set_gateway_default_workflow(&mut self) {
        self.workflow = Some(crate::discovery::GATEWAY_DEFAULT_SENTINEL.to_string());
        self.bundle_id = None;
        self.flow_id = None;
    }

    /// Record an explicit `bundle:flow` choice.
    pub fn set_explicit_workflow(&mut self, bundle_id: &str, flow_id: &str) {
        self.workflow = None;
        self.bundle_id = Some(bundle_id.to_string());
        self.flow_id = Some(flow_id.to_string());
    }

    pub fn load() -> Prefs {
        // Read the pre-rename file when the current one does not exist yet, so
        // an install from before this client was named `abstractcode` keeps its
        // theme, model and session. `path` stays the CURRENT location, so the
        // first save migrates the file forward.
        match legacy_prefs_path() {
            Some(legacy) => {
                let mut prefs = Prefs::load_from(legacy);
                prefs.path = Some(prefs_path());
                prefs
            }
            None => Prefs::load_from(prefs_path()),
        }
    }

    pub fn load_from(path: PathBuf) -> Prefs {
        let v = read_json_file(&path).unwrap_or(Value::Null);
        let s = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
        };
        let string_list = |k: &str| -> Vec<String> {
            v.get(k)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::trim)
                        .filter(|x| !x.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        };
        // tool_approval: {accepted_tier, overrides:{name: "auto"|"ask"}}.
        // Unknown tier spellings normalize to the STRICTEST ("read") at
        // load — a typo in a hand-edited prefs.json must never widen
        // what auto-runs. Unknown override decisions are dropped.
        let approval = v.get("tool_approval");
        let tool_accepted_tier = approval
            .and_then(|a| a.get("accepted_tier"))
            .and_then(Value::as_str)
            .map(|raw| {
                crate::tool_policy::Tier::parse_or_default(raw)
                    .label()
                    .to_string()
            })
            .unwrap_or_default();
        let tool_overrides: Vec<(String, String)> = approval
            .and_then(|a| a.get("overrides"))
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .filter_map(|(name, decision)| {
                        let d = decision.as_str()?.trim().to_lowercase();
                        let name = name.trim();
                        if name.is_empty() || !matches!(d.as_str(), "auto" | "ask") {
                            return None;
                        }
                        Some((name.to_string(), d))
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Per-session tool prefs: `[{"id": sid, "disabled_tools": [...],
        // "overrides": {name: decision}, "accepted_tier": "..."}]`.
        let mut seen_tool_ids = std::collections::HashSet::new();
        let session_tool_prefs: Vec<(String, SessionToolPrefs)> = v
            .get("session_tool_prefs")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|e| {
                        let id = e.get("id")?.as_str()?.trim().to_string();
                        if id.is_empty() || !seen_tool_ids.insert(id.clone()) {
                            return None;
                        }
                        let disabled_tools: Vec<String> = e
                            .get("disabled_tools")
                            .and_then(Value::as_array)
                            .map(|xs| {
                                xs.iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_string)
                                    .collect()
                            })
                            .unwrap_or_default();
                        let tool_overrides: Vec<(String, String)> = e
                            .get("overrides")
                            .and_then(Value::as_object)
                            .map(|m| {
                                m.iter()
                                    .filter_map(|(k, val)| {
                                        Some((k.clone(), val.as_str()?.to_string()))
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        let accepted_tier = e
                            .get("accepted_tier")
                            .and_then(Value::as_str)
                            .map(|s| {
                                crate::tool_policy::Tier::parse_or_default(s)
                                    .label()
                                    .to_string()
                            })
                            .unwrap_or_default();
                        Some((
                            id,
                            SessionToolPrefs {
                                disabled_tools,
                                tool_overrides,
                                accepted_tier,
                            },
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Prefs {
            theme: s("theme"),
            bundle_id: s("bundle_id"),
            flow_id: s("flow_id"),
            workflow: s("workflow"),
            provider: s("provider"),
            model: s("model"),
            reasoning: s("reasoning"),
            speculation: v.get("speculation").and_then(crate::speculation::normalize),
            voice: v.get("voice").filter(|x| x.is_object()).cloned(),
            companion: v.get("companion").filter(|x| x.is_object()).cloned(),
            reasoning_provider: s("reasoning_provider"),
            reasoning_model: s("reasoning_model"),
            workspace_mode: s("workspace_mode"),
            workspace_allowed: string_list("workspace_allowed"),
            show_details: v.get("show_details").and_then(Value::as_bool),
            // Unknown words read as "auto" (the safe default), never as
            // "always".
            send_local_workspace: s("send_local_workspace")
                .filter(|w| crate::workspace_files::SendLocalWorkspace::parse(w).is_some())
                .unwrap_or_default(),
            stream_replies: s("stream_replies")
                .and_then(|w| crate::streaming::StreamReplies::parse(&w))
                .unwrap_or_default(),
            animation: v.get("animation").and_then(Value::as_bool),
            tool_accepted_tier,
            tool_overrides,
            disabled_tools: string_list("disabled_tools"),
            skills: string_list("skills"),
            session_tool_prefs,
            goal_max_cycles: v
                .get("goal_max_cycles")
                .and_then(Value::as_u64)
                .map(|n| n.min(u32::MAX as u64) as u32)
                .unwrap_or(0),
            // Same range rule as the declaration surfaces (`/context`,
            // `--max-tokens` → `parse_token_count`: 1..=1e12): a hand-
            // edited out-of-range value reads as UNSET, matching this
            // file's load posture (malformed fails toward defaults) —
            // it must not declare a window the command surface refuses
            // (cycle-2 review P2-G).
            context_window: v
                .get("context_window")
                .and_then(Value::as_u64)
                .filter(|n| (1..=1_000_000_000_000).contains(n))
                .unwrap_or(0),
            // Same load posture as the window above: an out-of-range or
            // hand-edited value reads as UNSET rather than declaring a
            // budget the command surface would refuse.
            max_iterations: v
                .get("max_iterations")
                .and_then(Value::as_u64)
                .filter(|n| (1..=10_000).contains(n))
                .unwrap_or(0) as u32,
            path: Some(path),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = self.path.as_ref() else {
            return Ok(()); // ephemeral prefs (tests, default-constructed)
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = json!({
            "theme": self.theme,
            "bundle_id": self.bundle_id,
            "flow_id": self.flow_id,
            "workflow": self.workflow,
            "provider": self.provider,
            "model": self.model,
            "reasoning": self.reasoning,
            "speculation": self.speculation,
            "voice": self.voice,
            "companion": self.companion,
            "reasoning_provider": self.reasoning_provider,
            "reasoning_model": self.reasoning_model,
            "workspace_mode": self.workspace_mode,
            "workspace_allowed": self.workspace_allowed,
            "show_details": self.show_details,
            "send_local_workspace": crate::workspace_files::SendLocalWorkspace::parse(
                &self.send_local_workspace
            )
            .unwrap_or_default()
            .word(),
            "stream_replies": self.stream_replies.word(),
            "animation": self.animation,
            // Always written normalized + legible: headless users edit
            // this by hand (config-first for exec runs).
            "tool_approval": {
                "accepted_tier": crate::tool_policy::Tier::parse_or_default(
                    &self.tool_accepted_tier
                )
                .label(),
                "overrides": self
                    .tool_overrides
                    .iter()
                    .map(|(name, decision)| (name.clone(), json!(decision)))
                    .collect::<serde_json::Map<String, Value>>(),
            },
            "disabled_tools": self.disabled_tools,
            "skills": self.skills,
            "session_tool_prefs": self.session_tool_prefs.iter().map(|(id, tp)| json!({
                "id": id,
                "disabled_tools": tp.disabled_tools,
                "overrides": tp
                    .tool_overrides
                    .iter()
                    .map(|(name, decision)| (name.clone(), json!(decision)))
                    .collect::<serde_json::Map<String, Value>>(),
                "accepted_tier": crate::tool_policy::Tier::parse_or_default(&tp.accepted_tier).label(),
            })).collect::<Vec<_>>(),
            "goal_max_cycles": self.goal_max_cycles,
            "context_window": self.context_window,
            "max_iterations": self.max_iterations,
        });
        let body = format!(
            "{}\n",
            serde_json::to_string_pretty(&payload).unwrap_or_default()
        );
        // Atomic replace: a direct overwrite can be torn by a crash or a
        // concurrent instance; a torn read parses as null -> all defaults ->
        // a fresh session id overwrites the operator's continuity.
        let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
        fs::write(&tmp, body)?;
        fs::rename(&tmp, path)
    }

    /// A session's remembered tools-modal config (`None` = never touched;
    /// the caller seeds from the global baseline).
    pub fn session_tool_prefs(&self, id: &str) -> Option<SessionToolPrefs> {
        self.session_tool_prefs
            .iter()
            .find(|(sid, _)| sid == id)
            .map(|(_, tp)| tp.clone())
    }

    /// Write-through slot for a session's tools-modal config (same slot
    /// discipline as queues/goals: upsert to front, cap slot count). An
    /// all-empty/default slot still persists — an explicit "all off with
    /// tier read" is a real per-session choice, distinct from "never
    /// touched" (no slot).
    pub fn set_session_tool_prefs(&mut self, id: &str, tp: &SessionToolPrefs) {
        let id = id.trim();
        if id.is_empty() {
            return;
        }
        self.session_tool_prefs.retain(|(sid, _)| sid != id);
        self.session_tool_prefs
            .insert(0, (id.to_string(), tp.clone()));
        self.session_tool_prefs.truncate(SESSION_SLOTS_MAX);
    }

    /// The `/goal` cycle budget: the persisted value, else the default 8
    /// (the plan's pref default — hand-editable as `goal_max_cycles`).
    pub fn goal_cycles(&self) -> u32 {
        if self.goal_max_cycles == 0 {
            8
        } else {
            self.goal_max_cycles
        }
    }
}

/// Parse a human token count: `262144`, `262k`/`262K`, `1m`/`1M` (and
/// `1.5m`). Returns `None` for anything else — `/context` refuses loudly
/// instead of guessing. Suffix math is decimal (k = 1 000) because that
/// is how model windows are spoken ("128k", "262k" = 262 144 is the
/// binary spelling the OPERATOR types digits for if they mean it).
pub fn parse_token_count(raw: &str) -> Option<u64> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    let (num, mult) = match t.chars().last() {
        Some('k') | Some('K') => (&t[..t.len() - 1], 1_000f64),
        Some('m') | Some('M') => (&t[..t.len() - 1], 1_000_000f64),
        _ => (t, 1f64),
    };
    let n: f64 = num.trim().replace('_', "").parse().ok()?;
    if !n.is_finite() || n <= 0.0 {
        return None;
    }
    let v = (n * mult).round();
    if !(1.0..=1e12).contains(&v) {
        return None;
    }
    Some(v as u64)
}

/// Reasoning effort ladder accepted on the wire (contract v1, plan v13):
/// `none|minimal|low|medium|high|xhigh` + the passthroughs `auto`/`on`.
/// Parse-time validation refuses anything else loudly — an unknown value
/// must die at the flag, never ride to a provider ValueError mid-run.
pub const REASONING_LEVELS: &[&str] = &[
    "none", "minimal", "low", "medium", "high", "xhigh", "auto", "on",
];

pub fn valid_reasoning_level(v: &str) -> bool {
    REASONING_LEVELS.contains(&v.trim().to_ascii_lowercase().as_str())
}

/// The pair-coupled reasoning load: a persisted effort applies ONLY under
/// the provider/model it was saved with (coupling rule — a model change
/// resets the override). Returns "" when absent or mismatched.
pub fn coupled_reasoning(prefs: &Prefs, provider: &str, model: &str) -> String {
    let r = prefs.reasoning.clone().unwrap_or_default();
    if r.trim().is_empty() {
        return String::new();
    }
    let rp = prefs.reasoning_provider.clone().unwrap_or_default();
    let rm = prefs.reasoning_model.clone().unwrap_or_default();
    if rp == provider && rm == model {
        r.trim().to_ascii_lowercase()
    } else {
        String::new()
    }
}

/// Mint a session id: `acode-<12 hex>` hashed from time + pid + ASLR noise
/// (uniqueness, not cryptographic randomness — session ids are not secrets).
pub fn mint_session_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    let addr = {
        let x = 0u8;
        std::ptr::addr_of!(x) as usize as u128
    };
    let mut h: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for byte in nanos
        .to_le_bytes()
        .iter()
        .chain(pid.to_le_bytes().iter())
        .chain(addr.to_le_bytes().iter())
    {
        h ^= *byte as u128;
        h = h.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
    }
    format!("acode-{:012x}", (h >> 32) as u64 & 0xffff_ffff_ffff)
}

#[cfg(test)]
mod tests {
    /// The login store holds a bearer token: it is created 0600 from the
    /// start (never written under the umask and chmodded after), and a
    /// symlink at its path is replaced, never followed — a planted link
    /// must not redirect the token into another file.
    #[cfg(unix)]
    #[test]
    fn the_login_store_is_private_from_creation_and_never_follows_a_symlink() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("acode-login-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let store = dir.join("gateway.json");

        // A symlink at the target, pointing at a file someone else reads.
        let elsewhere = dir.join("elsewhere.txt");
        fs::write(&elsewhere, "untouched\n").unwrap();
        fs::set_permissions(&elsewhere, fs::Permissions::from_mode(0o644)).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &store).unwrap();
        write_login_to(&store, None, Some("agw_secret")).unwrap();
        assert_eq!(
            fs::read_to_string(&elsewhere).unwrap(),
            "untouched\n",
            "the link was followed"
        );
        assert_eq!(
            fs::metadata(&elsewhere).unwrap().permissions().mode() & 0o777,
            0o644,
            "the link target's mode was changed"
        );
        let meta = fs::symlink_metadata(&store).unwrap();
        assert!(
            meta.file_type().is_file(),
            "the store is a regular file, not the link"
        );
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        assert!(fs::read_to_string(&store).unwrap().contains("agw_secret"));

        // Rewriting keeps it private and leaves no temporary file behind.
        write_login_to(&store, Some("http://127.0.0.1:8080"), Some("agw_other")).unwrap();
        assert_eq!(
            fs::metadata(&store).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let names: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(sorted, vec!["elsewhere.txt", "gateway.json"], "{names:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// Created private: the file never exists with the umask's mode. The
    /// helper that creates it is observed directly (a chmod-after writer
    /// has a window where another user can open it).
    #[cfg(unix)]
    #[test]
    fn the_private_file_is_created_0600_before_any_byte_is_written() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("acode-private-create-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.json");
        let f = create_private_new(&p).unwrap();
        assert_eq!(f.metadata().unwrap().len(), 0);
        assert_eq!(
            fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(
            create_private_new(&p).is_err(),
            "O_EXCL: an existing path is refused"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    use super::*;

    #[test]
    fn reasoning_ladder_and_pair_coupled_load() {
        // Contract v1 ladder + passthroughs; junk refused.
        for v in [
            "none", "minimal", "low", "medium", "high", "xhigh", "auto", "on", " High ",
        ] {
            assert!(valid_reasoning_level(v), "{v:?} is legal");
        }
        assert!(!valid_reasoning_level("turbo"));
        assert!(!valid_reasoning_level(""));
        // Pair coupling: the persisted effort applies ONLY under the
        // route it was saved with (a route change resets it).
        let p = Prefs {
            reasoning: Some("high".into()),
            reasoning_provider: Some("lmstudio".into()),
            reasoning_model: Some("qwen3-4b".into()),
            ..Default::default()
        };
        assert_eq!(coupled_reasoning(&p, "lmstudio", "qwen3-4b"), "high");
        assert_eq!(coupled_reasoning(&p, "lmstudio", "other-model"), "");
        assert_eq!(coupled_reasoning(&p, "ollama", "qwen3-4b"), "");
        assert_eq!(coupled_reasoning(&Prefs::default(), "a", "b"), "");
    }

    #[test]
    fn stream_replies_defaults_to_the_gateway_and_reads_junk_as_default() {
        use crate::streaming::StreamReplies;
        let dir = std::env::temp_dir().join(format!("acode-prefs-stream-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("prefs.json");
        for (raw, want) in [
            ("{}", StreamReplies::GatewayDefault),
            (r#"{"stream_replies": "on"}"#, StreamReplies::On),
            (r#"{"stream_replies": "off"}"#, StreamReplies::Off),
            (
                r#"{"stream_replies": "gateway_default"}"#,
                StreamReplies::GatewayDefault,
            ),
            (
                r#"{"stream_replies": "sometimes"}"#,
                StreamReplies::GatewayDefault,
            ),
            (r#"{"stream_replies": true}"#, StreamReplies::GatewayDefault),
        ] {
            fs::write(&path, raw).expect("write");
            assert_eq!(Prefs::load_from(path.clone()).stream_replies, want, "{raw}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_ids_are_unique_enough() {
        let a = mint_session_id();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let b = mint_session_id();
        assert_ne!(a, b);
        assert!(a.starts_with("acode-"));
        assert_eq!(a.len(), "acode-".len() + 12);
    }

    #[test]
    fn iso_timestamp_shape() {
        let ts = now_iso_utc();
        assert_eq!(ts.len(), 20);
        assert!(ts.ends_with('Z'));
        assert_eq!(&ts[4..5], "-");
    }

    #[test]
    fn civil_from_days_epoch() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
    }

    #[test]
    fn default_prefs_are_ephemeral_and_never_touch_disk() {
        // REGRESSION (live incident 2026-07-21): the headless test harness
        // built UiCtx with Prefs::default(); save() wrote to the OPERATOR'S
        // real prefs file, overwriting their theme + model with fixture
        // values ("qwen-a"). Default prefs must be path-less no-ops.
        let p = Prefs {
            model: Some("qwen-a".into()),
            ..Prefs::default()
        };
        assert!(p.path.is_none());
        p.save().expect("ephemeral save is an Ok no-op");
    }

    #[test]
    fn prefs_round_trip_with_capability_fields() {
        let dir = std::env::temp_dir().join(format!("acode-prefs-test-{}", std::process::id()));
        let path = dir.join("prefs.json");
        let mut p = Prefs {
            theme: Some("nord".into()),
            disabled_tools: vec!["fetch_url".into()],
            skills: vec!["coredoc".into()],
            path: Some(path.clone()),
            ..Prefs::default()
        };
        // Per-session tool prefs (operator ask): each session's slot
        // round-trips independently.
        p.set_session_tool_prefs(
            "acode-aaa",
            &SessionToolPrefs {
                disabled_tools: vec!["camera_open".into(), "camera_close".into()],
                tool_overrides: vec![("write_file".into(), "ask".into())],
                accepted_tier: "write".into(),
            },
        );
        p.set_session_tool_prefs(
            "acode-bbb",
            &SessionToolPrefs {
                disabled_tools: vec![],
                tool_overrides: vec![],
                accepted_tier: "read".into(),
            },
        );
        p.save().expect("save to temp");
        let loaded = Prefs::load_from(path);
        assert_eq!(loaded.theme.as_deref(), Some("nord"));
        // Each session's tool slot survives independently.
        let aaa = loaded
            .session_tool_prefs("acode-aaa")
            .expect("aaa slot round-trips");
        assert_eq!(
            aaa.disabled_tools,
            vec!["camera_open".to_string(), "camera_close".to_string()]
        );
        assert_eq!(
            aaa.tool_overrides,
            vec![("write_file".to_string(), "ask".to_string())]
        );
        assert_eq!(aaa.accepted_tier, "write");
        let bbb = loaded
            .session_tool_prefs("acode-bbb")
            .expect("bbb slot round-trips (empty disabled is a real choice)");
        assert!(bbb.disabled_tools.is_empty());
        assert_eq!(bbb.accepted_tier, "read");
        assert!(
            loaded.session_tool_prefs("acode-never").is_none(),
            "an untouched session has no slot"
        );
        assert_eq!(loaded.disabled_tools, vec!["fetch_url".to_string()]);
        assert_eq!(loaded.skills, vec!["coredoc".to_string()]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn tool_approval_and_workspace_allowed_round_trip() {
        let dir = std::env::temp_dir().join(format!("acode-prefs-tier-{}", std::process::id()));
        let path = dir.join("prefs.json");
        let p = Prefs {
            tool_accepted_tier: "write".into(),
            tool_overrides: vec![
                ("fetch_url".into(), "auto".into()),
                ("read_file".into(), "ask".into()),
            ],
            workspace_allowed: vec!["/srv/data".into(), "/opt/shared".into()],
            path: Some(path.clone()),
            ..Prefs::default()
        };
        p.save().expect("save");
        let loaded = Prefs::load_from(path.clone());
        assert_eq!(loaded.tool_accepted_tier, "write");
        assert!(loaded
            .tool_overrides
            .contains(&("fetch_url".to_string(), "auto".to_string())));
        assert!(loaded
            .tool_overrides
            .contains(&("read_file".to_string(), "ask".to_string())));
        assert_eq!(
            loaded.workspace_allowed,
            vec!["/srv/data".to_string(), "/opt/shared".to_string()]
        );

        // A hand-edited unknown tier + junk overrides normalize at load:
        // tier falls to the STRICTEST ("read"), junk decisions drop.
        fs::write(
            &path,
            r#"{"tool_approval": {"accepted_tier": "yolo",
                 "overrides": {"write_file": "always", "edit_file": "ask", "": "auto"}}}"#,
        )
        .expect("write raw");
        let loaded = Prefs::load_from(path);
        assert_eq!(loaded.tool_accepted_tier, "read");
        assert_eq!(
            loaded.tool_overrides,
            vec![("edit_file".to_string(), "ask".to_string())]
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn prefs_round_trip_with_every_field_populated() {
        // Cycle-3 audit (item 4): six agents grew this schema across two
        // cycles — ONE test now loads every field at once and proves the
        // full save→load round trip. A new pref field must extend this.
        let dir = std::env::temp_dir().join(format!("acode-prefs-full-{}", std::process::id()));
        let path = dir.join("prefs.json");
        let p = Prefs {
            theme: Some("nord".into()),
            bundle_id: Some("basic-agent".into()),
            flow_id: Some("81795ea9".into()),
            workflow: None,
            provider: Some("lmstudio".into()),
            model: Some("qwen3-4b".into()),
            reasoning: Some("high".into()),
            speculation: Some(json!(false)),
            voice: Some(json!({"stt_language": "fr", "read_aloud": true, "reply_volume": 0.6})),
            companion: Some(json!({"enabled":true,"style":"hover","advice":false})),
            reasoning_provider: Some("lmstudio".into()),
            reasoning_model: Some("qwen3-4b".into()),
            workspace_mode: Some("workspace_or_allowed".into()),
            workspace_allowed: vec!["/srv/data".into(), "/opt/shared".into()],
            show_details: Some(false),
            send_local_workspace: "always".into(),
            stream_replies: crate::streaming::StreamReplies::Off,
            animation: Some(false),
            tool_accepted_tier: "write".into(),
            tool_overrides: vec![("fetch_url".into(), "auto".into())],
            disabled_tools: vec!["fetch_url".into()],
            skills: vec!["coredoc".into()],
            session_tool_prefs: Vec::new(),
            goal_max_cycles: 12,
            context_window: 262_144,
            max_iterations: 60,
            path: Some(path.clone()),
        };
        p.save().expect("save");

        // Human-readable at rest: pretty-printed JSON, the documented
        // hand-editable surfaces present under their documented names.
        let raw = fs::read_to_string(&path).expect("read raw");
        assert!(raw.contains("\n  \"tool_approval\""), "pretty + named keys");
        for key in [
            "\"theme\"",
            "\"bundle_id\"",
            "\"flow_id\"",
            "\"provider\"",
            "\"model\"",
            "\"workspace_mode\"",
            "\"workspace_allowed\"",
            "\"show_details\"",
            "\"send_local_workspace\"",
            "\"stream_replies\"",
            "\"animation\"",
            "\"accepted_tier\"",
            "\"overrides\"",
            "\"disabled_tools\"",
            "\"skills\"",
            "\"goal_max_cycles\"",
            "\"context_window\"",
        ] {
            assert!(raw.contains(key), "{key} at rest:\n{raw}");
        }

        let l = Prefs::load_from(path);
        assert_eq!(l.companion, p.companion);
        assert_eq!(l.theme.as_deref(), Some("nord"));
        assert_eq!(l.bundle_id.as_deref(), Some("basic-agent"));
        assert_eq!(l.flow_id.as_deref(), Some("81795ea9"));
        assert_eq!(l.provider.as_deref(), Some("lmstudio"));
        assert_eq!(l.model.as_deref(), Some("qwen3-4b"));
        assert_eq!(l.workspace_mode.as_deref(), Some("workspace_or_allowed"));
        assert_eq!(
            l.animation,
            Some(false),
            "the launch-animation pref survives"
        );
        assert_eq!(
            l.workspace_allowed,
            vec!["/srv/data".to_string(), "/opt/shared".to_string()]
        );
        assert_eq!(l.show_details, Some(false));
        assert_eq!(l.send_local_workspace, "always");
        assert_eq!(l.stream_replies, crate::streaming::StreamReplies::Off);
        assert!(raw.contains("\"stream_replies\": \"off\""), "{raw}");
        assert_eq!(l.tool_accepted_tier, "write");
        assert_eq!(
            l.tool_overrides,
            vec![("fetch_url".to_string(), "auto".to_string())]
        );
        assert_eq!(l.disabled_tools, vec!["fetch_url".to_string()]);
        assert_eq!(l.skills, vec!["coredoc".to_string()]);
        assert_eq!(l.goal_max_cycles, 12);
        assert_eq!(l.context_window, 262_144);
        assert_eq!(l.max_iterations, 60);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn prefs_load_tolerates_missing_and_malformed_fields() {
        // Cycle-3 audit (item 4): every field wrong-TYPED at once must
        // fail toward defaults — never a panic, never a widened posture.
        let dir = std::env::temp_dir().join(format!("acode-prefs-bad-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join("prefs.json");
        fs::write(
            &path,
            r#"{
                "theme": 7,
                "bundle_id": null,
                "provider": ["not", "a", "string"],
                "workspace_mode": {},
                "workspace_allowed": "not-a-list",
                "show_details": "yes",
                "tool_approval": "not-an-object",
                "disabled_tools": [1, 2, {"x": 3}],
                "skills": 42,
                "recent_sessions": {"not": "a list"},
                "session_queues": [{"id": "a"}, {"id": "b", "prompts": "not-a-list"},
                                    {"id": "c", "prompts": ["kept"]}],
                "session_goals": [{"id": "a", "text": 9}, {"text": "no id"},
                                   {"id": "g", "text": "kept goal", "run_id": 4}],
                "goal_max_cycles": "eight",
                "context_window": "lots"
            }"#,
        )
        .expect("write junk");
        let l = Prefs::load_from(path.clone());
        assert_eq!(l.theme, None);
        assert_eq!(l.bundle_id, None);
        assert_eq!(l.provider, None);
        assert_eq!(l.workspace_mode, None);
        assert!(l.workspace_allowed.is_empty());
        assert_eq!(l.show_details, None);
        assert_eq!(
            l.tool_accepted_tier, "",
            "unset tier stays the strictest-reading default"
        );
        assert!(l.tool_overrides.is_empty());
        assert!(l.disabled_tools.is_empty());
        assert!(l.skills.is_empty());
        assert_eq!(l.goal_max_cycles, 0);
        assert_eq!(l.goal_cycles(), 8, "unset budget resolves to the default");
        assert_eq!(l.context_window, 0, "wrong-typed window reads as unset");

        // Out-of-range declarations read as unset too (P2-G): the load
        // must honor the same 1..=1e12 range the declaration surfaces
        // (`/context`, `--max-tokens`) enforce — a hand-edited 1e18
        // otherwise rendered "ctx —/1000000000000.0M tk" in the footer.
        fs::write(
            &path,
            r#"{"context_window": 1000000000000000000, "theme": "nord"}"#,
        )
        .expect("write out-of-range");
        let l = Prefs::load_from(path.clone());
        assert_eq!(l.context_window, 0, "out-of-range window reads as unset");
        assert_eq!(l.theme.as_deref(), Some("nord"), "siblings unaffected");
        fs::write(&path, r#"{"context_window": 262144}"#).expect("write in-range");
        assert_eq!(Prefs::load_from(path.clone()).context_window, 262_144);

        // Non-object roots (a hand-edit gone wrong) read as all-defaults.
        for junk in ["[1,2,3]", "\"just a string\"", "not json at all", ""] {
            fs::write(&path, junk).expect("write junk root");
            let l = Prefs::load_from(path.clone());
            assert_eq!(l.theme, None, "junk root {junk:?} reads as defaults");
            assert!(l.session_tool_prefs.is_empty());
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn token_count_parsing() {
        assert_eq!(parse_token_count("262144"), Some(262_144));
        assert_eq!(parse_token_count("262k"), Some(262_000));
        assert_eq!(parse_token_count("128K"), Some(128_000));
        assert_eq!(parse_token_count("1m"), Some(1_000_000));
        assert_eq!(parse_token_count("1.5M"), Some(1_500_000));
        assert_eq!(parse_token_count(" 32_768 "), Some(32_768));
        for bad in ["", "abc", "-5", "0", "12kb", "1e99m", "nan"] {
            assert_eq!(parse_token_count(bad), None, "{bad:?} must refuse");
        }
    }

    /// This client keeps NO session list and no "last session": which
    /// conversations exist is the gateway's answer alone (operator ruling
    /// 2026-10-10). A prefs file written by an older build carries both;
    /// the next save drops them.
    #[test]
    fn no_session_list_is_kept_at_rest() {
        let dir = std::env::temp_dir().join(format!("acode-prefs-nolist-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("prefs.json");
        fs::write(
            &path,
            r#"{"theme":"nord","session_id":"acode-old","recent_sessions":[{"id":"acode-old","label":"x","last_used":"2026-10-10T10:00:00Z"}],"session_queues":[{"id":"acode-old","prompts":["queued"]}],"session_goals":[{"id":"acode-old","text":"ship it","run_id":"run-9"}]}"#,
        )
        .unwrap();
        let l = Prefs::load_from(path.clone());
        assert_eq!(l.theme.as_deref(), Some("nord"), "the rest still loads");
        l.save().expect("save");
        let raw = fs::read_to_string(&path).unwrap();
        assert!(
            !raw.contains("recent_sessions")
                && !raw.contains("\"session_id\"")
                && !raw.contains("session_queues")
                && !raw.contains("session_goals"),
            "no session list, no last session, no queued prompts, no goal at rest:\n{raw}"
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn goal_cycle_budget_round_trips() {
        let dir = std::env::temp_dir().join(format!("acode-prefs-goal-{}", std::process::id()));
        let path = dir.join("prefs.json");
        let p = Prefs {
            goal_max_cycles: 12,
            path: Some(path.clone()),
            ..Prefs::default()
        };
        p.save().expect("save");
        let loaded = Prefs::load_from(path);
        assert_eq!(loaded.goal_max_cycles, 12);
        assert_eq!(loaded.goal_cycles(), 12);
        assert_eq!(
            Prefs::default().goal_cycles(),
            8,
            "unset budget resolves to the plan default"
        );
        let _ = fs::remove_dir_all(dir);
    }

    /// §D: "Gateway default" persists as the `@default` SENTINEL (never the
    /// id it currently resolves to), a fresh file means the gateway default,
    /// and an explicit pick clears the sentinel.
    #[test]
    fn workflow_choice_persists_the_gateway_default_sentinel() {
        let dir = std::env::temp_dir().join(format!("acode-prefs-wf-{}", std::process::id()));
        let path = dir.join("prefs.json");
        let fresh = Prefs::load_from(path.clone());
        assert!(fresh.uses_gateway_default_workflow());
        assert_eq!(fresh.workflow_preference(), (None, None));

        let mut p = Prefs {
            path: Some(path.clone()),
            ..Prefs::default()
        };
        p.set_explicit_workflow("coding-agent", "coder");
        p.save().expect("save");
        let l = Prefs::load_from(path.clone());
        assert!(!l.uses_gateway_default_workflow());
        assert_eq!(
            l.workflow_preference(),
            (Some("coding-agent".into()), Some("coder".into()))
        );

        p.set_gateway_default_workflow();
        p.save().expect("save");
        let raw = fs::read_to_string(&path).expect("raw");
        assert!(raw.contains("\"workflow\": \"@default\""), "{raw}");
        let l = Prefs::load_from(path.clone());
        assert!(l.uses_gateway_default_workflow());
        assert_eq!(l.workflow_preference(), (None, None));

        // A hand-edit that leaves a stale bundle beside the sentinel: the
        // sentinel wins (it is the recorded choice).
        let mut both = l.clone();
        both.bundle_id = Some("basic-agent".into());
        assert_eq!(both.workflow_preference(), (None, None));
        let _ = fs::remove_dir_all(dir);
    }

    /// A scratch HOME (`<tmp>/acode-token-order-<pid>-<tag>`) whose login
    /// store holds `saved` = (base_url, token) when given. Returns the store.
    fn scratch_store(tag: &str, saved: Option<(Option<&str>, &str)>) -> PathBuf {
        let home =
            std::env::temp_dir().join(format!("acode-token-order-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let store = home.join(".abstractcode").join("gateway.json");
        if let Some((url, token)) = saved {
            write_login_to(&store, url, Some(token)).unwrap();
        }
        store
    }

    fn scratch_home(store: &std::path::Path) -> PathBuf {
        store.parent().unwrap().parent().unwrap().to_path_buf()
    }

    /// The environment of a test: only `vars` are set.
    fn env_of(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let vars: Vec<(String, String)> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name: &str| vars.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
    }

    /// The URL and the token, resolved as a launch resolves them, over a
    /// scratch home and an injected environment.
    fn launch_resolve(
        url_flag: Option<&str>,
        token_flag: Option<&str>,
        store: &std::path::Path,
        env: &dyn Fn(&str) -> Option<String>,
    ) -> (Resolved, Option<String>, TokenSource) {
        let url = resolve_gateway_url_with(url_flag, &scratch_home(store), store, env);
        let (token, source) = bearer(resolve_gateway_token_from(token_flag, &url, store, env));
        (url, token, source)
    }

    /// A resolution with its Bearer token as text (a session reads as
    /// "session:<value>", so a test can never mistake one for a token).
    fn bearer(
        r: (Option<crate::gateway::Credential>, TokenSource),
    ) -> (Option<String>, TokenSource) {
        let text = r.0.map(|c| match c {
            crate::gateway::Credential::Bearer(t) => t,
            crate::gateway::Credential::Session { session, .. } => format!("session:{session}"),
            crate::gateway::Credential::Local(gate) => gate.token().to_string(),
        });
        (text, r.1)
    }

    /// A URL as the resolver would hand it over (no file needed).
    fn resolved(value: &str, origin: UrlOrigin) -> Resolved {
        Resolved {
            value: value.into(),
            source: "test".into(),
            origin,
            warning: None,
            pointer_data_dir: None,
        }
    }

    #[test]
    fn the_token_flag_wins_over_the_saved_sign_in_and_the_environment() {
        let store = scratch_store("flag", Some((None, "agw_saved")));
        let env = env_of(&[
            ("ABSTRACTCODE_GATEWAY_TOKEN", "agtui_handed"),
            ("ABSTRACTGATEWAY_AUTH_TOKEN", "agw_env"),
        ]);
        let (_, token, source) = launch_resolve(None, Some(" agw_flag "), &store, &env);
        assert_eq!(
            (token, source),
            (Some("agw_flag".into()), TokenSource::Flag)
        );
        let _ = fs::remove_dir_all(scratch_home(&store));
    }

    /// The operator's stale `ABSTRACTGATEWAY_AUTH_TOKEN` export overrode a
    /// valid saved sign-in (HTTP 401 at launch): the saved sign-in now wins
    /// over each of the two gateway-named variables left in the shell.
    #[test]
    fn the_saved_sign_in_wins_over_each_token_variable_left_in_the_shell() {
        let store = scratch_store("saved", Some((None, "agw_saved")));
        for name in AMBIENT_TOKEN_ENV_VARS {
            let env = env_of(&[(name, "agw_stale")]);
            let (url, token, source) = launch_resolve(None, None, &store, &env);
            assert_eq!(url.origin, UrlOrigin::Default, "{name}");
            assert_eq!(
                (token, source),
                (Some("agw_saved".into()), TokenSource::Login(store.clone())),
                "{name}"
            );
        }
        let _ = fs::remove_dir_all(scratch_home(&store));
    }

    /// "Open in Terminal" with a stale saved sign-in: the gateway's launcher
    /// hands this launch its token in `ABSTRACTCODE_GATEWAY_TOKEN` (and its
    /// URL in `ABSTRACTCODE_GATEWAY_URL`), which win over the saved sign-in
    /// and over a variable left in the shell, whatever the URL.
    #[test]
    fn open_in_terminal_with_a_stale_saved_sign_in_uses_the_handed_token() {
        let store = scratch_store("handed", Some((None, "agw_stale_saved")));
        let env = env_of(&[
            ("ABSTRACTCODE_GATEWAY_TOKEN", "agtui_handed"),
            ("ABSTRACTCODE_GATEWAY_URL", "http://127.0.0.1:8081"),
            ("ABSTRACTGATEWAY_AUTH_TOKEN", "agw_shell"),
        ]);
        let (url, token, source) = launch_resolve(None, None, &store, &env);
        assert_eq!(url.origin, UrlOrigin::Env);
        assert_eq!(
            (token, source),
            (
                Some("agtui_handed".into()),
                TokenSource::Env("ABSTRACTCODE_GATEWAY_TOKEN")
            )
        );
        for u in [
            resolved("http://gw.example:9000", UrlOrigin::Flag),
            resolved("http://127.0.0.1:8080", UrlOrigin::Default),
        ] {
            let env = env_of(&[("ABSTRACTCODE_GATEWAY_TOKEN", "agtui_handed")]);
            assert_eq!(
                bearer(resolve_gateway_token_from(None, &u, &store, &env))
                    .0
                    .as_deref(),
                Some("agtui_handed"),
                "{}",
                u.value
            );
        }
        let _ = fs::remove_dir_all(scratch_home(&store));
    }

    /// Review F1: the saved sign-in (token only, the installer's shape) is
    /// for this computer's gateway. A URL from the environment is another
    /// gateway: the saved token is not sent there, the shell's token is.
    #[test]
    fn a_saved_token_never_goes_to_a_url_from_the_environment() {
        let store = scratch_store("env-url", Some((None, "agw_saved_a")));
        let env = env_of(&[
            ("ABSTRACTGATEWAY_URL", "http://gw-b.example:9000"),
            ("ABSTRACTGATEWAY_AUTH_TOKEN", "agw_b"),
        ]);
        let (url, token, source) = launch_resolve(None, None, &store, &env);
        assert_eq!(url.value, "http://gw-b.example:9000");
        assert_eq!(
            (token, source),
            (
                Some("agw_b".into()),
                TokenSource::Env("ABSTRACTGATEWAY_AUTH_TOKEN")
            )
        );
        // No shell token: none at all, never the saved one.
        let env = env_of(&[("ABSTRACTGATEWAY_URL", "http://gw-b.example:9000")]);
        let (_, token, source) = launch_resolve(None, None, &store, &env);
        assert_eq!((token, source), (None, TokenSource::None));
        let _ = fs::remove_dir_all(scratch_home(&store));
    }

    /// A sign-in saved WITH a URL goes to that URL only: a flag naming
    /// another one sends nothing; the stored URL (or the same text given
    /// again, trailing slash aside) gets the saved token. Text comparison
    /// only: `localhost` is not `127.0.0.1`.
    #[test]
    fn a_saved_token_goes_only_to_the_url_it_was_saved_for() {
        let store = scratch_store(
            "saved-url",
            Some((Some("http://gw-a.example:9000/"), "agw_a")),
        );
        let none = env_of(&[]);
        let (_, token, source) =
            launch_resolve(Some("http://gw-b.example:9000"), None, &store, &none);
        assert_eq!((token, source), (None, TokenSource::None));
        let (url, token, source) = launch_resolve(None, None, &store, &none);
        assert_eq!(url.origin, UrlOrigin::Login);
        assert_eq!(
            (token, source),
            (Some("agw_a".into()), TokenSource::Login(store.clone()))
        );
        let (_, token, _) =
            launch_resolve(Some(" http://gw-a.example:9000/ "), None, &store, &none);
        assert_eq!(token.as_deref(), Some("agw_a"));

        let local = scratch_store(
            "saved-local",
            Some((Some("http://127.0.0.1:9100"), "agw_l")),
        );
        let (_, token, _) = launch_resolve(Some("http://localhost:9100"), None, &local, &none);
        assert_eq!(token, None, "localhost is not 127.0.0.1 as text");
        let _ = fs::remove_dir_all(scratch_home(&store));
        let _ = fs::remove_dir_all(scratch_home(&local));
    }

    /// A token-only sign-in follows this computer's gateway: the pointer's
    /// URL and the default get it; a flag URL does not.
    #[test]
    fn a_token_only_sign_in_goes_to_the_pointer_and_the_default() {
        let store = scratch_store("pointer", Some((None, "agw_a")));
        let home = scratch_home(&store);
        let none = env_of(&[]);
        let (url, token, _) = launch_resolve(None, None, &store, &none);
        assert_eq!(
            (url.origin, token.as_deref()),
            (UrlOrigin::Default, Some("agw_a"))
        );

        let pointer = crate::gateway_pointer::pointer_path(&home);
        fs::create_dir_all(pointer.parent().unwrap()).unwrap();
        fs::write(&pointer, r#"{"schema":1,"url":"http://127.0.0.1:8123"}"#).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&pointer, fs::Permissions::from_mode(0o600)).unwrap();
        }
        let (url, token, _) = launch_resolve(None, None, &store, &none);
        assert_eq!(url.origin, UrlOrigin::Pointer, "{url:?}");
        assert_eq!(token.as_deref(), Some("agw_a"));

        let (_, token, _) = launch_resolve(Some("http://127.0.0.1:8123"), None, &store, &none);
        assert_eq!(token, None, "a flag URL never gets a token-only sign-in");
        let _ = fs::remove_dir_all(home);
    }

    /// A sign-in saved with the old built-in default URL gives way to the
    /// pointer (resolve_gateway_url): its token follows it there.
    #[test]
    fn a_sign_in_saved_with_the_old_default_follows_the_pointer() {
        let store = scratch_store("old-default", Some((Some(DEFAULT_GATEWAY_URL), "agw_a")));
        let ptr = resolved("http://127.0.0.1:8123", UrlOrigin::Pointer);
        assert_eq!(
            bearer(resolve_gateway_token_from(None, &ptr, &store, &env_of(&[])))
                .0
                .as_deref(),
            Some("agw_a")
        );
        let flag = resolved("http://127.0.0.1:8123", UrlOrigin::Flag);
        assert_eq!(
            bearer(resolve_gateway_token_from(
                None,
                &flag,
                &store,
                &env_of(&[])
            ))
            .0,
            None
        );
        let _ = fs::remove_dir_all(scratch_home(&store));
    }

    #[test]
    fn a_token_variable_is_used_when_there_is_no_saved_sign_in() {
        let store = scratch_store("env", None);
        for name in TOKEN_ENV_VARS {
            let env = env_of(&[(name, "agw_env")]);
            let (_, token, source) = launch_resolve(None, None, &store, &env);
            assert_eq!(
                (token, source),
                (Some("agw_env".into()), TokenSource::Env(name)),
                "{name}"
            );
        }
        assert_eq!(
            TokenSource::Env("ABSTRACTGATEWAY_AUTH_TOKEN").label(),
            "env ABSTRACTGATEWAY_AUTH_TOKEN",
            "doctor's label is unchanged"
        );
        let _ = fs::remove_dir_all(scratch_home(&store));
    }

    /// `login` saves what it is handed: a token in ANY of the three
    /// variables replaces a stale saved sign-in (the installer's
    /// `ABSTRACTCODE_GATEWAY_TOKEN=… abstractcode login`; review F2: a
    /// gateway-named variable too), and the flag still wins.
    #[test]
    fn login_takes_the_token_it_is_handed_over_the_saved_one() {
        let store = scratch_store("login", Some((None, "agw_stale_saved")));
        let here = resolved(DEFAULT_GATEWAY_URL, UrlOrigin::Default);
        for name in TOKEN_ENV_VARS {
            let env = env_of(&[(name, "agw_handed")]);
            assert_eq!(
                resolve_login_token_from(None, &here, &store, &env),
                (Some("agw_handed".into()), TokenSource::Env(name)),
                "{name}"
            );
        }
        let env = env_of(&[("ABSTRACTCODE_GATEWAY_TOKEN", "agw_handed")]);
        assert_eq!(
            resolve_login_token_from(Some("agw_flag"), &here, &store, &env),
            (Some("agw_flag".into()), TokenSource::Flag)
        );
        assert_eq!(
            resolve_login_token_from(None, &here, &store, &env_of(&[])),
            (
                Some("agw_stale_saved".into()),
                TokenSource::Login(store.clone())
            ),
            "nothing handed: the saved sign-in is verified again"
        );
        let _ = fs::remove_dir_all(scratch_home(&store));
    }

    /// Review F1 for `login`: with nothing handed, the saved token is never
    /// verified against (and so never saved under) another gateway's URL,
    /// e.g. one inherited from a shell URL variable.
    #[test]
    fn login_never_carries_the_saved_token_to_another_url() {
        let store = scratch_store("login-url", Some((None, "agw_a")));
        let env = env_of(&[("ABSTRACTGATEWAY_URL", "http://gw-b.example:9000")]);
        let u = resolve_gateway_url_with(None, &scratch_home(&store), &store, &env);
        assert_eq!(u.origin, UrlOrigin::Env);
        assert_eq!(
            resolve_login_token_from(None, &u, &store, &env),
            (None, TokenSource::None)
        );
        let _ = fs::remove_dir_all(scratch_home(&store));
    }

    #[test]
    fn no_flag_no_saved_sign_in_no_variable_is_no_token() {
        let store = scratch_store("none", None);
        let (_, token, source) = launch_resolve(None, None, &store, &env_of(&[]));
        assert_eq!((token, source), (None, TokenSource::None));
        assert_eq!(TokenSource::None.label(), "none");
        let _ = fs::remove_dir_all(scratch_home(&store));
    }

    /// A scratch home whose local gateway pointer names `url` and a data
    /// folder holding this computer's gateway credential `cred` (JSON) at
    /// `mode`. Returns (home, login store path, credential path).
    #[cfg(unix)]
    fn local_home(tag: &str, url: &str, cred: &str, mode: u32) -> (PathBuf, PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let store = scratch_store(tag, None);
        let home = scratch_home(&store);
        let data = home.join("gw-data");
        let file = crate::local_gateway::credential_path(&data);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, cred).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
        let pointer = crate::gateway_pointer::pointer_path(&home);
        fs::create_dir_all(pointer.parent().unwrap()).unwrap();
        fs::write(
            &pointer,
            format!(
                r#"{{"schema":1,"url":"{url}","data_dir":"{}"}}"#,
                data.display()
            ),
        )
        .unwrap();
        fs::set_permissions(&pointer, fs::Permissions::from_mode(0o600)).unwrap();
        (home, store, file)
    }

    const LOCAL_URL: &str = "http://127.0.0.1:8123";

    fn local_cred(url: &str) -> String {
        format!(
            r#"{{"schema":1,"token":"aglocal_x","url":"{url}","acts_as":{{"tenant_id":"default","user_id":"admin"}}}}"#
        )
    }

    /// No sign-in on the gateway's computer: this computer's gateway signs
    /// the launch in, for the pointer's URL, as the account it names.
    #[cfg(unix)]
    #[test]
    fn with_no_sign_in_this_computers_gateway_is_used_for_the_pointers_url() {
        let (home, store, file) = local_home("local-ok", LOCAL_URL, &local_cred(LOCAL_URL), 0o600);
        let (url, token, source) = launch_resolve(None, None, &store, &env_of(&[]));
        assert_eq!(url.origin, UrlOrigin::Pointer);
        assert_eq!(
            (token, source),
            (
                Some("aglocal_x".into()),
                TokenSource::Local {
                    path: file,
                    account: "admin".into()
                }
            )
        );
        let _ = fs::remove_dir_all(home);
    }

    /// The same URL given by a flag or the environment is another choice:
    /// the local credential is not used (a shell token variable then is).
    #[cfg(unix)]
    #[test]
    fn this_computers_gateway_is_not_used_for_a_url_from_a_flag_or_the_environment() {
        let (home, store, _) = local_home("local-flag", LOCAL_URL, &local_cred(LOCAL_URL), 0o600);
        let (_, token, _) = launch_resolve(Some(LOCAL_URL), None, &store, &env_of(&[]));
        assert_eq!(token, None);
        let env = env_of(&[("ABSTRACTCODE_GATEWAY_URL", LOCAL_URL)]);
        let (url, token, _) = launch_resolve(None, None, &store, &env);
        assert_eq!((url.origin, token), (UrlOrigin::Env, None));
        let env = env_of(&[
            ("ABSTRACTCODE_GATEWAY_URL", LOCAL_URL),
            ("ABSTRACTGATEWAY_AUTH_TOKEN", "agw_shell"),
        ]);
        let (_, token, _) = launch_resolve(None, None, &store, &env);
        assert_eq!(token.as_deref(), Some("agw_shell"));
        let _ = fs::remove_dir_all(home);
    }

    /// Each structural check refuses the file, and says which one failed.
    #[cfg(unix)]
    #[test]
    fn a_local_credential_failing_a_check_is_not_used_and_says_why() {
        let cases: [(&str, String, u32, &str); 5] = [
            (
                "group",
                local_cred(LOCAL_URL),
                0o640,
                "other users can open it (mode 640)",
            ),
            (
                "other",
                local_cred(LOCAL_URL),
                0o604,
                "other users can open it (mode 604)",
            ),
            (
                "url",
                local_cred("http://127.0.0.1:9999"),
                0o600,
                "it is for http://127.0.0.1:9999, not for http://127.0.0.1:8123",
            ),
            (
                "schema",
                local_cred(LOCAL_URL).replace(r#""schema":1"#, r#""schema":2"#),
                0o600,
                "unknown schema 2",
            ),
            (
                "token",
                local_cred(LOCAL_URL).replace("aglocal_x", ""),
                0o600,
                "it holds no token",
            ),
        ];
        for (tag, cred, mode, why) in cases {
            let (home, store, _) = local_home(&format!("local-{tag}"), LOCAL_URL, &cred, mode);
            let (url, token, source) = launch_resolve(None, None, &store, &env_of(&[]));
            assert_eq!((token, source), (None, TokenSource::None), "{tag}");
            let note = local_credential(&url).unwrap_err();
            assert!(note.contains(why), "{tag}: {note}");
            let _ = fs::remove_dir_all(home);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_local_credential_that_is_a_link_or_belongs_to_another_user_is_not_used() {
        use std::os::unix::fs::MetadataExt;
        let (home, store, file) =
            local_home("local-link", LOCAL_URL, &local_cred(LOCAL_URL), 0o600);
        let mine = fs::metadata(&file).unwrap().uid();
        let foreign =
            crate::local_gateway::read_credential_as(&file, mine + 1, LOCAL_URL).unwrap_err();
        assert!(foreign.contains("it belongs to another user"), "{foreign}");
        assert!(crate::local_gateway::read_credential_as(&file, mine, LOCAL_URL).is_ok());
        let real = file.with_file_name("real.json");
        fs::rename(&file, &real).unwrap();
        std::os::unix::fs::symlink(&real, &file).unwrap();
        let (url, token, _) = launch_resolve(None, None, &store, &env_of(&[]));
        assert_eq!(token, None);
        assert!(
            local_credential(&url)
                .unwrap_err()
                .contains("it is a symbolic link"),
            "{:?}",
            local_credential(&url)
        );
        let _ = fs::remove_dir_all(home);
    }

    /// `--token`, a token handed to this launch and a saved sign-in each win
    /// over this computer's gateway; it wins over a shell token variable.
    #[cfg(unix)]
    #[test]
    fn the_local_credential_sits_after_a_saved_sign_in_and_before_a_shell_variable() {
        let (home, store, _) = local_home("local-order", LOCAL_URL, &local_cred(LOCAL_URL), 0o600);
        let shell = env_of(&[("ABSTRACTGATEWAY_AUTH_TOKEN", "agw_shell")]);
        let (_, token, _) = launch_resolve(None, Some("agw_flag"), &store, &shell);
        assert_eq!(token.as_deref(), Some("agw_flag"));
        let handed = env_of(&[("ABSTRACTCODE_GATEWAY_TOKEN", "agtui_handed")]);
        let (_, token, _) = launch_resolve(None, None, &store, &handed);
        assert_eq!(token.as_deref(), Some("agtui_handed"));
        let (_, token, source) = launch_resolve(None, None, &store, &shell);
        assert_eq!(token.as_deref(), Some("aglocal_x"), "{source:?}");
        write_login_to(&store, None, Some("agw_saved")).unwrap();
        let (_, token, _) = launch_resolve(None, None, &store, &shell);
        assert_eq!(token.as_deref(), Some("agw_saved"));
        // `login --token` with nothing handed never takes (so never saves) it.
        write_login_to(&store, None, None).unwrap();
        let u = resolve_gateway_url_with(None, &home, &store, &env_of(&[]));
        assert_eq!(
            resolve_login_token_from(None, &u, &store, &env_of(&[])),
            (None, TokenSource::None)
        );
        let _ = fs::remove_dir_all(home);
    }

    /// The store says what it holds: a session is never read as a token, a
    /// token never as a session, and an unknown kind is not read at all.
    #[test]
    fn the_store_kind_keeps_a_token_and_a_session_apart() {
        let store = scratch_store("kind", None);
        let here = resolved(DEFAULT_GATEWAY_URL, UrlOrigin::Default);
        let grant = crate::gateway::SessionGrant {
            session: "agws_s.sig".into(),
            csrf: "agcsrf_c".into(),
            user_id: "laurent".into(),
            expires_at: Some("2026-12-29T10:00:00+00:00".into()),
        };
        write_session_login_to(&store, None, &grant).unwrap();
        let (cred, source) = resolve_gateway_token_from(None, &here, &store, &env_of(&[]));
        assert_eq!(
            cred,
            Some(crate::gateway::Credential::Session {
                session: "agws_s.sig".into(),
                csrf: "agcsrf_c".into()
            })
        );
        assert_eq!(
            source,
            TokenSource::Session {
                path: store.clone(),
                account: "laurent".into()
            }
        );
        // `login --token` with nothing handed does not take a session as a token.
        assert_eq!(
            resolve_login_token_from(None, &here, &store, &env_of(&[])),
            (None, TokenSource::None)
        );
        write_login_to(&store, None, Some("agw_t")).unwrap();
        let raw = fs::read_to_string(&store).unwrap();
        assert!(raw.contains(r#""kind": "token""#), "{raw}");
        fs::write(&store, r#"{"kind":"passkey","token":"agw_t"}"#).unwrap();
        assert_eq!(
            resolve_gateway_token_from(None, &here, &store, &env_of(&[])),
            (None, TokenSource::None)
        );
        let _ = fs::remove_dir_all(scratch_home(&store));
    }
}
