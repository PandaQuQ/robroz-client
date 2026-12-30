//! Scripted events for offline runs (`--fake`) and unit tests. No network.

use std::time::Duration;

use robroz_contract::{
    Bro, ChoiceOption, Event, MessageKind, Schedule, ScheduleEntry, TaskState, Unread, WaitingFor,
};
use robroz_ui::cards::{
    ActionKind, ApprovalCard, ApprovalState, Card, DraftCard, DraftChannel, DraftState,
};

use super::{EventSource, GroupCard, GroupDelegation, GroupEvent, GroupTab, SourceError};

/// Scripted events, released one step per `poll`. No network.
pub struct FakeSource {
    groups: Vec<GroupTab>,
    steps: Vec<Vec<GroupEvent>>,
    /// Approval/draft cards released with step `.0`.
    cards: Vec<(usize, GroupCard)>,
    /// `contract-v0.4.13` delegation events released with step `.0`.
    delegations: Vec<(usize, GroupDelegation)>,
    next: usize,
}

const SITE: &str = "g-site";
const OPS: &str = "g-ops";
/// Two bros delivering at the same time, plus one unattributed delivery.
const TWO: &str = "g-two";
/// Two live runs, for the working row and a 12s timer.
const WORK: &str = "g-work";
/// A finished 38s run and a blocked card, last in the feed for shots.
const PROC: &str = "g-proc";
/// A bro's private chat: a group whose only member is that bro.
const DM: &str = "dm-ada";

