//! Contract v0.4.14 in-chat components: the gallery and the option board.
//!
//! A card arrives as an ordinary `delivery` event with an additive
//! `component` field. [`read_card`] reads it from the raw event JSON with the
//! contract's `component_of`. Anything unusable renders the delivery
//! `summary` as before.

use std::collections::HashMap;

use robroz_contract::v0414::{
    component_of, Component, ComponentRead, GalleryItem, OptionBoardOption,
    FOLLOW_UP_SKIPPED_BRO_PAUSED,
};
use serde_json::Value;

use crate::i18n::{self, Key};

/// One decoded v0.4.14 card, keyed by the delivery event id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentCard {
    pub id: String,
    /// The bro that posted the card. Only its owner may answer a board.
    pub bot_id: String,
    pub bot_name: String,
    pub created_at: String,
    /// Set when the card is a reply in a thread.
    pub thread_root_id: Option<String>,
    /// `followUpSkipped` from the event, e.g. `"bro_paused"`.
    pub follow_up_skipped: Option<String>,
    pub body: ComponentBody,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComponentBody {
    Gallery {
        title: Option<String>,
        items: Vec<GalleryItem>,
    },
    OptionBoard {
        question: String,
        options: Vec<OptionBoardOption>,
        multi: bool,
        /// Chosen option ids, `None` until answered.
        answer: Option<Vec<String>>,
    },
}

/// Reads a card from one raw event. `None` when the event has no usable
/// component, so the caller renders the event as before (plain `summary`).
pub fn read_card(raw: &Value) -> Option<ComponentCard> {
    let ComponentRead::Card(card) = component_of(raw) else {
        return None;
    };
    let id = raw.get("id").and_then(Value::as_str)?.to_string();
    let s = |k: &str| raw.get(k).and_then(Value::as_str).map(str::to_string);
    let top_bot_name = s("botName");
    let bot_id = card.bot_id().unwrap_or_default().to_string();
    let (bot_name, body) = match *card {
        Component::Gallery {
            bot_name,
            title,
            items,
            ..
        } => (bot_name, ComponentBody::Gallery { title, items }),
        Component::OptionBoard {
            bot_name,
            question,
            options,
            multi,
            answer,
            ..
        } => (
            bot_name,
            ComponentBody::OptionBoard {
                question,
                options,
                multi,
                answer,
            },
        ),
        Component::Unknown => return None,
    };
    Some(ComponentCard {
        id,
        bot_id,
        bot_name: top_bot_name.unwrap_or(bot_name),
        created_at: s("createdAt").unwrap_or_default(),
        thread_root_id: s("threadRootId"),
        follow_up_skipped: s("followUpSkipped"),
        body,
    })
}

thread_local! {
    static SEEN: std::cell::RefCell<ComponentBook> = std::cell::RefCell::new(ComponentBook::default());
}

/// Records a card from raw event JSON for views that only get the typed
/// event (thread drawers). Returns the card when there is one.
pub fn remember_raw(raw: &Value) -> Option<ComponentCard> {
    let card = read_card(raw)?;
    SEEN.with(|b| b.borrow_mut().cards.insert(card.id.clone(), card.clone()));
    Some(card)
}

/// Card last remembered for this event id.
pub fn remembered(id: &str) -> Option<ComponentCard> {
    SEEN.with(|b| b.borrow().get(id).cloned())
}

/// The thread a raw event belongs to, if it is a thread reply.
pub fn thread_root_of(raw: &Value) -> Option<String> {
    raw.get("threadRootId")
        .and_then(Value::as_str)
        .map(str::to_string)
}

impl ComponentCard {
    pub fn is_answered(&self) -> bool {
        matches!(
            &self.body,
            ComponentBody::OptionBoard {
                answer: Some(_),
                ..
            }
        )
    }

    pub fn is_multi(&self) -> bool {
        matches!(&self.body, ComponentBody::OptionBoard { multi: true, .. })
    }

    /// Labels of the chosen options, in answer order.
    pub fn chosen_labels(&self) -> Vec<String> {
        match &self.body {
            ComponentBody::OptionBoard {
                options,
                answer: Some(answer),
                ..
            } => answer
                .iter()
                .filter_map(|id| options.iter().find(|o| &o.id == id))
                .map(|o| o.label.clone())
                .collect(),
            _ => Vec::new(),
        }
    }

    /// `(image id, host-relative url)` of each gallery image.
    pub fn images(&self) -> Vec<(String, String)> {
        match &self.body {
            ComponentBody::Gallery { items, .. } => items
                .iter()
                .map(|i| (i.image.id.clone(), i.image.url.clone()))
                .collect(),
            ComponentBody::OptionBoard { .. } => Vec::new(),
        }
    }
}

/// Cards by event id, plus the raw thread deliveries kept for thread drawers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComponentBook {
    pub cards: HashMap<String, ComponentCard>,
}

impl ComponentBook {
    /// Records the card in a raw event, replacing an older copy with the same
    /// id. Returns the card when the event carries one.
    pub fn observe(&mut self, raw: &Value) -> Option<ComponentCard> {
        let card = read_card(raw)?;
        self.cards.insert(card.id.clone(), card.clone());
        Some(card)
    }

    pub fn get(&self, id: &str) -> Option<&ComponentCard> {
        self.cards.get(id)
    }
}

