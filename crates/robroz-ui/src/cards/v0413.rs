//! Contract-v0.4.13 UI models: bro-to-bro task delegation.

use robroz_contract::{Delegation, DelegationEvent, TaskState};

use crate::i18n::Key;

/// One delegation tracked by the client for live rendering on parent and child
/// task status cards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelegationItem {
    pub id: String,
    pub parent_task_id: String,
    pub from_bot_id: String,
    pub to_bot_id: String,
    pub task_id: String,
    pub state: TaskState,
    pub brief: String,
    /// Client-only: the delegation was refused (`delegation_not_accepted`).
    /// Not a contract field; used by the fake rejected scenario.
    pub rejected: bool,
}

impl From<&Delegation> for DelegationItem {
    fn from(d: &Delegation) -> Self {
        Self {
            id: d.id.clone(),
            parent_task_id: d.parent_task_id.clone(),
            from_bot_id: d.from_bot_id.clone(),
            to_bot_id: d.to_bot_id.clone(),
            task_id: d.task_id.clone(),
            state: d.state,
            brief: d.brief.clone(),
            rejected: false,
        }
    }
}

impl From<&DelegationEvent> for DelegationItem {
    fn from(ev: &DelegationEvent) -> Self {
        match ev {
            DelegationEvent::Delegation {
                id,
                parent_task_id,
                from_bot_id,
                to_bot_id,
                task_id,
                state,
                brief,
            } => Self {
                id: id.clone(),
                parent_task_id: parent_task_id.clone(),
                from_bot_id: from_bot_id.clone(),
                to_bot_id: to_bot_id.clone(),
                task_id: task_id.clone(),
                state: *state,
                brief: brief.clone(),
                rejected: false,
            },
        }
    }
}

/// Live delegation index for a group (or across groups, keyed by unique task IDs).
/// Preserves oldest-first insertion order and updates existing items in place
/// when the host re-pushes a `delegation` event with a new `state`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DelegationBook {
    items: Vec<DelegationItem>,
}

impl DelegationBook {
    pub fn apply_event(&mut self, event: &DelegationEvent) {
        self.upsert(DelegationItem::from(event));
    }

    pub fn apply_list(&mut self, list: &[Delegation]) {
        for d in list {
            self.upsert(DelegationItem::from(d));
        }
    }

    pub fn upsert(&mut self, item: DelegationItem) {
        if let Some(existing) = self
            .items
            .iter_mut()
            .find(|x| x.id == item.id || x.task_id == item.task_id)
        {
            existing.state = item.state;
            if !item.brief.is_empty() {
                existing.brief = item.brief;
            }
            existing.parent_task_id = item.parent_task_id;
            existing.from_bot_id = item.from_bot_id;
            existing.to_bot_id = item.to_bot_id;
        } else {
            self.items.push(item);
        }
    }

    /// Keep child delegation state in sync when a status event for that child
    /// task arrives.
    pub fn sync_task_state(&mut self, task_id: &str, state: TaskState) {
        for item in &mut self.items {
            if item.task_id == task_id {
                item.state = state;
            }
        }
    }

    /// Delegated child tasks of `parent_task_id`, oldest first.
    pub fn children_of(&self, parent_task_id: &str) -> Vec<&DelegationItem> {
        self.items
            .iter()
            .filter(|x| x.parent_task_id == parent_task_id)
            .collect()
    }

    /// Rows shown on the parent card: existing child tasks first, refused
    /// delegations last. Each group keeps its original order.
    pub fn display_children_of(&self, parent_task_id: &str) -> Vec<&DelegationItem> {
        let mut children = self.children_of(parent_task_id);
        children.sort_by_key(|x| x.rejected);
        children
    }

    /// Number of child tasks created under `parent_task_id`. A refused
    /// delegation creates no child task and is not counted.
    pub fn accepted_count(&self, parent_task_id: &str) -> usize {
        self.items
            .iter()
            .filter(|x| x.parent_task_id == parent_task_id && !x.rejected)
            .count()
    }

