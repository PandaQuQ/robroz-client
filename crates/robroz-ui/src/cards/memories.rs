//! 记忆 page view model (robroz#62 `/api/memories`): what each bro may
//! remember about the person, grouped by who may use it, with inline edit,
//! a one-step confirm before 忘掉, and a small form to write one down.

use super::about::{place_of, Place};
use crate::i18n::Key;
use chrono::{DateTime, Datelike, Local, TimeZone};
use robroz_contract::{Memory, MemoryKind, MemoryScope, MemoryStatus};

pub const TITLE: Key = Key::MemoriesTitle;
pub const EMPTY_TITLE: Key = Key::MemoriesEmptyTitle;
pub const EMPTY_HINT: Key = Key::MemoriesEmptyHint;
pub const ALL_BROS: Key = Key::MemoriesAllBros;
pub const PENDING_TAG: Key = Key::MemoriesPendingTag;
pub const PENDING_HEAD: Key = Key::MemoriesPendingHead;
pub const KEPT_HEAD: Key = Key::MemoriesKeptHead;
pub const ADD: Key = Key::MemoriesAdd;
pub const EDIT: Key = Key::MemoriesEdit;
pub const SAVE: Key = Key::MemoriesSave;
pub const CANCEL: Key = Key::MemoriesCancel;
pub const FORGET: Key = Key::MemoriesForget;
pub const FORGET_ASK: Key = Key::MemoriesForgetAsk;
pub const NEW_PLACEHOLDER: Key = Key::MemoriesNewPlaceholder;
pub const TOO_LONG: Key = Key::MemoriesTooLong;
pub const EMPTY_TEXT: Key = Key::MemoriesEmptyText;
/// Shown next to the time right after a save.
pub const SAVED: Key = Key::MemoriesSaved;
/// Under the scope choices until one is picked.
pub const PICK_SCOPE: Key = Key::MemoriesPickScope;
/// Inline failure: 「没保存：<reason>」.
pub fn failed(reason: &str) -> String {
    Key::NotSaved.fill(&[&crate::i18n::host_text(reason)])
}

/// 资料 / 习惯 / 项目.
pub fn kind_label(kind: MemoryKind) -> &'static str {
    match kind {
        MemoryKind::Profile => Key::MemoriesKindProfile.as_str(),
        MemoryKind::Habit => Key::MemoriesKindHabit.as_str(),
        MemoryKind::Project => Key::MemoriesKindProject.as_str(),
    }
}

/// 「所有 bro」 or 「只给 Ada」. An unknown bro shows its id.
/// Top filter pill on the 记忆 page (P0-1: 全部 / 全局 / 当前对话).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MemoryScopeFilter {
    #[default]
    All,
    Global,
    Conversation,
}

impl MemoryScopeFilter {
    pub const ALL: [Self; 3] = [Self::All, Self::Global, Self::Conversation];

    pub fn label(self) -> Key {
        match self {
            Self::All => Key::MemoriesFilterAll,
            Self::Global => Key::MemoriesFilterGlobal,
            Self::Conversation => Key::MemoriesFilterConversation,
        }
    }
}

/// Light per-entry source tag: 「全局」 or 「当前对话」 (P0-1).
pub fn source_tag_key(scope: &str) -> Key {
    match MemoryScope::from_wire(scope) {
        MemoryScope::Conversation(_) => Key::MemoriesSourceConversation,
        _ => Key::MemoriesSourceGlobal,
    }
}

pub fn scope_label(scope: &str, bros: &[(String, String)]) -> String {
    match MemoryScope::parse(scope) {
        Some(MemoryScope::Bot(id)) => {
            let name = bros
                .iter()
                .find(|(b, _)| *b == id)
                .map_or(id.as_str(), |(_, n)| n.as_str());
            Key::MemoriesOnlyFor.fill(&[&name])
        }
        Some(MemoryScope::Conversation(_)) => Key::MemoriesFilterConversation.to_string(),
        Some(MemoryScope::Shared) => Key::MemoriesFilterGlobal.to_string(),
        _ => ALL_BROS.to_string(),
    }
}

