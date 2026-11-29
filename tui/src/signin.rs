//! Not signed in: what a gateway's 401/403 means for this client, and the
//! exact way to sign in.
//!
//! A gateway that answers 401 or 403 is REACHABLE, but it does not accept
//! this client's credential (none was sent, the token sent was refused, or
//! the saved session has ended). Every authenticated lane then fails the
//! same way: the workflow catalog, the session history, tools. Presented
//! lane by lane, that read as "no workflow yet" and "session history not
//! restored — retrying", which is untrue twice: the gateway may have
//! workflows, and nothing a retry does can sign the client in. This module
//! words the one true fact and the commands that fix it: `abstractcode
//! login` (an account and its password, or a token) and `abstractcode
//! doctor`. On the gateway's own computer a plain launch is signed in by
//! this computer's gateway (`local_gateway`), so the message appears there
//! only when that could not be used, and then it says why.
//!
//! Two surfaces use it:
//! - the launch preflight (`lib.rs`): a gateway refusing the credential at
//!   start ends the launch with [`not_signed_in_report`] on stderr, before
//!   the full-screen app opens, so the instructions stay in the terminal;
//! - the running app (`store.signed_out`): a credential lost mid-session
//!   shows [`signed_out_line`] where the status strip otherwise stands, and
//!   the header says "not signed in" instead of "no workflow yet".

use crate::config::{TokenSource, HANDED_TOKEN_ENV};
use crate::gateway::GwError;

/// The gateway refused this client's credential: 401 (none or unknown) or
/// 403 (refused for this caller). Status codes only — never message text.
pub fn refuses_credential(e: &GwError) -> bool {
    matches!(e.status, Some(401) | Some(403))
}

/// `--gateway-url <url> ` when the user chose the URL, else nothing.
fn url_part(url_to_save: Option<&str>) -> String {
    url_to_save
        .map(|u| format!("--gateway-url {} ", u.trim().trim_end_matches('/')))
        .unwrap_or_default()
}

/// The `abstractcode login --token` line for this gateway. `url_to_save` is
/// the URL the user chose (flag, env, or a saved login); a URL found through
/// the local gateway pointer or the default is left out, so the client
/// keeps following the pointer (see `config::Resolved::url_to_save`).
pub fn login_command(url_to_save: Option<&str>) -> String {
    format!(
        "abstractcode login {}--token <value>",
        url_part(url_to_save)
    )
}

/// The `abstractcode login --account` line (the account's password is then
/// asked): the account named when it is known (an ended session's).
pub fn account_login_command(url_to_save: Option<&str>, account: Option<&str>) -> String {
    let who = account.filter(|a| !a.trim().is_empty()).unwrap_or("<name>");
    format!(
        "abstractcode login {}--account {who}",
        url_part(url_to_save)
    )
}

/// Which credential the gateway refused, in the words every surface prints
/// (the launch, `exec`, `doctor`, `login`): naming the variable that
/// supplied a refused token is a fact; no surface ever tells a person to
/// set a variable.
pub fn refused_why(token_source: &TokenSource) -> String {
    match token_source {
        TokenSource::None => "this client has no token for it".to_string(),
        TokenSource::Env(name) => {
            format!("the token in the environment variable {name} was refused")
        }
        TokenSource::Flag | TokenSource::Login(_) => {
            "it refused the token this client sent".to_string()
        }
        TokenSource::Session { account, .. } => {
            format!("the sign-in saved for {account} has ended")
        }
        TokenSource::Local { path, .. } => format!(
            "it refused the token of this computer's gateway ({})",
            path.display()
        ),
    }
}