    /// Parent delegation record if `task_id` is a delegated child task.
    pub fn parent_of(&self, task_id: &str) -> Option<&DelegationItem> {
        self.items.iter().find(|x| x.task_id == task_id)
    }

    /// True if `task_id` has either a parent delegation or at least one child
    /// delegation.
    pub fn has_any_for(&self, task_id: &str) -> bool {
        self.items
            .iter()
            .any(|x| x.parent_task_id == task_id || x.task_id == task_id)
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// Localized label for a delegated child task's `TaskState`.
/// Same mapping as the task status card (`codes::task_state_label`).
pub fn delegation_state_label(state: TaskState) -> String {
    crate::cards::codes::task_state_label(state)
}

/// Colour of the child card's link back to its parent task.
pub fn parent_link_color(t: &crate::theme::Skin) -> crate::theme::Rgb {
    match t.mode {
        crate::theme::Mode::Light => t.palette.accent_strong,
        crate::theme::Mode::Dark => t.dark_accent_text(),
    }
}

/// Localized header label for the delegated subtasks list on a parent task card.
pub fn delegation_count_label(count: usize) -> String {
    if count == 1 {
        Key::DelegationCountOne.as_str().to_string()
    } else {
        Key::DelegationCount.fill(&[&count])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{scoped, Locale};

    fn sample_event(id: &str, parent: &str, child: &str, state: TaskState) -> DelegationEvent {
        DelegationEvent::Delegation {
            id: id.into(),
            parent_task_id: parent.into(),
            from_bot_id: "bot-ada".into(),
            to_bot_id: "bot-bob".into(),
            task_id: child.into(),
            state,
            brief: "Check deployment logs".into(),
        }
    }

    #[test]
    fn book_upserts_live_state_and_preserves_order() {
        let mut book = DelegationBook::default();
        book.apply_event(&sample_event(
            "delegation:t2",
            "t1",
            "t2",
            TaskState::Queued,
        ));
        book.apply_event(&sample_event(
            "delegation:t3",
            "t1",
            "t3",
            TaskState::Running,
        ));
        book.apply_event(&sample_event("delegation:t2", "t1", "t2", TaskState::Done));

        assert_eq!(book.len(), 2);
        let children = book.children_of("t1");
        assert_eq!(children.len(), 2);
        assert_eq!(children[0].task_id, "t2");
        assert_eq!(children[0].state, TaskState::Done);
        assert_eq!(children[1].task_id, "t3");
        assert_eq!(children[1].state, TaskState::Running);

        let parent = book.parent_of("t2").expect("child knows parent");
        assert_eq!(parent.parent_task_id, "t1");
        assert_eq!(parent.from_bot_id, "bot-ada");
        assert!(book.has_any_for("t1"));
        assert!(book.has_any_for("t2"));
        assert!(!book.has_any_for("t999"));
    }

    #[test]
    fn sync_task_state_updates_child_row() {
        let mut book = DelegationBook::default();
        book.apply_event(&sample_event(
            "delegation:t2",
            "t1",
            "t2",
            TaskState::Running,
        ));
        book.sync_task_state("t2", TaskState::Blocked);
        assert_eq!(book.parent_of("t2").unwrap().state, TaskState::Blocked);
    }

    #[test]
    fn parent_link_contrast_in_light_and_dark() {
        use crate::cards::status::contrast;
        use crate::theme::{Mode, Skin};

        for mode in [Mode::Light, Mode::Dark] {
            let t = Skin::for_mode(mode);
            let fg = parent_link_color(&t);
            let bg = t.palette.surface;
            let ratio = contrast(fg, bg);
            assert!(
                ratio >= 4.5,
                "{mode:?}: parent link {fg:?} on {bg:?} has contrast {ratio}"
            );
            match mode {
                Mode::Light => assert_eq!(fg, [0xb8, 0x4d, 0x1b]),
                Mode::Dark => assert_eq!(fg, [0xf0, 0x91, 0x5f]),
            }
        }
    }

    #[test]
    fn count_excludes_rejected_delegations_in_zh_and_en() {
        use crate::cards::status::contrast;
        use crate::theme::{Mode, Skin};

        let mut book = DelegationBook::default();
        let mut rejected = DelegationItem::from(&sample_event(
            "delegation:rejected-cy",
            "t1",
            "t-rejected",
            TaskState::Queued,
        ));
        rejected.to_bot_id = "bot-cy".into();
        rejected.rejected = true;
        book.upsert(rejected);
        assert_eq!(book.accepted_count("t1"), 0);

        book.apply_event(&sample_event(
            "delegation:t2",
            "t1",
            "t2",
            TaskState::Queued,
        ));
        assert_eq!(book.children_of("t1").len(), 2);
        assert_eq!(book.accepted_count("t1"), 1);
        let displayed = |book: &DelegationBook| {
            book.display_children_of("t1")
                .iter()
                .map(|x| x.id.clone())
                .collect::<Vec<_>>()
        };
        // The refused delegation arrived first but is shown last.
        assert_eq!(
            displayed(&book),
            vec!["delegation:t2", "delegation:rejected-cy"]
        );

        {
            let _zh = scoped(Locale::Zh);
            assert_eq!(
                delegation_count_label(book.accepted_count("t1")),
                "已委派 1 个子任务"
            );
        }
        {
            let _en = scoped(Locale::En);
            assert_eq!(
                delegation_count_label(book.accepted_count("t1")),
                "Delegated 1 subtask"
            );
        }

        for (id, state) in [
            ("t3", TaskState::Running),
            ("t4", TaskState::Blocked),
            ("t5", TaskState::Done),
        ] {
            book.apply_event(&sample_event(&format!("delegation:{id}"), "t1", id, state));
        }
        let mut second = DelegationItem::from(&sample_event(
            "delegation:rejected-dee",
            "t1",
            "t-rejected-dee",
            TaskState::Queued,
        ));
        second.to_bot_id = "bot-dee".into();
        second.rejected = true;
        book.upsert(second);
        book.apply_event(&sample_event(
            "delegation:t6",
            "t1",
            "t6",
            TaskState::Queued,
        ));
        assert_eq!(
            displayed(&book),
            vec![
                "delegation:t2",
                "delegation:t3",
                "delegation:t4",
                "delegation:t5",
                "delegation:t6",
                "delegation:rejected-cy",
                "delegation:rejected-dee",
            ]
        );
        assert_eq!(book.accepted_count("t1"), 5);
        for mode in [Mode::Light, Mode::Dark] {
            let t = Skin::for_mode(mode);
            let ratio = contrast(t.palette.text2, t.palette.sunken);
            assert!(ratio >= 4.5, "{mode:?}: rejected row contrast {ratio}");
        }
    }

    #[test]
    fn labels_localize_in_zh_and_en() {
        {
            let _zh = scoped(Locale::Zh);
            assert_eq!(delegation_count_label(1), "已委派 1 个子任务");
            assert_eq!(delegation_count_label(3), "已委派 3 个子任务");
            assert_eq!(delegation_state_label(TaskState::Done), "完成");
            assert_eq!(delegation_state_label(TaskState::Queued), "排队中");
            assert_eq!(Key::DelegationNotAccepted.as_str(), "不接受委派");
        }
        {
            let _en = scoped(Locale::En);
            assert_eq!(delegation_count_label(1), "Delegated 1 subtask");
            assert_eq!(delegation_count_label(3), "Delegated 3 subtasks");
            assert_eq!(delegation_state_label(TaskState::Done), "Done");
            assert_eq!(delegation_state_label(TaskState::Queued), "Queued");
            assert_eq!(
                Key::DelegationNotAccepted.as_str(),
                "Doesn't accept delegations"
            );
        }
    }
}
