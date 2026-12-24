//! 关于我 page view model (v0.3, host robroz#247): what the person told the
//! bros about themselves, in two sections.
//!
//! - 「我的资料」: `scope = user` and `kind = profile`. Kept and pending
//!   entries share 1000 characters, shown as a usage bar.
//! - 「所有 bro 都记得」: `scope = shared`, stored once, any kind, at most
//!   2000 characters each, no bar, only a count.
//!
//! A bro's own memories (`bot:<id>`) stay on the 记忆 page. A scope this
//! client does not know (or a `user` entry that is not a profile) is listed in
//! the second section under its raw scope, editable and deletable, marked
//! 「bro 暂时读不到这条」; it is never dropped.
//!
//! The page works on the same [`Book`] as the 记忆 page: one list, one set of
//! edit, delete, confirm and busy states, so an answer given on a chat card
//! shows up here at once.
//!
//! Everything is counted in Unicode scalar values (`chars().count()`), the way
//! the host counts, never in bytes or UTF-16 units.

use super::memories::{Book, NewMemory};
use crate::i18n::Key;
use robroz_contract::{Memory, MemoryKind, MemoryStatus};

pub const TITLE: Key = Key::AboutTitle;
pub const LEAD: Key = Key::AboutLead;
pub const PROFILE_TITLE: Key = Key::AboutProfileTitle;
pub const PROFILE_DESC: Key = Key::AboutProfileDesc;
pub const SHARED_TITLE: Key = Key::AboutSharedTitle;
pub const SHARED_DESC: Key = Key::AboutSharedDesc;
pub const ADD: Key = Key::AboutAdd;
pub const EDIT: Key = Key::AboutEdit;
pub const DELETE: Key = Key::AboutDelete;
pub const CANCEL: Key = Key::AboutCancel;
pub const SAVE: Key = Key::AboutSave;
pub const PENDING_TAG: Key = Key::AboutPendingTag;
pub const PENDING_HINT: Key = Key::AboutPendingHint;
pub const PENDING_NO: Key = Key::AboutPendingNo;
pub const PENDING_KEEP: Key = Key::AboutPendingKeep;
pub const EMPTY_PROFILE: Key = Key::AboutEmptyProfile;
pub const EMPTY_SHARED: Key = Key::AboutEmptyShared;
pub const UNREADABLE: Key = Key::AboutUnreadable;
pub const NEW_PLACEHOLDER: Key = Key::AboutNewPlaceholder;

/// 「我的资料」 holds at most this many characters, kept and pending together.
pub const PROFILE_MAX: usize = 1000;
/// One entry holds at most this many characters.
pub const ENTRY_MAX: usize = robroz_contract::MEMORY_TEXT_MAX;
/// The usage bar turns 「快满了」 from this percentage of [`PROFILE_MAX`].
pub const NEAR_PERCENT: usize = 90;

/// Characters the way the host counts them: Unicode scalar values, so an
/// emoji is 1 (not 2 as in UTF-16, not 4 as in UTF-8 bytes).
pub fn char_count(text: &str) -> usize {
    text.chars().count()
}

/// A memory's scope, read from the wire string. Same rule as
/// `MemoryScope::from_wire` in the host repository: only a value written
/// exactly as `user`, `shared` or `bot:<id>` is known, anything else is kept
/// raw. (The pinned contract tag does not have `shared` yet; when the client
/// moves to a tag that has it, this can become `Memory::scope_kind()`.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    User,
    Shared,
    Bot(String),
    Conversation(String),
    Other(String),
}

impl Scope {
    pub fn from_wire(raw: &str) -> Self {
        match raw {
            "user" => Scope::User,
            "shared" => Scope::Shared,
            _ => {
                if let Some(id) = raw.strip_prefix("bot:") {
                    if !id.is_empty() && !id.chars().any(char::is_whitespace) {
                        return Scope::Bot(id.to_string());
                    }
                }
                if let Some(id) = raw.strip_prefix("conv:") {
                    if !id.is_empty() && !id.chars().any(char::is_whitespace) {
                        return Scope::Conversation(id.to_string());
                    }
                }
                Scope::Other(raw.to_string())
            }
        }
    }
}