/// The add form's hint row once a scope is picked: 「所有 bro 都能用」
/// or 「只给 Bob 用」 or 「仅当前对话可用」. Same row as [`PICK_SCOPE`], so 保存 never moves.
pub fn chosen_scope_text(scope: &str, bros: &[(String, String)]) -> String {
    match MemoryScope::parse(scope) {
        Some(MemoryScope::Bot(id)) => {
            let name = bros
                .iter()
                .find(|(b, _)| *b == id)
                .map_or(id.as_str(), |(_, n)| n.as_str());
            Key::MemoriesChosenBot.fill(&[&name])
        }
        Some(MemoryScope::Conversation(_)) => Key::MemoriesChosenConversation.into(),
        Some(MemoryScope::Shared) => Key::MemoriesChosenGlobal.into(),
        _ => Key::MemoriesChosenAll.into(),
    }
}

/// Updated time in local time: `11月20日 10:31`, or `今天 10:31`.
pub fn updated_text_in<Tz: TimeZone>(at: &str, now: i64, tz: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let Ok(t) = DateTime::parse_from_rfc3339(at) else {
        return String::new();
    };
    let local = t.with_timezone(tz);
    let today = tz
        .timestamp_opt(now, 0)
        .single()
        .map(|n| n.date_naive() == local.date_naive())
        .unwrap_or(false);
    if today {
        Key::StatusToday.fill(&[&local.format("%H:%M")])
    } else {
        format!(
            "{} {}",
            crate::i18n::month_day(local.month(), local.day()),
            local.format("%H:%M")
        )
    }
}

pub fn updated_text(at: &str, now: i64) -> String {
    updated_text_in(at, now, &Local)
}

/// One scope's memories: pending apart from kept, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group<'a> {
    /// The wire scope (`user` or `bot:<id>`).
    pub scope: String,
    pub title: String,
    pub pending: Vec<&'a Memory>,
    pub kept: Vec<&'a Memory>,
}

impl Group<'_> {
    /// Sub-heads with counts, in page order: 「待确认 N」 when there are
    /// pending entries, and 「已记下 N」 whenever there are kept ones, even if
    /// nothing is pending, so every scope group reads the same.
    pub fn heads(&self) -> Vec<(&'static str, usize)> {
        let mut out = Vec::new();
        if !self.pending.is_empty() {
            out.push((PENDING_HEAD.as_str(), self.pending.len()));
        }
        if !self.kept.is_empty() {
            out.push((KEPT_HEAD.as_str(), self.kept.len()));
        }
        out
    }
}

/// The new-memory form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMemory {
    /// `None` until the person picks one; 保存 stays grey until then.
    pub scope: Option<String>,
    pub kind: MemoryKind,
    pub text: String,
}