/// Replaces the item with the same id in place, or appends it. Returns the
/// index it now occupies.
pub fn upsert_in_place<T>(items: &mut Vec<T>, id_of: impl Fn(&T) -> &str, item: T) -> usize {
    let id = id_of(&item).to_string();
    if let Some(idx) = items.iter().position(|existing| id_of(existing) == id) {
        items[idx] = item;
        idx
    } else {
        items.push(item);
        items.len() - 1
    }
}

/// Local answer state of one option board.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoardUi {
    /// Options picked locally on a multi-select board, before submit.
    pub picks: Vec<String>,
    /// Answer sent and waiting for the host.
    pub submitting: Option<Vec<String>>,
    /// Answer accepted by the host, before the re-pushed card arrives.
    pub accepted: Option<Vec<String>>,
    /// Friendly error text from the last failed answer.
    pub error: Option<String>,
    /// The host refused an answer with 403: lock the board.
    pub read_only: bool,
    /// The viewer is known not to be the bro's owner.
    pub not_owner: bool,
    /// The host answered 409: the board was already answered.
    pub conflict: bool,
}

/// Whether the viewer owns the bro that posted a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ownership {
    Owner,
    NotOwner,
    Unknown,
}

/// Compares the bro's owner user id with the signed-in user. Either side
/// unknown means the ownership is unknown.
pub fn ownership(me: Option<&str>, bro_owner: Option<&str>) -> Ownership {
    match (me, bro_owner) {
        (Some(me), Some(owner)) if !me.is_empty() && !owner.is_empty() => {
            if me == owner {
                Ownership::Owner
            } else {
                Ownership::NotOwner
            }
        }
        _ => Ownership::Unknown,
    }
}

impl BoardUi {
    pub fn toggle(&mut self, option: &str) {
        if let Some(pos) = self.picks.iter().position(|p| p == option) {
            self.picks.remove(pos);
        } else {
            self.picks.push(option.to_string());
        }
    }

    /// Starts sending `answer`. Returns false when an answer is in flight or
    /// already accepted.
    pub fn begin(&mut self, answer: Vec<String>) -> bool {
        if self.submitting.is_some()
            || self.accepted.is_some()
            || self.read_only
            || self.not_owner
            || answer.is_empty()
        {
            return false;
        }
        self.submitting = Some(answer);
        self.error = None;
        true
    }

    pub fn finish_ok(&mut self) {
        if let Some(sent) = self.submitting.take() {
            self.accepted = Some(sent);
        }
        self.error = None;
    }

    /// A failed answer. 409 means the board was already answered, so it stays
    /// locked until the re-pushed card arrives.
    pub fn finish_err(&mut self, status: u16, code: Option<&str>) {
        self.submitting = None;
        if status == 409 && self.accepted.is_none() {
            // The host does not say which option won. Lock the board without
            // claiming that this rejected answer was selected.
            self.accepted = Some(Vec::new());
            self.conflict = true;
        }
        if status == 403 {
            self.read_only = true;
        }
        self.error = Some(answer_error_text(status, code));
    }
}

/// How one option is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionLook {
    Open,
    Picked,
    Chosen,
    Locked,
}

/// The answer that locks a board: the host's, else the locally accepted or
/// in-flight one.
fn locking_answer<'a>(card: &'a ComponentCard, ui: Option<&'a BoardUi>) -> Option<&'a [String]> {
    if let ComponentBody::OptionBoard {
        answer: Some(answer),
        ..
    } = &card.body
    {
        return Some(answer);
    }
    ui.and_then(|u| u.accepted.as_deref().or(u.submitting.as_deref()))
}

/// True when the viewer cannot answer this board (not the owner, or 403).
pub fn board_read_only(card: &ComponentCard, ui: Option<&BoardUi>) -> bool {
    !card.is_answered() && ui.is_some_and(|u| u.read_only || u.not_owner)
}

/// Per-option looks for a board.
pub fn option_looks(card: &ComponentCard, ui: Option<&BoardUi>) -> Vec<(String, OptionLook)> {
    let ComponentBody::OptionBoard { options, .. } = &card.body else {
        return Vec::new();
    };
    let locked = locking_answer(card, ui);
    options
        .iter()
        .map(|o| {
            let look = if locked.is_none() && board_read_only(card, ui) {
                OptionLook::Locked
            } else {
                match locked {
                    Some(chosen) => {
                        if chosen.iter().any(|c| c == &o.id) {
                            OptionLook::Chosen
                        } else {
                            OptionLook::Locked
                        }
                    }
                    None if ui.is_some_and(|u| u.picks.iter().any(|p| p == &o.id)) => {
                        OptionLook::Picked
                    }
                    None => OptionLook::Open,
                }
            };
            (o.id.clone(), look)
        })
        .collect()
}

/// True when the board no longer accepts answers.
pub fn board_locked(card: &ComponentCard, ui: Option<&BoardUi>) -> bool {
    locking_answer(card, ui).is_some() || board_read_only(card, ui)
}

/// Labels chosen, from the host answer or the local accepted answer.
pub fn shown_chosen_labels(card: &ComponentCard, ui: Option<&BoardUi>) -> Vec<String> {
    let ComponentBody::OptionBoard { options, .. } = &card.body else {
        return Vec::new();
    };
    let Some(answer) = locking_answer(card, ui) else {
        return Vec::new();
    };
    // While submitting, do not claim the answer yet.
    if !card.is_answered() && ui.is_some_and(|u| u.accepted.is_none()) {
        return Vec::new();
    }
    answer
        .iter()
        .filter_map(|id| options.iter().find(|o| &o.id == id))
        .map(|o| o.label.clone())
        .collect()
}