impl FakeSource {
    pub fn new() -> Self {
        let groups = vec![
            group(SITE, "公司官网建设"),
            group(OPS, "运营日报"),
            group(TWO, "同时交付"),
            group(WORK, "一起处理"),
            group(PROC, "进度"),
            group(DM, "Ada"),
        ];
        let steps = vec![
            vec![
                msg(
                    SITE,
                    "m1",
                    MessageKind::Text,
                    "首页 hero 换成大透明 logo，手机上也要清楚。",
                ),
                msg(SITE, "m2", MessageKind::Image, "hero-draft.png"),
                status(SITE, "t-hero", "bot-ada", "Ada", TaskState::Queued, false),
                msg(
                    OPS,
                    "m3",
                    MessageKind::Text,
                    "每天早上 8 点出一份询价简报。",
                ),
                status(OPS, "t-crawl", "bot-cy", "Cy", TaskState::Queued, false),
                msg(
                    DM,
                    "m-dm1",
                    MessageKind::Text,
                    "你好 Ada，以后有事我直接在这里找你。",
                ),
            ],
            vec![with_progress(
                with_times(
                    status(SITE, "t-hero", "bot-ada", "Ada", TaskState::Running, true),
                    START_HERO,
                    START_HERO,
                ),
                "Writing the hero logo",
            )],
            vec![
                msg(SITE, "m4", MessageKind::File, "brand-guide.pdf"),
                status(SITE, "t-copy", "bot-bea", "Bea", TaskState::Queued, false),
            ],
            vec![status(
                OPS,
                "t-crawl",
                "bot-cy",
                "Cy",
                TaskState::Running,
                true,
            )],
            vec![with_waiting(
                status(SITE, "t-copy", "bot-bea", "Bea", TaskState::Blocked, false),
                WaitingFor::Takeover,
            )],
            vec![
                with_started_at(
                    with_times(
                        status(SITE, "t-hero", "bot-ada", "Ada", TaskState::Done, false),
                        START_HERO,
                        DONE_HERO,
                    ),
                    START_HERO,
                ),
                attributed_delivery(
                    SITE,
                    "d1",
                    "已写入结果",
                    "tasks/t-hero/result.txt",
                    false,
                    Some("t-hero"),
                    Some("bot-ada"),
                    Some("Ada"),
                ),
            ],
            vec![status(
                OPS,
                "t-crawl",
                "bot-cy",
                "Cy",
                TaskState::Running,
                false,
            )],
            // Node 5: a schedule fires a normal task. Its card is a normal
            // status card and its result is a normal delivery with
            // `briefing: true`. No separate card kind.
            vec![status(
                OPS,
                "t-brief",
                "bot-dee",
                "Dee",
                TaskState::Queued,
                false,
            )],
            vec![status(
                OPS,
                "t-brief",
                "bot-dee",
                "Dee",
                TaskState::Running,
                true,
            )],
            vec![
                status(OPS, "t-brief", "bot-dee", "Dee", TaskState::Done, false),
                attributed_delivery(
                    OPS,
                    "d2",
                    "已写入结果",
                    "tasks/t-brief/result.txt",
                    true,
                    Some("t-brief"),
                    Some("bot-dee"),
                    Some("Dee"),
                ),
            ],
            // Two bros deliver at the same instant, then a delivery with
            // no bot_name, so attribution can be checked at a glance.
            vec![
                msg(TWO, "m-two", MessageKind::Text, "Ada 和 Bea 同时交结果。"),
                attributed_delivery(
                    TWO,
                    "d-ada",
                    "已写入结果",
                    "tasks/t-ada/result.txt",
                    false,
                    Some("t-ada"),
                    Some("bot-ada"),
                    Some("Ada"),
                ),
                attributed_delivery(
                    TWO,
                    "d-bea",
                    "已写入结果",
                    "tasks/t-bea/result.txt",
                    false,
                    Some("t-bea"),
                    Some("bot-bea"),
                    Some("Bea"),
                ),
                delivery(
                    TWO,
                    "d-orphan",
                    "已写入结果",
                    "tasks/t-orphan/result.txt",
                    false,
                ),
            ],
            // Phase-1 cards: a choice (contract event from robroz#15) plus
            // an approval and a draft (client-side until the backend adds
            // them). Clicking them in `--fake` answers locally.
            vec![
                choice(SITE, "c-install", false),
                choice(SITE, "c-pages", true),
                // Six minutes later: a new group of the person's own.
                msg_at(
                    SITE,
                    "m5",
                    MessageKind::Text,
                    "收到。CI 变绿就发。",
                    "19:06:00",
                ),
                // A person's message and a bro's approval in the DM.
                msg_at(
                    DM,
                    "m-dm2",
                    MessageKind::Text,
                    "帮我把旧日志清一下。",
                    "19:00:40",
                ),
            ],
            // Two live runs in one group: the working row plus a 12s timer.
            vec![
                with_progress(
                    with_times(
                        status(
                            WORK,
                            "t-run-ada",
                            "bot-ada",
                            "Ada",
                            TaskState::Running,
                            true,
                        ),
                        START_LIVE,
                        START_LIVE,
                    ),
                    "Resizing the logo",
                ),
                with_progress(
                    with_times(
                        status(
                            WORK,
                            "t-run-bea",
                            "bot-bea",
                            "Bea",
                            TaskState::Running,
                            true,
                        ),
                        START_LIVE,
                        START_LIVE,
                    ),
                    "Drafting the copy",
                ),
                with_progress(
                    with_times(
                        status(PROC, "t-done", "bot-ada", "Ada", TaskState::Running, true),
                        START_HERO,
                        START_HERO,
                    ),
                    "Writing the hero logo",
                ),
            ],
            vec![
                maybe_started_at(
                    with_times(
                        status(PROC, "t-done", "bot-ada", "Ada", TaskState::Done, false),
                        START_HERO,
                        DONE_HERO,
                    ),
                    START_HERO,
                ),
                with_waiting(
                    status(PROC, "t-block", "bot-bea", "Bea", TaskState::Blocked, false),
                    WaitingFor::Takeover,
                ),
            ],
        ];
        let last = steps.len() - 1;
        let cards = vec![
            (
                last,
                GroupCard {
                    group_id: SITE.into(),
                    card: Card::Approval(ApprovalCard {
                        id: "a-logs".into(),
                        bot: "后端".into(),
                        kind: ActionKind::Delete,
                        summary: "清理 12 个旧日志文件".into(),
                        path: Some("logs/2026-10/".into()),
                        state: ApprovalState::Pending,
                        mcp_server: None,
                        mcp_tool: None,
                        reason: None,
                        reason_code: None,
                        owner_id: Some(crate::api::FAKE_ME_ID.into()),
                        owner_name: Some(crate::api::FAKE_ME_NAME.into()),
                        task_id: None,
                    }),
                },
            ),
            (
                last,
                GroupCard {
                    group_id: DM.into(),
                    card: Card::Approval(ApprovalCard {
                        id: "a-dm-logs".into(),
                        bot: "Ada".into(),
                        kind: ActionKind::Delete,
                        summary: "清理 12 个旧日志文件".into(),
                        path: Some("logs/2026-10/".into()),
                        state: ApprovalState::Pending,
                        mcp_server: None,
                        mcp_tool: None,
                        reason: None,
                        reason_code: None,
                        owner_id: Some(crate::api::FAKE_ME_ID.into()),
                        owner_name: Some(crate::api::FAKE_ME_NAME.into()),
                        task_id: None,
                    }),
                },
            ),
            (
                last,
                GroupCard {
                    group_id: SITE.into(),
                    card: Card::Draft(DraftCard {
                        id: "d-progress".into(),
                        bot: "文档哥".into(),
                        channel: DraftChannel::Email,
                        to: "team@example.com".into(),
                        subject: Some("robroz 第一期进度".into()),
                        body: DRAFT_BODY.into(),
                        state: DraftState::Pending,
                    }),
                },
            ),
        ];
        let delegations = vec![
            (
                2,
                GroupDelegation {
                    group_id: SITE.into(),
                    event: robroz_contract::DelegationEvent::Delegation {
                        id: "delegation:t-copy".into(),
                        parent_task_id: "t-hero".into(),
                        from_bot_id: "bot-ada".into(),
                        to_bot_id: "bot-bea".into(),
                        task_id: "t-copy".into(),
                        state: TaskState::Queued,
                        brief: "核对品牌手册并输出首页副标题文案".into(),
                    },
                },
            ),
            (
                4,
                GroupDelegation {
                    group_id: SITE.into(),
                    event: robroz_contract::DelegationEvent::Delegation {
                        id: "delegation:t-copy".into(),
                        parent_task_id: "t-hero".into(),
                        from_bot_id: "bot-ada".into(),
                        to_bot_id: "bot-bea".into(),
                        task_id: "t-copy".into(),
                        state: TaskState::Blocked,
                        brief: "核对品牌手册并输出首页副标题文案".into(),
                    },
                },
            ),
            (
                5,
                GroupDelegation {
                    group_id: SITE.into(),
                    event: robroz_contract::DelegationEvent::Delegation {
                        id: "delegation:t-hero-assets".into(),
                        parent_task_id: "t-hero".into(),
                        from_bot_id: "bot-ada".into(),
                        to_bot_id: "bot-cy".into(),
                        task_id: "t-hero-assets".into(),
                        state: TaskState::Done,
                        brief: "导出移动端 2x / 3x 透明 PNG 图标".into(),
                    },
                },
            ),
        ];
        Self {
            groups,
            steps,
            cards,
            delegations,
            next: 0,
        }
    }
}