/// The launch preflight's message (stderr, several lines): which gateway,
/// what it answered, and the exact commands that sign this client in.
/// `token_source` = where the credential sent came from (a refused token
/// from the environment is named by its variable; an ended session says
/// so). `local` = the gateway URL is on this machine (loopback): then
/// `local_note`, why this computer's gateway sign-in was not used, is said.
pub fn not_signed_in_report(
    base_url: &str,
    status: u16,
    token_source: &TokenSource,
    url_to_save: Option<&str>,
    local: bool,
    local_note: Option<&str>,
    login_store: &str,
) -> String {
    let base = base_url.trim().trim_end_matches('/');
    let mut out = Vec::new();
    let mut account = None;
    if let TokenSource::Session { account: who, .. } = token_source {
        // Plain words, not a status code: the session itself ended.
        account = Some(who.as_str());
        out.push(format!(
            "abstractcode: your sign-in to {base} as {who} has ended (a sign-in ends when its time is up, or when the account's password or token changes)."
        ));
    } else {
        out.push(format!(
            "abstractcode: not signed in to {base} (HTTP {status}: {}).",
            refused_why(token_source)
        ));
    }
    if let Some(note) = local_note.filter(|_| local) {
        out.push(format!(
            "This computer's gateway sign-in was not used: {note}."
        ));
    }
    out.push(String::new());
    out.push(format!(
        "Sign in with your account and password (saved to {login_store}, 0600):"
    ));
    out.push(format!("  {}", account_login_command(url_to_save, account)));
    out.push("Or with a token:".to_string());
    out.push(format!("  {}", login_command(url_to_save)));
    out.push("Check the connection:".to_string());
    out.push("  abstractcode doctor".to_string());
    out.push(String::new());
    if *token_source == TokenSource::Env(HANDED_TOKEN_ENV) {
        // A token handed to this launch wins over the saved sign-in, so a
        // sign-in saved now is not what the next launch here would use.
        out.push(format!(
            "{HANDED_TOKEN_ENV} is set in this terminal and wins over the saved sign-in."
        ));
        out.push(format!(
            "Then run abstractcode again in a terminal where {HANDED_TOKEN_ENV} is not set."
        ));
    } else {
        out.push("Then run abstractcode again.".to_string());
    }
    out.join("\n")
}

