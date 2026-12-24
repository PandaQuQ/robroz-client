//! Minimal blocking host client for the spike: `GET /api/groups`,
//! `GET /api/unread`, `GET /api/groups/{id}/events`, `GET /api/me`, the
//! bro list, `POST /api/bros` and the avatar `PATCH /api/bros/{id}`, every
//! request with `Authorization: Bearer <token>`. It decodes with the `robroz-contract`
//! types, so the wire format is the one the desktop client uses.
//!
//! ureq runs with rustls so an `https://` tunnel works on Android and iOS.
//! The token is never printed: `Debug` hides it and error texts only carry
//! the base URL. A 401 is shown as
//! [`robroz_ui::i18n::Key::ClientTokenRejected`], the same line the desktop
//! client uses, and never includes the token or the raw host body.

use std::fmt;
use std::time::Duration;

use robroz_contract::{
    Bro, BroAvatar, Bros, CreateBro, ErrorBody, Event, Group, GroupMembers, GroupSearch, Groups,
    McpCommandNotApproved, McpServer, McpServers, McpTestResult, Me, PatchBro, RenameGroup, Said,
    Say, ScheduleEntry, Schedules, Unread, Unreads, UserRole, FORBIDDEN_NOT_BRO_OWNER,
    GROUP_SEARCH_DEFAULT_LIMIT, MCP_COMMAND_NOT_APPROVED,
};
use robroz_ui::i18n::{host_text, Key};

#[derive(Clone)]
pub struct Conn {
    base: String,
    token: Option<String>,
    agent: ureq::Agent,
}

impl fmt::Debug for Conn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Conn")
            .field("base", &self.base)
            .field("token", &self.token.as_ref().map(|_| "***"))
            .finish()
    }
}

/// What went wrong, already in the active language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError(pub String);

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// `https://` is assumed when the user types a bare host. Only http and
/// https are accepted. `None` for anything else.
pub fn normalize_base(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    let with_scheme = if s.contains("://") {
        s.to_string()
    } else {
        format!("https://{s}")
    };
    let rest = with_scheme
        .strip_prefix("https://")
        .or_else(|| with_scheme.strip_prefix("http://"))?;
    let rest = rest.trim_end_matches('/');
    (!rest.is_empty() && !rest.starts_with('/') && !rest.contains(char::is_whitespace))
        .then(|| with_scheme.trim_end_matches('/').to_string())
}

/// Whether `host` is a remote `http://` address (not loopback). Same rule
/// as the desktop connection form: only then is
/// [`Key::ConnUnencryptedHint`] shown.
pub fn is_insecure_remote(host: &str) -> bool {
    let host = host.trim();
    let Some(rest) = host.strip_prefix("http://") else {
        return false;
    };
    let rest = rest.split_once('@').map(|(_, h)| h).unwrap_or(rest);
    let hostname = if let Some(rest) = rest.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        rest.split(['/', ':', '?']).next().unwrap_or("")
    };
    let hostname = hostname.trim_end_matches('.').to_ascii_lowercase();
    !matches!(hostname.as_str(), "127.0.0.1" | "localhost" | "::1")
}

/// The client-facing 401 line (UI-approved). Never includes the token.
pub fn unauthorized_message() -> String {
    Key::ClientTokenRejected.into()
}