/// Where an entry is listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// 「我的资料」.
    Profile,
    /// 「所有 bro 都记得」, a real `shared` entry.
    Shared,
    /// 「所有 bro 都记得」, under its raw scope label: a scope this client
    /// does not know, or a `user` entry that is not a profile. No bro reads it.
    Unread(String),
    /// A bro's own memory: the 记忆 page, not this one.
    Bro,
    /// Per-conversation memory (`conv:<groupId>`, P0-1): the 记忆 page, not this one.
    Conversation(String),
}

pub fn place_of(m: &Memory) -> Place {
    match Scope::from_wire(&m.scope) {
        Scope::User if m.kind == MemoryKind::Profile => Place::Profile,
        Scope::User => Place::Unread(m.scope.clone()),
        Scope::Shared => Place::Shared,
        Scope::Bot(_) => Place::Bro,
        Scope::Conversation(id) => Place::Conversation(id),
        Scope::Other(raw) => Place::Unread(raw),
    }
}

/// One row of 「所有 bro 都记得」.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedRow<'a> {
    pub memory: &'a Memory,
    /// The raw scope shown as a tag. `None` for a real `shared` entry.
    pub label: Option<&'a str>,
}

impl SharedRow<'_> {
    /// 「bro 暂时读不到这条」: only under a scope no bro reads.
    pub fn unreadable(&self) -> bool {
        self.label.is_some()
    }
}

/// The page's lists, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sections<'a> {
    /// Pending profile entries, shown on top of 「我的资料」.
    pub pending: Vec<&'a Memory>,
    pub profile: Vec<&'a Memory>,
    pub shared: Vec<SharedRow<'a>>,
}

/// How full 「我的资料」 is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Normal,
    /// 90% or more.
    Near,
    /// All 1000 characters used.
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub used: usize,
}

impl Usage {
    pub fn level(self) -> Level {
        if self.used >= PROFILE_MAX {
            Level::Full
        } else if self.used * 100 >= PROFILE_MAX * NEAR_PERCENT {
            Level::Near
        } else {
            Level::Normal
        }
    }

    pub fn left(self) -> usize {
        PROFILE_MAX.saturating_sub(self.used)
    }

    /// Bar fill, 0.0..=1.0.
    pub fn fraction(self) -> f32 {
        (self.used as f32 / PROFILE_MAX as f32).min(1.0)
    }

    /// 「{已用} / 1000 字」.
    pub fn text(self) -> String {
        Key::AboutUsage.fill(&[&self.used])
    }

    /// 「快满了，还能写 N 字」 / 「已满」; nothing below 90%.
    pub fn note(self) -> Option<String> {
        match self.level() {
            Level::Normal => None,
            Level::Near => Some(Key::AboutNearFull.fill(&[&self.left()])),
            Level::Full => Some(Key::AboutFull.to_string()),
        }
    }
}

/// What the host can refuse a save for, by its error `code`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    ProfileFull,
    ProfileScopeKind,
    TooLong,
}

impl Refusal {
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "profile_memory_full" => Some(Refusal::ProfileFull),
            "profile_scope_kind" => Some(Refusal::ProfileScopeKind),
            "memory_too_long" => Some(Refusal::TooLong),
            _ => None,
        }
    }

    /// The sentence shown under the box (it already starts with 「没保存：」).
    /// `n` is the profile total the save would reach for [`Refusal::ProfileFull`],
    /// or this entry's length for [`Refusal::TooLong`]; unused for the
    /// scope-kind refusal. The host's own text is never shown.
    pub fn copy(self, n: usize) -> String {
        match self {
            Refusal::ProfileFull => Key::AboutErrProfileFull.fill(&[&n]),
            Refusal::ProfileScopeKind => Key::AboutErrScopeKind.to_string(),
            Refusal::TooLong => Key::AboutErrTooLong.fill(&[&n]),
        }
    }
}