impl Default for NewMemory {
    fn default() -> Self {
        Self {
            scope: None,
            kind: MemoryKind::Profile,
            text: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Book {
    pub memories: Vec<Memory>,
    /// `(bot id, name)` in the host's order, for scope titles and the form.
    pub bros: Vec<(String, String)>,
    pub loaded: bool,
    /// Inline edit: `(id, draft)`.
    pub editing: Option<(String, String)>,
    /// 忘掉 asked once, waiting for the second click.
    pub confirm_forget: Option<String>,
    /// The 记一条 form, when open.
    pub adding: Option<NewMemory>,
    /// A request is in flight.
    pub busy: bool,
    /// Page-level problem (the list did not load), shown at the top.
    pub note: Option<String>,
    /// A failed save or forget, shown under that entry: `(id, text)`.
    pub entry_note: Option<(String, String)>,
    /// A failed 记一条, shown in the form.
    pub add_note: Option<String>,
    /// The entry saved last, marked 已保存 until the next action.
    pub just_saved: Option<String>,
    /// The 关于我 page is open: a draft over 2000 characters can still be sent,
    /// so the host's refusal (and the page's copy for it) is what the person
    /// sees. The 记忆 page keeps 保存 grey instead.
    pub over_limit_ok: bool,
    /// Active filter tab on the 记忆 page (default: 全部).
    pub scope_filter: MemoryScopeFilter,
    /// Active conversation id (`groupId`) when opened from a chat, for `conv:<groupId>` isolation.
    pub active_group_id: Option<String>,
}

/// Why a text cannot be saved, or `None` when it can.
pub fn text_problem(text: &str) -> Option<&'static str> {
    let t = text.trim();
    if t.is_empty() {
        Some(EMPTY_TEXT.as_str())
    } else if t.chars().count() > robroz_contract::MEMORY_TEXT_MAX {
        Some(TOO_LONG.as_str())
    } else {
        None
    }
}

impl Book {
    fn clear_notes(&mut self) {
        self.note = None;
        self.entry_note = None;
        self.add_note = None;
        self.just_saved = None;
    }

    /// The inline note under this entry, if its last request failed.
    pub fn note_for(&self, id: &str) -> Option<&str> {
        self.entry_note
            .as_ref()
            .filter(|(e, _)| e == id)
            .map(|(_, n)| n.as_str())
    }

    /// A save or forget of this entry failed: say so under it.
    pub fn entry_failed(&mut self, id: &str, reason: &str) {
        self.busy = false;
        self.entry_note = Some((id.to_string(), failed(reason)));
    }

    /// 记下 / 不用 did not go through: the note under the entry, as given.
    pub fn decide_failed(&mut self, id: &str, note: &str) {
        self.busy = false;
        self.entry_note = Some((id.to_string(), note.to_string()));
    }

    /// 记一条 failed: say so in the form and keep what was typed.
    pub fn add_failed(&mut self, reason: &str) {
        self.busy = false;
        self.add_note = Some(failed(reason));
    }

    /// Not empty, and within the limit unless the 关于我 page is open.
    fn text_ok(&self, text: &str) -> bool {
        match text_problem(text) {
            None => true,
            Some(_) => self.over_limit_ok && !text.trim().is_empty(),
        }
    }

    /// 改 can save: text not empty, within the limit, and changed.
    pub fn can_save_edit(&self) -> bool {
        let Some((id, draft)) = &self.editing else {
            return false;
        };
        let Some(m) = self.memories.iter().find(|m| &m.id == id) else {
            return false;
        };
        !self.busy && self.text_ok(draft) && draft.trim() != m.text.trim()
    }

    /// 记一条 can save: a scope picked and some text within the limit.
    pub fn can_add(&self) -> bool {
        self.adding
            .as_ref()
            .is_some_and(|n| !self.busy && n.scope.is_some() && self.text_ok(&n.text))
    }

    pub fn load(&mut self, mut memories: Vec<Memory>) {
        // Rejected ones are never listed; the host leaves them out by default.
        memories.retain(|m| m.status != MemoryStatus::Rejected);
        memories.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        self.memories = memories;
        self.loaded = true;
        if let Some((id, _)) = &self.editing {
            if !self.memories.iter().any(|m| &m.id == id) {
                self.editing = None;
            }
        }
    }

    pub fn set_active_group(&mut self, group_id: Option<String>) {
        self.active_group_id = group_id;
        if self.active_group_id.is_none() && self.scope_filter == MemoryScopeFilter::Conversation {
            self.scope_filter = MemoryScopeFilter::All;
        }
    }

    pub fn set_scope_filter(&mut self, filter: MemoryScopeFilter) {
        if filter == MemoryScopeFilter::Conversation && self.active_group_id.is_none() {
            return;
        }
        self.scope_filter = filter;
    }

    fn visible_in_memories(&self, m: &Memory) -> bool {
        match place_of(m) {
            Place::Bro => matches!(
                self.scope_filter,
                MemoryScopeFilter::All | MemoryScopeFilter::Global
            ),
            Place::Shared => matches!(
                self.scope_filter,
                MemoryScopeFilter::All | MemoryScopeFilter::Global
            ),
            Place::Conversation(gid) => {
                self.active_group_id.as_deref() == Some(gid.as_str())
                    && matches!(
                        self.scope_filter,
                        MemoryScopeFilter::All | MemoryScopeFilter::Conversation
                    )
            }
            _ => false,
        }
    }

    /// Nothing visible under the current 记忆 tab.
    pub fn is_empty(&self) -> bool {
        !self.memories.iter().any(|m| self.visible_in_memories(m))
    }

    /// Entries visible under the current 记忆 tab.
    pub fn bro_count(&self) -> usize {
        self.memories
            .iter()
            .filter(|m| self.visible_in_memories(m))
            .count()
    }

    /// Forget half-finished work from the other page: an open edit, add form,
    /// delete question and notes. Called when either page is opened.
    pub fn reset_ui(&mut self, about: bool) {
        self.editing = None;
        self.confirm_forget = None;
        self.adding = None;
        self.over_limit_ok = about;
        self.clear_notes();
    }

    /// One group per bro in the host's bro order, then bros the host no longer
    /// lists. Empty scopes are left out. Profile and shared entries belong to
    /// the 关于我 page.
    pub fn groups(&self) -> Vec<Group<'_>> {
        let mut scopes: Vec<String> = Vec::new();
        if let Some(gid) = &self.active_group_id {
            if matches!(
                self.scope_filter,
                MemoryScopeFilter::All | MemoryScopeFilter::Conversation
            ) {
                scopes.push(MemoryScope::for_conversation(gid).to_string());
            }
        }
        if matches!(
            self.scope_filter,
            MemoryScopeFilter::All | MemoryScopeFilter::Global
        ) {
            scopes.push(MemoryScope::Shared.to_string());
            scopes.extend(
                self.bros
                    .iter()
                    .map(|(id, _)| MemoryScope::for_bot(id).to_string()),
            );
        }
        for m in self.memories.iter().filter(|m| self.visible_in_memories(m)) {
            if !scopes.contains(&m.scope) {
                scopes.push(m.scope.clone());
            }
        }
        scopes
            .into_iter()
            .filter_map(|scope| {
                let mine = |m: &&Memory| {
                    self.visible_in_memories(m)
                        && (MemoryScope::parse(&m.scope)
                            .map(|s| s.to_string())
                            .as_deref()
                            == Some(scope.as_str())
                            || m.scope == scope)
                };
                let pending: Vec<_> = self
                    .memories
                    .iter()
                    .filter(mine)
                    .filter(|m| m.status == MemoryStatus::Pending)
                    .collect();
                let kept: Vec<_> = self
                    .memories
                    .iter()
                    .filter(mine)
                    .filter(|m| m.status == MemoryStatus::Kept)
                    .collect();
                (!pending.is_empty() || !kept.is_empty()).then(|| Group {
                    title: scope_label(&scope, &self.bros),
                    scope,
                    pending,
                    kept,
                })
            })
            .collect()
    }

    pub fn start_edit(&mut self, id: &str) {
        if let Some(m) = self.memories.iter().find(|m| m.id == id) {
            self.editing = Some((id.to_string(), m.text.clone()));
            self.confirm_forget = None;
            self.clear_notes();
        }
    }

    pub fn edit_text(&mut self, text: String) {
        if let Some((_, draft)) = &mut self.editing {
            *draft = text;
        }
    }

    pub fn cancel_edit(&mut self) {
        self.editing = None;
        self.clear_notes();
    }

    /// The PATCH to send for the open edit: `(id, trimmed text)`, or a note.
    pub fn edit_to_save(&mut self) -> Option<(String, String)> {
        if !self.can_save_edit() {
            return None;
        }
        let (id, draft) = self.editing.clone()?;
        self.entry_note = None;
        Some((id, draft.trim().to_string()))
    }

    /// The host's row after PATCH replaces ours and closes the edit.
    pub fn saved(&mut self, memory: Memory) {
        let id = memory.id.clone();
        if let Some(slot) = self.memories.iter_mut().find(|m| m.id == memory.id) {
            *slot = memory;
        }
        self.memories
            .sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        self.busy = false;
        self.editing = None;
        self.clear_notes();
        self.just_saved = Some(id);
    }

    /// First click on 忘掉: ask once.
    pub fn ask_forget(&mut self, id: &str) {
        self.confirm_forget = Some(id.to_string());
        self.editing = None;
        self.clear_notes();
    }

    pub fn cancel_forget(&mut self) {
        self.confirm_forget = None;
    }

    /// Second click: the id to DELETE, if one was asked.
    pub fn forget_to_send(&mut self) -> Option<String> {
        self.confirm_forget.take()
    }

    /// DELETE succeeded (204, also when it was already gone): drop it.
    /// 记下 / 不用 on a pending entry: the confirm card id to answer, or
    /// `None` when there is nothing to send (no card, not pending, busy).
    pub fn decide_to_send(&mut self, id: &str) -> Option<String> {
        if self.busy {
            return None;
        }
        let confirm = self
            .memories
            .iter()
            .find(|m| m.id == id && m.status == MemoryStatus::Pending)?
            .confirm_id
            .clone()?;
        self.clear_notes();
        self.busy = true;
        Some(confirm)
    }

    /// The host took the answer.
    pub fn decided(&mut self, id: &str, keep: bool) {
        self.busy = false;
        self.answered(id, keep);
    }

    /// A pending entry was answered, here or on its chat card: 记下 moves it
    /// to 已记下, 不用 takes it off the page (rejected is not listed).
    pub fn answered(&mut self, id: &str, keep: bool) {
        if !keep {
            self.memories.retain(|m| m.id != id);
            return;
        }
        if let Some(m) = self.memories.iter_mut().find(|m| m.id == id) {
            m.status = MemoryStatus::Kept;
            m.confirm_id = None;
        }
    }

    pub fn forgotten(&mut self, id: &str) {
        self.busy = false;
        self.memories.retain(|m| m.id != id);
        if self.editing.as_ref().is_some_and(|(e, _)| e == id) {
            self.editing = None;
        }
    }

    pub fn open_add(&mut self) {
        // P0-1: New memory defaults to current tab (All -> Global; Global -> Global; Conversation -> conv:<groupId>).
        let default_scope = match self.scope_filter {
            MemoryScopeFilter::Conversation => self
                .active_group_id
                .as_deref()
                .map(|gid| MemoryScope::for_conversation(gid).to_string()),
            MemoryScopeFilter::All | MemoryScopeFilter::Global => {
                if self.active_group_id.is_some() {
                    Some(MemoryScope::Shared.to_string())
                } else {
                    None
                }
            }
        };
        self.adding = Some(NewMemory {
            scope: default_scope,
            ..NewMemory::default()
        });
        self.editing = None;
        self.confirm_forget = None;
        self.clear_notes();
    }

    pub fn close_add(&mut self) {
        self.adding = None;
        self.clear_notes();
    }

    /// The POST to send for the form, or a note.
    pub fn add_to_send(&mut self) -> Option<NewMemory> {
        if !self.can_add() {
            return None;
        }
        let new = self.adding.clone()?;
        self.add_note = None;
        Some(NewMemory {
            text: new.text.trim().to_string(),
            ..new
        })
    }

    /// POST succeeded: newest first, form closed, marked 已保存.
    pub fn added(&mut self, memory: Memory) {
        self.busy = false;
        let id = memory.id.clone();
        self.memories.insert(0, memory);
        self.adding = None;
        self.clear_notes();
        self.just_saved = Some(id);
    }

    /// The add form's hint row: [`PICK_SCOPE`] until a scope is picked,
    /// then the picked result. `None` when the form is closed.
    pub fn add_scope_hint(&self) -> Option<String> {
        let new = self.adding.as_ref()?;
        Some(match &new.scope {
            None => PICK_SCOPE.to_string(),
            Some(scope) => chosen_scope_text(scope, &self.bros),
        })
    }

    pub fn scope_choices(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        out.push((
            MemoryScope::Shared.to_string(),
            Key::MemoriesFilterGlobal.to_string(),
        ));
        if let Some(gid) = &self.active_group_id {
            out.push((
                MemoryScope::for_conversation(gid).to_string(),
                Key::MemoriesFilterConversation.to_string(),
            ));
        }
        out.extend(self.bros.iter().map(|(id, name)| {
            (
                MemoryScope::for_bot(id).to_string(),
                Key::MemoriesOnlyFor.fill(&[name]),
            )
        }));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use robroz_contract::MemorySource;

    fn mem(id: &str, scope: &str, kind: MemoryKind, status: MemoryStatus, at: &str) -> Memory {
        Memory {
            id: id.into(),
            scope: scope.into(),
            kind,
            text: format!("记忆 {id}"),
            source: MemorySource::User,
            status,
            created_at: at.into(),
            updated_at: at.into(),
            confirm_id: None,
            source_task_id: None,
        }
    }

    fn book() -> Book {
        let mut b = Book {
            bros: vec![
                ("bot-ada".into(), "Ada".into()),
                ("bot-bob".into(), "Bob".into()),
            ],
            ..Book::default()
        };
        b.load(vec![
            mem(
                "1",
                "bot:bot-bob",
                MemoryKind::Habit,
                MemoryStatus::Kept,
                "2026-11-20T09:00:00Z",
            ),
            mem(
                "2",
                "user",
                MemoryKind::Profile,
                MemoryStatus::Kept,
                "2026-11-20T08:00:00Z",
            ),
            mem(
                "3",
                "bot:bot-ada",
                MemoryKind::Project,
                MemoryStatus::Pending,
                "2026-11-20T10:00:00Z",
            ),
            mem(
                "4",
                "user",
                MemoryKind::Habit,
                MemoryStatus::Pending,
                "2026-11-20T07:00:00Z",
            ),
            mem(
                "5",
                "bot:bot-ada",
                MemoryKind::Habit,
                MemoryStatus::Kept,
                "2026-11-20T06:00:00Z",
            ),
            mem(
                "6",
                "user",
                MemoryKind::Project,
                MemoryStatus::Rejected,
                "2026-11-20T11:00:00Z",
            ),
        ]);
        b
    }

    #[test]
    fn labels() {
        let _zh = crate::i18n::scoped(crate::i18n::Locale::Zh);
        assert_eq!(kind_label(MemoryKind::Profile), "资料");
        assert_eq!(kind_label(MemoryKind::Habit), "习惯");
        assert_eq!(kind_label(MemoryKind::Project), "项目");
        let bros = vec![("bot-ada".to_string(), "Ada".to_string())];
        assert_eq!(scope_label("user", &bros), "所有 bro");
        assert_eq!(scope_label("bot:bot-ada", &bros), "只给 Ada");
        assert_eq!(scope_label("bot:bot-zed", &bros), "只给 bot-zed");
    }

    #[test]
    fn each_bro_has_a_group_pending_apart_from_kept_and_user_entries_are_not_here() {
        let _zh = crate::i18n::scoped(crate::i18n::Locale::Zh);
        let b = book();
        let g = b.groups();
        let titles: Vec<_> = g.iter().map(|g| g.title.as_str()).collect();
        // 「所有 bro」 (scope user) moved to the 关于我 page; here only bros.
        assert_eq!(titles, ["只给 Ada", "只给 Bob"]);
        let ids = |v: &Vec<&Memory>| v.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&g[0].pending), ["3"]);
        assert_eq!(ids(&g[0].kept), ["5"]);
        assert_eq!(ids(&g[1].kept), ["1"]);
        assert_eq!(b.bro_count(), 3);
        assert!(!b.is_empty());
        assert!(b
            .memories
            .iter()
            .all(|m| m.status != MemoryStatus::Rejected));
    }