impl Conn {
    pub fn new(base: &str, token: &str) -> Result<Self, ApiError> {
        if base.trim().is_empty() {
            return Err(ApiError(Key::HostNeedUrl.as_str().to_string()));
        }
        let base = normalize_base(base)
            .ok_or_else(|| ApiError(Key::HostUrlInvalid.fill(&[&base.trim()])))?;
        let token = Some(token.trim().to_string()).filter(|t| !t.is_empty());
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .timeout_connect(Some(Duration::from_secs(5)))
            .http_status_as_error(false)
            .build()
            .into();
        Ok(Self { base, token, agent })
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    fn get(&self, path: &str) -> Result<String, ApiError> {
        self.send("GET", path, None).map_err(|e| e.message)
    }

    /// One request; a non-2xx keeps its status and `code` so callers can
    /// pick their own copy (the avatar page does).
    fn send(&self, method: &str, path: &str, json: Option<String>) -> Result<String, Failure> {
        let url = format!("{}{path}", self.base);
        let auth = self.token.as_ref().map(|t| format!("Bearer {t}"));
        let failed = |message: String| Failure {
            status: 0,
            code: None,
            message: ApiError(message),
            denied: None,
        };
        let sent = match (method, json) {
            ("GET", _) => {
                let mut req = self.agent.get(&url);
                if let Some(a) = &auth {
                    req = req.header("Authorization", a);
                }
                req.call()
            }
            ("DELETE", _) => {
                let mut req = self.agent.delete(&url);
                if let Some(a) = &auth {
                    req = req.header("Authorization", a);
                }
                req.call()
            }
            (_, body) => {
                let mut req = if method == "PATCH" {
                    self.agent.patch(&url)
                } else {
                    self.agent.post(&url)
                };
                if let Some(a) = &auth {
                    req = req.header("Authorization", a);
                }
                req.header("Content-Type", "application/json")
                    .send(body.unwrap_or_default())
            }
        };
        let mut response =
            sent.map_err(|e| failed(Key::ClientConnectFailed.fill(&[&self.base, &e])))?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|e| failed(Key::ClientReadFailed.fill(&[&url, &e])))?;
        if (200..300).contains(&status) {
            return Ok(body);
        }
        let code = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v.get("code")?.as_str().map(str::to_string));
        // MCP 409: the stdio command to show before approving it.
        let denied = (status == 409)
            .then(|| serde_json::from_str::<McpCommandNotApproved>(&body).ok())
            .flatten()
            .filter(|d| d.error == MCP_COMMAND_NOT_APPROVED);
        let failure = |message: String| Failure {
            status,
            code: code.clone(),
            message: ApiError(message),
            denied: denied.clone(),
        };
        if let Some(key) = code.as_deref().and_then(copy_for_code) {
            return Err(failure(key.as_str().to_string()));
        }
        // Same as the desktop client: a 401 is always the approved token
        // line, never the host body (which might echo the token).
        if status == 401 {
            return Err(failure(unauthorized_message()));
        }
        let msg = serde_json::from_str::<ErrorBody>(&body)
            .map(|e| host_text(&e.error).into_owned())
            .unwrap_or_else(|_| Key::ClientHttpStatus.fill(&[&method, &url, &status]));
        Err(failure(msg))
    }

    /// `GET /api/me`: who this client is. An older host has no such route;
    /// then nobody owns anything here and the avatar edit entry stays hidden.
    pub fn me(&self) -> Result<Me, ApiError> {
        Self::decode(&self.get("/api/me")?)
    }

    /// `GET /api/bros`, oldest first.
    pub fn bros(&self) -> Result<Vec<Bro>, ApiError> {
        Ok(Self::decode::<Bros>(&self.get("/api/bros")?)?.bros)
    }

    /// `POST /api/bros` with a name and an avatar.
    pub fn create_bro(&self, name: &str, avatar: BroAvatar) -> Result<Bro, ApiError> {
        let body = serde_json::to_string(&CreateBro {
            name: Some(name.trim().to_string()).filter(|n| !n.is_empty()),
            avatar: Some(avatar),
        })
        .expect("serialize bro");
        let out = self
            .send("POST", "/api/bros", Some(body))
            .map_err(|e| e.message)?;
        Self::decode(&out)
    }

    /// `PATCH /api/bros/{id}` with `{"avatar":{…}}`, or `{"avatar":null}`
    /// to go back to the id default.
    pub fn set_avatar(&self, id: &str, avatar: Option<BroAvatar>) -> Result<Bro, AvatarError> {
        let out = self.send(
            "PATCH",
            &format!("/api/bros/{id}"),
            Some(avatar_body(avatar)),
        );
        match out {
            Ok(body) => Self::decode(&body).map_err(|_| AvatarError::Failed),
            Err(f) => Err(AvatarError::from_failure(f.status, f.code.as_deref())),
        }
    }

    fn decode<T: serde::de::DeserializeOwned>(body: &str) -> Result<T, ApiError> {
        serde_json::from_str(body).map_err(|e| ApiError(Key::ClientDecodeFailed.fill(&[&e])))
    }

    /// `GET /api/groups`, oldest first.
    pub fn groups(&self) -> Result<Vec<Group>, ApiError> {
        Ok(Self::decode::<Groups>(&self.get("/api/groups")?)?.groups)
    }

    /// `GET /api/unread`, most recently active first.
    pub fn unread(&self) -> Result<Vec<Unread>, ApiError> {
        Ok(Self::decode::<Unreads>(&self.get("/api/unread")?)?.groups)
    }

    /// `GET /api/groups/{id}/events`, oldest first, each with whether a
    /// message is the user's own.
    ///
    /// The contract's `Event::Message` has no author field yet, so the side
    /// is read from a local `"from": "bro"` field on the raw JSON, which only
    /// the spike's fixture host sends. A real host omits it, so every message
    /// reads as the user's own (right side). The contract is not touched.
    pub fn events(&self, group_id: &str) -> Result<Vec<(Event, bool)>, ApiError> {
        let path = format!("/api/groups/{group_id}/events");
        let body = self.get(&path)?;
        decode_events_body(&body)
    }

    /// `PATCH /api/groups/{id}` with `{ "name": ... }`.
    pub fn rename_group(&self, id: &str, name: &str) -> Result<Group, ApiError> {
        let body = serde_json::to_string(&RenameGroup {
            name: name.trim().to_string(),
        })
        .expect("serialize rename group");
        Self::decode(
            &self
                .send("PATCH", &format!("/api/groups/{id}"), Some(body))
                .map_err(|e| e.message)?,
        )
    }

    /// `DELETE /api/groups/{id}`.
    pub fn delete_group(&self, id: &str) -> Result<(), ApiError> {
        self.send("DELETE", &format!("/api/groups/{id}"), None)
            .map(|_| ())
            .map_err(|e| e.message)
    }

    /// `POST /api/groups/{id}/say` with optional `appendToTaskId`.
    pub fn say(
        &self,
        group_id: &str,
        body: &str,
        append_to_task_id: Option<&str>,
    ) -> Result<Said, SayError> {
        let payload = serde_json::to_string(&Say {
            body: body.to_string(),
            append_to_task_id: append_to_task_id.map(str::to_string),
            thread_root_id: None,
            image_ids: None,
        })
        .expect("serialize say");
        match self.send(
            "POST",
            &format!("/api/groups/{group_id}/say"),
            Some(payload),
        ) {
            Ok(resp) => Self::decode(&resp).map_err(SayError::Other),
            Err(err)
                if err.status == 409 && err.code.as_deref() == Some("append_target_closed") =>
            {
                Err(SayError::AppendTargetClosed)
            }
            Err(err) => Err(SayError::Other(err.message)),
        }
    }

    /// `POST /api/queue/{id}/remove`.
    pub fn queue_remove(&self, queue_id: &str) -> Result<Option<Event>, QueueRemoveError> {
        match self.send("POST", &format!("/api/queue/{queue_id}/remove"), None) {
            Ok(resp) => {
                if resp.trim().is_empty() {
                    Ok(None)
                } else {
                    Ok(serde_json::from_str::<Event>(&resp).ok())
                }
            }
            Err(err)
                if err.status == 409 && err.code.as_deref() == Some("queue_item_not_queued") =>
            {
                Err(QueueRemoveError::NotQueued)
            }
            Err(err) => Err(QueueRemoveError::Other(err.message)),
        }
    }

    /// `GET /api/groups/{id}/members`.
    pub fn group_members(&self, id: &str) -> Result<GroupMembers, ApiError> {
        Self::decode(&self.get(&format!("/api/groups/{id}/members"))?)
    }

    /// `GET /api/groups/{id}/search?q=&limit=`.
    pub fn search_group(&self, id: &str, q: &str) -> Result<GroupSearch, ApiError> {
        let path = format!(
            "/api/groups/{id}/search?q={}&limit={GROUP_SEARCH_DEFAULT_LIMIT}",
            query_escape(q)
        );
        Self::decode(&self.get(&path)?)
    }

    /// `GET /api/mcp/servers`.
    pub fn mcp_servers(&self) -> Result<Vec<McpServer>, ApiError> {
        Ok(Self::decode::<McpServers>(&self.get("/api/mcp/servers")?)?.servers)
    }

    /// `PATCH /api/mcp/servers/{id}` with `{"enabled":…}`.
    pub fn set_mcp_enabled(&self, id: &str, on: bool) -> Result<McpServer, ApiError> {
        let out = self
            .send(
                "PATCH",
                &format!("/api/mcp/servers/{id}"),
                Some(format!(r#"{{"enabled":{on}}}"#)),
            )
            .map_err(|e| e.message)?;
        Self::decode(&out)
    }

    /// `POST /api/mcp/servers/{id}/test`.
    pub fn test_mcp(&self, id: &str) -> Result<McpTestResult, McpTestError> {
        match self.send("POST", &format!("/api/mcp/servers/{id}/test"), None) {
            Ok(body) => Self::decode(&body).map_err(McpTestError::Failed),
            Err(Failure {
                denied: Some(d), ..
            }) => Err(McpTestError::NeedsApproval(d)),
            Err(f) => Err(McpTestError::Failed(f.message)),
        }
    }

    /// `POST /api/mcp/servers/{id}/approve-command`.
    pub fn approve_mcp_command(&self, id: &str) -> Result<McpServer, ApiError> {
        let out = self
            .send(
                "POST",
                &format!("/api/mcp/servers/{id}/approve-command"),
                None,
            )
            .map_err(|e| e.message)?;
        Self::decode(&out)
    }

    /// `GET /api/groups/{id}/schedules`.
    pub fn schedules(&self, id: &str) -> Result<Vec<ScheduleEntry>, ApiError> {
        Ok(
            Self::decode::<Schedules>(&self.get(&format!("/api/groups/{id}/schedules"))?)?
                .schedules,
        )
    }
}

/// `{"events":[…]}` with each event left as raw JSON.
#[derive(serde::Deserialize)]
struct RawEvents {
    events: Vec<serde_json::Value>,
}

/// Decode a `GET /api/groups/{id}/events` body one event at a time, the way
/// the desktop client does (`client/src/source/http.rs`, `decode_events`).
/// A newer host may add event types (the contract only grows; v0.3 adds
/// `queue` and `handoff`). An event this client cannot read, unknown `type`
/// or malformed, is logged and skipped instead of failing the whole group
/// with `ClientDecodeFailed`. A response that is not an `{"events":[…]}`
/// object as a whole is still an error.
///
/// Reading continues past a skipped event, so later events are kept in host
/// order. Mobile has no `?since=` cursor: it always loads the whole list of
/// the group it shows, so unlike the desktop poll there is no stored
/// position a skipped event could hold back.
///
/// Unknown codes are stripped from the whole body first, as before. The
/// local `"from": "bro"` side is read from each raw event next to the event
/// it belongs to, so skipping never shifts the sides.
fn decode_events_body(body: &str) -> Result<Vec<(Event, bool)>, ApiError> {
    let mut raw = serde_json::from_str::<serde_json::Value>(body)
        .map_err(|e| ApiError(Key::ClientDecodeFailed.fill(&[&e])))?;
    // Unknown codes are logged and dropped so the card still decodes.
    robroz_ui::cards::codes::strip_unknown_codes(&mut raw);
    let raw = serde_json::from_value::<RawEvents>(raw)
        .map_err(|e| ApiError(Key::ClientDecodeFailed.fill(&[&e])))?;
    let mut out = Vec::new();
    for value in raw.events {
        let from = value.get("from").and_then(|f| f.as_str());
        let own = from != Some("bro");
        match serde_json::from_value::<Event>(value.clone()) {
            Ok(event) => out.push((event, own)),
            Err(err) => {
                if cfg!(debug_assertions) {
                    eprintln!(
                        "skip event type {:?}: {err}",
                        value.get("type").and_then(|t| t.as_str()).unwrap_or("?")
                    );
                }
            }
        }
    }
    Ok(out)
}

/// Approved copy for group error codes (same keys as the desktop client).
fn copy_for_code(code: &str) -> Option<Key> {
    Some(match code {
        "not_group_creator" => Key::HostNotGroupCreator,
        "group_is_dm" => Key::HostGroupIsDm,
        "not_group_member" => Key::HostNotGroupMember,
        _ => return None,
    })
}

fn query_escape(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Rename / delete / members: not a DM, and this user is admin or created it.

/// Error from `POST /api/groups/{id}/say`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SayError {
    /// 409 `append_target_closed`: preserve draft, clear append target, show notice.
    AppendTargetClosed,
    Other(ApiError),
}

/// Error from `POST /api/queue/{id}/remove`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueRemoveError {
    /// 409 `queue_item_not_queued`: item already dequeued/removed; refresh silently.
    NotQueued,
    Other(ApiError),
}