/// Friendly zh/en text for a failed answer. Never shows the backend message
/// or a request id.
pub fn answer_error_text(status: u16, code: Option<&str>) -> String {
    let key = match (status, code) {
        (401, _) => Key::OptionBoardErrUnauthorized,
        (403, _) => Key::OptionBoardErrNotOwner,
        (404, _) => Key::OptionBoardErrNotFound,
        (409, _) => Key::OptionBoardErrAlreadyAnswered,
        (400, _) => Key::OptionBoardErrInvalid,
        _ => Key::OptionBoardErrFailed,
    };
    i18n::t(key).to_string()
}

/// Small grey note for `followUpSkipped`. Unknown future reasons get the
/// generic note.
pub fn follow_up_note(reason: Option<&str>) -> Option<String> {
    let reason = reason?;
    Some(if reason == FOLLOW_UP_SKIPPED_BRO_PAUSED {
        i18n::t(Key::OptionBoardFollowUpPaused).to_string()
    } else {
        i18n::t(Key::OptionBoardFollowUpSkipped).to_string()
    })
}

/// Chosen-answer line for an answered board.
pub fn chosen_line(labels: &[String]) -> String {
    let joined = labels.join(i18n::t(Key::OptionBoardChosenJoin));
    Key::OptionBoardChosen.fill(&[&joined])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{scoped, Locale};
    use serde_json::json;

    fn gallery(n: usize) -> Value {
        let items: Vec<Value> = (0..n)
            .map(|i| {
                json!({"image":{"id":format!("img{i}"),"url":format!("/api/groups/g1/attachments/images/img{i}"),"mime":"image/png","sizeBytes":10,"sha256":"00"},"alt":format!("图{i}")})
            })
            .collect();
        json!({"type":"delivery","id":"gal-1","summary":"三张图","path":"","briefing":false,
            "createdAt":"2026-12-30T00:00:00.000Z","botId":"bot-a","botName":"A",
            "component":{"kind":"gallery","fallbackText":"三张图","botId":"bot-a","botName":"A","title":"草图","items":items}})
    }

    fn board(answer: Option<Vec<&str>>, skipped: bool, thread: Option<&str>) -> Value {
        let summary = if answer.is_some() {
            "选哪个？\n已选：方案乙"
        } else {
            "选哪个？"
        };
        let mut v = json!({"type":"delivery","id":"ob-1","summary":summary,"path":"","briefing":false,
            "createdAt":"2026-12-30T00:00:00.000Z","botId":"bot-a","botName":"A",
            "component":{"kind":"option_board","fallbackText":summary,"botId":"bot-a","botName":"A",
              "question":"选哪个？","multi":false,
              "options":[{"id":"a","label":"方案甲"},{"id":"b","label":"方案乙","description":"改动小"}],
              "answer":answer,"answeredAt":null,"answeredBy":null}});
        if skipped {
            v["followUpSkipped"] = json!("bro_paused");
        }
        if let Some(t) = thread {
            v["threadRootId"] = json!(t);
        }
        v
    }

    #[test]
    fn decodes_gallery_and_option_board() {
        let g = read_card(&gallery(4)).expect("gallery");
        assert_eq!(g.id, "gal-1");
        assert_eq!(g.images().len(), 4);
        assert!(matches!(g.body, ComponentBody::Gallery { .. }));
        let b = read_card(&board(None, false, Some("m1"))).expect("board");
        assert_eq!(b.thread_root_id.as_deref(), Some("m1"));
        assert!(!b.is_answered());
        let a = read_card(&board(Some(vec!["b"]), true, None)).expect("answered");
        assert!(a.is_answered());
        assert_eq!(a.chosen_labels(), vec!["方案乙".to_string()]);
        assert_eq!(a.follow_up_skipped.as_deref(), Some("bro_paused"));
    }

    #[test]
    fn unknown_missing_or_mismatched_component_falls_back() {
        let mut unknown = gallery(1);
        unknown["component"]["kind"] = json!("poll");
        assert!(read_card(&unknown).is_none());
        let mut missing = gallery(1);
        missing.as_object_mut().unwrap().remove("component");
        assert!(read_card(&missing).is_none());
        let mut mismatch = gallery(1);
        mismatch["summary"] = json!("别的");
        assert!(read_card(&mismatch).is_none());
        let mut malformed = gallery(1);
        malformed["component"] = json!("nope");
        assert!(read_card(&malformed).is_none());
    }

    #[test]
    fn repush_replaces_in_place_without_duplicate() {
        let mut book = ComponentBook::default();
        book.observe(&board(None, false, None));
        book.observe(&gallery(1));
        let mut order = vec!["ob-1".to_string(), "gal-1".to_string()];
        let answered = book.observe(&board(Some(vec!["b"]), false, None)).unwrap();
        let idx = upsert_in_place(&mut order, |s| s.as_str(), answered.id.clone());
        assert_eq!(idx, 0);
        assert_eq!(order, vec!["ob-1".to_string(), "gal-1".to_string()]);
        assert!(book.get("ob-1").unwrap().is_answered());
        assert_eq!(book.cards.len(), 2);
    }

    #[test]
    fn answer_state_locks_and_marks_choice() {
        let card = read_card(&board(None, false, None)).unwrap();
        let mut ui = BoardUi::default();
        assert!(!board_locked(&card, Some(&ui)));
        assert!(ui.begin(vec!["b".into()]));
        assert!(!ui.begin(vec!["a".into()]));
        assert!(board_locked(&card, Some(&ui)));
        ui.finish_ok();
        let looks = option_looks(&card, Some(&ui));
        assert_eq!(looks[1].1, OptionLook::Chosen);
        assert_eq!(looks[0].1, OptionLook::Locked);
        assert_eq!(
            shown_chosen_labels(&card, Some(&ui)),
            vec!["方案乙".to_string()]
        );

        let mut denied = BoardUi::default();
        denied.begin(vec!["a".into()]);
        denied.finish_err(403, Some("not_bro_owner"));
        assert!(board_locked(&card, Some(&denied)), "403 locks the board");
        assert!(denied.error.is_some());

        let mut conflict = BoardUi::default();
        conflict.begin(vec!["a".into()]);
        conflict.finish_err(409, Some("option_board_already_answered"));
        assert!(board_locked(&card, Some(&conflict)));
        assert!(shown_chosen_labels(&card, Some(&conflict)).is_empty());
        assert!(option_looks(&card, Some(&conflict))
            .iter()
            .all(|(_, look)| *look == OptionLook::Locked));
        let host = read_card(&board(Some(vec!["b"]), false, None)).unwrap();
        assert_eq!(shown_chosen_labels(&host, Some(&conflict)), vec!["方案乙"]);
    }

    #[test]
    fn error_mapping_is_friendly_in_both_locales() {
        let _guard = scoped(Locale::Zh);
        assert_eq!(
            answer_error_text(403, Some("not_bro_owner")),
            "只有这个 bro 的主人能回答选项板。"
        );
        assert_eq!(
            answer_error_text(409, Some("option_board_already_answered")),
            "这个选项板已经回答过了。"
        );
        assert_eq!(answer_error_text(404, None), "找不到这个选项板。");
        assert_eq!(
            answer_error_text(401, None),
            "登录已失效，请重新连接后再回答。"
        );
        assert_eq!(
            answer_error_text(400, Some("bad_request")),
            "这个回答无效。"
        );
        let _guard = scoped(Locale::En);
        assert_eq!(
            answer_error_text(403, None),
            "Only the owner of this bro can answer this option board."
        );
        assert_eq!(
            answer_error_text(409, None),
            "This option board has already been answered."
        );
        assert_eq!(
            follow_up_note(Some("bro_paused")).as_deref(),
            Some("Follow-up skipped: this bro is paused.")
        );
        assert!(follow_up_note(None).is_none());
        let _guard = scoped(Locale::Zh);
        assert_eq!(chosen_line(&["甲".into(), "乙".into()]), "已选：甲、乙");
    }
    fn multi_board(answer: Option<Vec<&str>>) -> Value {
        let mut v = board(answer, false, None);
        v["id"] = json!("ob-multi");
        v["component"]["multi"] = json!(true);
        v
    }

    #[test]
    fn conflict_409_locks_then_refetched_answer_shows_chosen() {
        let card = read_card(&board(None, false, None)).unwrap();
        let mut ui = BoardUi::default();
        assert!(ui.begin(vec!["a".into()]));
        ui.finish_err(409, Some("option_board_already_answered"));
        assert!(ui.conflict);
        assert!(board_locked(&card, Some(&ui)));
        assert!(shown_chosen_labels(&card, Some(&ui)).is_empty());
        assert!(!ui.begin(vec!["c".into()]), "locked after 409");

        // The refetch returns the re-pushed answered card.
        let events = json!({"events": [gallery(1), board(Some(vec!["b"]), false, None)]});
        let fresh = events["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(read_card)
            .find(|c| c.id == card.id && c.is_answered())
            .expect("answered copy");
        assert_eq!(shown_chosen_labels(&fresh, Some(&ui)), vec!["方案乙"]);
        let looks = option_looks(&fresh, Some(&ui));
        assert_eq!(looks[1].1, OptionLook::Chosen);
        assert_eq!(looks[0].1, OptionLook::Locked);
        {
            let _zh = scoped(Locale::Zh);
            assert_eq!(chosen_line(&fresh.chosen_labels()), "已选：方案乙");
        }

        // A failed refetch leaves the board locked and muted.
        assert!(board_locked(&card, Some(&ui)));
    }

    #[test]
    fn non_owner_is_read_only_and_403_locks_when_unknown() {
        let card = read_card(&board(None, false, None)).unwrap();
        assert_eq!(card.bot_id, "bot-a");
        assert_eq!(ownership(Some("u-me"), Some("u-me")), Ownership::Owner);
        assert_eq!(
            ownership(Some("u-me"), Some("u-other")),
            Ownership::NotOwner
        );
        assert_eq!(ownership(None, Some("u-other")), Ownership::Unknown);
        assert_eq!(ownership(Some("u-me"), None), Ownership::Unknown);

        let mut known = BoardUi::default();
        known.not_owner = ownership(Some("u-me"), Some("u-other")) == Ownership::NotOwner;
        assert!(board_read_only(&card, Some(&known)));
        assert!(board_locked(&card, Some(&known)));
        assert!(option_looks(&card, Some(&known))
            .iter()
            .all(|(_, look)| *look == OptionLook::Locked));
        assert!(!known.begin(vec!["a".into()]));

        let mut unknown = BoardUi::default();
        assert!(!board_locked(&card, Some(&unknown)));
        assert!(unknown.begin(vec!["a".into()]));
        unknown.finish_err(403, Some("not_bro_owner"));
        assert!(unknown.read_only);
        assert!(board_locked(&card, Some(&unknown)));
        assert!(option_looks(&card, Some(&unknown))
            .iter()
            .all(|(_, look)| *look == OptionLook::Locked));

        // An answered board still shows its answer to a non-owner.
        let answered = read_card(&board(Some(vec!["b"]), false, None)).unwrap();
        assert!(!board_read_only(&answered, Some(&known)));
        assert_eq!(
            option_looks(&answered, Some(&known))[1].1,
            OptionLook::Chosen
        );
    }

    #[test]
    fn multi_select_toggles_and_needs_a_pick_to_submit() {
        let card = read_card(&multi_board(None)).unwrap();
        assert!(card.is_multi());
        let mut ui = BoardUi::default();
        assert!(ui.picks.is_empty(), "submit stays disabled with no pick");
        ui.toggle("a");
        ui.toggle("b");
        assert_eq!(ui.picks, vec!["a".to_string(), "b".to_string()]);
        let looks = option_looks(&card, Some(&ui));
        assert_eq!(looks[0].1, OptionLook::Picked);
        assert_eq!(looks[1].1, OptionLook::Picked);
        ui.toggle("a");
        assert_eq!(ui.picks, vec!["b".to_string()]);
        assert!(ui.begin(ui.picks.clone()));
        ui.finish_ok();
        assert_eq!(shown_chosen_labels(&card, Some(&ui)), vec!["方案乙"]);

        let answered = read_card(&multi_board(Some(vec!["a", "b"]))).unwrap();
        let _zh = scoped(Locale::Zh);
        assert_eq!(
            chosen_line(&answered.chosen_labels()),
            "已选：方案甲、方案乙"
        );
        assert_eq!(i18n::t(Key::OptionBoardMultiHint), "可多选");
        assert_eq!(i18n::t(Key::OptionBoardSubmit), "提交");
        assert_eq!(i18n::t(Key::OptionBoardWaitOwner), "等 bro 的主人选择");
    }
}

/// Loaded gallery images by image id: `Ok(handle)` or `Err(())` on failure.
/// A fetched gallery image could not be decoded.
#[cfg(feature = "gui")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GalleryImageError;

#[cfg(feature = "gui")]
pub type ImageStates = HashMap<String, Result<GalleryImage, GalleryImageError>>;

/// A decoded gallery image and its pixel size, so a single image can keep
/// its aspect ratio.
#[cfg(feature = "gui")]
#[derive(Debug, Clone)]
pub struct GalleryImage {
    pub handle: iced::widget::image::Handle,
    pub width: u32,
    pub height: u32,
}

/// Decode a fetched gallery image before displaying it, so corrupt data
/// shows the same error tile as a failed request.
#[cfg(feature = "gui")]
pub fn gallery_image(bytes: Vec<u8>) -> Result<GalleryImage, GalleryImageError> {
    let decoded = image::load_from_memory(&bytes).map_err(|_| GalleryImageError)?;
    let (width, height) = image::GenericImageView::dimensions(&decoded);
    Ok(GalleryImage {
        handle: iced::widget::image::Handle::from_bytes(bytes),
        width,
        height,
    })
}

#[cfg(feature = "gui")]
pub use view::component_card;
#[cfg(feature = "gui")]
pub use view::component_card_without_sender;

#[cfg(feature = "gui")]
mod view {
    use super::*;
    use iced::widget::{button, column, container, image, row, text, Space};
    use iced::{Alignment, Background, Border, Color, Element, Length, Padding};

    use crate::theme::Skin;
    use crate::view::color;
    use crate::view::Action;

    fn touch(t: &Skin) -> bool {
        t.narrow || t.phone || t.chrome.is_some()
    }

    /// Widest gallery on wide screens.
    const GALLERY_WIDE_MAX: f32 = 560.0;
    /// Largest single image on wide screens.
    const SINGLE_WIDE_MAX_W: f32 = 480.0;
    const SINGLE_WIDE_MAX_H: f32 = 360.0;
    const TILE_RADIUS: f32 = 8.0;

    fn wide(t: &Skin) -> bool {
        !t.narrow && !t.phone
    }

    /// Draws a gallery or option board card, with the bro name (web).
    pub fn component_card<'a>(
        t: &Skin,
        card: &'a ComponentCard,
        ui: Option<&'a BoardUi>,
        images: &'a ImageStates,
        width: f32,
    ) -> Element<'a, Action> {
        render(t, card, ui, images, width, true)
    }

    /// Draws a card without the bro name line: desktop already shows the
    /// sender above the card.
    pub fn component_card_without_sender<'a>(
        t: &Skin,
        card: &'a ComponentCard,
        ui: Option<&'a BoardUi>,
        images: &'a ImageStates,
        width: f32,
    ) -> Element<'a, Action> {
        render(t, card, ui, images, width, false)
    }

    fn render<'a>(
        t: &Skin,
        card: &'a ComponentCard,
        ui: Option<&'a BoardUi>,
        images: &'a ImageStates,
        width: f32,
        show_sender: bool,
    ) -> Element<'a, Action> {
        let t = *t;
        if matches!(card.body, ComponentBody::Gallery { .. }) {
            // Measure the real content width, so the grid fills the card and
            // both insets match even when the caller's width estimate differs.
            let outer = iced::widget::Responsive::new(move |size| {
                gallery_card(&t, card, images, size.width, show_sender)
            })
            .height(Length::Shrink);
            let _ = width;
            return outer.into();
        }
        card_body(&t, card, ui, images, width, None, show_sender)
    }

    fn gallery_card<'a>(
        t: &Skin,
        card: &'a ComponentCard,
        images: &'a ImageStates,
        outer_w: f32,
        show_sender: bool,
    ) -> Element<'a, Action> {
        let pad = 2.0 * (t.controls.card_pad_h + t.stroke.card);
        let content = (outer_w - pad).max(60.0);
        if wide(t) {
            let gallery_w = content.min(GALLERY_WIDE_MAX);
            let card_w = gallery_w + pad;
            row![
                container(card_body(
                    t,
                    card,
                    None,
                    images,
                    card_w,
                    Some(gallery_w),
                    show_sender
                ))
                .width(Length::Fixed(card_w)),
                Space::new().width(Length::Fill),
            ]
            .width(Length::Fill)
            .into()
        } else {
            card_body(t, card, None, images, outer_w, Some(content), show_sender)
        }
    }

    fn card_body<'a>(
        t: &Skin,
        card: &'a ComponentCard,
        ui: Option<&'a BoardUi>,
        images: &'a ImageStates,
        width: f32,
        gallery_w: Option<f32>,
        show_sender: bool,
    ) -> Element<'a, Action> {
        let t = *t;
        let mut col = column![].spacing(8).width(Length::Fill);
        if show_sender {
            col = col.push(
                text(card.bot_name.as_str())
                    .size(t.type_.bot)
                    .font(crate::view::medium_on_web(crate::view::semibold()))
                    .color(color(t.palette.text)),
            );
        }
        match &card.body {
            ComponentBody::Gallery { title, items } => {
                if let Some(title) = title.as_deref().filter(|s| !s.trim().is_empty()) {
                    col = col.push(
                        text(title)
                            .size(t.type_.body)
                            .font(crate::view::semibold())
                            .color(color(t.palette.text)),
                    );
                }
                let inner = gallery_w.unwrap_or_else(|| {
                    (width - 2.0 * (t.controls.card_pad_h + t.stroke.card)).max(120.0)
                });
                col = col.push(gallery_grid(&t, items, images, inner));
            }
            ComponentBody::OptionBoard {
                question,
                options,
                multi,
                ..
            } => {
                col = col.push(
                    text(question.as_str())
                        .size(t.type_.body)
                        .color(color(t.palette.text)),
                );
                if *multi && !card.is_answered() {
                    col = col.push(
                        text(i18n::t(Key::OptionBoardMultiHint))
                            .size(t.type_.foot)
                            .color(color(t.palette.text2)),
                    );
                }
                col = col.push(option_list(&t, card, ui, options, *multi));
                let labels = shown_chosen_labels(card, ui);
                if !labels.is_empty() {
                    col = col.push(
                        text(chosen_line(&labels))
                            .size(t.type_.foot)
                            .color(color(t.palette.text2)),
                    );
                }
                if ui.is_some_and(|u| u.not_owner) && !card.is_answered() {
                    col = col.push(
                        text(i18n::t(Key::OptionBoardWaitOwner))
                            .size(t.type_.foot)
                            .color(color(t.palette.text2)),
                    );
                } else if let Some(err) = ui.and_then(|u| u.error.as_deref()) {
                    let c = if ui.is_some_and(|u| u.conflict) {
                        t.palette.text2
                    } else {
                        t.palette.text
                    };
                    col = col.push(text(err).size(t.type_.foot).color(color(c)));
                }
            }
        }
        if let Some(note) = follow_up_note(card.follow_up_skipped.as_deref()) {
            col = col.push(text(note).size(11).color(color(t.palette.text2)));
        }
        container(col)
            .padding(crate::view::card_padding(&t))
            .width(Length::Fill)
            .style(crate::view::card_style(t))
            .into()
    }

    fn columns_for(count: usize) -> usize {
        match count {
            0 | 1 => 1,
            2 | 4 => 2,
            _ => 3,
        }
    }

    /// inner is the card content width the grid may use.
    fn gallery_grid<'a>(
        t: &Skin,
        items: &'a [GalleryItem],
        images: &'a ImageStates,
        inner: f32,
    ) -> Element<'a, Action> {
        let cols = columns_for(items.len());
        let gap = 6.0;
        if cols == 1 {
            let Some(item) = items.first() else {
                return column![].into();
            };
            let state = images.get(&item.image.id);
            let (w, h) = if wide(t) {
                let (iw, ih) = match state {
                    Some(Ok(img)) if img.width > 0 && img.height > 0 => {
                        (img.width as f32, img.height as f32)
                    }
                    _ => (4.0, 3.0),
                };
                let scale = (inner.min(SINGLE_WIDE_MAX_W) / iw)
                    .min(SINGLE_WIDE_MAX_H / ih)
                    .min(1.0);
                ((iw * scale).max(60.0), (ih * scale).max(45.0))
            } else {
                let w = inner.max(60.0);
                (w, (w * 0.75).min(400.0))
            };
            return column![tile(t, item, state, w, h, wide(t))].into();
        }
        let tile_w = ((inner - gap * (cols as f32 - 1.0)) / cols as f32).max(40.0);
        let max_h = if wide(t) {
            f32::INFINITY
        } else if cols == 2 {
            250.0
        } else {
            155.0
        };
        let tile_h = (tile_w * 0.75).min(max_h);
        let mut grid = column![].spacing(gap);
        for chunk in items.chunks(cols) {
            let mut line = row![].spacing(gap);
            for item in chunk {
                line = line.push(tile(
                    t,
                    item,
                    images.get(&item.image.id),
                    tile_w,
                    tile_h,
                    false,
                ));
            }
            grid = grid.push(line);
        }
        grid.into()
    }

    fn tile<'a>(
        t: &Skin,
        item: &'a GalleryItem,
        state: Option<&'a Result<GalleryImage, GalleryImageError>>,
        w: f32,
        h: f32,
        single_wide: bool,
    ) -> Element<'a, Action> {
        let caption = item
            .caption
            .as_deref()
            .filter(|c| !c.trim().is_empty())
            .unwrap_or(item.alt.as_str());
        let sunken = color(t.palette.sunken);
        let loaded = matches!(state, Some(Ok(_)));
        let body: Element<'a, Action> = match state {
            Some(Ok(img)) => image(img.handle.clone())
                .width(Length::Fixed(w))
                .height(Length::Fixed(h))
                .content_fit(if single_wide {
                    iced::ContentFit::Fill
                } else if wide(t) {
                    iced::ContentFit::Cover
                } else {
                    iced::ContentFit::Contain
                })
                .border_radius(TILE_RADIUS)
                .into(),
            Some(Err(_)) => container(
                column![
                    crate::widgets::broken_image(color(t.palette.text2), 20.0),
                    text(i18n::t(Key::ImageLoadFailed))
                        .size(t.type_.foot)
                        .color(color(t.palette.text2)),
                ]
                .spacing(6)
                .align_x(Alignment::Center),
            )
            .center(Length::Fill)
            .into(),
            None => container(
                column![
                    text(i18n::t(Key::GalleryLoading))
                        .size(t.type_.foot)
                        .color(color(t.palette.text2)),
                    text(item.alt.as_str())
                        .size(t.type_.foot)
                        .color(color(t.palette.text2)),
                ]
                .spacing(4)
                .align_x(Alignment::Center),
            )
            .center(Length::Fill)
            .into(),
        };
        let frame = container(body)
            .width(Length::Fixed(w))
            .height(Length::Fixed(h))
            .clip(true)
            .style(move |_| container::Style {
                background: if loaded {
                    None
                } else {
                    Some(Background::Color(sunken))
                },
                border: Border {
                    radius: TILE_RADIUS.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            });
        column![
            frame,
            text(caption)
                .size(t.type_.foot)
                .color(color(t.palette.text2))
                .width(Length::Fixed(w)),
        ]
        .spacing(3)
        .into()
    }

    fn option_list<'a>(
        t: &Skin,
        card: &'a ComponentCard,
        ui: Option<&'a BoardUi>,
        options: &'a [OptionBoardOption],
        multi: bool,
    ) -> Element<'a, Action> {
        let looks = option_looks(card, ui);
        let locked = board_locked(card, ui);
        let min_h = if touch(t) { 44.0 } else { 36.0 };
        let mut col = column![].spacing(6).width(Length::Fill);
        for (opt, (_, look)) in options.iter().zip(looks) {
            let action = if locked {
                None
            } else if multi {
                Some(Action::OptionBoardToggle {
                    card: card.id.clone(),
                    option: opt.id.clone(),
                })
            } else {
                Some(Action::OptionBoardAnswer {
                    card: card.id.clone(),
                    options: vec![opt.id.clone()],
                })
            };
            let label_color = if look == OptionLook::Locked {
                color(t.palette.text2)
            } else {
                color(t.palette.text)
            };
            let mut label_col = column![text(opt.label.as_str())
                .size(t.type_.body)
                .color(label_color)]
            .spacing(2);
            if let Some(desc) = opt.description.as_deref().filter(|d| !d.trim().is_empty()) {
                label_col =
                    label_col.push(text(desc).size(t.type_.foot).color(color(t.palette.text2)));
            }
            let mut content = row![].spacing(6).align_y(Alignment::Center);
            let picked = Color::from_rgb8(0xb8, 0x4d, 0x1b);
            if multi {
                content = content.push(crate::widgets::checkbox(
                    crate::widgets::CheckBox {
                        checked: matches!(look, OptionLook::Chosen | OptionLook::Picked),
                        fill: if look == OptionLook::Picked {
                            picked
                        } else {
                            color(t.palette.text)
                        },
                        mark: if look == OptionLook::Picked {
                            Color::WHITE
                        } else {
                            color(t.palette.surface)
                        },
                        border: color(t.palette.text2),
                        border_width: 1.0,
                        radius: 3.0,
                        mark_stroke: 1.8,
                    },
                    16.0,
                ));
            } else if look == OptionLook::Chosen {
                content = content.push(crate::widgets::check_mark(
                    color(t.palette.text),
                    2.0,
                    16.0,
                    16.0,
                ));
            }
            let content = content.push(label_col.width(Length::Fill));
            let accent = color(t.palette.accent);
            let border_c = color(t.palette.border2);
            let surface = color(t.palette.surface);
            let picked_bg = if t.mode == crate::theme::Mode::Dark {
                surface
            } else {
                Color::WHITE
            };
            let sunken = color(t.palette.sunken);
            // Dark sunken is almost the card colour; use a lighter muted fill
            // so locked options read as muted, with secondary text >= 4.5:1.
            let muted = if t.mode == crate::theme::Mode::Dark {
                Color::from_rgb8(52, 56, 64)
            } else {
                sunken
            };
            let mut b = button(content)
                .padding(Padding::from([if touch(t) { 12.0 } else { 8.0 }, 12.0]))
                .width(Length::Fill)
                .style(move |_, status| {
                    let hovered =
                        matches!(status, button::Status::Hovered | button::Status::Pressed);
                    let (bg, bd, bw) = match look {
                        OptionLook::Chosen => (surface, accent, 2.0),
                        OptionLook::Picked => (picked_bg, picked, 1.0),
                        OptionLook::Locked => (muted, border_c, 1.0),
                        OptionLook::Open => (if hovered { sunken } else { surface }, border_c, 1.0),
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        text_color: label_color,
                        border: Border {
                            color: bd,
                            width: bw,
                            radius: 8.0.into(),
                        },
                        ..button::Style::default()
                    }
                });
            if let Some(action) = action {
                b = b.on_press(action);
            }
            col = col.push(container(b).width(Length::Fill));
        }
        if multi && !locked {
            let picks = ui.map(|u| u.picks.clone()).unwrap_or_default();
            let enabled = !picks.is_empty();
            let accent = color(t.palette.accent);
            let sunken = color(t.palette.sunken);
            let label_c = if enabled {
                Color::WHITE
            } else {
                color(t.palette.text2)
            };
            let mut submit = button(
                container(
                    text(i18n::t(Key::OptionBoardSubmit))
                        .size(t.type_.button)
                        .color(label_c),
                )
                .center_y(Length::Fixed(min_h)),
            )
            .padding(Padding::from([0.0, 16.0]))
            .height(Length::Fixed(min_h))
            .style(move |_, _| button::Style {
                background: Some(Background::Color(if enabled { accent } else { sunken })),
                text_color: label_c,
                border: Border {
                    radius: 8.0.into(),
                    ..Border::default()
                },
                ..button::Style::default()
            });
            if enabled {
                submit = submit.on_press(Action::OptionBoardAnswer {
                    card: card.id.clone(),
                    options: picks,
                });
            }
            col = col.push(row![Space::new().width(Length::Fill), submit]);
        }
        col.into()
    }
}