    #[test]
    fn kept_head_shows_even_without_pending() {
        let mut b = book();
        let mut p = mem(
            "p",
            "bot:bot-ada",
            MemoryKind::Habit,
            MemoryStatus::Pending,
            "2026-11-20T10:00:00Z",
        );
        p.confirm_id = Some("c-p".into());
        b.memories.push(p);
        let groups = b.groups();
        for g in &groups {
            let heads = g.heads();
            if g.kept.is_empty() {
                assert!(heads.iter().all(|(h, _)| *h != KEPT_HEAD), "{}", g.title);
            } else {
                assert!(
                    heads.contains(&(KEPT_HEAD.as_str(), g.kept.len())),
                    "{}: {heads:?}",
                    g.title
                );
            }
        }
        let only_kept = groups
            .iter()
            .find(|g| g.pending.is_empty() && !g.kept.is_empty())
            .unwrap();
        assert_eq!(
            only_kept.heads(),
            [(KEPT_HEAD.as_str(), only_kept.kept.len())]
        );
        let ada = groups.iter().find(|g| g.scope == "bot:bot-ada").unwrap();
        assert_eq!(
            ada.heads()[0],
            (PENDING_HEAD.as_str(), ada.pending.len()),
            "pending first"
        );
    }

    #[test]
    fn empty_book_has_no_groups() {
        let mut b = Book::default();
        b.load(vec![]);
        assert!(b.is_empty() && b.loaded && b.groups().is_empty());
    }