pub fn can_manage(me: Option<&Me>, group: &Group) -> bool {
    if group.dm {
        return false;
    }
    let Some(me) = me else {
        return false;
    };
    me.role == UserRole::Admin || group.created_by.as_deref() == Some(me.id.as_str())
}

/// A non-2xx with its status and error `code`.
struct Failure {
    status: u16,
    code: Option<String>,
    message: ApiError,
    denied: Option<McpCommandNotApproved>,
}

/// Why an MCP connection test did not run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpTestError {
    /// 409 `command_not_approved`: the command and args to approve.
    NeedsApproval(McpCommandNotApproved),
    Failed(ApiError),
}

/// Why an avatar save failed, for UI姐's two inline lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarError {
    /// 403 `not_bro_owner`: 「只有这个 bro 的主人能改头像」.
    NotOwner,
    /// 400 `invalid_avatar` and everything else: 「头像没存上，再试一次」.
    Failed,
}

impl AvatarError {
    fn from_failure(status: u16, code: Option<&str>) -> Self {
        if status == 403 && code == Some(FORBIDDEN_NOT_BRO_OWNER) {
            AvatarError::NotOwner
        } else {
            AvatarError::Failed
        }
    }

    pub fn copy(self) -> String {
        match self {
            AvatarError::NotOwner => Key::AvatarNotOwner.as_str().to_string(),
            AvatarError::Failed => Key::AvatarSaveFailed.as_str().to_string(),
        }
    }
}

