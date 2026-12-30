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
    group.map(|group_id| DeepLink {
        group_id,
        event_id: event,
    })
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
            (
                "delegation_approval",
                "委派任务需要你审批",
                "Delegated task needs your approval",
            ),
            (
                "option_board",
                "选项板等待你选择",
                "Option board waiting for your choice",
            ),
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

// ---------------------------------------------------------------------------
// Push settings: environment decision, subscription API and error mapping.
// ---------------------------------------------------------------------------

/// Friendly browser name for a push endpoint host, including the redacted
/// hosts returned by the subscription list.
pub fn browser_for_endpoint_host(host: &str) -> String {
    let h = host.to_ascii_lowercase();
    let under = |domain: &str| {
        h.strip_suffix(domain)
            .is_some_and(|prefix| prefix.len() > 1 && prefix.ends_with('.'))
    };
    if under("googleapis.com") {
        "Chrome".into()
    } else if under("mozilla.com") {
        "Firefox".into()
    } else if under("push.apple.com") || h == "***.apple.com" {
        // The contract redacts every host to its last two labels.
        "Safari".into()
    } else if under("notify.windows.com") || h == "***.windows.com" {
        "Edge".into()
    } else {
        host.to_string()
    }
}

pub fn os_from_navigator(
    user_agent: &str,
    platform: &str,
    max_touch_points: u32,
) -> Option<&'static str> {
    if is_ios(user_agent, platform, max_touch_points) {
        return Some("iOS");
    }
    let s = format!("{} {}", user_agent, platform).to_ascii_lowercase();
    if s.contains("android") {
        Some("Android")
    } else if s.contains("windows") || s.contains("win32") || s.contains("win64") {
        Some("Windows")
    } else if s.contains("cros") {
        Some("ChromeOS")
    } else if s.contains("macintosh") || s.contains("mac os") || s.contains("macintel") {
        Some("macOS")
    } else if s.contains("linux") {
        Some("Linux")
    } else {
        None
    }
}

pub fn device_name(host: &str, current: bool, current_os: Option<&str>) -> String {
    let browser = browser_for_endpoint_host(host);
    match current_os.filter(|_| current) {
        Some(os) => format!("{} · {}", browser, os),
        None => browser,
    }
}

#[cfg(test)]
mod device_name_tests {
    use super::*;

    #[test]
    fn maps_endpoint_hosts_to_browsers() {
        for (host, expected) in [
            ("fcm.googleapis.com", "Chrome"),
            ("other.googleapis.com", "Chrome"),
            ("***.googleapis.com", "Chrome"),
            ("FCM.GOOGLEAPIS.COM", "Chrome"),
            ("updates.push.services.mozilla.com", "Firefox"),
            ("push.mozilla.com", "Firefox"),
            ("***.mozilla.com", "Firefox"),
            ("web.push.apple.com", "Safari"),
            ("wns2-par02p.notify.windows.com", "Edge"),
            ("push.example.com", "push.example.com"),
            ("***.example.com", "***.example.com"),
            ("evilgoogleapis.com", "evilgoogleapis.com"),
            (
                "fcm.googleapis.com.example.com",
                "fcm.googleapis.com.example.com",
            ),
            ("apple.com", "apple.com"),
            ("www.apple.com", "www.apple.com"),
            ("www.windows.com", "www.windows.com"),
            ("", ""),
        ] {
            assert_eq!(browser_for_endpoint_host(host), expected, "{host}");
        }
    }

    #[test]
    fn maps_contract_redacted_hosts() {
        for (endpoint, expected) in [
            ("https://fcm.googleapis.com/fcm/send/fake", "Chrome"),
            (
                "https://updates.push.services.mozilla.com/wpush/v2/fake",
                "Firefox",
            ),
            ("https://web.push.apple.com/fake", "Safari"),
            (
                "https://wns2-par02p.notify.windows.com/w/?token=fake",
                "Edge",
            ),
            ("https://push.example.com/fake", "***.example.com"),
        ] {
            let host = robroz_contract::v0415::push_redacted_endpoint_host(endpoint).unwrap();
            assert_eq!(browser_for_endpoint_host(&host), expected, "{endpoint}");
        }
    }