impl FakeSource {
    /// A scripted run from parts; used by the approval scene.
    pub(super) fn from_parts(
        groups: Vec<GroupTab>,
        steps: Vec<Vec<GroupEvent>>,
        cards: Vec<(usize, GroupCard)>,
    ) -> Self {
        Self {
            groups,
            steps,
            cards,
            delegations: Vec::new(),
            next: 0,
        }
    }
}

impl Default for FakeSource {
    fn default() -> Self {
        Self::new()
    }
}

impl EventSource for FakeSource {
    fn groups(&mut self) -> Result<Vec<GroupTab>, SourceError> {
        Ok(self.groups.clone())
    }

    fn poll(&mut self) -> Result<Vec<GroupEvent>, SourceError> {
        Ok(match self.steps.get(self.next) {
            Some(step) => {
                self.next += 1;
                step.clone()
            }
            None => Vec::new(),
        })
    }

    fn has_more(&self) -> bool {
        self.next < self.steps.len()
    }

    fn poll_cards(&mut self) -> Vec<GroupCard> {
        let Some(released) = self.next.checked_sub(1) else {
            return Vec::new();
        };
        let out = self
            .cards
            .iter()
            .filter(|(step, _)| *step == released)
            .map(|(_, c)| c.clone())
            .collect();
        // Release each card once.
        self.cards.retain(|(step, _)| *step != released);
        out
    }

    fn poll_delegations(&mut self) -> Vec<GroupDelegation> {
        let Some(released) = self.next.checked_sub(1) else {
            return Vec::new();
        };
        let out = self
            .delegations
            .iter()
            .filter(|(step, _)| *step == released)
            .map(|(_, d)| d.clone())
            .collect();
        self.delegations.retain(|(step, _)| *step != released);
        out
    }

    fn interval(&self) -> Duration {
        Duration::from_millis(900)
    }
}

fn group(id: &str, name: &str) -> GroupTab {
    GroupTab::new(id, name)
}

fn at(seq: &str) -> String {
    format!("2026-10-07T19:00:{seq}.000Z")
}

pub use robroz_ui::process::FAKE_NOW_ISO as FAKE_NOW;
/// `t-hero` started; done 38s later.
const START_HERO: &str = "2026-10-07T19:00:01.000Z";
const DONE_HERO: &str = "2026-10-07T19:00:39.000Z";
/// Live runs in `g-two`: 12s before [`FAKE_NOW`].
const START_LIVE: &str = "2026-10-07T19:09:48.000Z";

fn with_times(mut ev: GroupEvent, created: &str, updated: &str) -> GroupEvent {
    if let Event::Status {
        created_at,
        updated_at,
        ..
    } = &mut ev.event
    {
        *created_at = created.into();
        *updated_at = updated.into();
    }
    ev
}