/// `PATCH /api/bros/{id}` body for an avatar change (contract `PatchBro`).
pub fn avatar_body(avatar: Option<BroAvatar>) -> String {
    serde_json::to_string(&PatchBro {
        name: None,
        avatar: Some(avatar),
    })
    .expect("serialize avatar")
}

/// Eight bullets: the only stand-in for a saved token, same as the desktop
/// connection form. The real value never goes in the field.
pub const TOKEN_MASK: &str = "••••••••";

/// What the token field should show: the mask when a token is saved and
/// the field has not been edited.
pub fn display_token(saved: Option<&str>, draft: &str, dirty: bool) -> String {
    if !dirty && saved.filter(|s| !s.is_empty()).is_some() {
        TOKEN_MASK.to_string()
    } else {
        draft.to_string()
    }
}

/// The token to send on Connect. Never treats the mask as the value.
pub fn token_for_connect(saved: Option<&str>, field: &str, dirty: bool) -> String {
    if !dirty {
        return saved.unwrap_or("").trim().to_string();
    }
    let trimmed = field.trim();
    if trimmed == TOKEN_MASK {
        return saved.unwrap_or("").trim().to_string();
    }
    trimmed.to_string()
}

/// Apply an edit to the token field. Typing over the mask starts a new
/// draft; leaving the mask in place keeps the saved token.
pub fn edit_token(dirty: bool, new_value: &str) -> (String, bool) {
    if !dirty {
        if new_value == TOKEN_MASK || new_value.is_empty() {
            return (String::new(), false);
        }
        let next = new_value
            .strip_prefix(TOKEN_MASK)
            .unwrap_or(new_value)
            .to_string();
        return (next, true);
    }
    (new_value.to_string(), true)
}