    #[test]
    fn forget_needs_a_second_click_then_the_row_is_gone() {
        let mut b = book();
        assert_eq!(b.forget_to_send(), None, "nothing asked, nothing sent");
        b.ask_forget("2");
        b.cancel_forget();
        assert_eq!(b.forget_to_send(), None);
        b.ask_forget("2");
        assert_eq!(b.forget_to_send().as_deref(), Some("2"));
        assert_eq!(b.confirm_forget, None);
        b.forgotten("2");
        assert!(!b.memories.iter().any(|m| m.id == "2"));
    }

    #[test]
    fn edit_save_is_grey_until_the_text_changes_and_marks_saved() {
        let mut b = book();
        assert!(!b.can_save_edit(), "nothing open");
        b.start_edit("2");
        assert_eq!(b.editing.as_ref().unwrap().1, "记忆 2");
        assert!(!b.can_save_edit(), "unchanged");
        assert_eq!(b.edit_to_save(), None);
        b.edit_text("  记忆 2 ".into());
        assert!(!b.can_save_edit(), "only spaces changed");
        b.edit_text("   ".into());
        assert!(!b.can_save_edit(), "empty");
        b.edit_text("x".repeat(2001));
        assert!(!b.can_save_edit(), "too long");
        b.edit_text("  喜欢简短的周报 ".into());
        assert!(b.can_save_edit());
        assert_eq!(
            b.edit_to_save(),
            Some(("2".into(), "喜欢简短的周报".into()))
        );
        b.busy = true;
        assert!(!b.can_save_edit(), "grey while in flight");
        let mut row = b.memories.iter().find(|m| m.id == "2").unwrap().clone();
        row.text = "喜欢简短的周报".into();
        row.updated_at = "2026-11-20T12:00:00Z".into();
        b.saved(row);
        assert!(!b.busy);
        assert_eq!(b.editing, None);
        assert_eq!(b.memories[0].id, "2", "newest first after the edit");
        assert_eq!(
            b.memories[0].updated_at, "2026-11-20T12:00:00Z",
            "time is the host's new one"
        );
        assert_eq!(b.just_saved.as_deref(), Some("2"), "marked 已保存");
        b.start_edit("1");
        assert_eq!(b.just_saved, None, "the mark goes with the next action");
    }