fn with_started_at(mut ev: GroupEvent, started: &str) -> GroupEvent {
    if let Event::Status { started_at, .. } = &mut ev.event {
        *started_at = Some(started.into());
    }
    ev
}

fn maybe_started_at(ev: GroupEvent, started: &str) -> GroupEvent {
    if std::env::var("ROBROZ_FAKE_STARTED_AT").as_deref() == Ok("1") {
        with_started_at(ev, started)
    } else {
        ev
    }
}

fn with_progress(mut ev: GroupEvent, progress: &str) -> GroupEvent {
    if let Event::Status { progress: slot, .. } = &mut ev.event {
        *slot = Some(progress.into());
    }
    ev
}

fn with_waiting(mut ev: GroupEvent, waiting: WaitingFor) -> GroupEvent {
    if let Event::Status { waiting_for, .. } = &mut ev.event {
        *waiting_for = Some(waiting);
    }
    ev
}

pub const DRAFT_BODY: &str = "大家好，第一期的 7 个节点里已经合并了 5 个：任务队列、Docker 沙箱、三级权限、定时任务和客户端外壳。剩下的是联调和真机测试，预计下周开始。";

fn option(id: &str, label: &str, primary: bool) -> ChoiceOption {
    ChoiceOption {
        id: id.into(),
        label: label.into(),
        primary,
    }
}

fn choice(group: &str, id: &str, multi: bool) -> GroupEvent {
    let (bot_id, bot_name, prompt, options) = if multi {
        (
            "bot-fe",
            "前端",
            "第一期客户端先做哪几页？",
            vec![
                option("chat", "群聊", false),
                option("routines", "例行任务", false),
                option("settings", "设置", false),
                option("files", "文件", false),
            ],
        )
    } else {
        (
            "bot-doc",
            "文档哥",
            "安装说明先写哪一种？",
            vec![
                option("docker", "Docker 一键", true),
                option("cargo", "cargo install", false),
                option("both", "两种都写", false),
            ],
        )
    };
    GroupEvent {
        group_id: group.into(),
        event: Event::Choice {
            id: id.into(),
            bot_id: bot_id.into(),
            bot_name: bot_name.into(),
            prompt: prompt.into(),
            options,
            multi,
            choice: None,
            created_at: at("04"),
            answered_at: None,
            answered_by: None,
        },
        approval_extras: None,
    }
}

/// Schedules for the offline API, one per fake group plus a paused one.
/// Unread counts and bros for the fake chats (`--fake`).
pub fn fake_chats() -> (Vec<Unread>, Vec<Bro>) {
    let unread = |g: &str, n: u64, sec: &str| Unread {
        group_id: g.into(),
        read_at: None,
        unread: n,
        last_activity_at: Some(at(sec)),
    };
    (
        vec![
            unread(SITE, 3, "40"),
            unread(DM, 1, "30"),
            unread(OPS, 0, "20"),
            unread(TWO, 0, "03"),
            unread(WORK, 0, "50"),
            unread(PROC, 0, "51"),
        ],
        vec![
            Bro {
                avatar: None,
                id: "bot-ada".into(),
                name: "Ada".into(),
                dm_group_id: Some(DM.into()),
                // The fake signed-in user owns Ada, so her avatar can be edited.
                owner_user_id: Some(crate::api::FAKE_ME_ID.into()),
            },
            Bro {
                avatar: None,
                id: "bot-bea".into(),
                name: "Bea".into(),
                dm_group_id: None,
                owner_user_id: None,
            },
        ],
    )
}

pub fn fake_schedules() -> Vec<ScheduleEntry> {
    let now = chrono::Utc::now();
    let entry = |id: &str, group: &str, prompt: &str, hours: i64, paused: bool| ScheduleEntry {
        schedule: Schedule {
            id: id.into(),
            group_id: group.into(),
            assignee_bot_id: "bot-dee".into(),
            cron: "0 8 * * *".into(),
            prompt: prompt.into(),
            next_run_at: (now + chrono::Duration::hours(hours))
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            last_task_id: None,
        },
        paused,
    };
    vec![
        entry("s-brief", OPS, "每日简报", 30, false),
        entry("s-deps", SITE, "依赖安全检查", 80, false),
        entry("s-weekly", OPS, "周报草稿", 50, true),
        entry("s-clean", SITE, "清理沙箱缓存", 3, false),
    ]
}