#[cfg(all(test, feature = "gui"))]
mod thread_tests {
    use super::*;
    use robroz_contract::Event;
    use serde_json::json;

    fn thread_board(answer: Option<Vec<&str>>) -> Value {
        let summary = if answer.is_some() {
            "线程里选哪个？\n已选：方案甲"
        } else {
            "线程里选哪个？"
        };
        json!({"type":"delivery","id":"ob-thread","summary":summary,"path":"","briefing":false,
          "createdAt":"2026-12-30T00:00:00.000Z","botId":"bot-a","botName":"A","threadRootId":"m-root",
          "component":{"kind":"option_board","fallbackText":summary,"botId":"bot-a","botName":"A",
            "question":"线程里选哪个？","multi":false,
            "options":[{"id":"a","label":"方案甲"},{"id":"b","label":"方案乙"}],
            "answer":answer,"answeredAt":null,"answeredBy":null}})
    }

    #[test]
    fn thread_endpoint_cards_render_in_drawer_and_refresh_in_place() {
        let raw = thread_board(None);
        let card = read_card(&raw).expect("thread card");
        assert_eq!(card.thread_root_id.as_deref(), Some("m-root"));
        let event: Event = serde_json::from_value(raw).unwrap();
        let mut drawer = crate::cards::threads::ThreadDrawer::open("g1".into(), "m-root".into());
        drawer.loaded(
            robroz_contract::ThreadEvents {
                group_id: "g1".into(),
                root_message: serde_json::from_value(json!({
                    "id":"m-root","kind":"text","body":"root","createdAt":"2026-12-30T00:00:00.000Z"
                }))
                .unwrap(),
                events: vec![event],
                reply_count: 1,
                next_cursor: None,
            },
            vec![card],
        );
        assert_eq!(drawer.components.len(), 1);
        assert!(!drawer.components[0].is_answered());

        let answered_raw = thread_board(Some(vec!["a"]));
        let answered_card = read_card(&answered_raw);
        let answered: Event = serde_json::from_value(answered_raw).unwrap();
        drawer.apply_delivery(&answered, answered_card);
        assert_eq!(drawer.events.len(), 1, "re-push must not duplicate");
        assert_eq!(drawer.components.len(), 1);
        assert!(drawer.components[0].is_answered());
        assert_eq!(
            drawer.components[0].chosen_labels(),
            vec!["方案甲".to_string()]
        );
    }

    #[test]
    fn plain_thread_delivery_has_no_card() {
        let raw = json!({"type":"delivery","id":"d-plain","summary":"普通回复","path":"","briefing":false,
          "createdAt":"2026-12-30T00:00:00.000Z","threadRootId":"m-root"});
        assert!(remember_raw(&raw).is_none());
        assert_eq!(thread_root_of(&raw).as_deref(), Some("m-root"));
    }
}