    #[test]
    fn failed_save_stays_open_with_an_inline_note() {
        let _zh = crate::i18n::scoped(crate::i18n::Locale::Zh);
        let mut b = book();
        b.start_edit("2");
        b.edit_text("新的".into());
        let _ = b.edit_to_save().unwrap();
        b.busy = true;
        b.entry_failed("2", "连不上主机");
        assert!(!b.busy);
        assert_eq!(b.note_for("2"), Some("没保存：连不上主机"));
        assert_eq!(b.note_for("1"), None);
        assert_eq!(
            b.editing.as_ref().unwrap().1,
            "新的",
            "draft kept for a retry"
        );

        b.open_add();
        b.adding.as_mut().unwrap().scope = Some("user".into());
        b.adding.as_mut().unwrap().text = "x".into();
        let _ = b.add_to_send().unwrap();
        b.add_failed("scope 只能是 user 或 bot:<botId>");
        assert_eq!(
            b.add_note.as_deref(),
            Some("没保存：scope 只能是 user 或 bot:<botId>")
        );
        assert_eq!(b.adding.as_ref().unwrap().text, "x", "typed text kept");
    }

    #[test]
    fn pending_entry_is_kept_or_dropped_through_its_confirm_card() {
        let _zh = crate::i18n::scoped(crate::i18n::Locale::Zh);
        let mut b = book();
        let mut p = mem(
            "p",
            "user",
            MemoryKind::Habit,
            MemoryStatus::Pending,
            "2026-11-20T10:00:00Z",
        );
        p.confirm_id = Some("c-p".into());
        let q = mem(
            "q",
            "user",
            MemoryKind::Habit,
            MemoryStatus::Pending,
            "2026-11-20T10:00:00Z",
        );
        b.memories.extend([p.clone(), q]);
        assert_eq!(b.decide_to_send("q"), None, "no confirm card: display only");
        assert_eq!(
            b.decide_to_send("1"),
            None,
            "kept entries have nothing to answer"
        );
        assert_eq!(b.decide_to_send("p").as_deref(), Some("c-p"));
        assert!(b.busy);
        assert_eq!(b.decide_to_send("p"), None, "one at a time");
        b.decide_failed("p", &crate::cards::confirm::decide_failed("连不上主机"));
        assert_eq!(b.note_for("p"), Some("没成功：连不上主机"));
        assert_eq!(b.decide_to_send("p").as_deref(), Some("c-p"));
        assert_eq!(b.note_for("p"), None, "a retry clears the note");
        b.decided("p", true);
        assert!(!b.busy);
        let kept = b.memories.iter().find(|m| m.id == "p").unwrap();
        assert_eq!(
            (kept.status, kept.confirm_id.clone()),
            (MemoryStatus::Kept, None),
            "moves to 已记下"
        );

        b.memories.push(p);
        b.answered("p", false);
        assert!(
            b.memories.iter().all(|m| m.id != "p"),
            "不用: gone from the page"
        );
        b.answered("gone", true);
    }