/// Wave 4 P3-1: realistic paginated run history for `--fake` mode (newest first).
pub fn fake_schedule_runs() -> std::collections::HashMap<String, Vec<robroz_contract::ScheduleRun>>
{
    use robroz_contract::{ScheduleRun, ScheduleRunSource, ScheduleRunStatus};
    let now = chrono::Utc::now();
    let ts = |mins_ago: i64| -> String {
        (now - chrono::Duration::minutes(mins_ago))
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    };
    let mut map = std::collections::HashMap::new();
    map.insert(
        "s-brief".to_string(),
        vec![
            ScheduleRun {
                id: "run-b-6".into(),
                schedule_id: "s-brief".into(),
                task_id: Some("t-b-6".into()),
                source: ScheduleRunSource::Schedule,
                status: ScheduleRunStatus::Succeeded,
                started_at: ts(12),
                finished_at: Some(ts(10)),
                failure_code: None,
                skip_reason: None,
                trigger_id: None,
            },
            ScheduleRun {
                id: "run-b-5".into(),
                schedule_id: "s-brief".into(),
                task_id: Some("t-b-5".into()),
                source: ScheduleRunSource::Manual,
                status: ScheduleRunStatus::Failed,
                started_at: ts(95),
                finished_at: Some(ts(94)),
                failure_code: Some("model_timeout".into()),
                skip_reason: None,
                trigger_id: None,
            },
            ScheduleRun {
                id: "run-b-4".into(),
                schedule_id: "s-brief".into(),
                task_id: None,
                source: ScheduleRunSource::Trigger,
                status: ScheduleRunStatus::Skipped,
                started_at: ts(320),
                finished_at: Some(ts(320)),
                failure_code: None,
                skip_reason: Some(robroz_contract::SCHEDULE_RUN_SKIP_QUIET_HOURS.into()),
                trigger_id: Some("trg-ci".into()),
            },
            ScheduleRun {
                id: "run-b-3".into(),
                schedule_id: "s-brief".into(),
                task_id: Some("t-b-3".into()),
                source: ScheduleRunSource::Schedule,
                status: ScheduleRunStatus::Succeeded,
                started_at: ts(1440),
                finished_at: Some(ts(1437)),
                failure_code: None,
                skip_reason: None,
                trigger_id: None,
            },
            ScheduleRun {
                id: "run-b-2".into(),
                schedule_id: "s-brief".into(),
                task_id: Some("t-b-2".into()),
                source: ScheduleRunSource::Schedule,
                status: ScheduleRunStatus::Succeeded,
                started_at: ts(2880),
                finished_at: Some(ts(2878)),
                failure_code: None,
                skip_reason: None,
                trigger_id: None,
            },
            ScheduleRun {
                id: "run-b-1".into(),
                schedule_id: "s-brief".into(),
                task_id: Some("t-b-1".into()),
                source: ScheduleRunSource::Schedule,
                status: ScheduleRunStatus::Succeeded,
                started_at: ts(4320),
                finished_at: Some(ts(4318)),
                failure_code: None,
                skip_reason: None,
                trigger_id: None,
            },
        ],
    );
    map.insert(
        "s-deps".to_string(),
        vec![ScheduleRun {
            id: "run-d-1".into(),
            schedule_id: "s-deps".into(),
            task_id: Some("t-d-1".into()),
            source: ScheduleRunSource::Schedule,
            status: ScheduleRunStatus::Started,
            started_at: ts(4),
            finished_at: None,
            failure_code: None,
            skip_reason: None,
            trigger_id: None,
        }],
    );
    map
}

/// Wave 4 P3-1: schedules whose previous run is still active (clicking Run now returns 409).
pub fn fake_active_schedule_runs() -> Vec<String> {
    vec!["s-deps".into()]
}

/// Wave 4 P3-1: interrupted task (`running && !containerUp`) eligible for manual rerun.
pub fn fake_rerunnable_tasks(
) -> std::collections::HashMap<String, (robroz_contract::TaskState, bool, u32)> {
    let mut map = std::collections::HashMap::new();
    map.insert(
        "t-crawl".into(),
        (robroz_contract::TaskState::Running, false, 0),
    );
    map
}