/// The running app's one-line notice (status strip). URL-free on purpose,
/// like every shown failure label (the gateway is in the footer already).
pub fn signed_out_line(reason: &str) -> String {
    format!(
        "not signed in to the gateway ({reason}) — quit, then `abstractcode login --account <name>` or `abstractcode login --token <value>`"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_401_and_403_mean_not_signed_in() {
        assert!(refuses_credential(&GwError::http(401, "x")));
        assert!(refuses_credential(&GwError::http(403, "x")));
        for code in [400u16, 404, 409, 500, 502] {
            assert!(!refuses_credential(&GwError::http(code, "x")), "{code}");
        }
        assert!(!refuses_credential(&GwError::unreachable("refused")));
        assert!(!refuses_credential(&GwError::timeout("slow")));
    }

    fn report(source: &TokenSource, url_to_save: Option<&str>, local: bool) -> String {
        not_signed_in_report(
            "http://127.0.0.1:8080/",
            401,
            source,
            url_to_save,
            local,
            None,
            "/h/.abstractcode/gateway.json",
        )
    }

    /// The owner's ruling (2026-11-29): the removed gateway command is never
    /// named; the ways to sign in are `abstractcode login` (an account and
    /// its password, or a token) and `abstractcode doctor`.
    #[test]
    fn the_report_offers_login_and_doctor_and_never_the_removed_gateway_command() {
        let r = report(&TokenSource::None, None, true);
        assert!(r.starts_with("abstractcode: not signed in to http://127.0.0.1:8080 (HTTP 401: this client has no token for it)."), "{r}");
        assert!(
            r.contains("\n  abstractcode login --account <name>\n"),
            "{r}"
        );
        assert!(
            r.contains("\n  abstractcode login --token <value>\n"),
            "{r}"
        );
        assert!(r.contains("\n  abstractcode doctor\n"), "{r}");
        assert!(r.contains("/h/.abstractcode/gateway.json, 0600"), "{r}");
        for gone in ["tui-command", "abstractgateway apps", "bootstrap-admin"] {
            assert!(!r.contains(gone), "{gone}: {r}");
        }
        assert!(!r.contains("no workflow"), "{r}");
        let l = signed_out_line("HTTP 401");
        assert!(
            !l.contains("tui-command") && !l.contains("abstractgateway"),
            "{l}"
        );
    }

    #[test]
    fn a_chosen_url_is_kept_in_both_login_lines() {
        let r = not_signed_in_report(
            "https://gw.example.com",
            403,
            &TokenSource::Login("/h/.abstractcode/gateway.json".into()),
            Some("https://gw.example.com/"),
            false,
            Some("not said for a remote gateway"),
            "/h/.abstractcode/gateway.json",
        );
        assert!(
            r.contains("HTTP 403: it refused the token this client sent"),
            "{r}"
        );
        assert!(
            r.contains(
                "  abstractcode login --gateway-url https://gw.example.com --account <name>"
            ),
            "{r}"
        );
        assert!(
            r.contains("  abstractcode login --gateway-url https://gw.example.com --token <value>"),
            "{r}"
        );
        assert!(!r.contains("not said for a remote gateway"), "{r}");
    }

    /// On the gateway's own computer the message says why this computer's
    /// gateway sign-in was not used.
    #[test]
    fn the_local_report_says_which_check_failed() {
        let r = not_signed_in_report(
            "http://127.0.0.1:8080",
            401,
            &TokenSource::None,
            None,
            true,
            Some("/d/auth/local-terminal.json: other users can open it (mode 644)"),
            "/h/.abstractcode/gateway.json",
        );
        assert!(
            r.contains("This computer's gateway sign-in was not used: /d/auth/local-terminal.json: other users can open it (mode 644)."),
            "{r}"
        );
    }

    /// An ended session says so in plain words (no status code) and names
    /// the account to sign in again with.
    #[test]
    fn an_ended_session_says_so_and_names_its_account() {
        let r = report(
            &TokenSource::Session {
                path: "/h/.abstractcode/gateway.json".into(),
                account: "laurent".into(),
            },
            None,
            true,
        );
        assert!(
            r.starts_with(
                "abstractcode: your sign-in to http://127.0.0.1:8080 as laurent has ended"
            ),
            "{r}"
        );
        assert!(!r.contains("HTTP 401"), "{r}");
        assert!(
            r.contains("\n  abstractcode login --account laurent\n"),
            "{r}"
        );
    }

    /// A refused token that came from the environment is named by its
    /// variable (a stale export, not the saved sign-in, was refused).
    #[test]
    fn a_refused_environment_token_names_its_variable() {
        let r = report(&TokenSource::Env("ABSTRACTGATEWAY_AUTH_TOKEN"), None, true);
        assert!(
            r.starts_with("abstractcode: not signed in to http://127.0.0.1:8080 (HTTP 401: the token in the environment variable ABSTRACTGATEWAY_AUTH_TOKEN was refused)."),
            "{r}"
        );
        assert!(
            r.contains("\n  abstractcode login --token <value>\n"),
            "{r}"
        );
    }

    /// Review F4: a refused token handed to this launch wins over any
    /// sign-in saved now, so the report says so instead of promising that a
    /// plain relaunch here works; other sources keep the plain last line.
    #[test]
    fn a_refused_handed_token_says_it_wins_over_the_saved_sign_in() {
        let r = report(&TokenSource::Env("ABSTRACTCODE_GATEWAY_TOKEN"), None, true);
        assert!(
            r.contains("ABSTRACTCODE_GATEWAY_TOKEN is set in this terminal and wins over the saved sign-in."),
            "{r}"
        );
        assert!(!r.ends_with("\nThen run abstractcode again."), "{r}");
        for other in [
            TokenSource::Env("ABSTRACTGATEWAY_AUTH_TOKEN"),
            TokenSource::Login("/h/.abstractcode/gateway.json".into()),
            TokenSource::None,
        ] {
            let r = report(&other, None, true);
            assert!(
                r.ends_with("\nThen run abstractcode again."),
                "{other:?}: {r}"
            );
            assert!(!r.contains("is set in this terminal"), "{other:?}: {r}");
        }
    }

    /// Whichever variable supplied the refused token is the one named.
    #[test]
    fn a_refused_token_names_whichever_variable_supplied_it() {
        for name in [
            "ABSTRACTCODE_GATEWAY_TOKEN",
            "ABSTRACTGATEWAY_AUTH_TOKEN",
            "ABSTRACTFLOW_GATEWAY_AUTH_TOKEN",
        ] {
            let r = not_signed_in_report(
                "https://gw.example.com",
                403,
                &TokenSource::Env(name),
                None,
                false,
                None,
                "/h/.abstractcode/gateway.json",
            );
            assert!(
                r.contains(&format!(
                    "(HTTP 403: the token in the environment variable {name} was refused)."
                )),
                "{r}"
            );
        }
    }

    #[test]
    fn a_pointer_found_url_is_not_pinned_by_the_login_line() {
        assert_eq!(login_command(None), "abstractcode login --token <value>");
        assert_eq!(
            account_login_command(None, None),
            "abstractcode login --account <name>"
        );
    }

    #[test]
    fn the_in_app_line_is_url_free_and_names_the_fixes() {
        let l = signed_out_line("HTTP 401");
        assert!(
            l.starts_with("not signed in to the gateway (HTTP 401)"),
            "{l}"
        );
        assert!(
            l.contains("abstractcode login --account <name>")
                && l.contains("abstractcode login --token <value>"),
            "{l}"
        );
        assert!(!l.contains("http://") && !l.contains("retrying"), "{l}");
    }
}