    #[test]
    fn add_form_hint_row_stays_and_shows_the_picked_scope() {
        let _zh = crate::i18n::scoped(crate::i18n::Locale::Zh);
        let mut b = book();
        assert_eq!(b.add_scope_hint(), None, "form closed");
        b.open_add();
        assert_eq!(b.add_scope_hint().as_deref(), Some(PICK_SCOPE.as_str()));
        b.adding.as_mut().unwrap().scope = Some("user".into());
        assert_eq!(b.add_scope_hint().as_deref(), Some("所有 bro 都能用"));
        b.adding.as_mut().unwrap().scope = Some("bot:bot-bob".into());
        assert_eq!(b.add_scope_hint().as_deref(), Some("只给 Bob 用"));
        b.adding.as_mut().unwrap().scope = Some("bot:bot-zed".into());
        assert_eq!(
            b.add_scope_hint().as_deref(),
            Some("只给 bot-zed 用"),
            "unknown bot falls back to its id"
        );
    }

    #[test]
    fn add_needs_a_scope_and_text_then_inserts_on_top() {
        let _zh = crate::i18n::scoped(crate::i18n::Locale::Zh);
        let mut b = book();
        assert!(!b.can_add(), "form closed");
        b.open_add();
        assert_eq!(
            b.adding.as_ref().unwrap().scope,
            None,
            "no scope until picked"
        );
        b.adding.as_mut().unwrap().text = "  我在伦敦  ".into();
        assert!(!b.can_add(), "no scope yet");
        assert_eq!(b.add_to_send(), None);
        b.adding.as_mut().unwrap().scope = Some("bot:bot-ada".into());
        assert!(b.can_add());
        b.adding.as_mut().unwrap().text = " ".into();
        assert!(!b.can_add(), "empty text");
        b.adding.as_mut().unwrap().text = "  我在伦敦  ".into();
        let new = b.add_to_send().unwrap();
        assert_eq!(new.text, "我在伦敦");
        let scope = new.scope.clone().unwrap();
        let mut row = mem(
            "9",
            &scope,
            new.kind,
            MemoryStatus::Kept,
            "2026-11-20T12:00:00Z",
        );
        row.text = new.text;
        b.added(row);
        assert_eq!(b.adding, None);
        assert_eq!(b.memories[0].id, "9");
        assert_eq!(b.just_saved.as_deref(), Some("9"));
        let choices: Vec<_> = b.scope_choices().into_iter().map(|(_, l)| l).collect();
        assert_eq!(choices, ["全局", "只给 Ada", "只给 Bob"]);
    }