/// Wave 4 P3-1: superseded old card + pending newer routine proposal card in `OPS`.
pub fn fake_routine_proposals() -> Vec<robroz_contract::RoutineProposalCard> {
    use robroz_contract::{RoutineProposalCard, RoutineProposalDraft, RoutineProposalStatus};
    vec![
        RoutineProposalCard {
            id: "rp-1".into(),
            group_id: OPS.into(),
            bot_id: "bot-ada".into(),
            bot_name: "Ada".into(),
            draft: RoutineProposalDraft {
                assignee_bot_id: "bot-ada".into(),
                cron: "0 9 * * 1".into(),
                prompt: "每周一汇总上周发布变更".into(),
            },
            status: RoutineProposalStatus::Superseded,
            revision: 1,
            supersedes_card_id: None,
            superseded_by_card_id: Some("rp-2".into()),
            schedule_id: None,
            owner_user_id: Some(crate::api::FAKE_ME_ID.into()),
            owner_name: Some(crate::api::FAKE_ME_NAME.into()),
            created_at: "2026-12-29T08:00:00Z".into(),
            answered_at: Some("2026-12-29T08:15:00Z".into()),
            expires_at: None,
        },
        RoutineProposalCard {
            id: "rp-2".into(),
            group_id: OPS.into(),
            bot_id: "bot-ada".into(),
            bot_name: "Ada".into(),
            draft: RoutineProposalDraft {
                assignee_bot_id: "bot-ada".into(),
                cron: "30 9 * * 1,4".into(),
                prompt: "每周一、四汇总发布变更与依赖告警".into(),
            },
            status: RoutineProposalStatus::Pending,
            revision: 2,
            supersedes_card_id: Some("rp-1".into()),
            superseded_by_card_id: None,
            schedule_id: None,
            owner_user_id: Some(crate::api::FAKE_ME_ID.into()),
            owner_name: Some(crate::api::FAKE_ME_NAME.into()),
            created_at: "2026-12-29T08:15:00Z".into(),
            answered_at: None,
            expires_at: None,
        },
    ]
}

/// Wave 4 P3-2: one owner-managed trigger (Ada) and one non-owner read-only trigger (Bea).
pub fn fake_triggers() -> Vec<robroz_contract::Trigger> {
    use robroz_contract::{QuietHours, Trigger, TriggerKind};
    vec![
        Trigger {
            id: "trg-ci".into(),
            group_id: OPS.into(),
            assignee_bot_id: "bot-ada".into(),
            kind: TriggerKind::Webhook,
            prompt: "收到 CI 失败事件后定位根因并回群汇报".into(),
            name: Some("GitHub CI 失败告警".into()),
            schedule_id: Some("s-brief".into()),
            quiet_hours: Some(QuietHours {
                start: "23:00".into(),
                end: "07:00".into(),
                timezone: "Europe/London".into(),
            }),
            enabled: true,
            webhook_path: Some("/api/hooks/trg-ci".into()),
            secret_last4: Some("9f3a".into()),
            created_at: "2026-12-28T10:00:00Z".into(),
            last_fired_at: Some("2026-12-29T07:45:00Z".into()),
        },
        Trigger {
            id: "trg-ops".into(),
            group_id: OPS.into(),
            assignee_bot_id: "bot-bea".into(),
            kind: TriggerKind::Webhook,
            prompt: "外部监控告警摘要".into(),
            name: Some("外部监控告警".into()),
            schedule_id: None,
            quiet_hours: Some(QuietHours {
                start: "00:00".into(),
                end: "06:00".into(),
                timezone: "UTC".into(),
            }),
            enabled: true,
            webhook_path: Some("/api/hooks/trg-ops".into()),
            secret_last4: Some("4c12".into()),
            created_at: "2026-12-28T11:00:00Z".into(),
            last_fired_at: None,
        },
    ]
}

/// Wave 5 P4-1: channel settings seed data for `--fake`.
pub fn fake_group_settings() -> Vec<robroz_contract::GroupSettings> {
    use robroz_contract::{GroupSettings, ReplyPolicy};
    vec![
        GroupSettings {
            group_id: SITE.into(),
            instructions: Some("回答前先确认改动是否影响移动端首屏；对外文案保持克制简洁。".into()),
            workdir: Some("docs/site".into()),
            reply_policy: ReplyPolicy::LeaderFirst,
        },
        GroupSettings {
            group_id: OPS.into(),
            instructions: Some("日报统一输出摘要、异常项与待确认事项三段。".into()),
            workdir: Some("reports/daily".into()),
            reply_policy: ReplyPolicy::MentionOnly,
        },
    ]
}