impl Book {
    /// Entries of the 关于我 page, newest first by creation, so an edit does
    /// not move a row.
    pub fn about(&self) -> Sections<'_> {
        let mut pending = Vec::new();
        let mut profile = Vec::new();
        let mut shared = Vec::new();
        for m in &self.memories {
            match (place_of(m), m.status) {
                (_, MemoryStatus::Rejected) | (Place::Bro, _) | (Place::Conversation(_), _) => {}
                (Place::Profile, MemoryStatus::Pending) => pending.push(m),
                (Place::Profile, _) => profile.push(m),
                (Place::Shared, _) => shared.push(SharedRow {
                    memory: m,
                    label: None,
                }),
                (Place::Unread(_), _) => shared.push(SharedRow {
                    memory: m,
                    label: Some(m.scope.as_str()),
                }),
            }
        }
        let newest = |a: &&Memory, b: &&Memory| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.id.cmp(&a.id))
        };
        pending.sort_by(newest);
        profile.sort_by(newest);
        shared.sort_by(|a, b| newest(&a.memory, &b.memory));
        Sections {
            pending,
            profile,
            shared,
        }
    }

    /// Characters 「我的资料」 uses now: every kept and pending profile entry.
    pub fn profile_usage(&self) -> Usage {
        let used = self
            .memories
            .iter()
            .filter(|m| place_of(m) == Place::Profile && m.status != MemoryStatus::Rejected)
            .map(|m| char_count(&m.text))
            .sum();
        Usage { used }
    }

    /// 添加 on the page: 「我的资料」 writes `user` + `profile`, the second
    /// section writes `shared` (kind `habit`: the page has no kind picker).
    pub fn open_add_about(&mut self, shared: bool) {
        self.open_add();
        self.adding = Some(NewMemory {
            scope: Some(if shared { "shared" } else { "user" }.into()),
            kind: if shared {
                MemoryKind::Habit
            } else {
                MemoryKind::Profile
            },
            text: String::new(),
        });
    }

    /// Which section the open add form belongs to: `Some(true)` for shared.
    pub fn adding_shared(&self) -> Option<bool> {
        self.adding
            .as_ref()
            .map(|n| n.scope.as_deref() == Some("shared"))
    }

    /// 「这条 N 字」 for the open edit box (or the add form).
    pub fn draft_chars(&self) -> usize {
        if let Some((_, draft)) = &self.editing {
            char_count(draft.trim())
        } else if let Some(new) = &self.adding {
            char_count(new.text.trim())
        } else {
            0
        }
    }

    /// The profile total a save of this draft would reach: what is used now,
    /// minus the entry being edited, plus the draft.
    fn profile_total_with(&self, replacing: Option<&str>, draft: &str) -> usize {
        let old = replacing
            .and_then(|id| self.memories.iter().find(|m| m.id == id))
            .filter(|m| place_of(m) == Place::Profile)
            .map_or(0, |m| char_count(&m.text));
        (self.profile_usage().used + char_count(draft.trim())).saturating_sub(old)
    }

    /// The host refused a save from the open edit box.
    pub fn entry_refused(&mut self, id: &str, why: Refusal) {
        let n = match (&self.editing, why) {
            (Some((_, draft)), Refusal::ProfileFull) => self.profile_total_with(Some(id), draft),
            (Some((_, draft)), _) => char_count(draft.trim()),
            (None, _) => 0,
        };
        self.busy = false;
        self.entry_note = Some((id.to_string(), why.copy(n)));
    }

    /// The host refused the open add form.
    pub fn add_refused(&mut self, why: Refusal) {
        let n = match (&self.adding, why) {
            (Some(new), Refusal::ProfileFull) => self.profile_total_with(None, &new.text),
            (Some(new), _) => char_count(new.text.trim()),
            (None, _) => 0,
        };
        self.busy = false;
        self.add_note = Some(why.copy(n));
    }

    /// 「删除后，所有 bro 都不再读到这条。」 for a profile entry, the
    /// 「…不再记得…」 one for everything in the second section.
    pub fn delete_ask_for(&self, id: &str) -> Key {
        match self.memories.iter().find(|m| m.id == id).map(place_of) {
            Some(Place::Profile) => Key::AboutDeleteProfileAsk,
            _ => Key::AboutDeleteSharedAsk,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use robroz_contract::MemorySource;

    fn mem(id: &str, scope: &str, kind: MemoryKind, status: MemoryStatus, text: &str) -> Memory {
        Memory {
            id: id.into(),
            scope: scope.into(),
            kind,
            text: text.into(),
            source: MemorySource::User,
            status,
            created_at: format!("2026-12-01T10:00:{id:0>2}Z"),
            updated_at: format!("2026-12-01T10:00:{id:0>2}Z"),
            confirm_id: None,
            source_task_id: None,
        }
    }

    fn book(memories: Vec<Memory>) -> Book {
        let mut b = Book::default();
        b.load(memories);
        b
    }

    fn profile(id: &str, n: usize) -> Memory {
        mem(
            id,
            "user",
            MemoryKind::Profile,
            MemoryStatus::Kept,
            &"字".repeat(n),
        )
    }

    fn ids<'a>(v: impl IntoIterator<Item = &'a Memory>) -> Vec<&'a str> {
        v.into_iter().map(|m| m.id.as_str()).collect()
    }

    #[test]
    fn characters_are_scalar_values_not_bytes_or_utf16_units() {
        assert_eq!(char_count(""), 0);
        assert_eq!(char_count("abc"), 3);
        assert_eq!(char_count("名字：PandaQuQ"), 11);
        // An emoji is one character, though 4 bytes and 2 UTF-16 units.
        assert_eq!(char_count("😀"), 1);
        assert_eq!("😀".len(), 4);
        assert_eq!("😀".encode_utf16().count(), 2);
        assert_eq!(char_count("周报😀😀"), 4);
        // Scalar values, like the host: a ZWJ family is 5.
        assert_eq!(char_count("👨‍👩‍👧"), 5);
    }

    #[test]
    fn usage_levels_switch_at_ninety_percent() {
        let _zh = crate::i18n::scoped(crate::i18n::Locale::Zh);
        let at = |used| Usage { used };
        assert_eq!(at(0).level(), Level::Normal);
        assert_eq!(at(899).level(), Level::Normal);
        assert_eq!(at(899).note(), None);
        assert_eq!(at(900).level(), Level::Near, "90% is near");
        assert_eq!(at(900).note().as_deref(), Some("快满了，还能写 100 字"));
        assert_eq!(at(954).note().as_deref(), Some("快满了，还能写 46 字"));
        assert_eq!(at(999).note().as_deref(), Some("快满了，还能写 1 字"));
        assert_eq!(at(1000).level(), Level::Full);
        assert_eq!(at(1000).note().as_deref(), Some("已满"));
        assert_eq!(at(76).text(), "76 / 1000 字");
        assert_eq!(at(0).fraction(), 0.0);
        assert!((at(500).fraction() - 0.5).abs() < f32::EPSILON);
        assert_eq!(at(1200).fraction(), 1.0, "the bar never overflows");
        assert_eq!(at(1200).left(), 0);
    }

    #[test]
    fn usage_counts_kept_and_pending_profile_entries_by_characters() {
        let mut pending = mem(
            "3",
            "user",
            MemoryKind::Profile,
            MemoryStatus::Pending,
            "我不吃香菜😀",
        );
        pending.confirm_id = Some("c3".into());
        let b = book(vec![
            profile("1", 10),
            mem(
                "2",
                "user",
                MemoryKind::Profile,
                MemoryStatus::Kept,
                "😀😀😀",
            ),
            pending,
            // Not counted: rejected, shared, a bro's own, other kinds.
            mem(
                "4",
                "user",
                MemoryKind::Profile,
                MemoryStatus::Rejected,
                "不要",
            ),
            mem(
                "5",
                "shared",
                MemoryKind::Habit,
                MemoryStatus::Kept,
                "共享的",
            ),
            mem(
                "6",
                "bot:ada",
                MemoryKind::Profile,
                MemoryStatus::Kept,
                "只给 Ada",
            ),
            mem(
                "7",
                "user",
                MemoryKind::Habit,
                MemoryStatus::Kept,
                "旧的习惯",
            ),
        ]);
        assert_eq!(b.profile_usage(), Usage { used: 10 + 3 + 6 });
    }

    #[test]
    fn scope_is_read_exactly_like_the_contract_does() {
        assert_eq!(Scope::from_wire("user"), Scope::User);
        assert_eq!(Scope::from_wire("shared"), Scope::Shared);
        assert_eq!(Scope::from_wire("bot:ada"), Scope::Bot("ada".into()));
        for raw in [
            "team", "group:g1", "Shared", " shared", "user ", "bot:", "bot:a b", "",
        ] {
            assert_eq!(Scope::from_wire(raw), Scope::Other(raw.into()), "{raw:?}");
        }
    }

    #[test]
    fn entries_land_in_one_section_and_none_is_dropped() {
        let mut pending = mem(
            "2",
            "user",
            MemoryKind::Profile,
            MemoryStatus::Pending,
            "旧的待确认",
        );
        pending.confirm_id = Some("c2".into());
        let b = book(vec![
            mem(
                "1",
                "user",
                MemoryKind::Profile,
                MemoryStatus::Kept,
                "名字：A",
            ),
            pending,
            mem(
                "3",
                "shared",
                MemoryKind::Habit,
                MemoryStatus::Kept,
                "共享 1",
            ),
            mem(
                "4",
                "shared",
                MemoryKind::Project,
                MemoryStatus::Kept,
                "共享 2",
            ),
            mem(
                "5",
                "team",
                MemoryKind::Project,
                MemoryStatus::Kept,
                "未知范围",
            ),
            mem(
                "6",
                "bot:ada",
                MemoryKind::Habit,
                MemoryStatus::Kept,
                "Ada 的",
            ),
            mem(
                "7",
                "user",
                MemoryKind::Habit,
                MemoryStatus::Kept,
                "迁移前遗留",
            ),
            mem(
                "8",
                "user",
                MemoryKind::Profile,
                MemoryStatus::Rejected,
                "不要的",
            ),
            mem(
                "9",
                "group:g1",
                MemoryKind::Habit,
                MemoryStatus::Pending,
                "未知待定",
            ),
        ]);
        let s = b.about();
        assert_eq!(ids(s.pending.iter().copied()), ["2"]);
        assert_eq!(ids(s.profile.iter().copied()), ["1"]);
        // Newest first; real shared entries carry no label.
        assert_eq!(
            s.shared
                .iter()
                .map(|r| (r.memory.id.as_str(), r.label))
                .collect::<Vec<_>>(),
            [
                ("9", Some("group:g1")),
                ("7", Some("user")),
                ("5", Some("team")),
                ("4", None),
                ("3", None),
            ]
        );
        assert!(s.shared.iter().all(|r| r.unreadable() == r.label.is_some()));
        // The bro's own memory stays on the 记忆 page, the rejected one is gone.
        let listed = s.pending.len() + s.profile.len() + s.shared.len();
        assert_eq!(listed, 7);
        assert_eq!(b.bro_count(), 3);
    }

    #[test]
    fn an_edit_does_not_move_a_row() {
        let mut b = book(vec![
            mem("1", "shared", MemoryKind::Habit, MemoryStatus::Kept, "a"),
            mem("2", "shared", MemoryKind::Habit, MemoryStatus::Kept, "b"),
        ]);
        assert_eq!(ids(b.about().shared.iter().map(|r| r.memory)), ["2", "1"]);
        let mut row = b.memories.iter().find(|m| m.id == "1").unwrap().clone();
        row.text = "a2".into();
        row.updated_at = "2026-12-02T00:00:00Z".into();
        b.saved(row);
        assert_eq!(ids(b.about().shared.iter().map(|r| r.memory)), ["2", "1"]);
    }

    #[test]
    fn host_codes_map_to_the_spec_copy_never_the_host_text() {
        let _zh = crate::i18n::scoped(crate::i18n::Locale::Zh);
        assert_eq!(
            Refusal::from_code("profile_memory_full"),
            Some(Refusal::ProfileFull)
        );
        assert_eq!(
            Refusal::from_code("profile_scope_kind"),
            Some(Refusal::ProfileScopeKind)
        );
        assert_eq!(
            Refusal::from_code("memory_too_long"),
            Some(Refusal::TooLong)
        );
        assert_eq!(Refusal::from_code("bad_scope"), None);
        assert_eq!(Refusal::from_code(""), None);
        assert_eq!(
            Refusal::ProfileFull.copy(1060),
            "没保存：我的资料最多 1000 字，加上这条会到 1060 字。先删掉或改短几条，再保存。"
        );
        assert_eq!(
            Refusal::ProfileScopeKind.copy(0),
            "没保存：我的资料只能放关于你的基础信息。工作习惯和项目记录请加到「所有 bro 都记得」，或者记到某个 bro 自己的记忆里。"
        );
        assert_eq!(
            Refusal::TooLong.copy(2048),
            "没保存：单条最多 2000 字，这条 2048 字。"
        );
    }

    #[test]
    fn english_copy_exists_for_every_refusal() {
        let _en = crate::i18n::scoped(crate::i18n::Locale::En);
        for r in [
            Refusal::ProfileFull,
            Refusal::ProfileScopeKind,
            Refusal::TooLong,
        ] {
            assert!(r.copy(7).starts_with("Not saved: "), "{r:?}");
        }
        assert!(Refusal::ProfileFull.copy(1060).contains("1060"));
    }

    #[test]
    fn a_refused_save_reports_the_total_it_would_reach() {
        let _zh = crate::i18n::scoped(crate::i18n::Locale::Zh);
        // 954 characters used, as in the 「接近上限」 mock.
        let mut b = book(vec![profile("1", 900), profile("2", 54)]);
        assert_eq!(b.profile_usage().used, 954);

        // New 106-character entry: 954 + 106 = 1060.
        b.open_add_about(false);
        b.adding.as_mut().unwrap().text = format!("  {}  ", "字".repeat(106));
        b.busy = true;
        b.add_refused(Refusal::ProfileFull);
        assert!(!b.busy);
        assert_eq!(
            b.add_note.as_deref(),
            Some("没保存：我的资料最多 1000 字，加上这条会到 1060 字。先删掉或改短几条，再保存。")
        );

        // Editing the 54-character entry into 200 characters: 900 + 200.
        b.start_edit("2");
        b.edit_text("字".repeat(200));
        b.busy = true;
        b.entry_refused("2", Refusal::ProfileFull);
        assert_eq!(
            b.note_for("2"),
            Some("没保存：我的资料最多 1000 字，加上这条会到 1100 字。先删掉或改短几条，再保存。")
        );
        // Too long reports the draft's own length.
        b.edit_text("😀".repeat(2048));
        b.entry_refused("2", Refusal::TooLong);
        assert_eq!(
            b.note_for("2"),
            Some("没保存：单条最多 2000 字，这条 2048 字。")
        );
    }

    #[test]
    fn over_2000_characters_can_be_sent_on_this_page_only() {
        let mut b = book(vec![mem(
            "1",
            "shared",
            MemoryKind::Habit,
            MemoryStatus::Kept,
            "短",
        )]);
        b.open_add_about(true);
        b.adding.as_mut().unwrap().text = "字".repeat(2048);
        assert!(!b.can_add(), "the 记忆 page keeps 保存 grey");
        b.over_limit_ok = true;
        assert!(b.can_add(), "here the host says no, in the page's words");
        b.adding.as_mut().unwrap().text = "   ".into();
        assert!(!b.can_add(), "empty is never sent");
        b.start_edit("1");
        b.edit_text("字".repeat(2001));
        assert!(b.can_save_edit());
        b.edit_text("   ".into());
        assert!(!b.can_save_edit());
    }

    #[test]
    fn add_writes_profile_to_user_and_anything_to_shared() {
        let mut b = book(vec![]);
        b.open_add_about(false);
        let new = b.adding.clone().unwrap();
        assert_eq!(
            (new.scope.as_deref(), new.kind),
            (Some("user"), MemoryKind::Profile)
        );
        assert_eq!(b.adding_shared(), Some(false));
        b.open_add_about(true);
        let new = b.adding.clone().unwrap();
        assert_eq!(new.scope.as_deref(), Some("shared"));
        assert_eq!(b.adding_shared(), Some(true));
        b.close_add();
        assert_eq!(b.adding_shared(), None);
    }

    #[test]
    fn draft_length_counts_the_trimmed_characters() {
        let mut b = book(vec![profile("1", 5)]);
        assert_eq!(b.draft_chars(), 0);
        b.start_edit("1");
        b.edit_text("  日期写成「12月7日」😀 ".into());
        assert_eq!(b.draft_chars(), 12);
    }

    #[test]
    fn delete_asks_with_the_section_s_own_sentence() {
        let _zh = crate::i18n::scoped(crate::i18n::Locale::Zh);
        let b = book(vec![
            profile("1", 3),
            mem("2", "shared", MemoryKind::Habit, MemoryStatus::Kept, "x"),
            mem("3", "team", MemoryKind::Habit, MemoryStatus::Kept, "y"),
        ]);
        assert_eq!(
            b.delete_ask_for("1").as_str(),
            "删除后，所有 bro 都不再读到这条。"
        );
        assert_eq!(
            b.delete_ask_for("2").as_str(),
            "删除后，所有 bro 都不再记得这条。"
        );
        assert_eq!(
            b.delete_ask_for("3").as_str(),
            "删除后，所有 bro 都不再记得这条。"
        );
    }

    #[test]
    fn page_copy_matches_the_design_spec() {
        let _zh = crate::i18n::scoped(crate::i18n::Locale::Zh);
        assert_eq!(TITLE.as_str(), "关于我");
        assert_eq!(LEAD.as_str(), "bro 记住的关于你的事。");
        assert_eq!(PROFILE_TITLE.as_str(), "我的资料");
        assert_eq!(
            PROFILE_DESC.as_str(),
            "所有 bro 都能读，只有你能改。和待确认的一起算，最多 1000 字。"
        );
        assert_eq!(SHARED_TITLE.as_str(), "所有 bro 都记得");
        assert_eq!(
            SHARED_DESC.as_str(),
            "只存一份，每个 bro 都会读到。bro 先读自己的记忆，再读这里的，两边合起来最多 4000 字；这次放不下的先不读，这里不会删。"
        );
        assert_eq!(
            [ADD, EDIT, DELETE, CANCEL, SAVE].map(Key::as_str),
            ["添加", "编辑", "删除", "取消", "保存"]
        );
        assert_eq!(
            [PENDING_TAG, PENDING_HINT, PENDING_NO, PENDING_KEEP].map(Key::as_str),
            ["等你确认", "确认后才会用", "不要", "保留"]
        );
        assert_eq!(
            EMPTY_PROFILE.as_str(),
            "还没有资料。点「添加」，写一条关于你的基础信息。"
        );
        assert_eq!(
            EMPTY_SHARED.as_str(),
            "还没有共享的记忆。这里写的事，每个 bro 都会记得。"
        );
        assert_eq!(UNREADABLE.as_str(), "bro 暂时读不到这条");
        assert_eq!(Key::AboutSharedCount.fill(&[&4]), "4 条");
        assert_eq!(Key::AboutEntryChars.fill(&[&106]), "这条 106 字");
        assert_eq!(Key::AboutFull.as_str(), "已满");
    }
}
