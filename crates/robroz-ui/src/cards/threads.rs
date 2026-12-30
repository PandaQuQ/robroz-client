//! Wave 2 P1-1: group chat topic threads state (`contract-v0.4.5`).

use robroz_contract::{Event, Message, ThreadEvents};

use crate::i18n::Key;

pub const TITLE: Key = Key::ThreadTitle;
pub const REPLY_ACTION: Key = Key::ThreadReplyAction;
pub const REPLY_COUNT_ONE: Key = Key::ThreadReplyCountOne;
pub const REPLY_COUNT_MANY: Key = Key::ThreadReplyCountMany;
pub const COMPOSER_PLACEHOLDER: Key = Key::ThreadComposerPlaceholder;
pub const EMPTY: Key = Key::ThreadEmpty;

/// Format the reply-count label (`1 reply` / `{0} replies`, `1 条回复` / `{0} 条回复`).
pub fn format_reply_count(count: u32) -> String {
    if count == 1 {
        REPLY_COUNT_ONE.as_str().to_string()
    } else {
        REPLY_COUNT_MANY.fill(&[&count])
    }
}

#[derive(Debug, Clone)]
pub struct ThreadDrawer {
    pub group_id: String,
    pub root_message_id: String,
    pub root_message: Option<Message>,
    pub events: Vec<Event>,
    /// v0.4.14 cards among `events`, kept so the drawer can borrow them.
    pub components: Vec<crate::cards::v0414::ComponentCard>,
    pub reply_count: u32,
    pub draft: String,
    pub loading: bool,
    pub sending: bool,
    pub error: Option<String>,
    pub root_expanded: bool,
    /// Web deep link: reply to reveal once the thread has loaded.
    pub pending_focus: Option<String>,
    /// Web deep link: reply currently highlighted.
    pub highlighted_reply: Option<String>,
}

impl ThreadDrawer {
    pub fn open(group_id: String, root_message_id: String) -> Self {
        Self {
            group_id,
            root_message_id,
            root_message: None,
            events: Vec::new(),
            components: Vec::new(),
            reply_count: 0,
            draft: String::new(),
            loading: true,
            sending: false,
            error: None,
            root_expanded: false,
            pending_focus: None,
            highlighted_reply: None,
        }
    }

    pub fn loaded(
        &mut self,
        page: ThreadEvents,
        components: Vec<crate::cards::v0414::ComponentCard>,
    ) {
        self.root_message = Some(page.root_message);
        self.events = page.events;
        self.components = components;
        self.reply_count = page.reply_count;
        self.loading = false;
        self.error = None;
    }

    /// v0.4.14: applies a re-pushed delivery to this thread in place.
    /// `card` is the decoded component carried with that delivery, if any.
    pub fn apply_delivery(
        &mut self,
        event: &Event,
        card: Option<crate::cards::v0414::ComponentCard>,
    ) {
        let Event::Delivery { id, .. } = event else {
            return;
        };
        let Some(slot) = self
            .events
            .iter_mut()
            .find(|ev| matches!(ev, Event::Delivery { id: other, .. } if other == id))
        else {
            return;
        };
        *slot = event.clone();
        match card {
            Some(card) => {
                if let Some(existing) = self.components.iter_mut().find(|c| c.id == card.id) {
                    *existing = card;
                } else {
                    self.components.push(card);
                }
            }
            None => self.components.retain(|c| &c.id != id),
        }
    }

    pub fn failed(&mut self, reason: String) {
        self.loading = false;
        self.sending = false;
        self.error = Some(reason);
    }

    pub fn can_send(&self) -> bool {
        !self.sending && !self.draft.trim().is_empty()
    }

    pub fn take_draft(&mut self) -> Option<String> {
        let trimmed = self.draft.trim().to_string();
        if trimmed.is_empty() || self.sending {
            return None;
        }
        self.sending = true;
        self.error = None;
        Some(trimmed)
    }

    pub fn sent(&mut self, msg: Message) {
        self.sending = false;
        self.draft.clear();
        self.reply_count = self.reply_count.saturating_add(1);
        self.events.push(Event::Message {
            id: msg.id,
            kind: msg.kind,
            body: msg.body,
            created_at: msg.created_at,
            author_user_id: msg.author_user_id,
            author_name: msg.author_name,
            thread_root_id: msg.thread_root_id,
            thread_reply_count: msg.thread_reply_count,
            thread_last_reply_at: msg.thread_last_reply_at,
            images: msg.images,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use robroz_contract::MessageKind;

    fn sample_msg(id: &str, body: &str, root: Option<&str>) -> Message {
        Message {
            id: id.into(),
            kind: MessageKind::Text,
            body: body.into(),
            created_at: "2026-12-24T20:30:00Z".into(),
            author_user_id: None,
            author_name: None,
            thread_root_id: root.map(str::to_string),
            thread_reply_count: None,
            thread_last_reply_at: None,
            images: None,
        }
    }

    #[test]
    fn thread_drawer_lifecycle_and_independent_draft() {
        let mut drawer = ThreadDrawer::open("g-1".into(), "m-root".into());
        assert!(drawer.loading);
        assert!(!drawer.can_send());

        drawer.loaded(
            ThreadEvents {
                group_id: "g-1".into(),
                root_message: sample_msg("m-root", "Root topic", None),
                events: Vec::new(),
                reply_count: 0,
                next_cursor: None,
            },
            Vec::new(),
        );
        assert!(!drawer.loading);
        assert_eq!(drawer.reply_count, 0);

        drawer.draft = "  Follow up  ".into();
        assert!(drawer.can_send());
        let body = drawer.take_draft().unwrap();
        assert_eq!(body, "Follow up");
        assert!(drawer.sending);

        drawer.sent(sample_msg("m-r1", "Follow up", Some("m-root")));
        assert!(!drawer.sending);
        assert!(drawer.draft.is_empty());
        assert_eq!(drawer.reply_count, 1);
        assert_eq!(drawer.events.len(), 1);
    }
}