/// Wave 5 P4-2: draft cards covering active pending, sent terminal,
/// discarded terminal, and non-owner read-only states.
pub fn fake_draft_cards() -> Vec<robroz_contract::DraftCard> {
    use robroz_contract::{
        DraftCard as ContractDraftCard, DraftChannel as ContractDraftChannel, DraftContent,
        DraftStatus,
    };
    vec![
        ContractDraftCard {
            id: "dr-4".into(),
            group_id: OPS.into(),
            bot_id: "bot-bea".into(),
            bot_name: "Bea".into(),
            content: DraftContent {
                channel: ContractDraftChannel::Message,
                recipients: vec!["值班群".into()],
                subject: None,
                body: "已核对监控告警，均为偶发超时，暂无服务中断。".into(),
            },
            status: DraftStatus::Pending,
            revision: 1,
            owner_user_id: Some("u-other".into()),
            owner_name: Some("Lin".into()),
            created_at: "2026-12-29T07:50:00Z".into(),
            updated_at: "2026-12-29T07:50:00Z".into(),
            finalized_at: None,
        },
        ContractDraftCard {
            id: "dr-3".into(),
            group_id: OPS.into(),
            bot_id: "bot-ada".into(),
            bot_name: "Ada".into(),
            content: DraftContent {
                channel: ContractDraftChannel::Webhook,
                recipients: vec!["https://hooks.example.com/deploy-notify".into()],
                subject: None,
                body: "{\"event\":\"deploy_preview\",\"version\":\"v0.4.8\"}".into(),
            },
            status: DraftStatus::Discarded,
            revision: 1,
            owner_user_id: Some(crate::api::FAKE_ME_ID.into()),
            owner_name: Some(crate::api::FAKE_ME_NAME.into()),
            created_at: "2026-12-29T08:10:00Z".into(),
            updated_at: "2026-12-29T08:12:00Z".into(),
            finalized_at: Some("2026-12-29T08:12:00Z".into()),
        },
        ContractDraftCard {
            id: "dr-2".into(),
            group_id: OPS.into(),
            bot_id: "bot-ada".into(),
            bot_name: "Ada".into(),
            content: DraftContent {
                channel: ContractDraftChannel::Slack,
                recipients: vec!["#release-updates".into()],
                subject: None,
                body: "今晚 22:00 进行例行维护，预计耗时 5 分钟，期间只读不受影响。".into(),
            },
            status: DraftStatus::Sent,
            revision: 2,
            owner_user_id: Some(crate::api::FAKE_ME_ID.into()),
            owner_name: Some(crate::api::FAKE_ME_NAME.into()),
            created_at: "2026-12-29T08:40:00Z".into(),
            updated_at: "2026-12-29T08:45:00Z".into(),
            finalized_at: Some("2026-12-29T08:45:00Z".into()),
        },
        ContractDraftCard {
            id: "dr-1".into(),
            group_id: OPS.into(),
            bot_id: "bot-ada".into(),
            bot_name: "Ada".into(),
            content: DraftContent {
                channel: ContractDraftChannel::Email,
                recipients: vec!["ops@example.com".into(), "release@example.com".into()],
                subject: Some("v0.4.8 频道设置与外发草稿上线说明".into()),
                body: "各位好，\nWave 5 已完成频道设置、外发草稿卡与按 bro 独立运行处。\n纯文本链接：https://example.com/release-notes（不会自动执行）。".into(),
            },
            status: DraftStatus::Pending,
            revision: 1,
            owner_user_id: Some(crate::api::FAKE_ME_ID.into()),
            owner_name: Some(crate::api::FAKE_ME_NAME.into()),
            created_at: "2026-12-29T09:30:00Z".into(),
            updated_at: "2026-12-29T09:30:00Z".into(),
            finalized_at: None,
        },
    ]
}

/// Wave 5 P4-3: per-bot runtime isolation seed data for `--fake`.
pub fn fake_bro_runtimes() -> Vec<robroz_contract::BroRuntime> {
    use robroz_contract::{BroRuntime, RuntimeIsolation};
    vec![
        BroRuntime {
            bot_id: "bot-ada".into(),
            isolation: RuntimeIsolation::PerBot,
        },
        BroRuntime {
            bot_id: "bot-bea".into(),
            isolation: RuntimeIsolation::GroupShared,
        },
    ]
}

fn msg(group: &str, id: &str, kind: MessageKind, body: &str) -> GroupEvent {
    msg_at(group, id, kind, body, "19:00:00")
}

/// A person's message sent at `hms` on the fake day (UTC).
fn msg_at(group: &str, id: &str, kind: MessageKind, body: &str, hms: &str) -> GroupEvent {
    GroupEvent {
        group_id: group.into(),
        event: Event::Message {
            id: id.into(),
            kind,
            body: body.into(),
            created_at: format!("2026-10-07T{hms}.000Z"),
            author_name: None,
            author_user_id: None,
            thread_root_id: None,
            thread_reply_count: None,
            thread_last_reply_at: None,
            images: None,
        },
        approval_extras: None,
    }
}

fn status(
    group: &str,
    task: &str,
    bot_id: &str,
    bot_name: &str,
    state: TaskState,
    container_up: bool,
) -> GroupEvent {
    GroupEvent {
        group_id: group.into(),
        event: Event::Status {
            progress_code: None,
            progress_params: None,
            id: task.into(),
            task_id: task.into(),
            bot_id: bot_id.into(),
            bot_name: bot_name.into(),
            state,
            label: state.label().into(),
            created_at: at("01"),
            updated_at: at("02"),
            container_up,
            canceled_reason: None,
            failure: None,
            progress: None,
            waiting_for: None,
            status_code: None,
            failure_code: None,
            failure_detail: None,
            started_at: None,
        },
        approval_extras: None,
    }
}