    #[test]
    fn adds_os_only_to_current_device() {
        let mac = os_from_navigator(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)",
            "MacIntel",
            0,
        );
        assert_eq!(mac, Some("macOS"));
        assert_eq!(
            device_name("***.googleapis.com", true, mac),
            "Chrome · macOS"
        );
        assert_eq!(device_name("***.googleapis.com", false, mac), "Chrome");
        assert_eq!(device_name("***.googleapis.com", true, None), "Chrome");
        assert_eq!(
            os_from_navigator(
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15)",
                "MacIntel",
                5
            ),
            Some("iOS")
        );
        assert_eq!(
            os_from_navigator(
                "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X)",
                "iPhone",
                5
            ),
            Some("iOS")
        );
        assert_eq!(
            os_from_navigator("Mozilla/5.0 (Linux; Android 14)", "Linux armv8l", 5),
            Some("Android")
        );
        assert_eq!(
            os_from_navigator("Mozilla/5.0 (Windows NT 10.0; Win64; x64)", "Win32", 0),
            Some("Windows")
        );
        assert_eq!(
            os_from_navigator("Mozilla/5.0 (X11; Linux x86_64)", "Linux x86_64", 0),
            Some("Linux")
        );
        assert_eq!(os_from_navigator("", "", 0), None);
    }
}

/// What the 「通知」 section shows for this browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushSupport {
    /// Service worker, PushManager and Notification are all available.
    Supported,
    /// The browser lacks push (or the page is not a secure context).
    Unsupported,
    /// iOS/iPadOS Safari in a normal tab: push only works once installed.
    IosNeedsInstall,
}

/// Decide from browser facts. `ios` covers iPhone/iPad, including iPadOS
/// desktop-class Safari (`Macintosh` UA with touch). `standalone` is
/// `navigator.standalone === true` or `display-mode: standalone`.
pub fn push_support(ios: bool, standalone: bool, apis_available: bool) -> PushSupport {
    if ios && !standalone {
        return PushSupport::IosNeedsInstall;
    }
    if apis_available {
        PushSupport::Supported
    } else {
        PushSupport::Unsupported
    }
}

pub fn is_ios(user_agent: &str, platform: &str, max_touch_points: u32) -> bool {
    let ua = user_agent.to_ascii_lowercase();
    if ua.contains("iphone") || ua.contains("ipad") || ua.contains("ipod") {
        return true;
    }
    // iPadOS 13+ reports itself as a Mac; only iPads have multi-touch there.
    (platform == "MacIntel" || ua.contains("macintosh")) && max_touch_points > 1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Permission {
    #[default]
    Default,
    Granted,
    Denied,
}

pub fn parse_permission(value: &str) -> Permission {
    match value {
        "granted" => Permission::Granted,
        "denied" => Permission::Denied,
        _ => Permission::Default,
    }
}

/// Friendly failure shown in the 「通知」 section. Never carries backend text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushFailure {
    SignedOut,
    NoUserRecord,
    OwnedByOtherUser,
    LimitReached,
    Rejected,
    NotFound,
    Network,
    Browser,
}

impl PushFailure {
    pub fn text(self, zh: bool) -> &'static str {
        match (self, zh) {
            (Self::SignedOut, true) => "登录已失效，请重新连接",
            (Self::SignedOut, false) => "Your sign-in expired. Connect again.",
            (Self::NoUserRecord, true) => "当前账号暂时不能开启通知",
            (Self::NoUserRecord, false) => "This account can't turn on notifications right now.",
            (Self::OwnedByOtherUser, true) => "这台设备的通知已绑定其他账号，请关闭后重新开启",
            (Self::OwnedByOtherUser, false) => {
                "Notifications on this device belong to another account. Turn them off and on again."
            }
            (Self::LimitReached, true) => "已登记的设备太多，请先移除一台",
            (Self::LimitReached, false) => "Too many registered devices. Remove one first.",
            (Self::Rejected, true) => "没能更新通知设置，请稍后再试",
            (Self::Rejected, false) => "Couldn't update notifications. Try again later.",
            (Self::NotFound, true) => "这台设备已经不在列表里了",
            (Self::NotFound, false) => "That device is no longer listed.",
            (Self::Network, true) => "网络连接失败，请检查网络后重试",
            (Self::Network, false) => "Network error. Check your connection and try again.",
            (Self::Browser, true) => "浏览器没能完成订阅，请稍后再试",
            (Self::Browser, false) => "The browser couldn't finish subscribing. Try again later.",
        }
    }
}

