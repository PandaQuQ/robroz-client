//! Wave 1 P0-3: cross-session task overview state and filtering (`GET /api/tasks`).

use robroz_contract::{CrossSessionTask, CrossSessionTasks, TaskState};

use crate::i18n::Key;

pub const ENTRY: Key = Key::TasksEntry;
pub const TITLE: Key = Key::TasksTitle;
pub const FILTER_ALL: Key = Key::TasksFilterAll;
pub const FILTER_RUNNING: Key = Key::TasksFilterRunning;
pub const FILTER_BLOCKED: Key = Key::TasksFilterBlocked;
pub const FILTER_QUEUED: Key = Key::TasksFilterQueued;
pub const EMPTY: Key = Key::TasksEmpty;
pub const EMPTY_FILTER: Key = Key::TasksEmptyFilter;
pub const REFRESH: Key = Key::TasksRefresh;
pub const OPEN_HINT: Key = Key::TasksOpenHint;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TaskFilter {
    #[default]
    All,
    Running,
    Blocked,
    Queued,
}

impl TaskFilter {
    pub const ALL_TABS: [TaskFilter; 4] = [
        TaskFilter::All,
        TaskFilter::Running,
        TaskFilter::Blocked,
        TaskFilter::Queued,
    ];

    pub fn label(self) -> Key {
        match self {
            TaskFilter::All => FILTER_ALL,
            TaskFilter::Running => FILTER_RUNNING,
            TaskFilter::Blocked => FILTER_BLOCKED,
            TaskFilter::Queued => FILTER_QUEUED,
        }
    }

    pub fn matches(self, state: TaskState) -> bool {
        match self {
            TaskFilter::All => true,
            TaskFilter::Running => state == TaskState::Running,
            TaskFilter::Blocked => state == TaskState::Blocked,
            TaskFilter::Queued => state == TaskState::Queued,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct TasksBook {
    pub tasks: Vec<CrossSessionTask>,
    pub next_cursor: Option<String>,
    pub filter: TaskFilter,
    pub loading: bool,
    pub error: Option<String>,
}

impl TasksBook {
    pub fn loaded(&mut self, page: CrossSessionTasks) {
        self.tasks = page.tasks;
        self.next_cursor = page.next_cursor;
        self.loading = false;
        self.error = None;
    }

    pub fn failed(&mut self, reason: String) {
        self.loading = false;
        self.error = Some(reason);
    }

    /// Sidebar badge counts ONLY `running + blocked`; 0 hides the badge.
    pub fn active_badge_count(&self) -> usize {
        self.tasks
            .iter()
            .filter(|t| matches!(t.state, TaskState::Running | TaskState::Blocked))
            .count()
    }

    pub fn count_for(&self, filter: TaskFilter) -> usize {
        self.tasks
            .iter()
            .filter(|t| filter.matches(t.state))
            .count()
    }

    /// Tasks under the active filter, with `blocked` pinned to the top.
    pub fn visible_tasks(&self) -> Vec<&CrossSessionTask> {
        let mut out: Vec<&CrossSessionTask> = self
            .tasks
            .iter()
            .filter(|t| self.filter.matches(t.state))
            .collect();
        out.sort_by_key(|t| {
            if t.state == TaskState::Blocked {
                0u8
            } else {
                1u8
            }
        });
        out
    }

    pub fn find_by_id(&self, id: &str) -> Option<&CrossSessionTask> {
        self.tasks.iter().find(|t| t.id == id)
    }

    /// Compact one-line title derived from the task's prompt.
    pub fn title_snippet(prompt: &str) -> String {
        let line = prompt
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("");
        let mut chars = line.chars();
        let head: String = chars.by_ref().take(72).collect();
        if chars.next().is_some() {
            format!("{head}…")
        } else {
            head
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use robroz_contract::{parse_task_deep_link, task_deep_link};

    fn sample(id: &str, state: TaskState, group: &str) -> CrossSessionTask {
        CrossSessionTask {
            id: id.into(),
            group_id: format!("g-{group}"),
            group_name: group.into(),
            is_dm: false,
            assignee_bot_id: "bot-1".into(),
            assignee_bot_name: "Frontend".into(),
            prompt: format!("Task {id}"),
            state,
            created_at: "2026-12-24T20:00:00Z".into(),
            updated_at: "2026-12-24T20:01:00Z".into(),
            deep_link: task_deep_link(id),
            canceled_reason: None,
        }
    }

    #[test]
    fn badge_counts_only_running_and_blocked() {
        let mut book = TasksBook::default();
        assert_eq!(book.active_badge_count(), 0);
        book.loaded(CrossSessionTasks {
            tasks: vec![
                sample("t-q", TaskState::Queued, "Room A"),
                sample("t-r", TaskState::Running, "Room A"),
                sample("t-b", TaskState::Blocked, "Room B"),
                sample("t-d", TaskState::Done, "Room B"),
            ],
            next_cursor: None,
        });
        assert_eq!(book.active_badge_count(), 2);
    }

    #[test]
    fn visible_tasks_pins_blocked_first_and_filters() {
        let mut book = TasksBook::default();
        book.loaded(CrossSessionTasks {
            tasks: vec![
                sample("t-r", TaskState::Running, "Room A"),
                sample("t-q", TaskState::Queued, "Room A"),
                sample("t-b", TaskState::Blocked, "Room B"),
            ],
            next_cursor: None,
        });
        let all: Vec<&str> = book.visible_tasks().iter().map(|t| t.id.as_str()).collect();
        assert_eq!(all, vec!["t-b", "t-r", "t-q"]);

        book.filter = TaskFilter::Blocked;
        assert_eq!(book.visible_tasks().len(), 1);
        assert_eq!(book.visible_tasks()[0].id, "t-b");
        assert_eq!(
            parse_task_deep_link(&book.visible_tasks()[0].deep_link),
            Some("t-b")
        );

        book.filter = TaskFilter::Queued;
        assert_eq!(book.visible_tasks().len(), 1);
        assert_eq!(book.visible_tasks()[0].id, "t-q");
    }
}