/// Sessions as the list shows them: most recently active first, with the
/// unread count. Groups without activity keep host order after the active
/// ones.
pub fn session_rows(groups: &[Group], unread: &[Unread]) -> Vec<(Group, u64)> {
    let mut rows: Vec<(Group, u64)> = Vec::new();
    for u in unread {
        if let Some(g) = groups.iter().find(|g| g.id == u.group_id) {
            rows.push((g.clone(), u.unread));
        }
    }
    for g in groups {
        if !rows.iter().any(|(r, _)| r.id == g.id) {
            rows.push((g.clone(), 0));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// One-request fake host; returns the raw request it saw.
    fn fake_host(status: &str, body: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let status = status.to_string();
        let handle = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = sock.read(&mut buf).unwrap();
            let reply = format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            sock.write_all(reply.as_bytes()).unwrap();
            String::from_utf8_lossy(&buf[..n]).to_string()
        });
        (format!("http://{addr}"), handle)
    }

    #[test]
    fn avatar_body_sets_or_clears() {
        assert_eq!(
            avatar_body(Some(BroAvatar { shape: 3, color: 9 })),
            r#"{"avatar":{"shape":3,"color":9}}"#
        );
        assert_eq!(avatar_body(None), r#"{"avatar":null}"#);
    }

    #[test]
    fn set_avatar_patches_and_maps_host_errors() {
        let (base, req) = fake_host(
            "400 Bad Request",
            r#"{"error":"头像不对","code":"invalid_avatar"}"#,
        );
        let conn = Conn::new(&base, "t").unwrap();
        let err = conn
            .set_avatar("b1", Some(BroAvatar { shape: 1, color: 2 }))
            .unwrap_err();
        assert_eq!(err, AvatarError::Failed);
        let sent = req.join().unwrap();
        assert!(sent.starts_with("PATCH /api/bros/b1 "), "{sent}");

        let (base, req) = fake_host(
            "403 Forbidden",
            r#"{"error":"x","code":"not_bro_owner","ownerName":"Bea"}"#,
        );
        let conn = Conn::new(&base, "t").unwrap();
        assert_eq!(
            conn.set_avatar("b1", None).unwrap_err(),
            AvatarError::NotOwner
        );
        assert!(req.join().unwrap().starts_with("PATCH /api/bros/b1 "));
    }

    #[test]
    fn avatar_errors_pick_the_two_lines() {
        assert_eq!(
            AvatarError::from_failure(403, Some("not_bro_owner")),
            AvatarError::NotOwner
        );
        assert_eq!(
            AvatarError::from_failure(400, Some("invalid_avatar")),
            AvatarError::Failed
        );
        assert_eq!(AvatarError::from_failure(0, None), AvatarError::Failed);
        assert_eq!(AvatarError::from_failure(500, None), AvatarError::Failed);
    }

    #[test]
    fn base_url_is_normalised() {
        assert_eq!(
            normalize_base(" example.com/ "),
            Some("https://example.com".into())
        );
        assert_eq!(
            normalize_base("http://10.0.2.2:8790"),
            Some("http://10.0.2.2:8790".into())
        );
        assert_eq!(normalize_base("ftp://x"), None);
        assert_eq!(normalize_base(""), None);
        assert_eq!(normalize_base("https://"), None);
    }

    #[test]
    fn sends_bearer_and_decodes_groups() {
        let (base, seen) = fake_host(
            "200 OK",
            r#"{"groups":[{"id":"g1","name":"Ada","tenantId":"t"}]}"#,
        );
        let conn = Conn::new(&base, "dummy-token-for-fixture-only").unwrap();
        let groups = conn.groups().unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "Ada");
        let request = seen.join().unwrap().to_ascii_lowercase();
        assert!(request.starts_with("get /api/groups "), "{request}");
        assert!(
            request.contains("authorization: bearer dummy-token-for-fixture-only"),
            "{request}"
        );
    }

    #[test]
    fn a_401_is_the_same_token_message_as_desktop() {
        use robroz_ui::i18n::{text_in, Locale};
        let body: &'static str = Box::leak(
            format!(
                r#"{{"error":"{}"}}"#,
                robroz_contract::host_text::TOKEN_REJECTED
            )
            .into_boxed_str(),
        );
        let (base, seen) = fake_host("401 Unauthorized", body);
        let conn = Conn::new(&base, "dummy-token-for-fixture-only").unwrap();
        let err = conn.groups().unwrap_err();
        seen.join().unwrap();
        assert_eq!(err.0, unauthorized_message());
        assert_eq!(
            text_in(Locale::En, Key::ClientTokenRejected),
            "The host rejected the token. Check ROBROZ_TOKEN."
        );
        assert_eq!(
            text_in(Locale::Zh, Key::ClientTokenRejected),
            "宿主拒绝了令牌，请检查 ROBROZ_TOKEN。"
        );
        assert!(!err.0.to_ascii_lowercase().contains("bearer"));
        assert!(!err.0.contains("dummy-token"));
        assert!(!err.0.contains(robroz_contract::host_text::TOKEN_REJECTED));
    }

    #[test]
    fn mcp_test_409_carries_the_command_to_approve() {
        let (base, seen) = fake_host(
            "409 Conflict",
            r#"{"error":"command_not_approved","command":"npx","args":["-y","pkg"]}"#,
        );
        let conn = Conn::new(&base, "dummy-token-for-fixture-only").unwrap();
        match conn.test_mcp("s1") {
            Err(McpTestError::NeedsApproval(d)) => {
                assert_eq!(d.command, "npx");
                assert_eq!(d.args, vec!["-y".to_string(), "pkg".to_string()]);
            }
            other => panic!("{other:?}"),
        }
        let request = seen.join().unwrap().to_ascii_lowercase();
        assert!(
            request.starts_with("post /api/mcp/servers/s1/test "),
            "{request}"
        );
    }

    #[test]
    fn mcp_enable_patches_the_flag() {
        let (base, seen) = fake_host(
            "200 OK",
            r#"{"id":"s1","name":"Docs","transport":"http","url":"https://x.invalid/","secrets":[],"enabled":true,"createdAt":"2026-11-27T00:00:00Z","updatedAt":"2026-11-27T00:00:00Z"}"#,
        );
        let conn = Conn::new(&base, "dummy-token-for-fixture-only").unwrap();
        let s = conn.set_mcp_enabled("s1", true).unwrap();
        assert!(s.enabled);
        let request = seen.join().unwrap();
        assert!(
            request
                .to_ascii_lowercase()
                .starts_with("patch /api/mcp/servers/s1 "),
            "{request}"
        );
    }

    #[test]
    fn unencrypted_hint_matches_the_desktop_rule() {
        assert!(!is_insecure_remote("http://127.0.0.1:8790"));
        assert!(!is_insecure_remote("http://localhost:8790"));
        assert!(!is_insecure_remote("http://[::1]:8790"));
        assert!(!is_insecure_remote("https://example.invalid:8790"));
        assert!(is_insecure_remote("http://example.invalid:8790"));
        assert!(is_insecure_remote("http://192.168.1.8:8790"));
        assert!(!is_insecure_remote("example.invalid"));
    }

    #[test]
    fn message_side_comes_from_the_local_from_field_and_defaults_to_own() {
        let body = r#"{"events":[
            {"type":"message","id":"m1","kind":"text","body":"hi","createdAt":"2026-11-20T10:00:00.000Z"},
            {"type":"message","id":"m2","kind":"text","body":"yo","createdAt":"2026-11-20T10:00:01.000Z","from":"bro"}]}"#;
        let (base, seen) = fake_host("200 OK", body);
        let conn = Conn::new(&base, "t").unwrap();
        let events = conn.events("g1").unwrap();
        seen.join().unwrap();
        let own: Vec<bool> = events.iter().map(|(_, own)| *own).collect();
        assert_eq!(own, [true, false]);
    }

    fn ids_and_sides(events: &[(Event, bool)]) -> Vec<(String, bool)> {
        events
            .iter()
            .map(|(e, own)| {
                let id = match e {
                    Event::Message { id, .. } => id.clone(),
                    _ => "?".to_string(),
                };
                (id, *own)
            })
            .collect()
    }

    #[test]
    fn unknown_event_types_are_skipped_and_later_events_are_kept_in_order() {
        // Modelled on the desktop test
        // `unknown_event_types_are_skipped_and_still_move_the_cursor`.
        let body = r#"{"events":[
            {"type":"message","id":"m1","kind":"text","body":"一","createdAt":"2026-11-20T02:00:00.000Z"},
            {"type":"queue","id":"q1","position":1,"createdAt":"2026-11-20T02:00:01.000Z"},
            {"type":"message","id":"m2","kind":"text","body":"二","createdAt":"2026-11-20T02:00:02.000Z","from":"bro"},
            {"type":"poll","id":"p1","question":"?","createdAt":"2026-11-20T02:00:03.000Z"},
            {"type":"message","id":"bad"},
            {"type":"message","id":"m3","kind":"text","body":"三","createdAt":"2026-11-20T02:00:04.000Z"}
        ]}"#;
        let (base, seen) = fake_host("200 OK", body);
        let conn = Conn::new(&base, "t").unwrap();
        let events = conn.events("g1").unwrap();
        seen.join().unwrap();
        assert_eq!(
            ids_and_sides(&events),
            [
                ("m1".to_string(), true),
                // bro side right after the skipped `queue`
                ("m2".to_string(), false),
                // kept after the skipped `poll` and malformed message
                ("m3".to_string(), true),
            ],
            "known events kept in host order, sides paired with their own event"
        );
    }

    #[test]
    fn a_body_that_is_not_an_events_object_is_still_an_error() {
        for body in ["not json", r#"{"groups":[]}"#, r#"{"events":{}}"#, "[]"] {
            let err = decode_events_body(body).unwrap_err();
            assert!(!err.0.is_empty(), "{body}");
        }
        assert_eq!(decode_events_body(r#"{"events":[]}"#).unwrap(), []);
    }

    #[test]
    fn token_stays_out_of_debug_output() {
        let conn = Conn::new("http://127.0.0.1:1", "dummy-token-for-fixture-only").unwrap();
        assert!(!format!("{conn:?}").contains("dummy-token"));
    }

    #[test]
    fn saved_token_is_exactly_eight_bullets() {
        assert_eq!(TOKEN_MASK, "••••••••");
        assert_eq!(TOKEN_MASK.chars().count(), 8);
        assert_eq!(
            display_token(Some("dummy-token-for-fixture-only"), "", false),
            TOKEN_MASK
        );
        assert_eq!(
            token_for_connect(Some("dummy-token-for-fixture-only"), TOKEN_MASK, false),
            "dummy-token-for-fixture-only"
        );
        assert_eq!(token_for_connect(Some("saved"), "typed", true), "typed");
        let (draft, dirty) = edit_token(false, TOKEN_MASK);
        assert!(!dirty, "{draft}");
        let (draft, dirty) = edit_token(false, format!("{TOKEN_MASK}abc").as_str());
        assert!(dirty);
        assert_eq!(draft, "abc");
    }

    #[test]
    fn rows_put_active_sessions_first() {
        let g = |id: &str| Group {
            created_by: None,
            dm: false,
            id: id.into(),
            name: id.into(),
            tenant_id: "t".into(),
        };
        let u = |id: &str, n: u64| Unread {
            group_id: id.into(),
            read_at: None,
            unread: n,
            last_activity_at: None,
        };
        let rows = session_rows(&[g("a"), g("b"), g("c")], &[u("c", 2), u("a", 0)]);
        let ids: Vec<_> = rows.iter().map(|(g, n)| (g.id.as_str(), *n)).collect();
        assert_eq!(ids, [("c", 2), ("a", 0), ("b", 0)]);
    }

    #[test]
    fn can_manage_hides_on_a_dm_and_shows_for_creator_or_admin() {
        let group = |dm: bool, created: Option<&str>| Group {
            created_by: created.map(str::to_string),
            dm,
            id: "g1".into(),
            name: "g1".into(),
            tenant_id: "t".into(),
        };
        let me = |admin: bool| Me {
            id: "u1".into(),
            name: "Panda".into(),
            role: if admin {
                UserRole::Admin
            } else {
                UserRole::Member
            },
        };
        let member = me(false);
        assert!(
            !can_manage(Some(&member), &group(true, Some("u1"))),
            "DMs never show manage entries"
        );
        assert!(can_manage(Some(&member), &group(false, Some("u1"))));
        assert!(!can_manage(Some(&member), &group(false, Some("other"))));
        let admin = me(true);
        assert!(can_manage(Some(&admin), &group(false, Some("other"))));
        assert!(
            can_manage(Some(&admin), &group(false, None)),
            "old groups: admin only"
        );
        assert!(!can_manage(Some(&member), &group(false, None)));
    }

    #[test]
    fn v04_queue_and_handoff_decode_and_draw_nothing() {
        let body = r#"{"events":[
            {"type":"message","id":"m1","kind":"text","body":"一","createdAt":"2026-12-07T10:00:00.000Z"},
            {"type":"queue","id":"queue:m2","botId":"b1","botName":"Ada","messageId":"m2","state":"queued","position":2,"createdAt":"2026-12-07T10:00:01.000Z","updatedAt":"2026-12-07T10:00:01.000Z"},
            {"type":"handoff","id":"handoff:t1","via":"router","toBotId":"b2","toBotName":"Bob","taskId":"t1","state":"running","entryCount":1,"createdAt":"2026-12-07T10:00:02.000Z","updatedAt":"2026-12-07T10:00:02.000Z"},
            {"type":"message","id":"m3","kind":"text","body":"三","createdAt":"2026-12-07T10:00:03.000Z","from":"bro"}
        ]}"#;
        let events = decode_events_body(body).unwrap();
        assert_eq!(events.len(), 4, "v0.4 types decode, nothing skipped");
        assert!(matches!(events[1].0, Event::Queue { .. }));
        assert!(matches!(events[2].0, Event::Handoff { .. }));
        assert!(!events[3].1, "sides stay paired");
        let items = crate::chat::build(&events);
        assert_eq!(
            items.len(),
            3,
            "messages and queue card are drawn; handoff stays hidden"
        );
        assert!(matches!(items[0], crate::chat::ChatItem::Text { .. }));
        assert!(matches!(items[1], crate::chat::ChatItem::Queue(_)));
        assert!(matches!(items[2], crate::chat::ChatItem::Text { .. }));
    }
}