/// Map a subscription API failure (HTTP status and error `code`) to a friendly
/// failure. The backend message and requestId are never used.
pub fn map_subscription_error(status: Option<u16>, code: Option<&str>) -> PushFailure {
    let Some(status) = status else {
        return PushFailure::Network;
    };
    match (status, code.unwrap_or("")) {
        (401, _) => PushFailure::SignedOut,
        (403, "push_user_record_missing") => PushFailure::NoUserRecord,
        (403, _) => PushFailure::SignedOut,
        (409, "push_subscription_conflict") => PushFailure::OwnedByOtherUser,
        (409, "push_subscription_limit_reached") => PushFailure::LimitReached,
        (404, _) => PushFailure::NotFound,
        _ => PushFailure::Rejected,
    }
}

/// Decode unpadded or padded base64url (the VAPID public key).
pub fn decode_base64url(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits = 0;
    for c in input.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            b'=' => break,
            _ => return None,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod settings_tests {
    use super::*;

    #[test]
    fn ios_hint_decision() {
        assert!(is_ios(
            "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X)",
            "iPhone",
            5
        ));
        assert!(is_ios(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15)",
            "MacIntel",
            5
        ));
        assert!(!is_ios(
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15)",
            "MacIntel",
            0
        ));
        assert!(!is_ios(
            "Mozilla/5.0 (Linux; Android 14)",
            "Linux armv8l",
            5
        ));

        // iOS Safari tab: hint, even if PushManager is missing there.
        assert_eq!(
            push_support(true, false, false),
            PushSupport::IosNeedsInstall
        );
        assert_eq!(
            push_support(true, false, true),
            PushSupport::IosNeedsInstall
        );
        // Installed to the home screen.
        assert_eq!(push_support(true, true, true), PushSupport::Supported);
        assert_eq!(push_support(true, true, false), PushSupport::Unsupported);
        // Other browsers.
        assert_eq!(push_support(false, false, true), PushSupport::Supported);
        assert_eq!(push_support(false, false, false), PushSupport::Unsupported);
    }

    #[test]
    fn subscription_error_mapping() {
        assert_eq!(
            map_subscription_error(Some(401), Some("token_rejected")),
            PushFailure::SignedOut
        );
        assert_eq!(
            map_subscription_error(Some(403), Some("push_user_record_missing")),
            PushFailure::NoUserRecord
        );
        assert_eq!(
            map_subscription_error(Some(409), Some("push_subscription_conflict")),
            PushFailure::OwnedByOtherUser
        );
        assert_eq!(
            map_subscription_error(Some(409), Some("push_subscription_limit_reached")),
            PushFailure::LimitReached
        );
        assert_eq!(
            map_subscription_error(Some(404), Some("push_subscription_not_found")),
            PushFailure::NotFound
        );
        assert_eq!(
            map_subscription_error(Some(400), Some("push_keys_invalid")),
            PushFailure::Rejected
        );
        assert_eq!(
            map_subscription_error(Some(500), None),
            PushFailure::Rejected
        );
        assert_eq!(map_subscription_error(None, None), PushFailure::Network);
        for f in [
            PushFailure::SignedOut,
            PushFailure::Rejected,
            PushFailure::Network,
        ] {
            assert!(!f.text(true).contains('_'));
            assert!(!f.text(false).contains("requestId"));
        }
    }

    #[test]
    fn base64url_decodes_vapid_key() {
        let key = decode_base64url("BAAB_v8").unwrap();
        assert_eq!(key, vec![4, 0, 1, 254, 255]);
        assert!(decode_base64url("abc$").is_none());
    }

    #[test]
    fn permission_parsing() {
        assert_eq!(parse_permission("denied"), Permission::Denied);
        assert_eq!(parse_permission("granted"), Permission::Granted);
        assert_eq!(parse_permission("default"), Permission::Default);
    }
}
