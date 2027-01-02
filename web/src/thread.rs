//! Thread routing for the web thread panel.

use robroz_contract::Event;

/// Where an event is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThreadRoute {
    /// Main timeline.
    Timeline,
    /// Inside the thread panel rooted at this message.
    Thread(String),
}

fn thread_root_of(event: &Event) -> Option<&str> {
    match event {
        Event::Message { thread_root_id, .. } => thread_root_id.as_deref(),
        _ => None,
    }
}

pub fn event_id(event: &Event) -> Option<&str> {
    match event {
        Event::Message { id, .. } | Event::Delivery { id, .. } => Some(id),
        _ => None,
    }
}

/// Route an event: replies and thread cards go to their thread panel.
pub fn route_event(event: &Event) -> ThreadRoute {
    if let Event::Delivery { id, .. } = event {
        // Typed deliveries drop threadRootId; cards keep it in the raw store.
        return robroz_ui::cards::v0414::remembered(id)
            .and_then(|c| c.thread_root_id)
            .filter(|r| !r.is_empty())
            .or_else(|| DELIVERY_ROOTS.with(|m| m.borrow().get(id).cloned()))
            .map(ThreadRoute::Thread)
            .unwrap_or(ThreadRoute::Timeline);
    }
    match thread_root_of(event) {
        Some(root) if !root.is_empty() => ThreadRoute::Thread(root.to_owned()),
        _ => ThreadRoute::Timeline,
    }
}

/// Route a deep-linked event id using the group's loaded events.
/// A root message with replies opens its own thread; a reply opens its root's thread.
/// Unknown ids stay on the timeline.
pub fn route_deep_link_event(events: &[Event], event_id_wanted: &str) -> ThreadRoute {
    for event in events {
        if event_id(event) == Some(event_id_wanted) {
            return match route_event(event) {
                ThreadRoute::Thread(root) => ThreadRoute::Thread(root),
                ThreadRoute::Timeline => {
                    if matches!(event, Event::Message { thread_reply_count: Some(n), .. } if *n > 0)
                    {
                        ThreadRoute::Thread(event_id_wanted.to_owned())
                    } else {
                        ThreadRoute::Timeline
                    }
                }
            };
        }
    }
    ThreadRoute::Timeline
}

thread_local! {
    /// Plain deliveries in threads lose their root when decoded into the typed contract.
    static DELIVERY_ROOTS: std::cell::RefCell<std::collections::HashMap<String, String>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

pub fn remember_delivery_root(raw: &serde_json::Value) {
    if raw.get("type").and_then(|v| v.as_str()) != Some("delivery") {
        return;
    }
    let Some(id) = raw.get("id").and_then(|v| v.as_str()) else {
        return;
    };
    DELIVERY_ROOTS.with(|m| {
        let mut m = m.borrow_mut();
        match raw
            .get("threadRootId")
            .and_then(|v| v.as_str())
            .filter(|r| !r.is_empty())
        {
            Some(root) => {
                m.insert(id.to_owned(), root.to_owned());
            }
            None => {
                m.remove(id);
            }
        }
    });
}

/// A thread drawer to open, and the reply within it to reveal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeepLinkTarget {
    pub root: String,
    pub reply: Option<String>,
}

pub fn deep_link_target(events: &[Event], wanted: &str) -> Option<DeepLinkTarget> {
    let event = events.iter().find(|e| event_id(e) == Some(wanted))?;
    let plain_delivery = match event {
        Event::Delivery { id, .. } => DELIVERY_ROOTS.with(|m| m.borrow().get(id).cloned()),
        _ => None,
    };
    if let Some(root) = plain_delivery {
        return Some(DeepLinkTarget {
            root,
            reply: Some(wanted.to_owned()),
        });
    }
    match route_event(event) {
        ThreadRoute::Thread(root) => Some(DeepLinkTarget {
            root,
            reply: Some(wanted.to_owned()),
        }),
        ThreadRoute::Timeline => match route_deep_link_event(events, wanted) {
            ThreadRoute::Thread(root) => Some(DeepLinkTarget { root, reply: None }),
            ThreadRoute::Timeline => None,
        },
    }
}

pub type ThreadRoots = std::collections::HashMap<String, (u32, Option<String>)>;

fn short_time(t: &str) -> String {
    t.split('T')
        .nth(1)
        .and_then(|v| v.get(0..5))
        .unwrap_or(t)
        .to_owned()
}

fn created_at(event: &Event) -> Option<&str> {
    match event {
        Event::Message { created_at, .. } | Event::Delivery { created_at, .. } => Some(created_at),
        _ => None,
    }
}

