//! Web Push payload parsing, notification text and deep links.
//!
//! Mirrors `web/sw.js` so the behaviour can be tested natively. The service
//! worker is the runtime implementation; keep both in sync.

use robroz_contract::v0415::{PushKind, PUSH_ID_MAX, PUSH_PAYLOAD_VERSION};
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushNotice {
    pub kind: PushKind,
    pub title: String,
    pub group_name: String,
    pub group_id: String,
    pub event_id: Option<String>,
}

#[derive(Deserialize)]
struct RawPayload {
    v: Option<u8>,
    kind: Option<String>,
    title: Option<String>,
    #[serde(rename = "groupName")]
    group_name: Option<String>,
    #[serde(rename = "groupId")]
    group_id: Option<String>,
    #[serde(rename = "eventId")]
    event_id: Option<String>,
}

pub fn parse_kind(kind: &str) -> Option<PushKind> {
    match kind {
        "approval_needed" => Some(PushKind::ApprovalNeeded),
        "delegation_approval" => Some(PushKind::DelegationApproval),
        "option_board" => Some(PushKind::OptionBoard),
        "delivery" => Some(PushKind::Delivery),
        _ => None,
    }
}

pub fn kind_code(kind: PushKind) -> &'static str {
    match kind {
        PushKind::ApprovalNeeded => "approval_needed",
        PushKind::DelegationApproval => "delegation_approval",
        PushKind::OptionBoard => "option_board",
        PushKind::Delivery => "delivery",
    }
}

/// 1 to 128 bytes of ASCII letters, digits, `-`, `_`, `:` or `.`.
pub fn valid_push_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= PUSH_ID_MAX
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':' | b'.'))
}