fn delivery(group: &str, id: &str, summary: &str, path: &str, briefing: bool) -> GroupEvent {
    attributed_delivery(group, id, summary, path, briefing, None, None, None)
}

fn attributed_delivery(
    group: &str,
    id: &str,
    summary: &str,
    path: &str,
    briefing: bool,
    task_id: Option<&str>,
    bot_id: Option<&str>,
    bot_name: Option<&str>,
) -> GroupEvent {
    GroupEvent {
        group_id: group.into(),
        event: Event::Delivery {
            id: id.into(),
            summary: summary.into(),
            path: path.into(),
            briefing,
            created_at: at("03"),
            failure: None,
            needs_setup: None,
            task_id: task_id.map(str::to_string),
            bot_id: bot_id.map(str::to_string),
            bot_name: bot_name.map(str::to_string),
            badge: None,
            failure_code: None,
            failure_detail: None,
        },
        approval_extras: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{group_items, Feed, Row};
    use std::collections::HashMap;

    fn drain() -> HashMap<String, Feed> {
        let mut source = FakeSource::new();
        let mut feeds: HashMap<String, Feed> = HashMap::new();
        while source.has_more() {
            for ge in source.poll().unwrap() {
                feeds.entry(ge.group_id).or_default().apply(&ge.event);
            }
            for gc in source.poll_cards() {
                feeds.entry(gc.group_id).or_default().apply_card(gc.card);
            }
        }
        assert!(source.poll().unwrap().is_empty());
        feeds
    }

    #[test]
    fn fake_script_covers_every_case() {
        let mut source = FakeSource::new();
        assert_eq!(source.groups().unwrap().len(), 6);
        let feeds = drain();
        let site: Vec<_> = feeds[SITE].rows().cloned().collect();
        let ops: Vec<_> = feeds[OPS].rows().cloned().collect();

        let status_of = |rows: &[Row], bot: &str| {
            rows.iter()
                .find_map(|r| match r {
                    Row::Status(c) if c.bot_name == bot => Some(c.clone()),
                    _ => None,
                })
                .unwrap()
        };
        let count_status = |rows: &[Row], bot: &str| {
            rows.iter()
                .filter(|r| matches!(r, Row::Status(c) if c.bot_name == bot))
                .count()
        };

        assert_eq!(count_status(&site, "Ada"), 1);
        assert_eq!(
            status_of(&site, "Ada").status_line,
            robroz_card::status_line(TaskState::Done, false)
        );
        assert_eq!(
            status_of(&site, "Bea").action,
            robroz_card::appearance(TaskState::Blocked, false).action
        );
        assert_eq!(
            status_of(&ops, "Cy").status_line,
            robroz_card::status_line(TaskState::Running, false)
        );
        assert!(site
            .iter()
            .any(|r| matches!(r, Row::Delivery(d) if d.badge.is_none())));
        assert!(ops.iter().any(
            |r| matches!(r, Row::Delivery(d) if d.badge == Some(robroz_card::briefing_badge()))
        ));
        assert_eq!(count_status(&ops, "Dee"), 1);
        assert_eq!(
            status_of(&ops, "Dee").status_line,
            robroz_card::status_line(TaskState::Done, false)
        );
        assert!(site.iter().any(|r| matches!(
            r,
            Row::Attachment {
                kind: MessageKind::Image,
                ..
            }
        )));
        assert!(site.iter().any(|r| matches!(
            r,
            Row::Attachment {
                kind: MessageKind::File,
                ..
            }
        )));
        let site_feed = &feeds[SITE];
        for id in ["c-install", "c-pages", "a-logs", "d-progress"] {
            assert!(site_feed.card(id).is_some(), "fake script has card {id}");
        }

        let two_feed = &feeds[TWO];
        let items: Vec<_> = two_feed.items().collect();
        let groups = group_items(items.iter().map(|(r, m)| (*r, (*m).clone())), 120);
        assert_eq!(groups.len(), 4);
        assert!(groups[0].sender.is_own());
        assert_eq!(groups[1].sender.name(), "Ada");
        assert_eq!(groups[2].sender.name(), "Bea");
        assert!(groups[3].sender.is_delivery());
    }

    #[test]
    fn fake_schedules_cover_running_and_paused() {
        let all = fake_schedules();
        assert!(all.iter().any(|s| s.paused));
        assert!(all.iter().any(|s| !s.paused));
    }
}