/// Use the loaded thread's total count for the root in the main timeline.
pub fn sync_loaded_count(
    roots: &mut ThreadRoots,
    seen: &mut std::collections::HashSet<String>,
    drawer: &robroz_ui::cards::threads::ThreadDrawer,
) {
    let entry = roots
        .entry(drawer.root_message_id.clone())
        .or_insert((0, None));
    entry.0 = drawer.reply_count;
    if let Some(last) = drawer.events.last().and_then(created_at) {
        entry.1 = Some(short_time(last));
    } else if let Some(last) = drawer
        .root_message
        .as_ref()
        .and_then(|m| m.thread_last_reply_at.as_deref())
    {
        entry.1 = Some(short_time(last));
    }
    seen.extend(drawer.events.iter().filter_map(event_id).map(str::to_owned));
}

/// Count a streamed reply once. Re-pushed deliveries and repeated events
/// keep the same id and do not change the count.
pub fn count_streamed_reply(
    roots: &mut ThreadRoots,
    seen: &mut std::collections::HashSet<String>,
    root: &str,
    event: &Event,
) {
    let Some(id) = event_id(event) else { return };
    if !seen.insert(id.to_owned()) {
        return;
    }
    let entry = roots.entry(root.to_owned()).or_insert((0, None));
    entry.0 = entry.0.saturating_add(1);
    if let Some(at) = created_at(event) {
        entry.1 = Some(short_time(at));
    }
}