    #[test]
    fn updated_time_is_local() {
        let _zh = crate::i18n::scoped(crate::i18n::Locale::Zh);
        let tz = chrono::FixedOffset::east_opt(0).unwrap();
        let now = DateTime::parse_from_rfc3339("2026-11-20T15:00:00Z")
            .unwrap()
            .timestamp();
        assert_eq!(
            updated_text_in("2026-11-20T10:31:00.000Z", now, &tz),
            "今天 10:31"
        );
        assert_eq!(
            updated_text_in("2026-11-19T22:05:00Z", now, &tz),
            "11月19日 22:05"
        );
        assert_eq!(updated_text_in("bad", now, &tz), "");
    }

    #[test]
    fn conversation_scope_filter_isolates_groups_and_defaults_new_memory() {
        let _zh = crate::i18n::scoped(crate::i18n::Locale::Zh);
        let mut b = Book::default();
        b.set_active_group(Some("g1".into()));
        b.load(vec![
            mem(
                "g-shared",
                "shared",
                MemoryKind::Habit,
                MemoryStatus::Kept,
                "2026-12-24T19:00:00Z",
            ),
            mem(
                "c-g1",
                "conv:g1",
                MemoryKind::Project,
                MemoryStatus::Kept,
                "2026-12-24T19:01:00Z",
            ),
            mem(
                "c-g2",
                "conv:g2",
                MemoryKind::Project,
                MemoryStatus::Kept,
                "2026-12-24T19:02:00Z",
            ),
        ]);

        // Default tab is All: shows global + current conversation g1, never leaks g2.
        assert_eq!(b.scope_filter, MemoryScopeFilter::All);
        assert_eq!(b.bro_count(), 2);
        assert_eq!(source_tag_key("shared"), Key::MemoriesSourceGlobal);
        assert_eq!(source_tag_key("conv:g1"), Key::MemoriesSourceConversation);

        // New memory under All defaults to Global (shared).
        b.open_add();
        assert_eq!(b.adding.as_ref().unwrap().scope.as_deref(), Some("shared"));

        // Switch to Global: only g-shared visible; new memory defaults to shared.
        b.set_scope_filter(MemoryScopeFilter::Global);
        assert_eq!(b.bro_count(), 1);
        b.open_add();
        assert_eq!(b.adding.as_ref().unwrap().scope.as_deref(), Some("shared"));

        // Switch to Conversation: only c-g1 visible; new memory defaults to conv:g1.
        b.set_scope_filter(MemoryScopeFilter::Conversation);
        assert_eq!(b.bro_count(), 1);
        b.open_add();
        assert_eq!(b.adding.as_ref().unwrap().scope.as_deref(), Some("conv:g1"));
    }
}