/// Parse the decrypted push payload. `None` when it is not a v1 payload of a known kind.
pub fn parse_push_payload(bytes: &[u8]) -> Option<PushNotice> {
    let raw: RawPayload = serde_json::from_slice(bytes).ok()?;
    if raw.v? != PUSH_PAYLOAD_VERSION {
        return None;
    }
    let kind = parse_kind(raw.kind.as_deref()?)?;
    let group_id = raw.group_id?;
    if !valid_push_id(&group_id) {
        return None;
    }
    let event_id = match raw.event_id {
        Some(id) => {
            if !valid_push_id(&id) {
                return None;
            }
            Some(id)
        }
        None => None,
    };
    Some(PushNotice {
        kind,
        title: raw.title.unwrap_or_default().trim().to_owned(),
        group_name: raw.group_name.unwrap_or_default().trim().to_owned(),
        group_id,
        event_id,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushLang {
    Zh,
    En,
}

/// zh when any preferred language is Chinese, en when English comes first, else zh.
pub fn push_lang(languages: &[&str]) -> PushLang {
    for lang in languages {
        let l = lang.to_ascii_lowercase();
        if l.starts_with("zh") {
            return PushLang::Zh;
        }
        if l.starts_with("en") {
            return PushLang::En;
        }
    }
    PushLang::Zh
}

pub fn kind_text(kind: PushKind, lang: PushLang) -> &'static str {
    match (kind, lang) {
        (PushKind::ApprovalNeeded, PushLang::Zh) => "需要你审批",
        (PushKind::DelegationApproval, PushLang::Zh) => "委派任务需要你审批",
        (PushKind::OptionBoard, PushLang::Zh) => "选项板等待你选择",
        (PushKind::Delivery, PushLang::Zh) => "有新的回复",
        (PushKind::ApprovalNeeded, PushLang::En) => "Needs your approval",
        (PushKind::DelegationApproval, PushLang::En) => "Delegated task needs your approval",
        (PushKind::OptionBoard, PushLang::En) => "Option board waiting for your choice",
        (PushKind::Delivery, PushLang::En) => "New reply",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationText {
    pub title: String,
    pub body: String,
    pub tag: String,
}

pub fn notification_text(notice: &PushNotice, lang: PushLang) -> NotificationText {
    let kind = kind_text(notice.kind, lang);
    let zh = kind_text(notice.kind, PushLang::Zh);
    let mut title = if notice.title.is_empty() {
        kind.to_owned()
    } else {
        notice.title.clone()
    };
    if lang == PushLang::En && (notice.title.is_empty() || notice.title == zh) {
        title = kind.to_owned();
    }
    let group = if notice.group_name.is_empty() {
        match lang {
            PushLang::Zh => "群组",
            PushLang::En => "Group",
        }
    } else {
        notice.group_name.as_str()
    };
    NotificationText {
        title,
        body: format!("{group} · {kind}"),
        tag: format!("robroz:{}:{}", notice.group_id, kind_code(notice.kind)),
    }
}

fn encode_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `/?group=<id>&event=<id>`, the URL the service worker opens on click.
pub fn deep_link(group_id: &str, event_id: Option<&str>) -> String {
    let mut url = format!("/?group={}", encode_component(group_id));
    if let Some(event) = event_id {
        url.push_str("&event=");
        url.push_str(&encode_component(event));
    }
    url
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeepLink {
    pub group_id: String,
    pub event_id: Option<String>,
}

/// Read `group` and `event` from a query string (`?a=b` or `a=b`).
pub fn parse_deep_link(search: &str) -> Option<DeepLink> {
    let search = search.strip_prefix('?').unwrap_or(search);
    let mut group = None;
    let mut event = None;
    for pair in search.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let v = percent_decode(v);
        match k {
            "group" if valid_push_id(&v) => group = Some(v),
            "event" if valid_push_id(&v) => event = Some(v),
            _ => {}
        }
    }
    group.map(|group_id| DeepLink { group_id, event_id: event })
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: &str = r#"{"v":1,"kind":"approval_needed","title":"需要你审批","groupName":"项目组","groupId":"g-1","eventId":"e-9"}"#;

    #[test]
    fn parses_v1_payload() {
        let n = parse_push_payload(FULL.as_bytes()).unwrap();
        assert_eq!(n.kind, PushKind::ApprovalNeeded);
        assert_eq!(n.group_name, "项目组");
        assert_eq!(n.group_id, "g-1");
        assert_eq!(n.event_id.as_deref(), Some("e-9"));
    }

    #[test]
    fn event_id_is_optional() {
        let n = parse_push_payload(
            br#"{"v":1,"kind":"delivery","title":"x","groupName":"g","groupId":"g1"}"#,
        )
        .unwrap();
        assert_eq!(n.event_id, None);
    }

    #[test]
    fn rejects_bad_payloads() {
        for bad in [
            "not json",
            r#"{"v":2,"kind":"delivery","groupId":"g"}"#,
            r#"{"v":1,"kind":"other","groupId":"g"}"#,
            r#"{"v":1,"kind":"delivery"}"#,
            r#"{"v":1,"kind":"delivery","groupId":"bad id"}"#,
            r#"{"v":1,"kind":"delivery","groupId":"g","eventId":"../x"}"#,
            "[]",
        ] {
            assert!(parse_push_payload(bad.as_bytes()).is_none(), "{bad}");
        }
    }

    #[test]
    fn notification_text_zh_and_en() {
        let n = parse_push_payload(FULL.as_bytes()).unwrap();
        let zh = notification_text(&n, PushLang::Zh);
        assert_eq!(zh.title, "需要你审批");
        assert_eq!(zh.body, "项目组 · 需要你审批");
        assert_eq!(zh.tag, "robroz:g-1:approval_needed");
        let en = notification_text(&n, PushLang::En);
        assert_eq!(en.title, "Needs your approval");
        assert_eq!(en.body, "项目组 · Needs your approval");
        assert_eq!(en.tag, zh.tag);
    }

    #[test]
    fn every_kind_has_text() {
        for (code, zh, en) in [
            ("approval_needed", "需要你审批", "Needs your approval"),
            ("delegation_approval", "委派任务需要你审批", "Delegated task needs your approval"),
            ("option_board", "选项板等待你选择", "Option board waiting for your choice"),
            ("delivery", "有新的回复", "New reply"),
        ] {
            let k = parse_kind(code).unwrap();
            assert_eq!(kind_text(k, PushLang::Zh), zh);
            assert_eq!(kind_text(k, PushLang::En), en);
            assert_eq!(k.title(), zh);
        }
    }

    #[test]
    fn language_choice() {
        assert_eq!(push_lang(&["zh-CN", "en"]), PushLang::Zh);
        assert_eq!(push_lang(&["en-US", "zh"]), PushLang::En);
        assert_eq!(push_lang(&["fr"]), PushLang::Zh);
        assert_eq!(push_lang(&[]), PushLang::Zh);
    }

    #[test]
    fn deep_link_round_trip() {
        let url = deep_link("g:1", Some("e.2"));
        assert_eq!(url, "/?group=g%3A1&event=e.2");
        let link = parse_deep_link(&url[1..]).unwrap();
        assert_eq!(link.group_id, "g:1");
        assert_eq!(link.event_id.as_deref(), Some("e.2"));
        assert!(parse_deep_link("?theme=dark").is_none());
        assert!(parse_deep_link("?group=bad%20id").is_none());
    }
}