/// Reply count shown on a root message's thread entry.
pub fn reply_count(event: &Event) -> Option<(String, u32, Option<String>)> {
    match event {
        Event::Message {
            id,
            thread_root_id: None,
            thread_reply_count,
            thread_last_reply_at,
            ..
        } => Some((
            id.clone(),
            thread_reply_count.unwrap_or(0),
            thread_last_reply_at.as_deref().map(|t| {
                t.split('T')
                    .nth(1)
                    .and_then(|v| v.get(0..5))
                    .unwrap_or(t)
                    .to_owned()
            }),
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(v: serde_json::Value) -> Event {
        serde_json::from_value(v).unwrap()
    }

    fn msg(id: &str, root: Option<&str>) -> Event {
        let mut v = json!({"type":"message","id":id,"kind":"text","body":"hi","createdAt":"2026-12-30T05:00:00Z"});
        if let Some(r) = root {
            v["threadRootId"] = json!(r);
        }
        ev(v)
    }

    #[test]
    fn replies_route_to_their_thread() {
        assert_eq!(route_event(&msg("m1", None)), ThreadRoute::Timeline);
        assert_eq!(
            route_event(&msg("m2", Some("m1"))),
            ThreadRoute::Thread("m1".into())
        );
    }

    #[test]
    fn deep_link_event_routing() {
        let root = ev(
            json!({"type":"message","id":"m1","kind":"text","body":"hi","createdAt":"2026-12-30T05:00:00Z","threadReplyCount":1}),
        );
        let events = vec![root, msg("m2", Some("m1")), msg("m3", None)];
        assert_eq!(
            route_deep_link_event(&events, "m1"),
            ThreadRoute::Thread("m1".into())
        );
        assert_eq!(route_deep_link_event(&events, "m3"), ThreadRoute::Timeline);
        assert_eq!(
            route_deep_link_event(&events, "m2"),
            ThreadRoute::Thread("m1".into())
        );
        assert_eq!(
            route_deep_link_event(&events, "missing"),
            ThreadRoute::Timeline
        );
    }

    #[test]
    fn deep_link_reveals_only_thread_replies() {
        let body = json!({"events": [
            {"type":"message","id":"dl-root","kind":"text","body":"root","createdAt":"2026-12-30T05:00:00Z","threadReplyCount":3},
            {"type":"message","id":"dl-reply","kind":"text","body":"reply","createdAt":"2026-12-30T05:01:00Z","threadRootId":"dl-root"},
            {"type":"delivery","id":"dl-delivery","summary":"plain reply","path":"","briefing":false,"createdAt":"2026-12-30T05:02:00Z","threadRootId":"dl-root"},
            {"type":"delivery","id":"dl-card","summary":"选哪个？","path":"","briefing":false,"createdAt":"2026-12-30T05:03:00Z","threadRootId":"dl-root",
             "component":{"kind":"option_board","fallbackText":"选哪个？","botId":"bot-a","botName":"A","question":"选哪个？","multi":false,"options":[{"id":"a","label":"甲"}],"answer":null,"answeredAt":null,"answeredBy":null}},
            {"type":"message","id":"dl-main","kind":"text","body":"main","createdAt":"2026-12-30T05:04:00Z"}
        ]}).to_string();
        let events = crate::protocol::decode_events_lenient(&body).unwrap();
        assert_eq!(events.len(), 5);
        for reply in ["dl-reply", "dl-delivery", "dl-card"] {
            assert_eq!(
                deep_link_target(&events, reply),
                Some(DeepLinkTarget {
                    root: "dl-root".into(),
                    reply: Some(reply.into())
                }),
                "{reply}"
            );
        }
        assert_eq!(
            deep_link_target(&events, "dl-root"),
            Some(DeepLinkTarget {
                root: "dl-root".into(),
                reply: None
            })
        );
        assert_eq!(deep_link_target(&events, "dl-main"), None);
        assert_eq!(deep_link_target(&events, "missing"), None);
    }

    #[test]
    fn loaded_thread_updates_main_timeline_count() {
        let page = crate::protocol::decode_thread_page(
            &json!({
                "groupId":"g1",
                "rootMessage":{"id":"m-root","kind":"text","body":"root","createdAt":"2026-12-30T05:00:00Z"},
                "events":[
                    {"type":"message","id":"count-r1","kind":"text","body":"one","createdAt":"2026-12-30T05:01:00Z","threadRootId":"m-root"},
                    {"type":"message","id":"count-r2","kind":"text","body":"two","createdAt":"2026-12-30T05:02:00Z","threadRootId":"m-root"}
                ],
                "replyCount":11
            })
            .to_string(),
        )
        .unwrap();
        let mut drawer =
            robroz_ui::cards::threads::ThreadDrawer::open("g1".into(), "m-root".into());
        drawer.loaded(page.page, page.components);
        let mut roots = ThreadRoots::from([
            ("m-root".to_string(), (3, None)),
            ("other".to_string(), (1, None)),
        ]);
        let mut seen = std::collections::HashSet::new();
        sync_loaded_count(&mut roots, &mut seen, &drawer);
        assert_eq!(roots["m-root"], (11, Some("05:02".to_string())));
        assert_eq!(roots["other"], (1, None));
        count_streamed_reply(
            &mut roots,
            &mut seen,
            "m-root",
            &msg("count-r2", Some("m-root")),
        );
        assert_eq!(roots["m-root"].0, 11, "a reply already in the thread page");
    }

    #[test]
    fn streamed_replies_increment_main_timeline_count_once() {
        let mut roots = ThreadRoots::from([("m-root".to_string(), (3, None))]);
        let mut seen = std::collections::HashSet::new();
        let reply = msg("count-live-1", Some("m-root"));
        count_streamed_reply(&mut roots, &mut seen, "m-root", &reply);
        count_streamed_reply(&mut roots, &mut seen, "m-root", &reply);
        assert_eq!(roots["m-root"], (4, Some("05:00".to_string())));

        let raw = json!({"type":"delivery","id":"count-live-d1","summary":"reply","path":"","briefing":false,"createdAt":"2026-12-30T06:00:00Z","threadRootId":"m-root"});
        remember_delivery_root(&raw);
        let delivery = ev(raw);
        assert_eq!(route_event(&delivery), ThreadRoute::Thread("m-root".into()));
        count_streamed_reply(&mut roots, &mut seen, "m-root", &delivery);
        count_streamed_reply(&mut roots, &mut seen, "m-root", &delivery);
        assert_eq!(roots["m-root"], (5, Some("06:00".to_string())));

        count_streamed_reply(
            &mut roots,
            &mut seen,
            "new-root",
            &msg("count-live-2", Some("new-root")),
        );
        assert_eq!(roots["new-root"].0, 1);
    }

    fn dedup_card(id: &str, answered: bool) -> serde_json::Value {
        let summary = if answered {
            "选哪个？\n已选：甲"
        } else {
            "选哪个？"
        };
        json!({"type":"delivery","id":id,"summary":summary,"path":"","briefing":false,
            "createdAt":"2026-12-30T05:03:00Z","threadRootId":"m-root",
            "component":{"kind":"option_board","fallbackText":summary,"botId":"bot-a","botName":"A",
                "question":"选哪个？","multi":false,"options":[{"id":"a","label":"甲"}],
                "answer": if answered { json!(["a"]) } else { serde_json::Value::Null }}})
    }

    fn decode_stream(raw: serde_json::Value) -> Event {
        robroz_ui::cards::v0414::remember_raw(&raw);
        remember_delivery_root(&raw);
        ev(raw)
    }

    fn stream_raw(
        roots: &mut ThreadRoots,
        seen: &mut std::collections::HashSet<String>,
        event: Event,
    ) {
        match route_event(&event) {
            ThreadRoute::Thread(root) => count_streamed_reply(roots, seen, &root, &event),
            ThreadRoute::Timeline => panic!("expected a thread reply"),
        }
    }

    #[test]
    fn dedup_web_reposted_thread_card_adds_one_reply() {
        let mut roots = ThreadRoots::from([("m-root".to_string(), (3, None))]);
        let mut seen = std::collections::HashSet::new();
        stream_raw(
            &mut roots,
            &mut seen,
            decode_stream(dedup_card("web-dedup-card", false)),
        );
        assert_eq!(roots["m-root"].0, 4);
        stream_raw(
            &mut roots,
            &mut seen,
            decode_stream(dedup_card("web-dedup-card", true)),
        );
        assert_eq!(roots["m-root"].0, 4);
    }

    #[test]
    fn dedup_web_replayed_stream_message_adds_one_reply() {
        let mut roots = ThreadRoots::from([("m-root".to_string(), (3, None))]);
        let mut seen = std::collections::HashSet::new();
        let reply = msg("web-dedup-message", Some("m-root"));
        stream_raw(&mut roots, &mut seen, reply.clone());
        assert_eq!(roots["m-root"].0, 4);
        stream_raw(&mut roots, &mut seen, reply);
        assert_eq!(roots["m-root"].0, 4);
    }

    #[test]
    fn dedup_web_loaded_thread_reply_is_not_counted_again() {
        let message = json!({"type":"message","id":"web-dedup-loaded","kind":"text","body":"reply",
            "createdAt":"2026-12-30T05:01:00Z","threadRootId":"m-root"});
        let card = dedup_card("web-dedup-loaded-card", false);
        let load = |events: Vec<serde_json::Value>| {
            let count = events.len();
            let page = crate::protocol::decode_thread_page(&json!({
                "groupId":"g1",
                "rootMessage":{"id":"m-root","kind":"text","body":"root","createdAt":"2026-12-30T05:00:00Z"},
                "events":events,"replyCount":count
            }).to_string()).unwrap();
            let mut drawer =
                robroz_ui::cards::threads::ThreadDrawer::open("g1".into(), "m-root".into());
            drawer.loaded(page.page, page.components);
            drawer
        };
        let mut roots = ThreadRoots::new();
        let mut seen = std::collections::HashSet::new();
        sync_loaded_count(
            &mut roots,
            &mut seen,
            &load(vec![message.clone(), card.clone()]),
        );
        assert_eq!(roots["m-root"].0, 2);
        stream_raw(&mut roots, &mut seen, decode_stream(message.clone()));
        stream_raw(
            &mut roots,
            &mut seen,
            decode_stream(dedup_card("web-dedup-loaded-card", true)),
        );
        assert_eq!(roots["m-root"].0, 2);

        let next = msg("web-dedup-next", Some("m-root"));
        stream_raw(&mut roots, &mut seen, next.clone());
        assert_eq!(roots["m-root"].0, 3);
        let next_json = json!({"type":"message","id":"web-dedup-next","kind":"text","body":"hi",
            "createdAt":"2026-12-30T05:00:00Z","threadRootId":"m-root"});
        sync_loaded_count(&mut roots, &mut seen, &load(vec![message, card, next_json]));
        stream_raw(&mut roots, &mut seen, next);
        assert_eq!(roots["m-root"].0, 3);
    }

    #[test]
    fn thread_page_decodes_cards() {
        let body = json!({
            "groupId": "g1",
            "rootMessage": {"id":"m1","kind":"text","body":"root","createdAt":"2026-12-30T05:00:00Z"},
            "events": [
                {"type":"delivery","id":"d1","groupId":"g1","taskId":"t1","broId":"b1","botName":"Ada","summary":"选哪个？","path":"","briefing":false,"createdAt":"2026-12-30T05:01:00Z","threadRootId":"m1",
                 "component":{"kind":"option_board","fallbackText":"选哪个？","botId":"bot-a","botName":"A","question":"选哪个？","multi":false,"options":[{"id":"a","label":"甲"},{"id":"b","label":"乙"}],"answer":null,"answeredAt":null,"answeredBy":null}}
            ],
            "replyCount": 1
        })
        .to_string();
        let page = crate::protocol::decode_thread_page(&body).unwrap();
        assert_eq!(page.page.events.len(), 1);
        assert_eq!(page.components.len(), 1);
        assert_eq!(page.components[0].thread_root_id.as_deref(), Some("m1"));
    }
}
