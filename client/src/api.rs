//! Calls the client makes when someone clicks a card, a routine toggle, a
//! chat or 「＋ 新 bro」.
//!
//! All endpoint paths live in [`paths`], so switching to final backend names
//! is a one-place change.
//! - `choice` and routines use robroz#15: `POST /api/choices/:id/answer`,
//!   `GET /api/groups/:id/schedules`, `PATCH /api/schedules/:id`.
//! - Unread uses robroz#26: `GET /api/unread`, `POST /api/groups/:id/read`.
//! - Bros and DMs use robroz#28: `GET /api/bros`, `POST /api/bros`.
//! - The composer uses robroz#39: `POST /api/groups/:id/say` stores the
//!   text and, in a DM or after `@名字` in a group, queues a task (the host
//!   decides who, in one transaction).
//! - `approval` uses robroz#32: `POST /api/approvals/:id/approve` and
//!   `/deny`, no body, answered once (409 after).
//! - `draft` has no backend endpoint yet (phase 2). It uses the UI SPEC §9
//!   suggestion `POST /api/cards/:id/send` until the backend defines it.

use std::sync::Mutex;

use robroz_contract::{
    next_bro_name, parse_skill_slug, route_mention, Answer, AnswerChoice, ApprovalAction,
    ApprovalDecision, Bro, BroAvatar, Bros, CreateBro, CreateMemory, CreateReviewRule, CreateSkill,
    Event, Group, GroupMembers, GroupSearch, McpCommandNotApproved, McpServer, McpServers,
    McpTestResult, McpTool, McpTools, Memories, Memory, MemoryKind, MemorySource, MemoryStatus,
    Message, MessageKind, PatchBro, PendingReviewRules, RenameBro, RenameGroup, ReviewRuleCreated,
    ReviewRules, Said, Say, ScheduleEntry, Schedules, Skill, Skills, Task, TaskState, Unread,
    Unreads, UpdateMemory, UpdateSchedule, UpdateSkill, MCP_COMMAND_NOT_APPROVED,
    SETTINGS_APPROVAL_BOT_ID, SETTINGS_APPROVAL_BOT_NAME,
};
use robroz_contract::{
    ApprovalForbidden, ApprovalForbiddenReason, Me, APPROVAL_FORBIDDEN, FORBIDDEN_NOT_BRO_OWNER,
};
use robroz_contract::{
    ModelSettings, ModelSettingsSource, ModelTestResult, SearchSettings, SearchTestResult,
};
use robroz_ui::avatar::INVALID_AVATAR;
use robroz_ui::cards::group_approval::owner_label;
use robroz_ui::cards::interact::Note;
use robroz_ui::cards::mcp::{Save as McpSave, SecretPut};
use robroz_ui::i18n::{host_text, Key as Text};

use robroz_ui::cards::model as model_page;
use robroz_ui::cards::review_rules;

use crate::conn::Conn;
use crate::event_decode;
use robroz_ui::cards::search;
use robroz_ui::cards::ApprovalExtras;

/// The signed-in person in `--fake` runs; fake cards owned by this id show
/// the owner's buttons, any other id the read-only view.
pub const FAKE_ME_ID: &str = "u-me";
pub const FAKE_ME_NAME: &str = "Panda";

pub mod paths {
    /// v0.2: who this client is signed in as.
    pub const ME: &str = "/api/me";
    /// robroz#62: list and write memories.
    pub const MEMORIES: &str = "/api/memories";
    /// robroz#62: edit (PATCH) or forget (DELETE) one memory.
    pub fn memory(id: &str) -> String {
        format!("/api/memories/{id}")
    }
    /// robroz#71: list and write skills.
    pub const SKILLS: &str = "/api/skills";
    /// robroz#71: edit (PATCH) or forget (DELETE) one skill.
    pub fn skill(slug: &str) -> String {
        format!("/api/skills/{slug}")
    }
    /// contract-v0.4.4 P0-3: cross-session task overview (`GET /api/tasks`).
    pub fn tasks(status: Option<&str>, limit: Option<usize>, cursor: Option<&str>) -> String {
        let mut params: Vec<String> = Vec::new();
        if let Some(s) = status.filter(|s| !s.is_empty()) {
            params.push(format!("status={s}"));
        }
        if let Some(n) = limit {
            params.push(format!("limit={n}"));
        }
        if let Some(c) = cursor.filter(|c| !c.is_empty()) {
            params.push(format!("cursor={c}"));
        }
        if params.is_empty() {
            "/api/tasks".to_string()
        } else {
            format!("/api/tasks?{}", params.join("&"))
        }
    }
    /// contract-v0.4.4 P0-2: list scripts attached to a skill.
    pub fn skill_scripts(slug: &str) -> String {
        format!("/api/skills/{slug}/scripts")
    }
    /// contract-v0.4.4 P0-2: GET / PUT / DELETE one skill script.
    pub fn skill_script(slug: &str, name: &str) -> String {
        format!("/api/skills/{slug}/scripts/{name}")
    }
    /// robroz#71: enable (PUT) or disable (DELETE) a skill in a group.
    pub fn group_skill(group_id: &str, slug: &str) -> String {
        format!("/api/groups/{group_id}/skills/{slug}")
    }
    /// robroz#75: list skills enabled in this group.
    pub fn group_skills(group_id: &str) -> String {
        format!("/api/groups/{group_id}/skills")
    }
    /// robroz#81: list and create MCP servers.
    pub const MCP_SERVERS: &str = "/api/mcp/servers";
    /// robroz#81: patch or delete one MCP server.
    pub fn mcp_server(id: &str) -> String {
        format!("/api/mcp/servers/{id}")
    }
    pub fn mcp_tools(id: &str) -> String {
        format!("/api/mcp/servers/{id}/tools")
    }
    pub fn mcp_test(id: &str) -> String {
        format!("/api/mcp/servers/{id}/test")
    }
    pub fn mcp_approve_command(id: &str) -> String {
        format!("/api/mcp/servers/{id}/approve-command")
    }
    /// robroz#81: MCP servers enabled in this group.
    pub fn group_mcp(group_id: &str) -> String {
        format!("/api/groups/{group_id}/mcp")
    }
    pub fn group_mcp_server(group_id: &str, server_id: &str) -> String {
        format!("/api/groups/{group_id}/mcp/{server_id}")
    }
    /// robroz#15.
    pub fn answer_choice(id: &str) -> String {
        format!("/api/choices/{id}/answer")
    }
    /// robroz#15.
    pub fn group_schedules(group_id: &str) -> String {
        format!("/api/groups/{group_id}/schedules")
    }
    /// robroz#15.
    pub fn schedule(id: &str) -> String {
        format!("/api/schedules/{id}")
    }
    /// robroz#26.
    pub const UNREAD: &str = "/api/unread";
    /// robroz#26.
    pub fn mark_read(group_id: &str) -> String {
        format!("/api/groups/{group_id}/read")
    }
    /// robroz#28.
    pub const BROS: &str = "/api/bros";
    /// robroz#28: rename a bro (its DM follows).
    pub fn bro(id: &str) -> String {
        format!("/api/bros/{id}")
    }
    /// robroz#39: what the person typed; the host routes it.
    pub fn say(group_id: &str) -> String {
        format!("/api/groups/{group_id}/say")
    }

    /// Wave 2 P1-1: list threads in a group.
    pub fn group_threads(group_id: &str) -> String {
        format!("/api/groups/{group_id}/threads")
    }

    /// Wave 2 P1-2: upload an image attachment to a group.
    pub fn group_images(group_id: &str) -> String {
        format!("/api/groups/{group_id}/attachments/images")
    }

    /// Wave 2 P1-2: fetch one image attachment by id.
    pub fn group_image(group_id: &str, attachment_id: &str) -> String {
        format!("/api/groups/{group_id}/attachments/images/{attachment_id}")
    }

    /// Wave 2 P1-1: root message + paginated replies for one thread.
    pub fn group_thread(
        group_id: &str,
        root_message_id: &str,
        limit: Option<usize>,
        cursor: Option<&str>,
    ) -> String {
        let mut url = format!("/api/groups/{group_id}/threads/{root_message_id}");
        let mut sep = '?';
        if let Some(n) = limit {
            url.push(sep);
            url.push_str(&format!("limit={n}"));
            sep = '&';
        }
        if let Some(c) = cursor.filter(|c| !c.is_empty()) {
            url.push(sep);
            url.push_str(&format!("cursor={c}"));
        }
        url
    }

    pub fn queue_remove(id: &str) -> String {
        format!("/api/queue/{id}/remove")
    }
    /// robroz#32: approve or deny an approval card, once.
    pub fn approval(id: &str) -> String {
        format!("/api/approvals/{id}")
    }
    pub fn approval_decision(id: &str, approve: bool) -> String {
        let verb = if approve { "approve" } else { "deny" };
        format!("/api/approvals/{id}/{verb}")
    }
    /// robroz#195: rename (`PATCH`) or delete (`DELETE`) a group.
    pub fn group(id: &str) -> String {
        format!("/api/groups/{id}")
    }
    /// robroz#195: bros and users in a group.
    pub fn group_members(id: &str) -> String {
        format!("/api/groups/{id}/members")
    }
    /// robroz#266: read group protocol watermarks and leader.
    pub fn group_protocol_status(id: &str) -> String {
        format!("/api/groups/{id}/protocol-status")
    }
    /// robroz#266: set or clear the group leader bot.
    pub fn group_leader(id: &str) -> String {
        format!("/api/groups/{id}/leader")
    }
    /// Wave 3 P2-1: list or create secret request cards for a group.
    pub fn group_secret_requests(id: &str) -> String {
        format!("/api/groups/{id}/secret-requests")
    }
    /// Wave 3 P2-1: submit a secret value (owner-only, single-use).
    pub fn secret_request_submit(id: &str) -> String {
        format!("/api/secret-requests/{id}/submit")
    }
    /// Wave 3 P2-1: cancel a pending secret request card.
    pub fn secret_request_cancel(id: &str) -> String {
        format!("/api/secret-requests/{id}/cancel")
    }
    /// Wave 3 P2-1: list or create custom MCP proposal cards for a group.
    pub fn group_mcp_proposals(id: &str) -> String {
        format!("/api/groups/{id}/mcp-proposals")
    }
    /// Wave 3 P2-1: accept a custom MCP proposal card.
    pub fn mcp_proposal_accept(id: &str) -> String {
        format!("/api/mcp-proposals/{id}/accept")
    }
    /// Wave 3 P2-1: dismiss a custom MCP proposal card.
    pub fn mcp_proposal_dismiss(id: &str) -> String {
        format!("/api/mcp-proposals/{id}/dismiss")
    }
    /// Wave 3 P2-2: upload a voice clip for transcription.
    pub fn group_voice_transcribe(id: &str) -> String {
        format!("/api/groups/{id}/voice/transcribe")
    }
    /// Wave 4 P3-1: routine run history (paginated, newest first).
    pub fn schedule_runs(id: &str, limit: u32, cursor: Option<&str>) -> String {
        match cursor {
            Some(c) if !c.is_empty() => format!(
                "/api/schedules/{id}/runs?limit={limit}&cursor={}",
                super::query_escape(c)
            ),
            _ => format!("/api/schedules/{id}/runs?limit={limit}"),
        }
    }
    /// Wave 4 P3-1: run a routine once now (202).
    pub fn schedule_run_now(id: &str) -> String {
        format!("/api/schedules/{id}/run")
    }
    /// Wave 4 P3-1: manually rerun an interrupted task (running && !containerUp).
    pub fn task_rerun(id: &str) -> String {
        format!("/api/tasks/{id}/rerun")
    }
    /// Wave 4 P3-1: list or create routine proposal cards for a group.
    pub fn group_routine_proposals(id: &str, include_all: bool) -> String {
        if include_all {
            format!("/api/groups/{id}/routine-proposals?status=all")
        } else {
            format!("/api/groups/{id}/routine-proposals")
        }
    }
    /// Wave 4 P3-1: edit a routine proposal card.
    pub fn routine_proposal(id: &str) -> String {
        format!("/api/routine-proposals/{id}")
    }
    /// Wave 4 P3-1: accept a routine proposal card.
    pub fn routine_proposal_accept(id: &str) -> String {
        format!("/api/routine-proposals/{id}/accept")
    }
    /// Wave 4 P3-1: dismiss a routine proposal card.
    pub fn routine_proposal_dismiss(id: &str) -> String {
        format!("/api/routine-proposals/{id}/dismiss")
    }
    /// Wave 4 P3-2: list or create triggers.
    pub const TRIGGERS: &str = "/api/triggers";
    /// Wave 4 P3-2: list triggers filtered by group.
    pub fn triggers_for_group(group_id: &str) -> String {
        format!("/api/triggers?groupId={}", super::query_escape(group_id))
    }
    /// Wave 4 P3-2: patch or delete a single trigger.
    pub fn trigger(id: &str) -> String {
        format!("/api/triggers/{id}")
    }
    /// Wave 5 P4-1: channel / group settings.
    pub fn group_settings(group_id: &str) -> String {
        format!("/api/groups/{group_id}/settings")
    }
    /// Wave 5 P4-2: create or list draft cards for a group.
    pub fn group_drafts(group_id: &str, status: Option<robroz_contract::DraftStatus>) -> String {
        match status {
            Some(s) => {
                let s_str = match s {
                    robroz_contract::DraftStatus::Pending => "pending",
                    robroz_contract::DraftStatus::Sent => "sent",
                    robroz_contract::DraftStatus::Discarded => "discarded",
                };
                format!("/api/groups/{group_id}/drafts?status={s_str}")
            }
            None => format!("/api/groups/{group_id}/drafts"),
        }
    }
    /// Wave 5 P4-2: patch a draft card.
    pub fn draft(id: &str) -> String {
        format!("/api/drafts/{id}")
    }
    /// Wave 5 P4-2: send a draft card (one-shot).
    pub fn draft_send(id: &str) -> String {
        format!("/api/drafts/{id}/send")
    }
    /// Wave 5 P4-2: discard a draft card.
    pub fn draft_discard(id: &str) -> String {
        format!("/api/drafts/{id}/discard")
    }
    /// Wave 5 P4-3: per-bot runtime isolation.
    pub fn bro_runtime(bot_id: &str) -> String {
        format!("/api/bros/{bot_id}/runtime")
    }
    /// `contract-v0.4.13`: owner-only cross-owner delegation switch.
    pub fn bro_delegation_settings(bot_id: &str) -> String {
        format!("/api/bros/{bot_id}/delegation-settings")
    }
    /// `contract-v0.4.13`: list / create delegations for a parent task.
    #[allow(dead_code)]
    pub fn task_delegations(task_id: &str) -> String {
        format!("/api/tasks/{task_id}/delegations")
    }
    /// Wave 6 (contract-v0.4.11): bro contact management.
    pub const BROS_PREFS: &str = robroz_contract::BRO_PREFS_LIST_PATH;
    pub const BROS_PAUSE_ALL: &str = "/api/bros/pause-all";
    pub const BROS_RESUME_ALL: &str = "/api/bros/resume-all";
    pub fn bro_detail(bot_id: &str) -> String {
        format!("/api/bros/{bot_id}")
    }
    pub fn bro_prefs(bot_id: &str) -> String {
        format!("/api/bros/{bot_id}/prefs")
    }
    pub fn bro_pause(bot_id: &str) -> String {
        format!("/api/bros/{bot_id}/pause")
    }
    pub fn bro_resume(bot_id: &str) -> String {
        format!("/api/bros/{bot_id}/resume")
    }
    pub fn bro_copy(bot_id: &str) -> String {
        format!("/api/bros/{bot_id}/copy")
    }
    /// Wave 6 (`contract-v0.4.9`): admin users list / create.
    pub const USERS: &str = "/api/users";
    /// Wave 6 (`contract-v0.4.9`): admin per-user tokens list / create.
    pub fn user_tokens(user_id: &str) -> String {
        format!("/api/users/{user_id}/tokens")
    }
    /// `contract-v0.4.10`: the caller's own tokens (GET list, POST create).
    pub const ME_TOKENS: &str = "/api/me/tokens";
    /// Wave 6 (`contract-v0.4.9`): admin revoke a per-user token.
    pub fn token(token_id: &str) -> String {
        format!("/api/tokens/{token_id}")
    }
    /// robroz#195: find messages in a group.
    pub fn group_search(id: &str, q: &str, limit: usize) -> String {
        format!(
            "/api/groups/{id}/search?q={}&limit={limit}",
            super::query_escape(q)
        )
    }
    /// robroz#76: read (GET) or change (PUT) the search config.
    pub const SEARCH_SETTINGS: &str = "/api/settings/search";
    /// robroz#76: try the effective config once.
    pub const SEARCH_TEST: &str = "/api/settings/search/test";

    /// GET confirmed rules; POST proposes an add (202 + approvalId).
    pub const REVIEW_RULES: &str = "/api/settings/review-rules";
    pub const REVIEW_RULES_PENDING: &str = "/api/settings/review-rules/pending";
    /// DELETE proposes removing a confirmed rule (202 + approvalId).
    pub fn review_rule(id: &str) -> String {
        format!("/api/settings/review-rules/{id}")
    }
    /// robroz#102: read (GET) or change (PUT) the model config.
    pub const MODEL_SETTINGS: &str = "/api/settings/model";
    /// robroz#102: try the effective config once.
    pub const MODEL_TEST: &str = "/api/settings/model/test";

    /// SPEC §9 suggestion; not in the backend yet.
    pub fn send_draft(id: &str) -> String {
        format!("/api/cards/{id}/send")
    }
}

fn query_escape(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Request bodies, kept as pure functions so their shape is tested.
pub mod bodies {
    use super::*;

    /// `{"choice":[ids],"answeredBy":…}`; an array even for single choice,
    /// `answeredBy` left out when unknown (robroz#43).
    pub fn answer(choice: &[String], by: Option<&str>) -> String {
        serde_json::to_string(&AnswerChoice {
            choice: choice.to_vec(),
            answered_by: by.map(str::to_string),
        })
        .expect("serialize answer")
    }

    /// `/approve` and `/deny`: `{"answeredBy":…}`, or no body when unknown
    /// (the old request, robroz#43).
    pub fn decision(by: Option<&str>) -> Option<String> {
        by.map(|b| {
            serde_json::to_string(&Answer {
                answered_by: Some(b.to_string()),
            })
            .expect("serialize decision")
        })
    }

    /// `{"body":…}`.
    pub fn say(body: &str) -> String {
        say_append(body, None)
    }

    /// Wave 2 P1-2: `{"body":…,"imageIds":[…]}`.
    pub fn say_with_images(
        body: &str,
        image_ids: &[String],
        append_to_task_id: Option<&str>,
    ) -> String {
        serde_json::to_string(&Say {
            append_to_task_id: append_to_task_id.map(str::to_string),
            body: body.to_string(),
            thread_root_id: None,
            image_ids: (!image_ids.is_empty()).then(|| image_ids.to_vec()),
        })
        .expect("serialize say_with_images")
    }

    /// Wave 2 P1-1: `{"body":…,"threadRootId":…}`.
    pub fn say_in_thread(body: &str, root_message_id: &str) -> String {
        serde_json::to_string(&Say {
            append_to_task_id: None,
            body: body.to_string(),
            thread_root_id: Some(root_message_id.to_string()),
            image_ids: None,
        })
        .expect("serialize say_in_thread")
    }

    /// `{"body":…,"appendToTaskId"?:…}`.
    pub fn say_append(body: &str, append_to_task_id: Option<&str>) -> String {
        serde_json::to_string(&Say {
            append_to_task_id: append_to_task_id.map(str::to_string),
            body: body.to_string(),
            thread_root_id: None,
            image_ids: None,
        })
        .expect("serialize say")
    }

    /// `{"name":…}`.
    pub fn rename(name: &str) -> String {
        serde_json::to_string(&RenameBro {
            name: name.to_string(),
        })
        .expect("serialize rename")
    }

    /// `POST /api/bros`: `{"name"?,"avatar"?}`. With neither it is the
    /// v0.2 body `{}` (`CreateBro::default()`).
    pub fn create_bro(name: Option<&str>, avatar: Option<BroAvatar>) -> String {
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        if name.is_none() && avatar.is_none() {
            return serde_json::to_string(&CreateBro::default()).expect("serialize bro");
        }
        serde_json::to_string(&CreateBro {
            name: name.map(str::to_string),
            avatar,
        })
        .expect("serialize bro")
    }

    /// `PATCH /api/bros/{id}`: `{"avatar":{…}}` or `{"avatar":null}`.
    pub fn avatar(avatar: Option<BroAvatar>) -> String {
        serde_json::to_string(&PatchBro {
            name: None,
            avatar: Some(avatar),
        })
        .expect("serialize avatar")
    }

    pub fn paused(paused: bool) -> String {
        serde_json::to_string(&UpdateSchedule { paused }).expect("serialize patch")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// 409, e.g. the choice was already answered.
    Conflict(String),
    /// 409 `command_not_approved` from MCP `/test` or `/tools`.
    CommandNotApproved(McpCommandNotApproved),
    /// 400, e.g. an option that is not on the card.
    BadRequest(String),
    NotFound(String),
    Status(u16, String),
    Transport(String),
    Decode(String),
    /// 403 `approval_forbidden` + `not_owner`: only the bro's owner may
    /// decide. The host's owner name when it sent one.
    NotApprovalOwner {
        owner: Option<String>,
    },
    /// 403 `approval_forbidden` + `decided` / `expired`: not an error to
    /// show; the card is fetched again and shows what happened.
    ApprovalSettled,
    /// 403 `not_bro_owner`: only this bro's owner may rename it, open its
    /// DM, or add it to a group. The host's owner name when it sent one.
    NotBroOwner {
        owner: Option<String>,
    },
    /// 401 `token_rejected`.
    TokenRejected,
    /// 409 `append_target_closed` on `POST /api/groups/{id}/say` with `appendToTaskId`.
    AppendTargetClosed,
    /// 409 `queue_item_not_queued` on `POST /api/queue/{id}/remove`.
    QueueItemNotQueued,
    /// 400 `invalid_avatar` (robroz#194): shape or color out of range.
    InvalidAvatar,
    /// 400 `profile_memory_full`, `profile_scope_kind` or `memory_too_long`
    /// from `/api/memories` (robroz#247). The 关于我 page picks its own copy.
    MemoryRefused(robroz_ui::cards::about::Refusal),
    /// 409 `schedule_run_in_progress` on `POST /api/schedules/{id}/run`.
    ScheduleRunInProgress,
    /// 409 `task_not_rerunnable` on `POST /api/tasks/{id}/rerun`.
    TaskNotRerunnable,
    /// 409 `routine_proposal_stale` on edit/accept of an outdated or superseded card.
    RoutineProposalStale,
    /// 400 `group_workdir_invalid` on PATCH /api/groups/{id}/settings.
    GroupWorkdirInvalid,
    /// 404 `draft_not_found` on draft endpoints.
    DraftNotFound,
    /// 409 `draft_stale` on PATCH/send/discard of a draft with outdated revision.
    DraftStale,
    /// 409 `draft_already_finalized` on PATCH/send/discard of a sent/discarded draft.
    DraftAlreadyFinalized,
    /// 403 `not_admin` on admin-only user/token endpoints (`contract-v0.4.9`).
    NotAdmin,
    /// 404 `user_not_found` (`contract-v0.4.9`).
    UserNotFound,
    /// 404 `token_not_found` (`contract-v0.4.9`).
    TokenNotFound,
    /// 409 `user_name_taken` on POST /api/users (`contract-v0.4.9`).
    UserNameTaken,
    /// 403 `not_token_owner` (`contract-v0.4.10`): not the token owner, or
    /// the caller has no user record.
    NotTokenOwner,
    /// 409 `token_limit_reached` on POST /api/me/tokens (`contract-v0.4.10`).
    TokenLimitReached,
    /// 409 bro_has_active_tasks on DELETE /api/bros/{id} (contract-v0.4.11).
    BroHasActiveTasks,
    /// 400 bro_description_too_long on PATCH /api/bros/{id} (contract-v0.4.11).
    BroDescriptionTooLong,
    /// 409 bro_paused when starting work for a paused bro (contract-v0.4.11).
    BroPaused,
    /// 400 bro_id_reserved (contract-v0.4.11).
    BroIdReserved,
    /// 403 delegation_not_accepted (contract-v0.4.13).
    DelegationNotAccepted,
    /// 409 delegation_cycle (contract-v0.4.13).
    DelegationCycle,
    /// 409 delegation_limit_reached (contract-v0.4.13).
    DelegationLimitReached,
    /// 409 delegation_depth_exceeded (contract-v0.4.13).
    DelegationDepthExceeded,
    /// 400 delegation_prompt_too_long (contract-v0.4.13).
    DelegationPromptTooLong,
}

/// A v0.2 error body with a `code`. The client never shows the host's
/// `error` or `message`; it picks its own copy from the code (and
/// `reason` / `ownerName` when those are present).
fn coded_error(body: &str) -> Option<ApiError> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct CodedBody {
        code: String,
        #[serde(default)]
        owner_name: Option<String>,
    }
    let coded = serde_json::from_str::<CodedBody>(body).ok()?;
    if coded.code.trim().is_empty() {
        return None;
    }
    let owner = coded.owner_name.filter(|n| !n.trim().is_empty());
    Some(match coded.code.as_str() {
        APPROVAL_FORBIDDEN => {
            let refused = serde_json::from_str::<ApprovalForbidden>(body).ok()?;
            match refused.reason {
                ApprovalForbiddenReason::NotOwner => ApiError::NotApprovalOwner { owner },
                ApprovalForbiddenReason::Decided | ApprovalForbiddenReason::Expired => {
                    ApiError::ApprovalSettled
                }
            }
        }
        FORBIDDEN_NOT_BRO_OWNER => ApiError::NotBroOwner { owner },
        "token_rejected" => ApiError::TokenRejected,
        "append_target_closed" => ApiError::AppendTargetClosed,
        "queue_item_not_queued" => ApiError::QueueItemNotQueued,
        "schedule_run_in_progress" => ApiError::ScheduleRunInProgress,
        "task_not_rerunnable" => ApiError::TaskNotRerunnable,
        "routine_proposal_stale" => ApiError::RoutineProposalStale,
        "group_workdir_invalid" => ApiError::GroupWorkdirInvalid,
        "draft_not_found" => ApiError::DraftNotFound,
        "draft_stale" => ApiError::DraftStale,
        "draft_already_finalized" => ApiError::DraftAlreadyFinalized,
        "not_admin" => ApiError::NotAdmin,
        "user_not_found" => ApiError::UserNotFound,
        "token_not_found" => ApiError::TokenNotFound,
        "user_name_taken" => ApiError::UserNameTaken,
        "not_token_owner" => ApiError::NotTokenOwner,
        "token_limit_reached" => ApiError::TokenLimitReached,
        "bro_has_active_tasks" => ApiError::BroHasActiveTasks,
        "bro_description_too_long" => ApiError::BroDescriptionTooLong,
        "bro_paused" => ApiError::BroPaused,
        "bro_id_reserved" => ApiError::BroIdReserved,
        "delegation_not_accepted" => ApiError::DelegationNotAccepted,
        "delegation_cycle" => ApiError::DelegationCycle,
        "delegation_limit_reached" => ApiError::DelegationLimitReached,
        "delegation_depth_exceeded" => ApiError::DelegationDepthExceeded,
        "delegation_prompt_too_long" => ApiError::DelegationPromptTooLong,
        INVALID_AVATAR => ApiError::InvalidAvatar,
        other => ApiError::MemoryRefused(robroz_ui::cards::about::Refusal::from_code(other)?),
    })
}

/// The `code` of a v0.2 error body, when it has one.
fn error_code(body: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct CodeOnly {
        code: String,
    }
    let code = serde_json::from_str::<CodeOnly>(body).ok()?.code;
    (!code.trim().is_empty()).then_some(code)
}

/// i18n for a host `code` the client shows. Unknown codes get a generic
/// sentence, never the host's `error` text.
fn copy_for_code(code: &str) -> String {
    let key = match code {
        "token_rejected" => Text::ClientTokenRejected,
        "group_not_found" => Text::HostGroupNotFound,
        "bot_not_in_group" => Text::HostBotNotInGroup,
        "need_text" => Text::HostNeedText,
        "need_name" => Text::HostNeedName,
        "need_title" => Text::HostNeedTitle,
        "need_instruction" => Text::HostNeedInstruction,
        "need_url" => Text::HostNeedUrl,
        "need_model_name" => Text::HostNeedModelName,
        "need_command" => Text::HostNeedCommand,
        "need_secret_name" => Text::HostNeedSecretName,
        "need_secret_value" => Text::HostNeedSecretValue,
        "need_rule" => Text::HostNeedRule,
        "need_action" => Text::HostNeedAction,
        "need_searxng_url" => Text::HostNeedSearxngUrl,
        "bad_request_format" => Text::HostBadRequestFormat,
        "body_not_json" => Text::HostBodyNotJson,
        "body_invalid" => Text::HostBodyInvalid,
        "nothing_to_change" => Text::HostNothingToChange,
        "database_error" => Text::HostDatabaseError,
        "already_answered" => Text::HostAlreadyAnswered,
        "name_too_long" => Text::HostNameTooLong,
        "name_taken" => Text::HostNameTaken,
        "slug_taken" => Text::HostSlugTaken,
        "bad_slug" => Text::HostBadSlug,
        "bro_not_found" => Text::HostBroNotFound,
        "unknown_bro" => Text::HostUnknownBro,
        "task_not_found" => Text::HostTaskNotFound,
        "approval_not_found" => Text::HostApprovalNotFound,
        "memory_not_found" => Text::HostMemoryNotFound,
        "skill_not_found" => Text::HostSkillNotFound,
        "mcp_server_not_found" => Text::HostMcpNotFound,
        "mcp_stdio_only_approve" => Text::HostStdioOnlyApprove,
        "action_not_supported" => Text::HostUnsupportedAction,
        "resume_needs_approval" => Text::HostResumeNeedsApproval,
        "resume_no_intent" => Text::HostResumeNoIntent,
        "resume_marker_failed" => Text::HostResumeMarkerFailed,
        "not_group_creator" => Text::HostNotGroupCreator,
        "group_is_dm" => Text::HostGroupIsDm,
        "not_group_member" => Text::HostNotGroupMember,
        "schedule_run_in_progress" => Text::HostScheduleRunInProgress,
        "task_not_rerunnable" => Text::HostTaskNotRerunnable,
        "routine_proposal_not_found" => Text::HostRoutineProposalNotFound,
        "routine_proposal_already_answered" => Text::HostRoutineProposalAlreadyAnswered,
        "routine_proposal_stale" => Text::HostRoutineProposalStale,
        "trigger_not_found" => Text::HostTriggerNotFound,
        "trigger_disabled" => Text::HostTriggerDisabled,
        "quiet_hours_invalid" => Text::HostQuietHoursInvalid,
        "webhook_bad_signature" => Text::HostWebhookBadSignature,
        "webhook_timestamp_outside_window" => Text::HostWebhookTimestampOutsideWindow,
        "webhook_replay" => Text::HostWebhookReplay,
        "webhook_body_too_large" => Text::HostWebhookBodyTooLarge,
        "instruction_too_long" => Text::HostInstructionTooLong,
        "group_workdir_invalid" => Text::HostGroupWorkdirInvalid,
        "draft_not_found" => Text::HostDraftNotFound,
        "draft_stale" => Text::HostDraftStale,
        "draft_already_finalized" => Text::HostDraftAlreadyFinalized,
        "not_admin" => Text::HostNotAdmin,
        "user_not_found" => Text::HostUserNotFound,
        "token_not_found" => Text::HostTokenNotFound,
        "user_name_taken" => Text::HostUserNameTaken,
        "delegation_not_accepted" => Text::HostDelegationNotAccepted,
        "delegation_cycle" => Text::HostDelegationCycle,
        "delegation_limit_reached" => Text::HostDelegationLimitReached,
        "delegation_depth_exceeded" => Text::HostDelegationDepthExceeded,
        "delegation_prompt_too_long" => Text::HostDelegationPromptTooLong,
        "bad_request" => Text::HostBadRequest,
        _ => Text::ClientRequestFailed,
    };
    key.into()
}

impl ApiError {
    /// Map a failed request onto the connection form's two cases:
    /// a rejected token, or a host that cannot be reached.
    #[allow(dead_code)] // connection form, follow-up PR
    pub fn as_conn_error(&self) -> crate::conn::ConnError {
        use crate::conn::ConnError;
        match self {
            ApiError::Status(401, _) | ApiError::TokenRejected => ConnError::Unauthorized,
            ApiError::Transport(msg)
            | ApiError::Status(_, msg)
            | ApiError::Conflict(msg)
            | ApiError::BadRequest(msg)
            | ApiError::NotFound(msg)
            | ApiError::Decode(msg) => ConnError::classify(msg),
            ApiError::CommandNotApproved(_)
            | ApiError::NotApprovalOwner { .. }
            | ApiError::NotBroOwner { .. }
            | ApiError::InvalidAvatar
            | ApiError::MemoryRefused(_)
            | ApiError::ApprovalSettled
            | ApiError::AppendTargetClosed
            | ApiError::QueueItemNotQueued
            | ApiError::ScheduleRunInProgress
            | ApiError::TaskNotRerunnable
            | ApiError::RoutineProposalStale
            | ApiError::GroupWorkdirInvalid
            | ApiError::DraftNotFound
            | ApiError::DraftStale
            | ApiError::DraftAlreadyFinalized
            | ApiError::NotAdmin
            | ApiError::UserNotFound
            | ApiError::TokenNotFound
            | ApiError::UserNameTaken
            | ApiError::NotTokenOwner
            | ApiError::TokenLimitReached
            | ApiError::BroHasActiveTasks
            | ApiError::BroDescriptionTooLong
            | ApiError::BroPaused
            | ApiError::BroIdReserved
            | ApiError::DelegationNotAccepted
            | ApiError::DelegationCycle
            | ApiError::DelegationLimitReached
            | ApiError::DelegationDepthExceeded
            | ApiError::DelegationPromptTooLong => ConnError::classify(&self.reason()),
        }
    }

    /// Plain reason for notes outside cards (send, rename, new bro):
    /// the host's message, or 「连不上主机」.
    pub fn reason(&self) -> String {
        match self {
            ApiError::Transport(_) => Text::ClientNoHost.into(),
            ApiError::CommandNotApproved(_) => robroz_ui::cards::mcp::COMMAND_UNAPPROVED.into(),
            ApiError::NotApprovalOwner { owner } => {
                Text::ApprovalOnlyOwner.fill(&[&owner_label(owner.as_deref())])
            }
            ApiError::NotBroOwner { owner } => {
                Text::BroOnlyOwner.fill(&[&owner_label(owner.as_deref())])
            }
            ApiError::TokenRejected => Text::ClientTokenRejected.into(),
            ApiError::AppendTargetClosed => {
                robroz_ui::cards::queue::APPEND_CLOSED_NOTICE.to_string()
            }
            ApiError::QueueItemNotQueued => String::new(),
            ApiError::InvalidAvatar => Text::AvatarSaveFailed.into(),
            // The 记忆 page's own words; the 关于我 page uses its copy instead.
            ApiError::MemoryRefused(robroz_ui::cards::about::Refusal::TooLong) => {
                Text::MemoriesTooLong.into()
            }
            ApiError::MemoryRefused(_) => Text::ClientRequestFailed.into(),
            // Never shown; the card is fetched again instead.
            ApiError::ApprovalSettled => Text::InteractAlreadyDecided.into(),
            ApiError::ScheduleRunInProgress => Text::HostScheduleRunInProgress.into(),
            ApiError::TaskNotRerunnable => Text::HostTaskNotRerunnable.into(),
            ApiError::RoutineProposalStale => Text::HostRoutineProposalStale.into(),
            ApiError::GroupWorkdirInvalid => Text::HostGroupWorkdirInvalid.into(),
            ApiError::DraftNotFound => Text::HostDraftNotFound.into(),
            ApiError::DraftStale => Text::HostDraftStale.into(),
            ApiError::DraftAlreadyFinalized => Text::HostDraftAlreadyFinalized.into(),
            ApiError::NotAdmin => Text::HostNotAdmin.into(),
            ApiError::UserNotFound => Text::HostUserNotFound.into(),
            ApiError::TokenNotFound => Text::HostTokenNotFound.into(),
            ApiError::UserNameTaken => Text::HostUserNameTaken.into(),
            ApiError::NotTokenOwner => Text::HostNotTokenOwner.into(),
            ApiError::TokenLimitReached => Text::MyTokensLimitReached.into(),
            ApiError::BroHasActiveTasks => Text::HostBroHasActiveTasks.into(),
            ApiError::BroDescriptionTooLong => Text::HostBroDescriptionTooLong.into(),
            ApiError::BroPaused => Text::HostBroPaused.into(),
            ApiError::BroIdReserved => Text::HostBroIdReserved.into(),
            ApiError::DelegationNotAccepted => Text::HostDelegationNotAccepted.into(),
            ApiError::DelegationCycle => Text::HostDelegationCycle.into(),
            ApiError::DelegationLimitReached => Text::HostDelegationLimitReached.into(),
            ApiError::DelegationDepthExceeded => Text::HostDelegationDepthExceeded.into(),
            ApiError::DelegationPromptTooLong => Text::HostDelegationPromptTooLong.into(),
            ApiError::Conflict(msg)
            | ApiError::BadRequest(msg)
            | ApiError::NotFound(msg)
            | ApiError::Status(_, msg)
            | ApiError::Decode(msg) => host_text(msg).into_owned(),
        }
    }

    /// Footnote for a card whose action failed.
    pub fn note(&self) -> Note {
        match self {
            ApiError::Conflict(_) => Note::AlreadyAnswered,
            ApiError::CommandNotApproved(_) => {
                Note::Failed(robroz_ui::cards::mcp::COMMAND_UNAPPROVED.into())
            }
            ApiError::BadRequest(msg) => Note::Rejected(msg.clone()),
            ApiError::NotApprovalOwner { owner } => Note::OnlyOwner(owner.clone()),
            ApiError::NotBroOwner { owner } => {
                Note::Copy(Text::BroOnlyOwner.fill(&[&owner_label(owner.as_deref())]))
            }
            ApiError::TokenRejected => Note::Copy(Text::ClientTokenRejected.into()),
            ApiError::InvalidAvatar => Note::Copy(Text::AvatarSaveFailed.into()),
            ApiError::MemoryRefused(_) => Note::Copy(self.reason()),
            ApiError::ApprovalSettled => Note::Settled,
            ApiError::AppendTargetClosed => {
                Note::Copy(robroz_ui::cards::queue::APPEND_CLOSED_NOTICE.into())
            }
            ApiError::QueueItemNotQueued => Note::Settled,
            ApiError::ScheduleRunInProgress => Note::Copy(Text::HostScheduleRunInProgress.into()),
            ApiError::TaskNotRerunnable => Note::Copy(Text::HostTaskNotRerunnable.into()),
            ApiError::RoutineProposalStale => Note::Copy(Text::HostRoutineProposalStale.into()),
            ApiError::GroupWorkdirInvalid => Note::Copy(Text::HostGroupWorkdirInvalid.into()),
            ApiError::DraftNotFound => Note::Copy(Text::HostDraftNotFound.into()),
            ApiError::DraftStale => Note::Copy(Text::HostDraftStale.into()),
            ApiError::DraftAlreadyFinalized => Note::Copy(Text::HostDraftAlreadyFinalized.into()),
            ApiError::NotAdmin => Note::Copy(Text::HostNotAdmin.into()),
            ApiError::UserNotFound => Note::Copy(Text::HostUserNotFound.into()),
            ApiError::TokenNotFound => Note::Copy(Text::HostTokenNotFound.into()),
            ApiError::UserNameTaken => Note::Copy(Text::HostUserNameTaken.into()),
            ApiError::NotTokenOwner => Note::Copy(Text::HostNotTokenOwner.into()),
            ApiError::TokenLimitReached => Note::Copy(Text::MyTokensLimitReached.into()),
            ApiError::BroHasActiveTasks => Note::Copy(Text::HostBroHasActiveTasks.into()),
            ApiError::BroDescriptionTooLong => Note::Copy(Text::HostBroDescriptionTooLong.into()),
            ApiError::BroPaused => Note::Copy(Text::HostBroPaused.into()),
            ApiError::BroIdReserved => Note::Copy(Text::HostBroIdReserved.into()),
            ApiError::DelegationNotAccepted => Note::Copy(Text::HostDelegationNotAccepted.into()),
            ApiError::DelegationCycle => Note::Copy(Text::HostDelegationCycle.into()),
            ApiError::DelegationLimitReached => Note::Copy(Text::HostDelegationLimitReached.into()),
            ApiError::DelegationDepthExceeded => {
                Note::Copy(Text::HostDelegationDepthExceeded.into())
            }
            ApiError::DelegationPromptTooLong => {
                Note::Copy(Text::HostDelegationPromptTooLong.into())
            }
            ApiError::Transport(_) => Note::Retry,
            ApiError::NotFound(msg) | ApiError::Status(_, msg) | ApiError::Decode(msg) => {
                Note::Failed(msg.clone())
            }
        }
    }

    pub fn command_not_approved(&self) -> Option<&McpCommandNotApproved> {
        match self {
            ApiError::CommandNotApproved(denied) => Some(denied),
            _ => None,
        }
    }
}

/// Blocking calls; the app runs them off the UI thread.
pub trait CardApi: Send + Sync {
    /// v0.2: the user this client is signed in as. Older hosts have no
    /// such route; the caller treats any error as "unknown".
    fn me(&self) -> Result<Me, ApiError>;
    /// Every group's unread count and last activity, newest first.
    fn unread(&self) -> Result<Vec<Unread>, ApiError>;
    /// Mark a chat read up to now; returns its new unread state.
    fn mark_read(&self, group_id: &str) -> Result<Unread, ApiError>;
    /// All bros with their DM group and avatar.
    fn bros(&self) -> Result<Vec<Bro>, ApiError>;
    /// New bro and its DM. No name means the next default name; no avatar
    /// means the id-based default.
    fn create_bro(&self, name: Option<&str>, avatar: Option<BroAvatar>) -> Result<Bro, ApiError>;
    /// Rename a bro; the host renames its DM too.
    fn rename_bro(&self, id: &str, name: &str) -> Result<Bro, ApiError>;
    /// robroz#194: set (`Some`) or clear (`None`) a bro's avatar. Owner
    /// only: 403 `not_bro_owner`, 400 `invalid_avatar`.
    fn set_avatar(&self, id: &str, avatar: Option<BroAvatar>) -> Result<Bro, ApiError>;
    /// Composer: store the text; the host queues a task when a bro is meant.
    fn say(&self, group_id: &str, body: &str) -> Result<Said, ApiError>;
    fn say_append(
        &self,
        group_id: &str,
        body: &str,
        append_to_task_id: Option<&str>,
    ) -> Result<Said, ApiError> {
        let _ = append_to_task_id;
        self.say(group_id, body)
    }
    fn queue_remove(&self, queue_id: &str) -> Result<Option<Event>, ApiError> {
        let _ = queue_id;
        Ok(None)
    }
    /// Returns the updated `choice` event when the host sends it back.
    /// v0.4.14: `POST /api/option-boards/{id}/answer`. Returns the raw card
    /// event JSON so the caller can read its `component`.
    /// v0.4.14: cards on the group's event list, used to refetch a board
    /// after a 409.
    fn group_cards(
        &self,
        _group_id: &str,
    ) -> Result<Vec<robroz_ui::cards::v0414::ComponentCard>, ApiError> {
        Ok(Vec::new())
    }

    fn answer_option_board(&self, _id: &str, _answer: &[String]) -> Result<String, ApiError> {
        Err(ApiError::Status(501, String::new()))
    }

    fn answer_choice(&self, id: &str, choice: &[String]) -> Result<Option<Event>, ApiError>;
    /// Returns the answered `approval` event when the host sends it back.
    fn decide(
        &self,
        id: &str,
        approve: bool,
    ) -> Result<Option<(Event, Option<ApprovalExtras>)>, ApiError>;
    fn send_draft(&self, id: &str) -> Result<(), ApiError>;
    fn schedules(&self, group_id: &str) -> Result<Vec<ScheduleEntry>, ApiError>;
    fn set_paused(&self, id: &str, paused: bool) -> Result<ScheduleEntry, ApiError>;
    /// robroz#195: rename a group. 403 `not_group_creator` or `group_is_dm`.
    fn rename_group(&self, id: &str, name: &str) -> Result<Group, ApiError>;
    /// robroz#195: delete a group and its messages, tasks and routines.
    fn delete_group(&self, id: &str) -> Result<(), ApiError>;
    /// robroz#195: bros and users connected to the group.
    fn group_members(&self, id: &str) -> Result<GroupMembers, ApiError>;
    /// robroz#266: group protocol watermarks and leader status.
    fn group_protocol_status(
        &self,
        id: &str,
    ) -> Result<robroz_ui::protocol_status::GroupProtocolStatusView, ApiError>;
    /// robroz#266: set or clear the group leader bot (`None` clears).
    fn set_group_leader(
        &self,
        id: &str,
        leader_bot_id: Option<&str>,
    ) -> Result<robroz_ui::protocol_status::GroupProtocolStatusView, ApiError>;
    /// robroz#195: search messages in the group, best match first.
    fn search_group(&self, id: &str, q: &str, limit: usize) -> Result<GroupSearch, ApiError>;
    /// Wave 3 P2-1: list secret request cards in a group.
    fn list_secret_requests(
        &self,
        group_id: &str,
    ) -> Result<robroz_contract::SecretRequests, ApiError>;
    /// Wave 3 P2-1: submit a secret value (never echoed back).
    fn submit_secret_request(
        &self,
        id: &str,
        value: &str,
    ) -> Result<robroz_contract::SecretRequestCard, ApiError>;
    /// Wave 3 P2-1: cancel a pending secret request card.
    fn cancel_secret_request(
        &self,
        id: &str,
    ) -> Result<robroz_contract::SecretRequestCard, ApiError>;
    /// Wave 3 P2-1: list custom MCP proposal cards in a group.
    fn list_mcp_proposals(&self, group_id: &str)
        -> Result<robroz_contract::McpProposals, ApiError>;
    /// Wave 3 P2-1: accept a custom MCP proposal card.
    fn accept_mcp_proposal(
        &self,
        id: &str,
        body: &robroz_contract::AcceptMcpProposalBody,
    ) -> Result<robroz_contract::AcceptMcpProposalResponse, ApiError>;
    /// Wave 3 P2-1: dismiss a custom MCP proposal card.
    fn dismiss_mcp_proposal(&self, id: &str) -> Result<robroz_contract::McpProposalCard, ApiError>;
    /// Wave 3 P2-2: upload raw audio bytes for transcription.
    fn transcribe_voice(
        &self,
        group_id: &str,
        mime: &str,
        duration_ms: Option<u32>,
        bytes: Vec<u8>,
    ) -> Result<robroz_contract::VoiceTranscript, ApiError>;
    /// Wave 4 P3-1: paginated routine run history, newest first.
    fn schedule_runs(
        &self,
        id: &str,
        limit: u32,
        cursor: Option<&str>,
    ) -> Result<robroz_contract::ScheduleRuns, ApiError>;
    /// Wave 4 P3-1: run a routine once now (202).
    fn run_schedule_now(
        &self,
        id: &str,
    ) -> Result<robroz_contract::RunScheduleNowResponse, ApiError>;
    /// Wave 4 P3-1: edit schedule fields (`PatchSchedule`).
    fn patch_schedule(
        &self,
        id: &str,
        body: &robroz_contract::PatchSchedule,
    ) -> Result<ScheduleEntry, ApiError>;
    /// Wave 4 P3-1: manually rerun an interrupted task (`running && !containerUp`).
    fn rerun_task(&self, id: &str) -> Result<robroz_contract::RerunTaskResponse, ApiError>;
    /// Wave 4 P3-1: list routine proposal cards in a group.
    fn list_routine_proposals(
        &self,
        group_id: &str,
        include_all: bool,
    ) -> Result<robroz_contract::RoutineProposals, ApiError>;
    /// Wave 4 P3-1: create a routine proposal card in a group.
    #[allow(dead_code)]
    fn create_routine_proposal(
        &self,
        group_id: &str,
        body: &robroz_contract::CreateRoutineProposal,
    ) -> Result<robroz_contract::RoutineProposalCard, ApiError>;
    /// Wave 4 P3-1: edit a routine proposal card (stays on same card, revision +1).
    fn edit_routine_proposal(
        &self,
        id: &str,
        body: &robroz_contract::EditRoutineProposalBody,
    ) -> Result<robroz_contract::RoutineProposalCard, ApiError>;
    /// Wave 4 P3-1: accept a routine proposal card.
    fn accept_routine_proposal(
        &self,
        id: &str,
        body: &robroz_contract::AcceptRoutineProposalBody,
    ) -> Result<robroz_contract::AcceptRoutineProposalResponse, ApiError>;
    /// Wave 4 P3-1: dismiss a routine proposal card.
    fn dismiss_routine_proposal(
        &self,
        id: &str,
    ) -> Result<robroz_contract::RoutineProposalCard, ApiError>;
    /// Wave 4 P3-2: list triggers (optionally filtered by group).
    fn list_triggers(&self, group_id: Option<&str>) -> Result<robroz_contract::Triggers, ApiError>;
    /// Wave 4 P3-2: create a webhook trigger (returns secret once).
    fn create_trigger(
        &self,
        body: &robroz_contract::CreateTrigger,
    ) -> Result<robroz_contract::CreateTriggerResponse, ApiError>;
    /// Wave 4 P3-2: enable or disable a trigger.
    fn patch_trigger(
        &self,
        id: &str,
        body: &robroz_contract::PatchTrigger,
    ) -> Result<robroz_contract::Trigger, ApiError>;
    /// Wave 4 P3-2: delete a trigger (204).
    fn delete_trigger(&self, id: &str) -> Result<(), ApiError>;
    /// Wave 5 P4-1: read channel / group settings.
    fn get_group_settings(
        &self,
        group_id: &str,
    ) -> Result<robroz_contract::GroupSettings, ApiError>;
    /// Wave 5 P4-1: update channel / group settings (creator or admin).
    fn patch_group_settings(
        &self,
        group_id: &str,
        body: &robroz_contract::PatchGroupSettings,
    ) -> Result<robroz_contract::GroupSettings, ApiError>;
    /// Wave 5 P4-2: list draft cards for a group.
    fn list_draft_cards(
        &self,
        group_id: &str,
        status: Option<robroz_contract::DraftStatus>,
    ) -> Result<robroz_contract::DraftCards, ApiError>;
    /// Wave 5 P4-2: create a draft card for a group.
    #[allow(dead_code)]
    fn create_draft_card(
        &self,
        group_id: &str,
        body: &robroz_contract::CreateDraft,
    ) -> Result<robroz_contract::DraftCard, ApiError>;
    /// Wave 5 P4-2: edit a draft card (requires revision).
    fn patch_draft_card(
        &self,
        id: &str,
        body: &robroz_contract::PatchDraft,
    ) -> Result<robroz_contract::DraftCard, ApiError>;
    /// Wave 5 P4-2: send a draft card (one-shot, owner only).
    fn send_draft_card(
        &self,
        id: &str,
        body: &robroz_contract::SendDraftBody,
    ) -> Result<robroz_contract::DraftCard, ApiError>;
    /// Wave 5 P4-2: discard a draft card (owner only).
    fn discard_draft_card(
        &self,
        id: &str,
        body: &robroz_contract::DiscardDraftBody,
    ) -> Result<robroz_contract::DraftCard, ApiError>;
    /// Wave 5 P4-3 / v0.4.13: read a bro's runtime isolation and delegation switch.
    fn get_bro_runtime(
        &self,
        bot_id: &str,
    ) -> Result<robroz_contract::BroRuntimeSettings, ApiError>;
    /// Wave 5 P4-3: update a bro's runtime isolation setting (owner only).
    fn patch_bro_runtime(
        &self,
        bot_id: &str,
        body: &robroz_contract::PatchBroRuntime,
    ) -> Result<robroz_contract::BroRuntime, ApiError>;
    /// `contract-v0.4.13`: toggle `acceptDelegationsFromOthers` (owner only).
    fn patch_bro_delegation_settings(
        &self,
        bot_id: &str,
        body: &robroz_contract::PatchBroDelegationSettings,
    ) -> Result<robroz_contract::BroDelegationSettings, ApiError>;
    /// `contract-v0.4.13`: list delegations whose parent is `task_id`.
    #[allow(dead_code)]
    fn list_task_delegations(
        &self,
        task_id: &str,
    ) -> Result<robroz_contract::Delegations, ApiError>;
    /// `contract-v0.4.13`: create a delegation from parent `task_id` (owner only).
    #[allow(dead_code)]
    fn create_task_delegation(
        &self,
        task_id: &str,
        body: &robroz_contract::CreateDelegation,
    ) -> Result<robroz_contract::Delegation, ApiError>;
    /// Wave 6 (`contract-v0.4.9`): list all users (admin only).
    fn list_users(&self) -> Result<robroz_contract::Users, ApiError>;
    /// Wave 6 (`contract-v0.4.9`): create a user (admin only; 409 `user_name_taken`).
    fn create_user(
        &self,
        body: &robroz_contract::CreateUser,
    ) -> Result<robroz_contract::User, ApiError>;
    /// Wave 6 (`contract-v0.4.9`): list per-user tokens (admin only; includes revoked).
    fn list_user_tokens(&self, user_id: &str) -> Result<robroz_contract::UserTokens, ApiError>;
    /// Wave 6 (`contract-v0.4.9`): create a per-user token (admin only; returns plaintext once).
    fn create_user_token(
        &self,
        user_id: &str,
        body: &robroz_contract::CreateUserToken,
    ) -> Result<robroz_contract::CreatedUserToken, ApiError>;
    /// Wave 6 (`contract-v0.4.9`): revoke a per-user token (admin only; 204 idempotent).
    fn revoke_token(&self, token_id: &str) -> Result<(), ApiError>;
    /// `contract-v0.4.10`: list the caller's own tokens, revoked included, `last4` only.
    fn list_my_tokens(&self) -> Result<robroz_contract::UserTokens, ApiError> {
        Err(ApiError::NotFound(String::new()))
    }
    /// `contract-v0.4.10`: create a token for the caller (201 plaintext once; 409 limit).
    fn create_my_token(
        &self,
        _body: &robroz_contract::CreateMyToken,
    ) -> Result<robroz_contract::CreatedUserToken, ApiError> {
        Err(ApiError::NotFound(String::new()))
    }
    /// Last four characters of the configured per-user token, if any.
    fn configured_token_last4(&self) -> Option<String> {
        None
    }
    /// Whether `plaintext` is the token this client is signed in with.
    fn configured_token_equals(&self, _plaintext: &str) -> bool {
        false
    }
    fn bro_detail(&self, _bot_id: &str) -> Result<robroz_contract::BroDetail, ApiError> {
        Err(ApiError::NotFound(String::new()))
    }
    fn patch_bro_profile(
        &self,
        _bot_id: &str,
        _body: &robroz_contract::PatchBroProfile,
    ) -> Result<robroz_contract::BroDetail, ApiError> {
        Err(ApiError::NotFound(String::new()))
    }
    fn bros_prefs(&self) -> Result<robroz_contract::BroPrefsList, ApiError> {
        Ok(robroz_contract::BroPrefsList { prefs: Vec::new() })
    }
    fn patch_bro_prefs(
        &self,
        _bot_id: &str,
        _body: &robroz_contract::PatchBroPrefs,
    ) -> Result<robroz_contract::BroPrefs, ApiError> {
        Err(ApiError::NotFound(String::new()))
    }
    fn pause_bro(&self, _bot_id: &str) -> Result<(), ApiError> {
        Err(ApiError::NotFound(String::new()))
    }
    fn resume_bro(&self, _bot_id: &str) -> Result<(), ApiError> {
        Err(ApiError::NotFound(String::new()))
    }
    fn pause_all_bros(&self) -> Result<(), ApiError> {
        Ok(())
    }
    fn resume_all_bros(&self) -> Result<(), ApiError> {
        Ok(())
    }
    fn copy_bro(&self, _bot_id: &str) -> Result<robroz_contract::BroDetail, ApiError> {
        Err(ApiError::NotFound(String::new()))
    }
    fn delete_bro(&self, _bot_id: &str) -> Result<(), ApiError> {
        Err(ApiError::NotFound(String::new()))
    }
    /// 记忆 page: kept and pending memories, newest first (robroz#62).
    fn memories(&self) -> Result<Vec<Memory>, ApiError>;
    /// The person writes one down; the host keeps it at once.
    fn create_memory(&self, scope: &str, kind: MemoryKind, text: &str) -> Result<Memory, ApiError>;
    /// Change a memory's text.
    fn update_memory(&self, id: &str, text: &str) -> Result<Memory, ApiError>;
    /// 忘掉: soft delete; already gone is fine (204).
    fn forget_memory(&self, id: &str) -> Result<(), ApiError>;
    /// 技能 page: kept and pending skills, newest first (robroz#71).
    fn skills(&self) -> Result<Vec<Skill>, ApiError>;
    /// The person writes one down; the host keeps it at once.
    fn create_skill(
        &self,
        scope: &str,
        slug: &str,
        title: &str,
        instruction: &str,
    ) -> Result<Skill, ApiError>;
    /// Change a skill's title and instruction.
    fn update_skill(&self, slug: &str, title: &str, instruction: &str) -> Result<Skill, ApiError>;
    /// 删除: soft delete; already gone is fine (204).
    fn forget_skill(&self, slug: &str) -> Result<(), ApiError>;
    /// P0-3: cross-session task overview (`GET /api/tasks`).
    fn list_tasks(
        &self,
        status: Option<&str>,
        limit: Option<usize>,
        cursor: Option<&str>,
    ) -> Result<robroz_contract::CrossSessionTasks, ApiError>;
    /// Wave 2 P1-1: list active threads in a group.
    #[allow(dead_code)]
    fn list_group_threads(&self, group_id: &str)
        -> Result<robroz_contract::GroupThreads, ApiError>;
    /// Wave 2 P1-1: fetch root message + paginated replies for one thread.
    fn get_thread_events(
        &self,
        group_id: &str,
        root_message_id: &str,
        limit: Option<usize>,
        cursor: Option<&str>,
    ) -> Result<robroz_contract::ThreadEvents, ApiError>;

    /// v0.4.14: thread page with decoded gallery and option-board cards.
    fn get_thread_page(
        &self,
        group_id: &str,
        root_message_id: &str,
        limit: Option<usize>,
        cursor: Option<&str>,
    ) -> Result<ThreadPage, ApiError> {
        self.get_thread_events(group_id, root_message_id, limit, cursor)
            .map(|page| ThreadPage {
                page,
                components: Vec::new(),
            })
    }
    /// Wave 2 P1-1: send a reply inside a group message's topic thread.
    fn say_in_thread(
        &self,
        group_id: &str,
        root_message_id: &str,
        body: &str,
    ) -> Result<Said, ApiError>;
    /// Wave 2 P1-2: upload a raw image byte payload (`image/png|jpeg|webp|gif`).
    fn upload_group_image(
        &self,
        group_id: &str,
        mime: &str,
        bytes: Vec<u8>,
    ) -> Result<robroz_contract::ImageAttachment, ApiError>;
    /// Wave 2 P1-2: download raw bytes for a group image attachment.
    fn fetch_group_image(&self, group_id: &str, attachment_id: &str) -> Result<Vec<u8>, ApiError>;
    /// Wave 2 P1-2: send a message with 1–9 attached image ids (body may be empty).
    fn say_with_images(
        &self,
        group_id: &str,
        body: &str,
        image_ids: &[String],
        append_to_task_id: Option<&str>,
    ) -> Result<Said, ApiError>;
    /// P0-2: list scripts attached to a skill.
    fn list_skill_scripts(&self, slug: &str) -> Result<robroz_contract::SkillScripts, ApiError>;
    /// P0-2: create or replace one script on a skill.
    fn upsert_skill_script(
        &self,
        slug: &str,
        name: &str,
        body: &robroz_contract::UpsertSkillScript,
    ) -> Result<robroz_contract::SkillScript, ApiError>;
    /// P0-2: delete one script from a skill (204; already gone is fine).
    fn delete_skill_script(&self, slug: &str, name: &str) -> Result<(), ApiError>;
    /// Enable or disable a kept skill in this group.
    fn set_skill_enabled(&self, group_id: &str, slug: &str, on: bool) -> Result<(), ApiError>;
    /// Skills this group has turned on (robroz#75). Missing group is 404.
    fn group_skills(&self, group_id: &str) -> Result<Vec<Skill>, ApiError>;
    /// MCP servers, minus secret values (robroz#81).
    fn mcp_servers(&self) -> Result<Vec<McpServer>, ApiError>;
    fn create_mcp_server(&self, save: &McpSave) -> Result<McpServer, ApiError>;
    fn update_mcp_server(&self, save: &McpSave) -> Result<McpServer, ApiError>;
    fn delete_mcp_server(&self, id: &str) -> Result<(), ApiError>;
    fn mcp_tools(&self, id: &str) -> Result<Vec<McpTool>, ApiError>;
    fn test_mcp_server(&self, id: &str) -> Result<McpTestResult, ApiError>;
    fn approve_mcp_command(&self, id: &str) -> Result<McpServer, ApiError>;
    fn set_mcp_enabled(&self, id: &str, on: bool) -> Result<McpServer, ApiError>;
    fn group_mcp(&self, group_id: &str) -> Result<Vec<McpServer>, ApiError>;
    fn set_group_mcp(&self, group_id: &str, server_id: &str, on: bool) -> Result<(), ApiError>;
    /// 联网搜索 page: what is in effect; never the key (robroz#76).
    fn search_settings(&self) -> Result<search::Current, ApiError>;
    fn put_search(&self, put: &search::Put) -> Result<search::Current, ApiError>;
    /// `{ok, error?}`: 「能用了」 or 「连不上：原因」.
    fn test_search(&self) -> Result<(bool, Option<String>), ApiError>;

    /// Confirmed allow rules only.
    fn review_rules(&self) -> Result<Vec<review_rules::Rule>, ApiError>;
    fn pending_review_rules(&self) -> Result<Vec<Event>, ApiError>;
    /// Propose adding a rule. Returns the pending approval id (202).
    fn propose_review_rule(&self, text: &str) -> Result<String, ApiError>;
    /// Propose deleting a confirmed rule. Returns the pending approval id (202).
    fn propose_delete_review_rule(&self, id: &str) -> Result<String, ApiError>;
    /// `GET /api/approvals/{id}`: the confirm card, same JSON as the event.
    fn approval(&self, id: &str) -> Result<Event, ApiError>;
    /// 模型 page: what is in effect; never the key (robroz#102).
    fn model_settings(&self) -> Result<model_page::Current, ApiError>;
    fn put_model(&self, put: &model_page::Put) -> Result<model_page::Current, ApiError>;
    fn test_model(&self) -> Result<(bool, Option<String>), ApiError>;
}

/// `GET`/`PUT /api/settings/search` body. `source` is read only when the
/// host sends it; absent or unknown stays `None` (no label, no guess).
fn decode_review_rules(body: &str) -> Result<Vec<review_rules::Rule>, ApiError> {
    let list: ReviewRules = decode(body)?;
    Ok(list
        .rules
        .into_iter()
        .map(|r| review_rules::Rule {
            id: r.id,
            text: r.text,
            created_at: r.created_at,
        })
        .collect())
}

fn decode_pending_review_rules(body: &str) -> Result<Vec<Event>, ApiError> {
    let list: PendingReviewRules = decode(body)?;
    Ok(list.approvals)
}

fn decode_approval_id(body: &str) -> Result<String, ApiError> {
    let created: ReviewRuleCreated = decode(body)?;
    if created.approval_id.is_empty() {
        return Err(ApiError::Decode(Text::ClientDecodeNeedsApprovalId.into()));
    }
    Ok(created.approval_id)
}

fn decode_approval_event(body: &str) -> Result<Event, ApiError> {
    event_decode::parse_event_str(body)
        .map(|(event, _)| event)
        .map_err(|e| ApiError::Decode(Text::ClientDecodeFailed.fill(&[&e])))
}

pub fn decode_search(body: &str) -> Result<search::Current, ApiError> {
    let s: SearchSettings = decode(body)?;
    let raw: serde_json::Value = decode(body)?;
    Ok(search::Current {
        provider: s.provider.as_deref().and_then(search::Provider::parse),
        url: s.url,
        has_key: s.has_key,
        key_last4: s.key_last4,
        source: search::Source::parse(raw.get("source").and_then(|v| v.as_str())),
    })
}

pub fn decode_model(body: &str) -> Result<model_page::Current, ApiError> {
    let s: ModelSettings = decode(body)?;
    Ok(model_page::Current {
        base_url: s.base_url,
        model: s.model,
        has_key: s.has_key,
        key_last4: s.key_last4,
        source: s.source.map(|src| match src {
            ModelSettingsSource::Env => model_page::Source::Env,
            ModelSettingsSource::Settings => model_page::Source::Settings,
        }),
    })
}

pub mod model_body {
    use super::model_page::Put;
    /// Missing field: leave; `null`: clear (falls back to env).
    pub fn put(p: &Put) -> String {
        let mut m = serde_json::Map::new();
        if let Some(u) = &p.base_url {
            m.insert(
                "baseUrl".into(),
                u.clone().map_or(serde_json::Value::Null, Into::into),
            );
        }
        if let Some(model) = &p.model {
            m.insert(
                "model".into(),
                model.clone().map_or(serde_json::Value::Null, Into::into),
            );
        }
        if let Some(k) = &p.key {
            m.insert(
                "key".into(),
                k.clone().map_or(serde_json::Value::Null, Into::into),
            );
        }
        serde_json::Value::Object(m).to_string()
    }
}

pub mod search_body {
    use super::search::Put;
    /// Missing `key` leaves it; `null` clears it.
    pub fn put(p: &Put) -> String {
        let mut m = serde_json::Map::new();
        if p.clear {
            return serde_json::json!({"provider": null, "url": null, "key": null}).to_string();
        }
        m.insert("provider".into(), p.provider.as_str().into());
        if let Some(u) = &p.url {
            m.insert("url".into(), u.clone().into());
        }
        if let Some(k) = &p.key {
            m.insert(
                "key".into(),
                k.clone().map_or(serde_json::Value::Null, Into::into),
            );
        }
        serde_json::Value::Object(m).to_string()
    }
}

pub struct HttpApi {
    conn: Conn,
    /// Sent as `answeredBy` when answering cards.
    name: Option<String>,
}

impl HttpApi {
    pub fn new(conn: Conn) -> Self {
        Self { conn, name: None }
    }

    /// Name this client answers cards as (`answeredBy`).
    pub fn answering_as(mut self, name: &str) -> Self {
        self.name = Some(name.to_string());
        self
    }

    fn finish(
        &self,
        method: &str,
        url: &str,
        result: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<String, ApiError> {
        let mut response = result.map_err(|e| {
            ApiError::Transport(Text::ClientConnectFailed.fill(&[&self.conn.base(), &e]))
        })?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|e| ApiError::Transport(Text::ClientReadFailed.fill(&[&url, &e])))?;
        if (200..300).contains(&status) {
            return Ok(body);
        }
        if status == 409 {
            if let Ok(denied) = serde_json::from_str::<McpCommandNotApproved>(&body) {
                if denied.error == MCP_COMMAND_NOT_APPROVED {
                    return Err(ApiError::CommandNotApproved(denied));
                }
            }
        }
        if let Some(err) = coded_error(&body) {
            return Err(err);
        }
        let msg = match error_code(&body) {
            // A known-shape body: show the code's i18n, never the host text.
            Some(code) => copy_for_code(&code),
            None => crate::conn::error_text(method, url, status, &body),
        };
        Err(match status {
            400 => ApiError::BadRequest(msg),
            401 => ApiError::Status(401, msg),
            404 => ApiError::NotFound(msg),
            409 => ApiError::Conflict(msg),
            _ => ApiError::Status(status, msg),
        })
    }

    fn post(&self, path: &str, body: Option<String>) -> Result<String, ApiError> {
        let url = self.conn.url(path);
        let req = self.conn.post(path);
        let result = match body {
            Some(b) => req.header("content-type", "application/json").send(b),
            None => req.send_empty(),
        };
        self.finish("POST", &url, result)
    }

    fn patch(&self, path: &str, body: String) -> Result<String, ApiError> {
        let url = self.conn.url(path);
        let result = self
            .conn
            .patch(path)
            .header("content-type", "application/json")
            .send(body);
        self.finish("PATCH", &url, result)
    }

    fn put(&self, path: &str) -> Result<String, ApiError> {
        let url = self.conn.url(path);
        let result = self.conn.put(path).send_empty();
        self.finish("PUT", &url, result)
    }

    fn put_json(&self, path: &str, body: String) -> Result<String, ApiError> {
        let url = self.conn.url(path);
        let result = self
            .conn
            .put(path)
            .header("content-type", "application/json")
            .send(body);
        self.finish("PUT", &url, result)
    }

    fn get(&self, path: &str) -> Result<String, ApiError> {
        let url = self.conn.url(path);
        let result = self.conn.get(path).call();
        self.finish("GET", &url, result)
    }

    fn delete(&self, path: &str) -> Result<String, ApiError> {
        let url = self.conn.url(path);
        let result = self.conn.delete(path).call();
        self.finish("DELETE", &url, result)
    }
}

fn decode<T: serde::de::DeserializeOwned>(body: &str) -> Result<T, ApiError> {
    serde_json::from_str(body).map_err(|e| ApiError::Decode(Text::ClientDecodeFailed.fill(&[&e])))
}

/// Decode a `ThreadEvents` page one event at a time so an unknown or malformed
/// event kind is skipped instead of failing the entire thread page
/// (`contract-v0.4.13`).
/// A thread page plus the v0.4.14 cards decoded from its raw events.
/// The cards are decoded on the thread that reads the response, so the
/// UI thread does not depend on a thread-local store.
#[derive(Debug, Clone)]
pub struct ThreadPage {
    pub page: robroz_contract::ThreadEvents,
    pub components: Vec<robroz_ui::cards::v0414::ComponentCard>,
}

pub(crate) fn decode_thread_events(body: &str) -> Result<robroz_contract::ThreadEvents, ApiError> {
    decode_thread_page(body).map(|loaded| loaded.page)
}

pub(crate) fn decode_thread_page(body: &str) -> Result<ThreadPage, ApiError> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawThreadEvents {
        group_id: String,
        root_message: robroz_contract::Message,
        #[serde(default)]
        events: Vec<serde_json::Value>,
        #[serde(default)]
        reply_count: u32,
        #[serde(default)]
        next_cursor: Option<String>,
    }
    let raw: RawThreadEvents = decode(body)?;
    let mut events = Vec::with_capacity(raw.events.len());
    let mut components = Vec::new();
    for value in raw.events {
        if let Some(card) = robroz_ui::cards::v0414::read_card(&value) {
            components.push(card);
        }
        match crate::event_decode::parse_event(value.clone()) {
            Ok((event, _)) => events.push(event),
            Err(err) => {
                if cfg!(debug_assertions) {
                    eprintln!(
                        "skip thread event type {:?}: {err}",
                        value.get("type").and_then(|t| t.as_str()).unwrap_or("?")
                    );
                }
            }
        }
    }
    Ok(ThreadPage {
        page: robroz_contract::ThreadEvents {
            group_id: raw.group_id,
            root_message: raw.root_message,
            events,
            reply_count: raw.reply_count,
            next_cursor: raw.next_cursor,
        },
        components,
    })
}

fn mcp_secret_json(s: &SecretPut) -> serde_json::Value {
    let mut v = serde_json::json!({
        "name": s.name,
        "in": s.placement.as_str(),
    });
    match &s.key {
        None => {}
        Some(None) => v["key"] = serde_json::Value::Null,
        Some(Some(k)) => v["key"] = serde_json::json!(k),
    }
    v
}

/// Build a create or patch body. Secret `key` is omitted when unchanged,
/// `null` when cleared — never rely on the contract struct's default
/// serialize, which would turn "leave as-is" into `null`.
fn mcp_save_body(save: &McpSave, patch: bool) -> String {
    let mut v = serde_json::json!({
        "name": save.name,
        "transport": save.transport.as_str(),
    });
    match save.transport {
        robroz_ui::cards::mcp::Transport::Stdio => {
            if let Some(command) = &save.command {
                v["command"] = serde_json::json!(command);
            }
            if let Some(args) = &save.args {
                v["args"] = serde_json::json!(args);
            }
            if patch {
                v["url"] = serde_json::Value::Null;
            }
        }
        robroz_ui::cards::mcp::Transport::Http => {
            if let Some(url) = &save.url {
                v["url"] = serde_json::json!(url);
            }
            if patch {
                v["command"] = serde_json::Value::Null;
            }
        }
    }
    if !save.secrets.is_empty() || patch {
        v["secrets"] = serde_json::Value::Array(save.secrets.iter().map(mcp_secret_json).collect());
    }
    v.to_string()
}

impl CardApi for HttpApi {
    fn me(&self) -> Result<Me, ApiError> {
        decode(&self.get(paths::ME)?)
    }

    fn unread(&self) -> Result<Vec<Unread>, ApiError> {
        Ok(decode::<Unreads>(&self.get(paths::UNREAD)?)?.groups)
    }

    fn mark_read(&self, group_id: &str) -> Result<Unread, ApiError> {
        decode(&self.post(&paths::mark_read(group_id), None)?)
    }

    fn bros(&self) -> Result<Vec<Bro>, ApiError> {
        Ok(decode::<Bros>(&self.get(paths::BROS)?)?.bros)
    }

    fn create_bro(&self, name: Option<&str>, avatar: Option<BroAvatar>) -> Result<Bro, ApiError> {
        decode(&self.post(paths::BROS, Some(bodies::create_bro(name, avatar)))?)
    }

    fn rename_bro(&self, id: &str, name: &str) -> Result<Bro, ApiError> {
        decode(&self.patch(&paths::bro(id), bodies::rename(name))?)
    }

    fn set_avatar(&self, id: &str, avatar: Option<BroAvatar>) -> Result<Bro, ApiError> {
        decode(&self.patch(&paths::bro(id), bodies::avatar(avatar))?)
    }

    fn say(&self, group_id: &str, body: &str) -> Result<Said, ApiError> {
        self.say_append(group_id, body, None)
    }

    fn say_append(
        &self,
        group_id: &str,
        body: &str,
        append_to_task_id: Option<&str>,
    ) -> Result<Said, ApiError> {
        decode(&self.post(
            &paths::say(group_id),
            Some(bodies::say_append(body, append_to_task_id)),
        )?)
    }

    fn queue_remove(&self, queue_id: &str) -> Result<Option<Event>, ApiError> {
        let body = self.post(&paths::queue_remove(queue_id), None)?;
        if body.trim().is_empty() {
            return Ok(None);
        }
        Ok(decode::<Event>(&body).ok())
    }

    fn answer_option_board(&self, id: &str, answer: &[String]) -> Result<String, ApiError> {
        let body = serde_json::json!({ "answer": answer }).to_string();
        self.post(&format!("/api/option-boards/{id}/answer"), Some(body))
    }

    fn group_cards(
        &self,
        group_id: &str,
    ) -> Result<Vec<robroz_ui::cards::v0414::ComponentCard>, ApiError> {
        let body = self.get(&format!(
            "/api/groups/{group_id}/events?includeThreadReplies=true"
        ))?;
        let env: serde_json::Value =
            serde_json::from_str(&body).map_err(|e| ApiError::Decode(e.to_string()))?;
        Ok(env
            .get("events")
            .and_then(serde_json::Value::as_array)
            .map(|events| {
                events
                    .iter()
                    .filter_map(robroz_ui::cards::v0414::read_card)
                    .collect()
            })
            .unwrap_or_default())
    }

    fn answer_choice(&self, id: &str, choice: &[String]) -> Result<Option<Event>, ApiError> {
        let body = self.post(
            &paths::answer_choice(id),
            Some(bodies::answer(choice, self.name.as_deref())),
        )?;
        Ok(decode::<Event>(&body).ok())
    }

    fn decide(
        &self,
        id: &str,
        approve: bool,
    ) -> Result<Option<(Event, Option<ApprovalExtras>)>, ApiError> {
        let body = self.post(
            &paths::approval_decision(id, approve),
            bodies::decision(self.name.as_deref()),
        )?;
        if body.trim().is_empty() {
            return Ok(None);
        }
        event_decode::parse_event_str(&body)
            .map(Some)
            .map_err(|e| ApiError::Decode(Text::ClientDecodeFailed.fill(&[&e])))
    }

    fn send_draft(&self, id: &str) -> Result<(), ApiError> {
        self.post(&paths::send_draft(id), None).map(|_| ())
    }

    fn schedules(&self, group_id: &str) -> Result<Vec<ScheduleEntry>, ApiError> {
        let body = self.get(&paths::group_schedules(group_id))?;
        Ok(decode::<Schedules>(&body)?.schedules)
    }

    fn set_paused(&self, id: &str, paused: bool) -> Result<ScheduleEntry, ApiError> {
        decode(&self.patch(&paths::schedule(id), bodies::paused(paused))?)
    }

    fn memories(&self) -> Result<Vec<Memory>, ApiError> {
        Ok(decode::<Memories>(&self.get(paths::MEMORIES)?)?.memories)
    }

    fn create_memory(&self, scope: &str, kind: MemoryKind, text: &str) -> Result<Memory, ApiError> {
        let body = serde_json::to_string(&CreateMemory {
            scope: scope.to_string(),
            kind,
            text: text.to_string(),
        })
        .expect("serialize memory");
        decode(&self.post(paths::MEMORIES, Some(body))?)
    }

    fn update_memory(&self, id: &str, text: &str) -> Result<Memory, ApiError> {
        let body = serde_json::to_string(&UpdateMemory {
            text: Some(text.to_string()),
            ..UpdateMemory::default()
        })
        .expect("serialize memory edit");
        decode(&self.patch(&paths::memory(id), body)?)
    }

    fn forget_memory(&self, id: &str) -> Result<(), ApiError> {
        self.delete(&paths::memory(id)).map(|_| ())
    }

    fn skills(&self) -> Result<Vec<Skill>, ApiError> {
        Ok(decode::<Skills>(&self.get(paths::SKILLS)?)?.skills)
    }

    fn create_skill(
        &self,
        scope: &str,
        slug: &str,
        title: &str,
        instruction: &str,
    ) -> Result<Skill, ApiError> {
        let body = serde_json::to_string(&CreateSkill {
            scope: scope.to_string(),
            slug: slug.to_string(),
            title: title.to_string(),
            instruction: instruction.to_string(),
        })
        .expect("serialize skill");
        decode(&self.post(paths::SKILLS, Some(body))?)
    }

    fn update_skill(&self, slug: &str, title: &str, instruction: &str) -> Result<Skill, ApiError> {
        let body = serde_json::to_string(&UpdateSkill {
            title: Some(title.to_string()),
            instruction: Some(instruction.to_string()),
            ..UpdateSkill::default()
        })
        .expect("serialize skill edit");
        decode(&self.patch(&paths::skill(slug), body)?)
    }

    fn forget_skill(&self, slug: &str) -> Result<(), ApiError> {
        self.delete(&paths::skill(slug)).map(|_| ())
    }

    fn list_tasks(
        &self,
        status: Option<&str>,
        limit: Option<usize>,
        cursor: Option<&str>,
    ) -> Result<robroz_contract::CrossSessionTasks, ApiError> {
        decode(&self.get(&paths::tasks(status, limit, cursor))?)
    }

    fn list_group_threads(
        &self,
        group_id: &str,
    ) -> Result<robroz_contract::GroupThreads, ApiError> {
        decode(&self.get(&paths::group_threads(group_id))?)
    }

    fn get_thread_events(
        &self,
        group_id: &str,
        root_message_id: &str,
        limit: Option<usize>,
        cursor: Option<&str>,
    ) -> Result<robroz_contract::ThreadEvents, ApiError> {
        decode_thread_events(&self.get(&paths::group_thread(
            group_id,
            root_message_id,
            limit,
            cursor,
        ))?)
    }

    fn get_thread_page(
        &self,
        group_id: &str,
        root_message_id: &str,
        limit: Option<usize>,
        cursor: Option<&str>,
    ) -> Result<ThreadPage, ApiError> {
        decode_thread_page(&self.get(&paths::group_thread(
            group_id,
            root_message_id,
            limit,
            cursor,
        ))?)
    }

    fn say_in_thread(
        &self,
        group_id: &str,
        root_message_id: &str,
        body: &str,
    ) -> Result<Said, ApiError> {
        decode(&self.post(
            &paths::say(group_id),
            Some(bodies::say_in_thread(body, root_message_id)),
        )?)
    }

    fn upload_group_image(
        &self,
        group_id: &str,
        mime: &str,
        bytes: Vec<u8>,
    ) -> Result<robroz_contract::ImageAttachment, ApiError> {
        let path = paths::group_images(group_id);
        let url = self.conn.url(&path);
        let result = self
            .conn
            .post(&path)
            .header("content-type", mime)
            .send(bytes.as_slice());
        decode(&self.finish("POST", &url, result)?)
    }

    fn fetch_group_image(&self, group_id: &str, attachment_id: &str) -> Result<Vec<u8>, ApiError> {
        let path = paths::group_image(group_id, attachment_id);
        let mut resp = self
            .conn
            .get(&path)
            .call()
            .map_err(|e| ApiError::Transport(e.to_string()))?;
        let status = resp.status().as_u16();
        if status >= 400 {
            let msg = resp.body_mut().read_to_string().unwrap_or_default();
            return Err(ApiError::Status(status, msg));
        }
        resp.body_mut()
            .read_to_vec()
            .map_err(|e| ApiError::Transport(e.to_string()))
    }

    fn say_with_images(
        &self,
        group_id: &str,
        body: &str,
        image_ids: &[String],
        append_to_task_id: Option<&str>,
    ) -> Result<Said, ApiError> {
        decode(&self.post(
            &paths::say(group_id),
            Some(bodies::say_with_images(body, image_ids, append_to_task_id)),
        )?)
    }

    fn list_skill_scripts(&self, slug: &str) -> Result<robroz_contract::SkillScripts, ApiError> {
        decode(&self.get(&paths::skill_scripts(slug))?)
    }

    fn upsert_skill_script(
        &self,
        slug: &str,
        name: &str,
        body: &robroz_contract::UpsertSkillScript,
    ) -> Result<robroz_contract::SkillScript, ApiError> {
        let payload = serde_json::to_string(body).expect("serialize skill script");
        decode(&self.put_json(&paths::skill_script(slug, name), payload)?)
    }

    fn delete_skill_script(&self, slug: &str, name: &str) -> Result<(), ApiError> {
        self.delete(&paths::skill_script(slug, name)).map(|_| ())
    }

    fn set_skill_enabled(&self, group_id: &str, slug: &str, on: bool) -> Result<(), ApiError> {
        let path = paths::group_skill(group_id, slug);
        if on {
            self.put(&path).map(|_| ())
        } else {
            self.delete(&path).map(|_| ())
        }
    }

    fn group_skills(&self, group_id: &str) -> Result<Vec<Skill>, ApiError> {
        Ok(decode::<Skills>(&self.get(&paths::group_skills(group_id))?)?.skills)
    }

    fn mcp_servers(&self) -> Result<Vec<McpServer>, ApiError> {
        Ok(decode::<McpServers>(&self.get(paths::MCP_SERVERS)?)?.servers)
    }

    fn create_mcp_server(&self, save: &McpSave) -> Result<McpServer, ApiError> {
        decode(&self.post(paths::MCP_SERVERS, Some(mcp_save_body(save, false)))?)
    }

    fn update_mcp_server(&self, save: &McpSave) -> Result<McpServer, ApiError> {
        let id = save
            .id
            .as_deref()
            .ok_or_else(|| ApiError::BadRequest(Text::ClientNoSuchServer.into()))?;
        decode(&self.patch(&paths::mcp_server(id), mcp_save_body(save, true))?)
    }

    fn delete_mcp_server(&self, id: &str) -> Result<(), ApiError> {
        self.delete(&paths::mcp_server(id)).map(|_| ())
    }

    fn mcp_tools(&self, id: &str) -> Result<Vec<McpTool>, ApiError> {
        Ok(decode::<McpTools>(&self.get(&paths::mcp_tools(id))?)?.tools)
    }

    fn test_mcp_server(&self, id: &str) -> Result<McpTestResult, ApiError> {
        decode(&self.post(&paths::mcp_test(id), None)?)
    }

    fn approve_mcp_command(&self, id: &str) -> Result<McpServer, ApiError> {
        decode(&self.post(&paths::mcp_approve_command(id), None)?)
    }

    fn set_mcp_enabled(&self, id: &str, on: bool) -> Result<McpServer, ApiError> {
        decode(&self.patch(&paths::mcp_server(id), format!(r#"{{"enabled":{on}}}"#))?)
    }

    fn group_mcp(&self, group_id: &str) -> Result<Vec<McpServer>, ApiError> {
        Ok(decode::<McpServers>(&self.get(&paths::group_mcp(group_id))?)?.servers)
    }

    fn set_group_mcp(&self, group_id: &str, server_id: &str, on: bool) -> Result<(), ApiError> {
        let path = paths::group_mcp_server(group_id, server_id);
        if on {
            self.put(&path).map(|_| ())
        } else {
            self.delete(&path).map(|_| ())
        }
    }

    fn search_settings(&self) -> Result<search::Current, ApiError> {
        decode_search(&self.get(paths::SEARCH_SETTINGS)?)
    }

    fn put_search(&self, put: &search::Put) -> Result<search::Current, ApiError> {
        decode_search(&self.put_json(paths::SEARCH_SETTINGS, search_body::put(put))?)
    }

    fn test_search(&self) -> Result<(bool, Option<String>), ApiError> {
        let r: SearchTestResult = decode(&self.post(paths::SEARCH_TEST, None)?)?;
        Ok((r.ok, r.error))
    }

    fn review_rules(&self) -> Result<Vec<review_rules::Rule>, ApiError> {
        decode_review_rules(&self.get(paths::REVIEW_RULES)?)
    }

    fn pending_review_rules(&self) -> Result<Vec<Event>, ApiError> {
        match self.get(paths::REVIEW_RULES_PENDING) {
            Ok(body) => decode_pending_review_rules(&body),
            // Pre-v0.4.2 hosts do not expose `/pending`; keep the page working.
            Err(ApiError::NotFound(_)) => Ok(Vec::new()),
            Err(err) => Err(err),
        }
    }

    fn propose_review_rule(&self, text: &str) -> Result<String, ApiError> {
        let n = text.chars().count();
        if n > review_rules::REVIEW_RULE_MAX {
            return Err(ApiError::BadRequest(review_rules::too_long_note(
                n - review_rules::REVIEW_RULE_MAX,
            )));
        }
        let payload = serde_json::to_string(&CreateReviewRule {
            text: text.to_string(),
        })
        .expect("serialize CreateReviewRule");
        let body = self.post(paths::REVIEW_RULES, Some(payload))?;
        decode_approval_id(&body)
    }

    fn propose_delete_review_rule(&self, id: &str) -> Result<String, ApiError> {
        let body = self.delete(&paths::review_rule(id))?;
        decode_approval_id(&body)
    }

    fn approval(&self, id: &str) -> Result<Event, ApiError> {
        decode_approval_event(&self.get(&paths::approval(id))?)
    }

    fn model_settings(&self) -> Result<model_page::Current, ApiError> {
        decode_model(&self.get(paths::MODEL_SETTINGS)?)
    }

    fn put_model(&self, put: &model_page::Put) -> Result<model_page::Current, ApiError> {
        decode_model(&self.put_json(paths::MODEL_SETTINGS, model_body::put(put))?)
    }

    fn test_model(&self) -> Result<(bool, Option<String>), ApiError> {
        let r: ModelTestResult = decode(&self.post(paths::MODEL_TEST, None)?)?;
        Ok((r.ok, r.error))
    }

    fn rename_group(&self, id: &str, name: &str) -> Result<Group, ApiError> {
        let body = serde_json::to_string(&RenameGroup {
            name: name.trim().to_string(),
        })
        .expect("serialize rename group");
        decode(&self.patch(&paths::group(id), body)?)
    }

    fn delete_group(&self, id: &str) -> Result<(), ApiError> {
        self.delete(&paths::group(id)).map(|_| ())
    }

    fn group_members(&self, id: &str) -> Result<GroupMembers, ApiError> {
        decode(&self.get(&paths::group_members(id))?)
    }

    fn group_protocol_status(
        &self,
        id: &str,
    ) -> Result<robroz_ui::protocol_status::GroupProtocolStatusView, ApiError> {
        decode(&self.get(&paths::group_protocol_status(id))?)
    }

    fn set_group_leader(
        &self,
        id: &str,
        leader_bot_id: Option<&str>,
    ) -> Result<robroz_ui::protocol_status::GroupProtocolStatusView, ApiError> {
        let req = robroz_ui::protocol_status::SetGroupLeaderRequest {
            leader_bot_id: leader_bot_id.map(str::to_string),
        };
        let body = serde_json::to_string(&req).expect("serialize SetGroupLeaderRequest");
        decode(&self.patch(&paths::group_leader(id), body)?)
    }

    fn search_group(&self, id: &str, q: &str, limit: usize) -> Result<GroupSearch, ApiError> {
        decode(&self.get(&paths::group_search(id, q, limit))?)
    }

    fn list_secret_requests(
        &self,
        group_id: &str,
    ) -> Result<robroz_contract::SecretRequests, ApiError> {
        decode(&self.get(&paths::group_secret_requests(group_id))?)
    }

    fn submit_secret_request(
        &self,
        id: &str,
        value: &str,
    ) -> Result<robroz_contract::SecretRequestCard, ApiError> {
        let req = robroz_contract::SubmitSecretRequestBody {
            value: value.to_string(),
        };
        let body = serde_json::to_string(&req).expect("serialize SubmitSecretRequestBody");
        decode(&self.post(&paths::secret_request_submit(id), Some(body))?)
    }

    fn cancel_secret_request(
        &self,
        id: &str,
    ) -> Result<robroz_contract::SecretRequestCard, ApiError> {
        decode(&self.post(&paths::secret_request_cancel(id), None)?)
    }

    fn list_mcp_proposals(
        &self,
        group_id: &str,
    ) -> Result<robroz_contract::McpProposals, ApiError> {
        decode(&self.get(&paths::group_mcp_proposals(group_id))?)
    }

    fn accept_mcp_proposal(
        &self,
        id: &str,
        body: &robroz_contract::AcceptMcpProposalBody,
    ) -> Result<robroz_contract::AcceptMcpProposalResponse, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize AcceptMcpProposalBody");
        decode(&self.post(&paths::mcp_proposal_accept(id), Some(raw))?)
    }

    fn dismiss_mcp_proposal(&self, id: &str) -> Result<robroz_contract::McpProposalCard, ApiError> {
        decode(&self.post(&paths::mcp_proposal_dismiss(id), None)?)
    }

    fn transcribe_voice(
        &self,
        group_id: &str,
        mime: &str,
        duration_ms: Option<u32>,
        bytes: Vec<u8>,
    ) -> Result<robroz_contract::VoiceTranscript, ApiError> {
        let mut path = paths::group_voice_transcribe(group_id);
        if let Some(ms) = duration_ms {
            path.push_str(&format!("?durationMs={ms}"));
        }
        let url = self.conn.url(&path);
        let result = self
            .conn
            .post(&path)
            .header("content-type", mime)
            .send(bytes.as_slice());
        decode(&self.finish("POST", &url, result)?)
    }

    fn schedule_runs(
        &self,
        id: &str,
        limit: u32,
        cursor: Option<&str>,
    ) -> Result<robroz_contract::ScheduleRuns, ApiError> {
        decode(&self.get(&paths::schedule_runs(id, limit, cursor))?)
    }

    fn run_schedule_now(
        &self,
        id: &str,
    ) -> Result<robroz_contract::RunScheduleNowResponse, ApiError> {
        decode(&self.post(&paths::schedule_run_now(id), None)?)
    }

    fn patch_schedule(
        &self,
        id: &str,
        body: &robroz_contract::PatchSchedule,
    ) -> Result<ScheduleEntry, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize PatchSchedule");
        decode(&self.patch(&paths::schedule(id), raw)?)
    }

    fn rerun_task(&self, id: &str) -> Result<robroz_contract::RerunTaskResponse, ApiError> {
        decode(&self.post(&paths::task_rerun(id), None)?)
    }

    fn list_routine_proposals(
        &self,
        group_id: &str,
        include_all: bool,
    ) -> Result<robroz_contract::RoutineProposals, ApiError> {
        decode(&self.get(&paths::group_routine_proposals(group_id, include_all))?)
    }

    fn create_routine_proposal(
        &self,
        group_id: &str,
        body: &robroz_contract::CreateRoutineProposal,
    ) -> Result<robroz_contract::RoutineProposalCard, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize CreateRoutineProposal");
        decode(&self.post(&paths::group_routine_proposals(group_id, false), Some(raw))?)
    }

    fn edit_routine_proposal(
        &self,
        id: &str,
        body: &robroz_contract::EditRoutineProposalBody,
    ) -> Result<robroz_contract::RoutineProposalCard, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize EditRoutineProposalBody");
        decode(&self.patch(&paths::routine_proposal(id), raw)?)
    }

    fn accept_routine_proposal(
        &self,
        id: &str,
        body: &robroz_contract::AcceptRoutineProposalBody,
    ) -> Result<robroz_contract::AcceptRoutineProposalResponse, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize AcceptRoutineProposalBody");
        decode(&self.post(&paths::routine_proposal_accept(id), Some(raw))?)
    }

    fn dismiss_routine_proposal(
        &self,
        id: &str,
    ) -> Result<robroz_contract::RoutineProposalCard, ApiError> {
        decode(&self.post(&paths::routine_proposal_dismiss(id), None)?)
    }

    fn list_triggers(&self, group_id: Option<&str>) -> Result<robroz_contract::Triggers, ApiError> {
        let path = match group_id {
            Some(g) => paths::triggers_for_group(g),
            None => paths::TRIGGERS.to_string(),
        };
        decode(&self.get(&path)?)
    }

    fn create_trigger(
        &self,
        body: &robroz_contract::CreateTrigger,
    ) -> Result<robroz_contract::CreateTriggerResponse, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize CreateTrigger");
        decode(&self.post(paths::TRIGGERS, Some(raw))?)
    }

    fn patch_trigger(
        &self,
        id: &str,
        body: &robroz_contract::PatchTrigger,
    ) -> Result<robroz_contract::Trigger, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize PatchTrigger");
        decode(&self.patch(&paths::trigger(id), raw)?)
    }

    fn delete_trigger(&self, id: &str) -> Result<(), ApiError> {
        self.delete(&paths::trigger(id))?;
        Ok(())
    }

    fn get_group_settings(
        &self,
        group_id: &str,
    ) -> Result<robroz_contract::GroupSettings, ApiError> {
        decode(&self.get(&paths::group_settings(group_id))?)
    }

    fn patch_group_settings(
        &self,
        group_id: &str,
        body: &robroz_contract::PatchGroupSettings,
    ) -> Result<robroz_contract::GroupSettings, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize PatchGroupSettings");
        decode(&self.patch(&paths::group_settings(group_id), raw)?)
    }

    fn list_draft_cards(
        &self,
        group_id: &str,
        status: Option<robroz_contract::DraftStatus>,
    ) -> Result<robroz_contract::DraftCards, ApiError> {
        decode(&self.get(&paths::group_drafts(group_id, status))?)
    }

    fn create_draft_card(
        &self,
        group_id: &str,
        body: &robroz_contract::CreateDraft,
    ) -> Result<robroz_contract::DraftCard, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize CreateDraft");
        decode(&self.post(&paths::group_drafts(group_id, None), Some(raw))?)
    }

    fn patch_draft_card(
        &self,
        id: &str,
        body: &robroz_contract::PatchDraft,
    ) -> Result<robroz_contract::DraftCard, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize PatchDraft");
        decode(&self.patch(&paths::draft(id), raw)?)
    }

    fn send_draft_card(
        &self,
        id: &str,
        body: &robroz_contract::SendDraftBody,
    ) -> Result<robroz_contract::DraftCard, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize SendDraftBody");
        decode(&self.post(&paths::draft_send(id), Some(raw))?)
    }

    fn discard_draft_card(
        &self,
        id: &str,
        body: &robroz_contract::DiscardDraftBody,
    ) -> Result<robroz_contract::DraftCard, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize DiscardDraftBody");
        decode(&self.post(&paths::draft_discard(id), Some(raw))?)
    }

    fn get_bro_runtime(
        &self,
        bot_id: &str,
    ) -> Result<robroz_contract::BroRuntimeSettings, ApiError> {
        decode(&self.get(&paths::bro_runtime(bot_id))?)
    }

    fn patch_bro_runtime(
        &self,
        bot_id: &str,
        body: &robroz_contract::PatchBroRuntime,
    ) -> Result<robroz_contract::BroRuntime, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize PatchBroRuntime");
        decode(&self.patch(&paths::bro_runtime(bot_id), raw)?)
    }

    fn patch_bro_delegation_settings(
        &self,
        bot_id: &str,
        body: &robroz_contract::PatchBroDelegationSettings,
    ) -> Result<robroz_contract::BroDelegationSettings, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize PatchBroDelegationSettings");
        decode(&self.patch(&paths::bro_delegation_settings(bot_id), raw)?)
    }

    fn list_task_delegations(
        &self,
        task_id: &str,
    ) -> Result<robroz_contract::Delegations, ApiError> {
        decode(&self.get(&paths::task_delegations(task_id))?)
    }

    fn create_task_delegation(
        &self,
        task_id: &str,
        body: &robroz_contract::CreateDelegation,
    ) -> Result<robroz_contract::Delegation, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize CreateDelegation");
        decode(&self.post(&paths::task_delegations(task_id), Some(raw))?)
    }

    fn list_users(&self) -> Result<robroz_contract::Users, ApiError> {
        decode(&self.get(paths::USERS)?)
    }

    fn create_user(
        &self,
        body: &robroz_contract::CreateUser,
    ) -> Result<robroz_contract::User, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize CreateUser");
        decode(&self.post(paths::USERS, Some(raw))?)
    }

    fn list_user_tokens(&self, user_id: &str) -> Result<robroz_contract::UserTokens, ApiError> {
        decode(&self.get(&paths::user_tokens(user_id))?)
    }

    fn create_user_token(
        &self,
        user_id: &str,
        body: &robroz_contract::CreateUserToken,
    ) -> Result<robroz_contract::CreatedUserToken, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize CreateUserToken");
        decode(&self.post(&paths::user_tokens(user_id), Some(raw))?)
    }

    fn revoke_token(&self, token_id: &str) -> Result<(), ApiError> {
        let _ = self.delete(&paths::token(token_id))?;
        Ok(())
    }

    fn list_my_tokens(&self) -> Result<robroz_contract::UserTokens, ApiError> {
        decode(&self.get(paths::ME_TOKENS)?)
    }

    fn create_my_token(
        &self,
        body: &robroz_contract::CreateMyToken,
    ) -> Result<robroz_contract::CreatedUserToken, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize CreateMyToken");
        decode(&self.post(paths::ME_TOKENS, Some(raw))?)
    }

    fn configured_token_last4(&self) -> Option<String> {
        self.conn.user_token_last4()
    }

    fn configured_token_equals(&self, plaintext: &str) -> bool {
        self.conn.token_equals(plaintext)
    }
    fn bro_detail(&self, bot_id: &str) -> Result<robroz_contract::BroDetail, ApiError> {
        decode(&self.get(&paths::bro_detail(bot_id))?)
    }
    fn patch_bro_profile(
        &self,
        bot_id: &str,
        body: &robroz_contract::PatchBroProfile,
    ) -> Result<robroz_contract::BroDetail, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize PatchBroProfile");
        decode(&self.patch(&paths::bro_detail(bot_id), raw)?)
    }
    fn bros_prefs(&self) -> Result<robroz_contract::BroPrefsList, ApiError> {
        decode(&self.get(paths::BROS_PREFS)?)
    }
    fn patch_bro_prefs(
        &self,
        bot_id: &str,
        body: &robroz_contract::PatchBroPrefs,
    ) -> Result<robroz_contract::BroPrefs, ApiError> {
        let raw = serde_json::to_string(body).expect("serialize PatchBroPrefs");
        decode(&self.patch(&paths::bro_prefs(bot_id), raw)?)
    }
    fn pause_bro(&self, bot_id: &str) -> Result<(), ApiError> {
        let _ = self.post(&paths::bro_pause(bot_id), Some("{}".into()))?;
        Ok(())
    }
    fn resume_bro(&self, bot_id: &str) -> Result<(), ApiError> {
        let _ = self.post(&paths::bro_resume(bot_id), Some("{}".into()))?;
        Ok(())
    }
    fn pause_all_bros(&self) -> Result<(), ApiError> {
        let _ = self.post(paths::BROS_PAUSE_ALL, Some("{}".into()))?;
        Ok(())
    }
    fn resume_all_bros(&self) -> Result<(), ApiError> {
        let _ = self.post(paths::BROS_RESUME_ALL, Some("{}".into()))?;
        Ok(())
    }
    fn copy_bro(&self, bot_id: &str) -> Result<robroz_contract::BroDetail, ApiError> {
        decode(&self.post(&paths::bro_copy(bot_id), Some("{}".into()))?)
    }
    fn delete_bro(&self, bot_id: &str) -> Result<(), ApiError> {
        let _ = self.delete(&paths::bro_detail(bot_id))?;
        Ok(())
    }
}

/// The host's refusals for a memory write (robroz#247), for `--fake`: one
/// entry at most 2000 characters; `user` only takes `profile`, at most 1000
/// characters in all (kept and pending, not counting the entry replaced).
fn fake_check_memory(
    all: &[Memory],
    scope: &str,
    kind: MemoryKind,
    text: &str,
    replacing: Option<&str>,
) -> Result<(), ApiError> {
    use robroz_ui::cards::about::{char_count, Refusal, ENTRY_MAX, PROFILE_MAX};
    let n = char_count(text.trim());
    if n > ENTRY_MAX {
        return Err(ApiError::MemoryRefused(Refusal::TooLong));
    }
    if scope == "user" {
        if kind != MemoryKind::Profile {
            return Err(ApiError::MemoryRefused(Refusal::ProfileScopeKind));
        }
        let used: usize = all
            .iter()
            .filter(|m| {
                m.scope == "user"
                    && m.kind == MemoryKind::Profile
                    && m.status != MemoryStatus::Rejected
                    && Some(m.id.as_str()) != replacing
            })
            .map(|m| char_count(&m.text))
            .sum();
        if used + n > PROFILE_MAX {
            return Err(ApiError::MemoryRefused(Refusal::ProfileFull));
        }
    }
    Ok(())
}

/// Offline API for `--fake` and the gallery: accepts everything and keeps
/// schedules, unread counts and bros in memory.
pub struct FakeApi {
    memories: Mutex<Vec<Memory>>,
    skills: Mutex<Vec<Skill>>,
    skill_enabled: Mutex<std::collections::HashSet<(String, String)>>,
    mcp_servers: Mutex<Vec<McpServer>>,
    mcp_group: Mutex<std::collections::HashSet<(String, String)>>,
    search: Mutex<search::Current>,

    review_rules: Mutex<Vec<review_rules::Rule>>,
    pending_review: Mutex<Vec<FakeRuleApproval>>,
    model: Mutex<model_page::Current>,

    schedules: Mutex<Vec<ScheduleEntry>>,
    unread: Mutex<Vec<Unread>>,
    bros: Mutex<Vec<Bro>>,
    group_leaders: Mutex<std::collections::HashMap<String, Option<String>>>,
    secret_requests: Mutex<Vec<robroz_contract::SecretRequestCard>>,
    mcp_proposals: Mutex<Vec<robroz_contract::McpProposalCard>>,
    schedule_runs: Mutex<std::collections::HashMap<String, Vec<robroz_contract::ScheduleRun>>>,
    active_schedule_runs: Mutex<std::collections::HashSet<String>>,
    rerunnable_tasks:
        Mutex<std::collections::HashMap<String, (robroz_contract::TaskState, bool, u32)>>,
    routine_proposals: Mutex<Vec<robroz_contract::RoutineProposalCard>>,
    triggers: Mutex<Vec<robroz_contract::Trigger>>,
    group_settings: Mutex<std::collections::HashMap<String, robroz_contract::GroupSettings>>,
    non_creator_groups: Mutex<std::collections::HashSet<String>>,
    drafts: Mutex<Vec<robroz_contract::DraftCard>>,
    bro_runtimes: Mutex<std::collections::HashMap<String, robroz_contract::RuntimeIsolation>>,
    bro_delegation_settings: Mutex<std::collections::HashMap<String, bool>>,
    #[allow(dead_code)]
    delegations: Mutex<Vec<robroz_contract::Delegation>>,
    bro_descriptions: Mutex<std::collections::HashMap<String, String>>,
    bro_paused: Mutex<std::collections::HashSet<String>>,
    bro_prefs: Mutex<std::collections::HashMap<String, robroz_contract::BroPrefs>>,
    users: Mutex<Vec<robroz_contract::User>>,
    user_tokens: Mutex<Vec<robroz_contract::UserToken>>,
    admin_forbidden: Mutex<bool>,
}

impl FakeApi {
    pub fn new(schedules: Vec<ScheduleEntry>) -> Self {
        Self {
            memories: Mutex::new(Vec::new()),
            skills: Mutex::new(Vec::new()),
            skill_enabled: Mutex::new(std::collections::HashSet::new()),
            mcp_servers: Mutex::new(Vec::new()),
            mcp_group: Mutex::new(std::collections::HashSet::new()),
            search: Mutex::new(search::Current::default()),

            review_rules: Mutex::new(Vec::new()),
            pending_review: Mutex::new(Vec::new()),
            model: Mutex::new(model_page::Current::default()),

            schedules: Mutex::new(schedules),
            unread: Mutex::new(Vec::new()),
            bros: Mutex::new(Vec::new()),
            group_leaders: Mutex::new(std::collections::HashMap::new()),
            secret_requests: Mutex::new(Vec::new()),
            mcp_proposals: Mutex::new(Vec::new()),
            schedule_runs: Mutex::new(std::collections::HashMap::new()),
            active_schedule_runs: Mutex::new(std::collections::HashSet::new()),
            rerunnable_tasks: Mutex::new(std::collections::HashMap::new()),
            routine_proposals: Mutex::new(Vec::new()),
            triggers: Mutex::new(Vec::new()),
            group_settings: Mutex::new(std::collections::HashMap::new()),
            non_creator_groups: Mutex::new(std::collections::HashSet::new()),
            drafts: Mutex::new(Vec::new()),
            bro_runtimes: Mutex::new(std::collections::HashMap::new()),
            bro_delegation_settings: Mutex::new(std::collections::HashMap::new()),
            delegations: Mutex::new(Vec::new()),
            bro_descriptions: Mutex::new(std::collections::HashMap::from([(
                "bot-ada".to_string(),
                "负责日报整理与研发进度跟进的通用助手。".to_string(),
            )])),
            bro_paused: Mutex::new(std::collections::HashSet::new()),
            bro_prefs: Mutex::new(std::collections::HashMap::new()),
            users: Mutex::new(vec![
                robroz_contract::User {
                    id: "u-me".into(),
                    name: "admin".into(),
                    role: robroz_contract::UserRole::Admin,
                    created_at: "2026-12-01T08:00:00Z".into(),
                },
                robroz_contract::User {
                    id: "u-alice".into(),
                    name: "alice".into(),
                    role: robroz_contract::UserRole::Member,
                    created_at: "2026-12-15T10:30:00Z".into(),
                },
                robroz_contract::User {
                    id: "u-ops".into(),
                    name: "ops-bot".into(),
                    role: robroz_contract::UserRole::Member,
                    created_at: "2026-12-20T14:00:00Z".into(),
                },
            ]),
            user_tokens: Mutex::new(vec![
                robroz_contract::UserToken {
                    id: "tok-admin-1".into(),
                    user_id: "u-me".into(),
                    label: Some("办公电脑".into()),
                    last4: "9f2a".into(),
                    created_at: "2026-12-28T09:15:00Z".into(),
                    expires_at: Some("2027-03-28T09:15:00Z".into()),
                    last_used_at: Some("2026-12-29T18:00:00Z".into()),
                    revoked_at: None,
                },
                robroz_contract::UserToken {
                    id: "tok-admin-2".into(),
                    user_id: "u-me".into(),
                    label: Some("旧笔记本".into()),
                    last4: "3c8e".into(),
                    created_at: "2026-11-10T11:00:00Z".into(),
                    expires_at: Some("2027-02-10T11:00:00Z".into()),
                    last_used_at: None,
                    revoked_at: Some("2026-12-20T16:40:00Z".into()),
                },
                robroz_contract::UserToken {
                    id: "tok-alice-1".into(),
                    user_id: "u-alice".into(),
                    label: Some("alice-laptop".into()),
                    last4: "7b1d".into(),
                    created_at: "2026-12-26T13:20:00Z".into(),
                    expires_at: None,
                    last_used_at: None,
                    revoked_at: None,
                },
                robroz_contract::UserToken {
                    id: "tok-alice-2".into(),
                    user_id: "u-alice".into(),
                    label: Some("alice-old".into()),
                    last4: "4a0c".into(),
                    created_at: "2026-12-16T08:00:00Z".into(),
                    expires_at: Some("2027-01-16T08:00:00Z".into()),
                    last_used_at: None,
                    revoked_at: Some("2026-12-25T10:00:00Z".into()),
                },
            ]),
            admin_forbidden: Mutex::new(false),
        }
    }

    /// Seed Wave 5 group settings for `--fake` and unit tests.
    pub fn with_group_settings(self, settings: Vec<robroz_contract::GroupSettings>) -> Self {
        let mut map = self
            .group_settings
            .lock()
            .expect("fake group_settings lock");
        for s in settings {
            map.insert(s.group_id.clone(), s);
        }
        drop(map);
        self
    }

    /// Mark groups where the fake user is a member but NOT creator/admin (403 on PATCH).
    #[allow(dead_code)]
    pub fn with_non_creator_groups(self, groups: Vec<String>) -> Self {
        *self
            .non_creator_groups
            .lock()
            .expect("fake non_creator_groups lock") = groups.into_iter().collect();
        self
    }

    /// Seed Wave 5 draft cards for `--fake` and unit tests.
    pub fn with_drafts(self, drafts: Vec<robroz_contract::DraftCard>) -> Self {
        *self.drafts.lock().expect("fake drafts lock") = drafts;
        self
    }

    /// Seed Wave 5 bro runtime isolation for `--fake` and unit tests.
    pub fn with_bro_runtimes(self, runtimes: Vec<robroz_contract::BroRuntime>) -> Self {
        let mut map = self.bro_runtimes.lock().expect("fake bro_runtimes lock");
        for r in runtimes {
            map.insert(r.bot_id, r.isolation);
        }
        drop(map);
        self
    }

    /// Seed Wave 4 routine run history for `--fake` and unit tests.
    pub fn with_schedule_runs(
        self,
        runs: std::collections::HashMap<String, Vec<robroz_contract::ScheduleRun>>,
    ) -> Self {
        *self.schedule_runs.lock().expect("fake schedule_runs lock") = runs;
        self
    }

    /// Seed schedules whose previous run is still active (returns 409 on Run now).
    pub fn with_active_schedule_runs(self, ids: impl IntoIterator<Item = String>) -> Self {
        *self
            .active_schedule_runs
            .lock()
            .expect("fake active_schedule_runs lock") = ids.into_iter().collect();
        self
    }

    /// Seed task states for `POST /api/tasks/{id}/rerun` in `--fake` and unit tests.
    pub fn with_rerunnable_tasks(
        self,
        tasks: std::collections::HashMap<String, (robroz_contract::TaskState, bool, u32)>,
    ) -> Self {
        *self
            .rerunnable_tasks
            .lock()
            .expect("fake rerunnable_tasks lock") = tasks;
        self
    }

    /// Seed Wave 4 routine proposal cards for `--fake` and unit tests.
    pub fn with_routine_proposals(self, cards: Vec<robroz_contract::RoutineProposalCard>) -> Self {
        *self
            .routine_proposals
            .lock()
            .expect("fake routine_proposals lock") = cards;
        self
    }

    /// Seed Wave 4 webhook triggers for `--fake` and unit tests.
    pub fn with_triggers(self, triggers: Vec<robroz_contract::Trigger>) -> Self {
        *self.triggers.lock().expect("fake triggers lock") = triggers;
        self
    }

    /// Seed Wave 3 secret request cards for `--fake` and unit tests.
    #[allow(dead_code)]
    pub fn with_secret_requests(self, cards: Vec<robroz_contract::SecretRequestCard>) -> Self {
        *self
            .secret_requests
            .lock()
            .expect("fake secret_requests lock") = cards;
        self
    }

    /// Seed Wave 3 custom MCP proposal cards for `--fake` and unit tests.
    #[allow(dead_code)]
    pub fn with_mcp_proposals(self, cards: Vec<robroz_contract::McpProposalCard>) -> Self {
        *self.mcp_proposals.lock().expect("fake mcp_proposals lock") = cards;
        self
    }

    /// Seed unread counts and DMs for the fake chats.
    pub fn with_chats(self, unread: Vec<Unread>, bros: Vec<Bro>) -> Self {
        *self.unread.lock().expect("fake unread lock") = unread;
        *self.bros.lock().expect("fake bros lock") = bros;
        self
    }

    /// Seed the 模型 page for `--fake` screenshots or a review script.
    #[allow(dead_code)]
    pub fn with_model(self, cur: model_page::Current) -> Self {
        *self.model.lock().expect("fake model lock") = cur;
        self
    }

    /// Seed confirmed allow-rules for `--fake` screenshots or a review script.
    #[allow(dead_code)]
    pub fn with_review_rules(self, rules: Vec<review_rules::Rule>) -> Self {
        *self.review_rules.lock().expect("fake review rules lock") = rules;
        self
    }
}

impl CardApi for FakeApi {
    fn me(&self) -> Result<Me, ApiError> {
        Ok(Me {
            id: FAKE_ME_ID.into(),
            name: FAKE_ME_NAME.into(),
            role: robroz_contract::UserRole::Admin,
        })
    }

    fn unread(&self) -> Result<Vec<Unread>, ApiError> {
        let mut all = self.unread.lock().expect("fake unread lock").clone();
        all.sort_by(|a, b| b.last_activity_at.cmp(&a.last_activity_at));
        Ok(all)
    }

    fn mark_read(&self, group_id: &str) -> Result<Unread, ApiError> {
        let mut all = self.unread.lock().expect("fake unread lock");
        let u = all
            .iter_mut()
            .find(|u| u.group_id == group_id)
            .ok_or_else(|| ApiError::NotFound("群不存在".into()))?;
        u.unread = 0;
        u.read_at = Some(chrono::Utc::now().to_rfc3339());
        Ok(u.clone())
    }

    fn bros(&self) -> Result<Vec<Bro>, ApiError> {
        Ok(self.bros.lock().expect("fake bros lock").clone())
    }

    fn create_bro(&self, name: Option<&str>, avatar: Option<BroAvatar>) -> Result<Bro, ApiError> {
        if avatar.is_some_and(|a| !a.is_valid()) {
            return Err(ApiError::InvalidAvatar);
        }
        let mut bros = self.bros.lock().expect("fake bros lock");
        let n = bros.len() + 1;
        let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
            Some(n) if n.chars().count() > robroz_contract::BRO_NAME_MAX => {
                return Err(ApiError::BadRequest("名字太长".into()));
            }
            Some(n) => n.to_string(),
            None => next_bro_name(bros.iter().map(|b| b.name.as_str())),
        };
        let bro = Bro {
            id: format!("fake-bro-{n}"),
            name,
            dm_group_id: Some(format!("fake-dm-{n}")),
            owner_user_id: Some(FAKE_ME_ID.into()),
            avatar,
        };
        bros.push(bro.clone());
        self.unread.lock().expect("fake unread lock").push(Unread {
            group_id: format!("fake-dm-{n}"),
            read_at: None,
            unread: 0,
            last_activity_at: Some(chrono::Utc::now().to_rfc3339()),
        });
        Ok(bro)
    }

    fn rename_bro(&self, id: &str, name: &str) -> Result<Bro, ApiError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(ApiError::BadRequest("请填写名称".into()));
        }
        if name.chars().count() > robroz_contract::BRO_NAME_MAX {
            return Err(ApiError::BadRequest("名字太长".into()));
        }
        let mut bros = self.bros.lock().expect("fake bros lock");
        let bro = bros
            .iter_mut()
            .find(|b| b.id == id)
            .ok_or_else(|| ApiError::NotFound("bro 不存在".into()))?;
        bro.name = name.to_string();
        Ok(bro.clone())
    }

    /// Same checks as robroz#194: owner only, indices in range.
    fn set_avatar(&self, id: &str, avatar: Option<BroAvatar>) -> Result<Bro, ApiError> {
        if avatar.is_some_and(|a| !a.is_valid()) {
            return Err(ApiError::InvalidAvatar);
        }
        let mut bros = self.bros.lock().expect("fake bros lock");
        let bro = bros
            .iter_mut()
            .find(|b| b.id == id)
            .ok_or_else(|| ApiError::NotFound("bro 不存在".into()))?;
        if bro
            .owner_user_id
            .as_deref()
            .is_some_and(|o| o != FAKE_ME_ID)
        {
            return Err(ApiError::NotBroOwner { owner: None });
        }
        bro.avatar = avatar;
        Ok(bro.clone())
    }

    /// Same rule as the host: a DM goes to its bro; a group routes a
    /// leading `@名字` (the fake treats every known bro as a member).
    fn say(&self, group_id: &str, body: &str) -> Result<Said, ApiError> {
        let body = body.trim();
        if body.is_empty() {
            return Err(ApiError::BadRequest("请填写内容".into()));
        }
        let bros = self.bros.lock().expect("fake bros lock");
        let route = match bros
            .iter()
            .find(|b| b.dm_group_id.as_deref() == Some(group_id))
        {
            Some(bro) => Some((bro.id.clone(), body.to_string())),
            None => route_mention(body, bros.iter().map(|b| (b.id.as_str(), b.name.as_str()))),
        };
        Ok(Said {
            queue_id: None,
            message: Message {
                id: format!("fake-msg-{}", uuid_ish()),
                kind: MessageKind::Text,
                body: body.to_string(),
                created_at: chrono::Utc::now().to_rfc3339(),
                author_name: None,
                author_user_id: None,
                thread_root_id: None,
                thread_reply_count: None,
                thread_last_reply_at: None,
                images: None,
            },
            task: route.map(|(bot, prompt)| Task {
                id: format!("fake-task-{}", uuid_ish()),
                assignee_bot_id: bot,
                prompt,
                state: TaskState::Queued,
            }),
            appended_to_task_id: None,
        })
    }

    fn answer_choice(&self, _: &str, _: &[String]) -> Result<Option<Event>, ApiError> {
        Ok(None)
    }

    fn decide(
        &self,
        id: &str,
        approve: bool,
    ) -> Result<Option<(Event, Option<ApprovalExtras>)>, ApiError> {
        if let Some(reply) = decide_fake_review_rule(self, id, approve)? {
            return Ok(Some(reply));
        }
        Ok(None)
    }

    fn send_draft(&self, _: &str) -> Result<(), ApiError> {
        Ok(())
    }

    fn schedules(&self, group_id: &str) -> Result<Vec<ScheduleEntry>, ApiError> {
        let all = self.schedules.lock().expect("fake schedules lock");
        Ok(all
            .iter()
            .filter(|s| s.schedule.group_id == group_id)
            .cloned()
            .collect())
    }

    fn set_paused(&self, id: &str, paused: bool) -> Result<ScheduleEntry, ApiError> {
        let mut all = self.schedules.lock().expect("fake schedules lock");
        let entry = all
            .iter_mut()
            .find(|s| s.schedule.id == id)
            .ok_or_else(|| ApiError::NotFound("例行任务不存在".into()))?;
        entry.paused = paused;
        Ok(entry.clone())
    }

    fn memories(&self) -> Result<Vec<Memory>, ApiError> {
        let mut all = self.memories.lock().expect("fake memories lock").clone();
        all.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(all)
    }

    fn create_memory(&self, scope: &str, kind: MemoryKind, text: &str) -> Result<Memory, ApiError> {
        fake_check_memory(
            &self.memories.lock().expect("fake memories lock"),
            scope,
            kind,
            text,
            None,
        )?;
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let memory = Memory {
            id: format!("m-{}", uuid_ish()),
            scope: scope.to_string(),
            kind,
            text: text.to_string(),
            source: MemorySource::User,
            status: MemoryStatus::Kept,
            created_at: now.clone(),
            updated_at: now,
            confirm_id: None,
            source_task_id: None,
        };
        self.memories
            .lock()
            .expect("fake memories lock")
            .push(memory.clone());
        Ok(memory)
    }

    fn update_memory(&self, id: &str, text: &str) -> Result<Memory, ApiError> {
        let mut all = self.memories.lock().expect("fake memories lock");
        let (scope, kind) = all
            .iter()
            .find(|m| m.id == id)
            .map(|m| (m.scope.clone(), m.kind))
            .ok_or_else(|| ApiError::NotFound("没有这条记忆".into()))?;
        fake_check_memory(&all, &scope, kind, text, Some(id))?;
        let m = all
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or_else(|| ApiError::NotFound("没有这条记忆".into()))?;
        m.text = text.to_string();
        m.updated_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        Ok(m.clone())
    }

    fn forget_memory(&self, id: &str) -> Result<(), ApiError> {
        self.memories
            .lock()
            .expect("fake memories lock")
            .retain(|m| m.id != id);
        Ok(())
    }

    fn skills(&self) -> Result<Vec<Skill>, ApiError> {
        let mut all = self.skills.lock().expect("fake skills lock").clone();
        all.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(all)
    }

    fn create_skill(
        &self,
        scope: &str,
        slug: &str,
        title: &str,
        instruction: &str,
    ) -> Result<Skill, ApiError> {
        let slug = parse_skill_slug(slug)
            .ok_or_else(|| ApiError::BadRequest("slug 只能是小写字母、数字和连字符".into()))?
            .to_string();
        let title = title.trim();
        let instruction = instruction.trim();
        if title.is_empty() {
            return Err(ApiError::BadRequest("请填写标题".into()));
        }
        if instruction.is_empty() {
            return Err(ApiError::BadRequest("请填写说明".into()));
        }
        let mut all = self.skills.lock().expect("fake skills lock");
        if all.iter().any(|s| s.slug == slug) {
            return Err(ApiError::Conflict("这个 slug 已经有了".into()));
        }
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let skill = Skill {
            source_task_id: None,
            steps: None,
            scripts: None,
            id: format!("s-{}", uuid_ish()),
            scope: scope.to_string(),
            slug,
            title: title.to_string(),
            instruction: instruction.to_string(),
            source: MemorySource::User,
            status: MemoryStatus::Kept,
            created_at: now.clone(),
            updated_at: now,
            confirm_id: None,
        };
        all.push(skill.clone());
        Ok(skill)
    }

    fn update_skill(&self, slug: &str, title: &str, instruction: &str) -> Result<Skill, ApiError> {
        let mut all = self.skills.lock().expect("fake skills lock");
        let s = all
            .iter_mut()
            .find(|s| s.slug == slug)
            .ok_or_else(|| ApiError::NotFound("技能不存在".into()))?;
        s.title = title.to_string();
        s.instruction = instruction.to_string();
        s.updated_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        Ok(s.clone())
    }

    fn forget_skill(&self, slug: &str) -> Result<(), ApiError> {
        let mut all = self.skills.lock().expect("fake skills lock");
        let before = all.len();
        all.retain(|s| s.slug != slug);
        if all.len() == before {
            // Already gone is fine, like the host's second DELETE.
            return Ok(());
        }
        self.skill_enabled
            .lock()
            .expect("fake skill enable lock")
            .retain(|(_, s)| s != slug);
        Ok(())
    }

    fn list_group_threads(
        &self,
        group_id: &str,
    ) -> Result<robroz_contract::GroupThreads, ApiError> {
        Ok(robroz_contract::GroupThreads {
            group_id: group_id.to_string(),
            threads: Vec::new(),
        })
    }

    fn get_thread_events(
        &self,
        group_id: &str,
        root_message_id: &str,
        _limit: Option<usize>,
        _cursor: Option<&str>,
    ) -> Result<robroz_contract::ThreadEvents, ApiError> {
        Ok(robroz_contract::ThreadEvents {
            group_id: group_id.to_string(),
            root_message: robroz_contract::Message {
                id: root_message_id.to_string(),
                kind: robroz_contract::MessageKind::Text,
                body: "Root message".into(),
                created_at: "2026-12-24T20:30:00Z".into(),
                author_user_id: None,
                author_name: None,
                thread_root_id: None,
                thread_reply_count: Some(0),
                thread_last_reply_at: None,
                images: None,
            },
            events: Vec::new(),
            reply_count: 0,
            next_cursor: None,
        })
    }

    fn say_in_thread(
        &self,
        _group_id: &str,
        root_message_id: &str,
        body: &str,
    ) -> Result<Said, ApiError> {
        Ok(Said {
            message: robroz_contract::Message {
                id: format!("msg-thread-{root_message_id}"),
                kind: robroz_contract::MessageKind::Text,
                body: body.to_string(),
                created_at: "2026-12-24T20:35:00Z".into(),
                author_user_id: None,
                author_name: None,
                thread_root_id: Some(root_message_id.to_string()),
                thread_reply_count: None,
                thread_last_reply_at: None,
                images: None,
            },
            task: None,
            appended_to_task_id: None,
            queue_id: None,
        })
    }

    fn upload_group_image(
        &self,
        group_id: &str,
        mime: &str,
        bytes: Vec<u8>,
    ) -> Result<robroz_contract::ImageAttachment, ApiError> {
        let id = format!("img-fake-{}", bytes.len());
        Ok(robroz_contract::ImageAttachment {
            id: id.clone(),
            url: paths::group_image(group_id, &id),
            mime: mime.to_string(),
            size_bytes: bytes.len() as u64,
            width: Some(640),
            height: Some(480),
            alt: None,
            sha256: "fake-sha256".into(),
        })
    }

    fn fetch_group_image(
        &self,
        _group_id: &str,
        _attachment_id: &str,
    ) -> Result<Vec<u8>, ApiError> {
        Ok(Vec::new())
    }

    fn say_with_images(
        &self,
        group_id: &str,
        body: &str,
        image_ids: &[String],
        append_to_task_id: Option<&str>,
    ) -> Result<Said, ApiError> {
        let images = image_ids
            .iter()
            .map(|id| robroz_contract::ImageAttachment {
                id: id.clone(),
                url: paths::group_image(group_id, id),
                mime: "image/png".into(),
                size_bytes: 128,
                width: Some(640),
                height: Some(480),
                alt: None,
                sha256: "fake-sha256".into(),
            })
            .collect();
        Ok(Said {
            message: robroz_contract::Message {
                id: format!("msg-img-{}", image_ids.len()),
                kind: robroz_contract::MessageKind::Text,
                body: body.to_string(),
                created_at: "2026-12-24T20:55:00Z".into(),
                author_user_id: None,
                author_name: None,
                thread_root_id: None,
                thread_reply_count: None,
                thread_last_reply_at: None,
                images: Some(images),
            },
            task: None,
            appended_to_task_id: append_to_task_id.map(str::to_string),
            queue_id: None,
        })
    }

    fn list_tasks(
        &self,
        status: Option<&str>,
        limit: Option<usize>,
        _cursor: Option<&str>,
    ) -> Result<robroz_contract::CrossSessionTasks, ApiError> {
        let allowed: Vec<&str> = status
            .unwrap_or("queued,running,blocked")
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        let cap = limit.unwrap_or(50).min(200);
        let tasks = vec![
            robroz_contract::CrossSessionTask {
                id: "task-demo-blocked".into(),
                group_id: "g-demo".into(),
                group_name: "Demo Room".into(),
                is_dm: false,
                assignee_bot_id: "bro-1".into(),
                assignee_bot_name: "Bro".into(),
                prompt: "Approve deployment".into(),
                state: robroz_contract::TaskState::Blocked,
                created_at: "2026-12-24T20:00:00Z".into(),
                updated_at: "2026-12-24T20:02:00Z".into(),
                deep_link: robroz_contract::task_deep_link("task-demo-blocked"),
                canceled_reason: None,
            },
            robroz_contract::CrossSessionTask {
                id: "task-demo-running".into(),
                group_id: "g-demo".into(),
                group_name: "Demo Room".into(),
                is_dm: false,
                assignee_bot_id: "bro-1".into(),
                assignee_bot_name: "Bro".into(),
                prompt: "Run integration tests".into(),
                state: robroz_contract::TaskState::Running,
                created_at: "2026-12-24T20:00:00Z".into(),
                updated_at: "2026-12-24T20:01:00Z".into(),
                deep_link: robroz_contract::task_deep_link("task-demo-running"),
                canceled_reason: None,
            },
            robroz_contract::CrossSessionTask {
                id: "task-demo-queued".into(),
                group_id: "g-demo".into(),
                group_name: "Demo Room".into(),
                is_dm: false,
                assignee_bot_id: "bro-1".into(),
                assignee_bot_name: "Bro".into(),
                prompt: "Publish release notes".into(),
                state: robroz_contract::TaskState::Queued,
                created_at: "2026-12-24T20:00:00Z".into(),
                updated_at: "2026-12-24T20:00:30Z".into(),
                deep_link: robroz_contract::task_deep_link("task-demo-queued"),
                canceled_reason: None,
            },
        ]
        .into_iter()
        .filter(|t| {
            let s = match t.state {
                robroz_contract::TaskState::Queued => "queued",
                robroz_contract::TaskState::Running => "running",
                robroz_contract::TaskState::Blocked => "blocked",
                robroz_contract::TaskState::Done => "done",
            };
            allowed.contains(&s)
        })
        .take(cap)
        .collect();
        Ok(robroz_contract::CrossSessionTasks {
            tasks,
            next_cursor: None,
        })
    }

    fn list_skill_scripts(&self, slug: &str) -> Result<robroz_contract::SkillScripts, ApiError> {
        let all = self.skills.lock().expect("fake skills lock");
        let skill = all
            .iter()
            .find(|s| s.slug == slug || s.id == slug)
            .ok_or_else(|| ApiError::NotFound("skill not found".into()))?;
        Ok(robroz_contract::SkillScripts {
            scripts: skill.scripts.clone().unwrap_or_default(),
        })
    }

    fn upsert_skill_script(
        &self,
        slug: &str,
        name: &str,
        body: &robroz_contract::UpsertSkillScript,
    ) -> Result<robroz_contract::SkillScript, ApiError> {
        if !robroz_contract::validate_skill_script_name(name) {
            return Err(ApiError::BadRequest("invalid script name".into()));
        }
        if body.content.len() > robroz_contract::SKILL_SCRIPT_MAX_BYTES {
            return Err(ApiError::BadRequest("script too large".into()));
        }
        let mut all = self.skills.lock().expect("fake skills lock");
        let skill = all
            .iter_mut()
            .find(|s| s.slug == slug || s.id == slug)
            .ok_or_else(|| ApiError::NotFound("skill not found".into()))?;
        let list = skill.scripts.get_or_insert_with(Vec::new);
        let replacing = list.iter().any(|m| m.name == name);
        if !replacing && list.len() >= robroz_contract::SKILL_SCRIPTS_PER_SKILL_MAX {
            return Err(ApiError::Conflict("too many scripts".into()));
        }
        let meta = robroz_contract::SkillScriptMeta {
            name: name.to_string(),
            runtime: body.runtime.clone(),
            sha256: format!("{:064x}", body.content.len()),
            size_bytes: body.content.len() as u64,
            updated_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        };
        list.retain(|m| m.name != name);
        list.push(meta.clone());
        list.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(robroz_contract::SkillScript {
            meta,
            content: body.content.clone(),
        })
    }

    fn delete_skill_script(&self, slug: &str, name: &str) -> Result<(), ApiError> {
        let mut all = self.skills.lock().expect("fake skills lock");
        if let Some(skill) = all.iter_mut().find(|s| s.slug == slug || s.id == slug) {
            if let Some(list) = skill.scripts.as_mut() {
                list.retain(|m| m.name != name);
            }
        }
        Ok(())
    }

    fn set_skill_enabled(&self, group_id: &str, slug: &str, on: bool) -> Result<(), ApiError> {
        let all = self.skills.lock().expect("fake skills lock");
        if !all.iter().any(|s| s.slug == slug) {
            return Err(ApiError::NotFound("技能不存在".into()));
        }
        drop(all);
        let mut en = self.skill_enabled.lock().expect("fake skill enable lock");
        let key = (group_id.to_string(), slug.to_string());
        if on {
            en.insert(key);
        } else {
            en.remove(&key);
        }
        Ok(())
    }

    fn group_skills(&self, group_id: &str) -> Result<Vec<Skill>, ApiError> {
        let enabled = self
            .skill_enabled
            .lock()
            .expect("fake skill enable lock")
            .clone();
        let mut all = self.skills.lock().expect("fake skills lock").clone();
        all.retain(|s| enabled.contains(&(group_id.to_string(), s.slug.clone())));
        all.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(all)
    }

    fn mcp_servers(&self) -> Result<Vec<McpServer>, ApiError> {
        let mut all = self.mcp_servers.lock().expect("fake mcp lock").clone();
        all.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(all)
    }

    fn create_mcp_server(&self, save: &McpSave) -> Result<McpServer, ApiError> {
        let mut all = self.mcp_servers.lock().expect("fake mcp lock");
        if all.iter().any(|s| s.name == save.name) {
            return Err(ApiError::Conflict("这个名字已经有了".into()));
        }
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let server = fake_mcp_from_save(save, format!("mcp-{}", uuid_ish()), now);
        all.push(server.clone());
        Ok(server)
    }

    fn update_mcp_server(&self, save: &McpSave) -> Result<McpServer, ApiError> {
        let id = save
            .id
            .as_deref()
            .ok_or_else(|| ApiError::BadRequest("没有这台服务器".into()))?;
        let mut all = self.mcp_servers.lock().expect("fake mcp lock");
        let pos = all
            .iter()
            .position(|s| s.id == id)
            .ok_or_else(|| ApiError::NotFound("MCP 服务器不存在".into()))?;
        if all.iter().any(|s| s.name == save.name && s.id != id) {
            return Err(ApiError::Conflict("这个名字已经有了".into()));
        }
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let mut server = fake_mcp_from_save(save, id.to_string(), now);
        let prev = &all[pos];
        server.created_at = prev.created_at.clone();
        server.enabled = prev.enabled;
        let command_changed = server.transport != prev.transport
            || server.command != prev.command
            || server.args != prev.args;
        if server.transport.eq_ignore_ascii_case("stdio") && !command_changed {
            server.command_approved = prev.command_approved;
            server.command_approved_at = prev.command_approved_at.clone();
        }
        // merge secrets: omitted keys keep last4
        let prev = all[pos].secrets.clone();
        for (i, put) in save.secrets.iter().enumerate() {
            if put.key.is_none() {
                let kept = prev
                    .iter()
                    .find(|s| s.name == put.name)
                    .or(server.secrets.get(i))
                    .cloned();
                if let Some(old) = kept {
                    if let Some(slot) = server.secrets.iter_mut().find(|s| s.name == put.name) {
                        slot.has_key = old.has_key;
                        slot.key_last4 = old.key_last4.clone();
                    }
                }
            }
        }
        all[pos] = server.clone();
        Ok(server)
    }

    fn delete_mcp_server(&self, id: &str) -> Result<(), ApiError> {
        let mut all = self.mcp_servers.lock().expect("fake mcp lock");
        let before = all.len();
        all.retain(|s| s.id != id);
        if all.len() == before {
            return Ok(());
        }
        self.mcp_group
            .lock()
            .expect("fake mcp group lock")
            .retain(|(_, s)| s != id);
        Ok(())
    }

    fn mcp_tools(&self, id: &str) -> Result<Vec<McpTool>, ApiError> {
        let all = self.mcp_servers.lock().expect("fake mcp lock");
        let s = all
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| ApiError::NotFound("MCP 服务器不存在".into()))?;
        if let Some(err) = fake_mcp_unapproved(s) {
            return Err(err);
        }
        if s.command.as_deref() == Some("/fail") {
            return Err(ApiError::Status(502, "连不上这台服务器".into()));
        }
        Ok(fake_mcp_tools())
    }

    fn test_mcp_server(&self, id: &str) -> Result<McpTestResult, ApiError> {
        let all = self.mcp_servers.lock().expect("fake mcp lock");
        let s = all
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| ApiError::NotFound("MCP 服务器不存在".into()))?;
        if let Some(err) = fake_mcp_unapproved(s) {
            return Err(err);
        }
        if s.command.as_deref() == Some("/fail") {
            return Ok(McpTestResult {
                ok: false,
                error: Some("连不上这台服务器".into()),
                tool_count: None,
            });
        }
        Ok(McpTestResult {
            ok: true,
            error: None,
            tool_count: Some(2),
        })
    }

    fn approve_mcp_command(&self, id: &str) -> Result<McpServer, ApiError> {
        let mut all = self.mcp_servers.lock().expect("fake mcp lock");
        let s = all
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| ApiError::NotFound("MCP 服务器不存在".into()))?;
        if !s.transport.eq_ignore_ascii_case("stdio") {
            return Err(ApiError::BadRequest(
                "只有 stdio 服务器需要批准启动命令".into(),
            ));
        }
        if s.command
            .as_ref()
            .map(|c| c.trim().is_empty())
            .unwrap_or(true)
        {
            return Err(ApiError::BadRequest("请填写启动命令".into()));
        }
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        s.command_approved = Some(true);
        s.command_approved_at = Some(now.clone());
        s.updated_at = now;
        Ok(s.clone())
    }

    fn set_mcp_enabled(&self, id: &str, on: bool) -> Result<McpServer, ApiError> {
        let mut all = self.mcp_servers.lock().expect("fake mcp lock");
        let s = all
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| ApiError::NotFound("MCP 服务器不存在".into()))?;
        s.enabled = on;
        Ok(s.clone())
    }

    fn group_mcp(&self, group_id: &str) -> Result<Vec<McpServer>, ApiError> {
        let enabled = self.mcp_group.lock().expect("fake mcp group lock").clone();
        let mut all = self.mcp_servers.lock().expect("fake mcp lock").clone();
        all.retain(|s| enabled.contains(&(group_id.to_string(), s.id.clone())));
        Ok(all)
    }

    fn set_group_mcp(&self, group_id: &str, server_id: &str, on: bool) -> Result<(), ApiError> {
        let all = self.mcp_servers.lock().expect("fake mcp lock");
        if !all.iter().any(|s| s.id == server_id) {
            return Err(ApiError::NotFound("MCP 服务器不存在".into()));
        }
        drop(all);
        let mut en = self.mcp_group.lock().expect("fake mcp group lock");
        let key = (group_id.to_string(), server_id.to_string());
        if on {
            en.insert(key);
        } else {
            en.remove(&key);
        }
        Ok(())
    }

    fn search_settings(&self) -> Result<search::Current, ApiError> {
        Ok(self.search.lock().expect("fake search lock").clone())
    }

    fn put_search(&self, put: &search::Put) -> Result<search::Current, ApiError> {
        let mut cur = self.search.lock().expect("fake search lock");
        if put.clear {
            *cur = search::Current::default();
            return Ok(cur.clone());
        }
        cur.provider = Some(put.provider);
        if put.url.is_some() {
            cur.url = put.url.clone();
        }
        match &put.key {
            Some(Some(k)) => {
                cur.has_key = true;
                cur.key_last4 = Some(
                    k.chars()
                        .rev()
                        .take(4)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect(),
                );
            }
            Some(None) => {
                cur.has_key = false;
                cur.key_last4 = None;
            }
            None => {}
        }
        cur.source = Some(search::Source::Settings);
        Ok(cur.clone())
    }

    fn test_search(&self) -> Result<(bool, Option<String>), ApiError> {
        let cur = self.search.lock().expect("fake search lock");
        Ok(match cur.provider {
            Some(search::Provider::Brave) if !cur.has_key => (false, Some("还没填 key".into())),
            Some(_) => (true, None),
            None => (false, Some(search::NOT_SET.into())),
        })
    }

    fn review_rules(&self) -> Result<Vec<review_rules::Rule>, ApiError> {
        Ok(self
            .review_rules
            .lock()
            .expect("fake review rules lock")
            .clone())
    }

    fn pending_review_rules(&self) -> Result<Vec<Event>, ApiError> {
        let pending = self
            .pending_review
            .lock()
            .expect("fake pending review lock");
        Ok(pending
            .iter()
            .filter(|p| !p.decided)
            .map(|p| fake_review_event(&p.id, &p.text, p.delete_id.is_some(), &p.created_at, None))
            .collect())
    }

    fn propose_review_rule(&self, text: &str) -> Result<String, ApiError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(ApiError::BadRequest(review_rules::NEED_TEXT.into()));
        }
        let n = text.chars().count();
        if n > review_rules::REVIEW_RULE_MAX {
            return Err(ApiError::BadRequest(review_rules::too_long_note(
                n - review_rules::REVIEW_RULE_MAX,
            )));
        }
        let id = format!("apr-add-{}", uuid_ish());
        self.pending_review
            .lock()
            .expect("fake pending review lock")
            .push(FakeRuleApproval {
                id: id.clone(),
                text: text.to_string(),
                delete_id: None,
                decided: false,
                created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            });
        Ok(id)
    }

    fn propose_delete_review_rule(&self, id: &str) -> Result<String, ApiError> {
        let all = self.review_rules.lock().expect("fake review rules lock");
        let Some(rule) = all.iter().find(|r| r.id == id) else {
            return Err(ApiError::NotFound("规则不存在".into()));
        };
        let approval_id = format!("apr-del-{}", uuid_ish());
        self.pending_review
            .lock()
            .expect("fake pending review lock")
            .push(FakeRuleApproval {
                id: approval_id.clone(),
                text: rule.text.clone(),
                delete_id: Some(id.to_string()),
                decided: false,
                created_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            });
        Ok(approval_id)
    }

    fn approval(&self, id: &str) -> Result<Event, ApiError> {
        let pending = self
            .pending_review
            .lock()
            .expect("fake pending review lock");
        let Some(p) = pending.iter().find(|p| p.id == id) else {
            return Err(ApiError::NotFound("审批卡不存在".into()));
        };
        if p.decided {
            // Host returns the settled card; we only need pending cards on
            // the settings page after 202, so treat decided as gone.
            return Err(ApiError::NotFound("审批卡不存在".into()));
        }
        Ok(fake_review_event(
            &p.id,
            &p.text,
            p.delete_id.is_some(),
            &p.created_at,
            None,
        ))
    }

    fn model_settings(&self) -> Result<model_page::Current, ApiError> {
        Ok(self.model.lock().expect("fake model lock").clone())
    }

    fn put_model(&self, put: &model_page::Put) -> Result<model_page::Current, ApiError> {
        let mut cur = self.model.lock().expect("fake model lock");
        if let Some(url) = &put.base_url {
            match url {
                None => cur.base_url = None,
                Some(raw) => {
                    let url = model_page::normalize_url(raw).to_string();
                    if url.is_empty() {
                        return Err(ApiError::BadRequest(model_page::NEED_URL.into()));
                    }
                    if !url.starts_with("http://") && !url.starts_with("https://") {
                        return Err(ApiError::BadRequest(model_page::BAD_URL.into()));
                    }
                    cur.base_url = Some(url);
                }
            }
        }
        if let Some(name) = &put.model {
            match name {
                None => cur.model = None,
                Some(raw) => {
                    let name = raw.trim().to_string();
                    if name.is_empty() {
                        return Err(ApiError::BadRequest(model_page::NEED_MODEL.into()));
                    }
                    cur.model = Some(name);
                }
            }
        }
        match &put.key {
            Some(Some(k)) => {
                if k.is_empty() {
                    return Err(ApiError::BadRequest("密钥不能为空".into()));
                }
                if k.chars().any(char::is_whitespace) {
                    return Err(ApiError::BadRequest("密钥里不能有空白".into()));
                }
                cur.has_key = true;
                cur.key_last4 = Some(
                    k.chars()
                        .rev()
                        .take(4)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect(),
                );
            }
            Some(None) => {
                cur.has_key = false;
                cur.key_last4 = None;
            }
            None => {}
        }
        cur.source = if cur.base_url.is_none() && cur.model.is_none() && !cur.has_key {
            None
        } else {
            Some(model_page::Source::Settings)
        };
        Ok(cur.clone())
    }

    fn test_model(&self) -> Result<(bool, Option<String>), ApiError> {
        let cur = self.model.lock().expect("fake model lock");
        Ok(if cur.base_url.is_some() && cur.model.is_some() {
            (true, None)
        } else {
            (false, Some(model_page::NOT_SET.into()))
        })
    }

    fn rename_group(&self, id: &str, name: &str) -> Result<Group, ApiError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(ApiError::BadRequest(Text::HostNeedName.into()));
        }
        Ok(Group {
            id: id.to_string(),
            name: name.to_string(),
            tenant_id: "fake".into(),
            created_by: Some(FAKE_ME_ID.into()),
            dm: false,
        })
    }

    fn delete_group(&self, _id: &str) -> Result<(), ApiError> {
        Ok(())
    }

    fn group_members(&self, id: &str) -> Result<GroupMembers, ApiError> {
        let bros = self.bros.lock().expect("fake bros lock");
        let listed: Vec<_> = bros
            .iter()
            .take(3)
            .map(|b| robroz_contract::GroupMemberBro {
                bot_id: b.id.clone(),
                name: b.name.clone(),
                owner_user_id: b.owner_user_id.clone(),
                owner_name: Some(FAKE_ME_NAME.into()),
            })
            .collect();
        let bro_ids = bros
            .iter()
            .filter(|b| b.owner_user_id.as_deref() == Some(FAKE_ME_ID))
            .map(|b| b.id.clone())
            .collect();
        Ok(GroupMembers {
            group_id: id.to_string(),
            created_by: Some(FAKE_ME_ID.into()),
            bros: listed,
            users: vec![robroz_contract::GroupMemberUser {
                user_id: FAKE_ME_ID.into(),
                name: Some(FAKE_ME_NAME.into()),
                creator: true,
                bro_ids,
            }],
        })
    }

    fn search_group(&self, _id: &str, q: &str, _limit: usize) -> Result<GroupSearch, ApiError> {
        let _ = q;
        Ok(GroupSearch {
            results: Vec::new(),
        })
    }

    fn group_protocol_status(
        &self,
        id: &str,
    ) -> Result<robroz_ui::protocol_status::GroupProtocolStatusView, ApiError> {
        let bros = self.bros.lock().expect("fake bros lock");
        let leaders = self.group_leaders.lock().expect("fake leaders lock");
        let leader = leaders
            .get(id)
            .cloned()
            .unwrap_or_else(|| bros.first().map(|b| b.id.clone()));
        let head_seq = 12u64;
        let participants = bros
            .iter()
            .take(3)
            .enumerate()
            .map(|(i, b)| {
                let (state, unread) = match i {
                    0 => ("running", 0u64),
                    1 => ("blocked", 3u64),
                    _ => ("idle", 0u64),
                };
                robroz_ui::protocol_status::ParticipantStatusRow {
                    role: b.id.clone(),
                    state: state.into(),
                    read_seq: head_seq.saturating_sub(unread),
                    head_seq,
                    unread_count: unread,
                    last_turn_seq: Some(head_seq.saturating_sub(unread)),
                }
            })
            .collect();
        Ok(robroz_ui::protocol_status::GroupProtocolStatusView {
            group_id: id.to_string(),
            leader_bot_id: leader,
            head_seq,
            participants,
            compact: String::new(),
        })
    }

    fn set_group_leader(
        &self,
        id: &str,
        leader_bot_id: Option<&str>,
    ) -> Result<robroz_ui::protocol_status::GroupProtocolStatusView, ApiError> {
        {
            let mut leaders = self.group_leaders.lock().expect("fake leaders lock");
            leaders.insert(id.to_string(), leader_bot_id.map(str::to_string));
        }
        self.group_protocol_status(id)
    }

    fn list_secret_requests(
        &self,
        group_id: &str,
    ) -> Result<robroz_contract::SecretRequests, ApiError> {
        let requests = self
            .secret_requests
            .lock()
            .expect("fake secret_requests lock")
            .iter()
            .filter(|c| c.group_id == group_id)
            .cloned()
            .collect();
        Ok(robroz_contract::SecretRequests { requests })
    }

    fn submit_secret_request(
        &self,
        id: &str,
        value: &str,
    ) -> Result<robroz_contract::SecretRequestCard, ApiError> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err(ApiError::BadRequest("secret_value_required".into()));
        }
        let mut guard = self
            .secret_requests
            .lock()
            .expect("fake secret_requests lock");
        let card = guard
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| ApiError::NotFound("secret_request_not_found".into()))?;
        if card.status != robroz_contract::SecretRequestStatus::Pending {
            return Err(ApiError::Conflict("secret_request_already_answered".into()));
        }
        let chars: Vec<char> = trimmed.chars().collect();
        let last4: String = chars.iter().rev().take(4).rev().collect();
        card.status = robroz_contract::SecretRequestStatus::Submitted;
        card.key_last4 = Some(last4);
        card.answered_at = Some("2026-12-24T21:10:00Z".into());
        Ok(card.clone())
    }

    fn cancel_secret_request(
        &self,
        id: &str,
    ) -> Result<robroz_contract::SecretRequestCard, ApiError> {
        let mut guard = self
            .secret_requests
            .lock()
            .expect("fake secret_requests lock");
        let card = guard
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| ApiError::NotFound("secret_request_not_found".into()))?;
        if card.status != robroz_contract::SecretRequestStatus::Pending {
            return Err(ApiError::Conflict("secret_request_already_answered".into()));
        }
        card.status = robroz_contract::SecretRequestStatus::Cancelled;
        card.answered_at = Some("2026-12-24T21:10:00Z".into());
        Ok(card.clone())
    }

    fn list_mcp_proposals(
        &self,
        group_id: &str,
    ) -> Result<robroz_contract::McpProposals, ApiError> {
        let proposals = self
            .mcp_proposals
            .lock()
            .expect("fake mcp_proposals lock")
            .iter()
            .filter(|c| c.group_id == group_id)
            .cloned()
            .collect();
        Ok(robroz_contract::McpProposals { proposals })
    }

    fn accept_mcp_proposal(
        &self,
        id: &str,
        body: &robroz_contract::AcceptMcpProposalBody,
    ) -> Result<robroz_contract::AcceptMcpProposalResponse, ApiError> {
        let mut guard = self.mcp_proposals.lock().expect("fake mcp_proposals lock");
        let card = guard
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| ApiError::NotFound("mcp_proposal_not_found".into()))?;
        if card.status != robroz_contract::McpProposalStatus::Pending {
            return Err(ApiError::Conflict("mcp_proposal_already_answered".into()));
        }
        if card.transport.eq_ignore_ascii_case("stdio") && body.approve_stdio_command != Some(true)
        {
            return Err(ApiError::BadRequest("command_not_approved".into()));
        }
        let server_id = format!("mcp-{}", card.id);
        card.status = robroz_contract::McpProposalStatus::Installed;
        card.server_id = Some(server_id.clone());
        card.answered_at = Some("2026-12-24T21:10:00Z".into());
        let is_stdio = card.transport.eq_ignore_ascii_case("stdio");
        let server = McpServer {
            id: server_id,
            name: card.name.clone(),
            transport: card.transport.clone(),
            command: card.command.clone(),
            args: card.args.clone(),
            url: card.url.clone(),
            enabled: true,
            secrets: Vec::new(),
            tool_count: None,
            created_at: card.created_at.clone(),
            updated_at: "2026-12-24T21:10:00Z".into(),
            command_approved: if is_stdio { Some(true) } else { None },
            command_approved_at: if is_stdio {
                Some("2026-12-24T21:10:00Z".into())
            } else {
                None
            },
        };
        Ok(robroz_contract::AcceptMcpProposalResponse {
            proposal: card.clone(),
            server,
        })
    }

    fn dismiss_mcp_proposal(&self, id: &str) -> Result<robroz_contract::McpProposalCard, ApiError> {
        let mut guard = self.mcp_proposals.lock().expect("fake mcp_proposals lock");
        let card = guard
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| ApiError::NotFound("mcp_proposal_not_found".into()))?;
        if card.status != robroz_contract::McpProposalStatus::Pending {
            return Err(ApiError::Conflict("mcp_proposal_already_answered".into()));
        }
        card.status = robroz_contract::McpProposalStatus::Dismissed;
        card.answered_at = Some("2026-12-24T21:10:00Z".into());
        Ok(card.clone())
    }

    fn transcribe_voice(
        &self,
        _group_id: &str,
        mime: &str,
        duration_ms: Option<u32>,
        bytes: Vec<u8>,
    ) -> Result<robroz_contract::VoiceTranscript, ApiError> {
        if !robroz_contract::is_allowed_voice_mime(mime) {
            return Err(ApiError::Status(415, "unsupported_audio_type".into()));
        }
        if bytes.len() > robroz_contract::VOICE_ATTACHMENT_MAX_BYTES {
            return Err(ApiError::Status(413, "audio_too_large".into()));
        }
        if let Some(ms) = duration_ms {
            if ms > robroz_contract::VOICE_DURATION_MAX_MS {
                return Err(ApiError::Status(413, "audio_too_long".into()));
            }
        }
        Ok(robroz_contract::VoiceTranscript {
            id: "vt-fake-1".into(),
            text: "Test voice transcript".into(),
            mime: mime.to_string(),
            size_bytes: bytes.len() as u64,
            duration_ms,
            language: Some("en".into()),
            sha256: "0".repeat(64),
        })
    }

    fn schedule_runs(
        &self,
        id: &str,
        limit: u32,
        cursor: Option<&str>,
    ) -> Result<robroz_contract::ScheduleRuns, ApiError> {
        let exists = self
            .schedules
            .lock()
            .expect("fake schedules lock")
            .iter()
            .any(|s| s.schedule.id == id);
        if !exists {
            return Err(ApiError::NotFound("routine_not_found".into()));
        }
        let guard = self.schedule_runs.lock().expect("fake schedule_runs lock");
        let all = guard.get(id).cloned().unwrap_or_default();
        let offset = cursor
            .and_then(|c| c.parse::<usize>().ok())
            .unwrap_or(0)
            .min(all.len());
        let lim = (limit as usize).clamp(1, robroz_contract::SCHEDULE_RUNS_MAX_LIMIT as usize);
        let end = (offset + lim).min(all.len());
        let page = all[offset..end].to_vec();
        let next_cursor = (end < all.len()).then(|| end.to_string());
        Ok(robroz_contract::ScheduleRuns {
            runs: page,
            next_cursor,
        })
    }

    fn run_schedule_now(
        &self,
        id: &str,
    ) -> Result<robroz_contract::RunScheduleNowResponse, ApiError> {
        let exists = self
            .schedules
            .lock()
            .expect("fake schedules lock")
            .iter()
            .any(|s| s.schedule.id == id);
        if !exists {
            return Err(ApiError::NotFound("routine_not_found".into()));
        }
        let mut active = self
            .active_schedule_runs
            .lock()
            .expect("fake active_schedule_runs lock");
        if active.contains(id) {
            return Err(ApiError::ScheduleRunInProgress);
        }
        active.insert(id.to_string());
        let mut runs_map = self.schedule_runs.lock().expect("fake schedule_runs lock");
        let list = runs_map.entry(id.to_string()).or_default();
        let n = list.len() + 1;
        let task_id = format!("task-manual-{id}-{n}");
        let run = robroz_contract::ScheduleRun {
            id: format!("run-manual-{id}-{n}"),
            schedule_id: id.to_string(),
            task_id: Some(task_id.clone()),
            source: robroz_contract::ScheduleRunSource::Manual,
            status: robroz_contract::ScheduleRunStatus::Started,
            started_at: chrono::Utc::now().to_rfc3339(),
            finished_at: None,
            failure_code: None,
            skip_reason: None,
            trigger_id: None,
        };
        list.insert(0, run.clone());
        Ok(robroz_contract::RunScheduleNowResponse {
            run,
            task_id: Some(task_id),
        })
    }

    fn patch_schedule(
        &self,
        id: &str,
        body: &robroz_contract::PatchSchedule,
    ) -> Result<ScheduleEntry, ApiError> {
        if *body == robroz_contract::PatchSchedule::default() {
            return Err(ApiError::BadRequest("nothing_to_change".into()));
        }
        let mut guard = self.schedules.lock().expect("fake schedules lock");
        let entry = guard
            .iter_mut()
            .find(|s| s.schedule.id == id)
            .ok_or_else(|| ApiError::NotFound("routine_not_found".into()))?;
        if let Some(p) = body.paused {
            entry.paused = p;
        }
        if let Some(cron) = &body.cron {
            let trimmed = cron.trim();
            if trimmed.is_empty() {
                return Err(ApiError::BadRequest("bad_cron".into()));
            }
            entry.schedule.cron = trimmed.to_string();
        }
        if let Some(prompt) = &body.prompt {
            let trimmed = prompt.trim();
            if trimmed.is_empty() {
                return Err(ApiError::BadRequest("need_text".into()));
            }
            entry.schedule.prompt = trimmed.to_string();
        }
        if let Some(bot) = &body.assignee_bot_id {
            entry.schedule.assignee_bot_id = bot.clone();
        }
        Ok(entry.clone())
    }

    fn rerun_task(&self, id: &str) -> Result<robroz_contract::RerunTaskResponse, ApiError> {
        let mut guard = self
            .rerunnable_tasks
            .lock()
            .expect("fake rerunnable_tasks lock");
        let entry = guard
            .get_mut(id)
            .ok_or_else(|| ApiError::NotFound("task_not_found".into()))?;
        if !robroz_contract::is_task_rerunnable(entry.0, entry.1) {
            return Err(ApiError::TaskNotRerunnable);
        }
        entry.0 = robroz_contract::TaskState::Queued;
        entry.1 = false;
        entry.2 += 1;
        Ok(robroz_contract::RerunTaskResponse {
            task_id: id.to_string(),
            state: robroz_contract::TaskState::Queued,
            rerun_count: entry.2,
        })
    }

    fn list_routine_proposals(
        &self,
        group_id: &str,
        include_all: bool,
    ) -> Result<robroz_contract::RoutineProposals, ApiError> {
        let proposals = self
            .routine_proposals
            .lock()
            .expect("fake routine_proposals lock")
            .iter()
            .filter(|c| {
                c.group_id == group_id
                    && (include_all || c.status == robroz_contract::RoutineProposalStatus::Pending)
            })
            .cloned()
            .collect();
        Ok(robroz_contract::RoutineProposals { proposals })
    }

    fn create_routine_proposal(
        &self,
        group_id: &str,
        body: &robroz_contract::CreateRoutineProposal,
    ) -> Result<robroz_contract::RoutineProposalCard, ApiError> {
        let mut guard = self
            .routine_proposals
            .lock()
            .expect("fake routine_proposals lock");
        let id = format!("rp-fake-{}", guard.len() + 1);
        let card = robroz_contract::RoutineProposalCard {
            id,
            group_id: group_id.to_string(),
            bot_id: body.bot_id.clone(),
            bot_name: body.bot_id.clone(),
            draft: robroz_contract::RoutineProposalDraft {
                assignee_bot_id: body.assignee_bot_id.clone(),
                cron: body.cron.clone(),
                prompt: body.prompt.clone(),
            },
            status: robroz_contract::RoutineProposalStatus::Pending,
            revision: 1,
            supersedes_card_id: None,
            superseded_by_card_id: None,
            schedule_id: None,
            owner_user_id: Some(FAKE_ME_ID.into()),
            owner_name: Some(FAKE_ME_NAME.into()),
            created_at: chrono::Utc::now().to_rfc3339(),
            answered_at: None,
            expires_at: None,
        };
        guard.push(card.clone());
        Ok(card)
    }

    fn edit_routine_proposal(
        &self,
        id: &str,
        body: &robroz_contract::EditRoutineProposalBody,
    ) -> Result<robroz_contract::RoutineProposalCard, ApiError> {
        let mut guard = self
            .routine_proposals
            .lock()
            .expect("fake routine_proposals lock");
        let card = guard
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| ApiError::NotFound("routine_proposal_not_found".into()))?;
        if card.status == robroz_contract::RoutineProposalStatus::Superseded {
            return Err(ApiError::RoutineProposalStale);
        }
        if card.status != robroz_contract::RoutineProposalStatus::Pending {
            return Err(ApiError::Conflict(
                "routine_proposal_already_answered".into(),
            ));
        }
        if let Some(rev) = body.revision {
            if rev != card.revision {
                return Err(ApiError::RoutineProposalStale);
            }
        }
        let mut changed = false;
        if let Some(cron) = &body.cron {
            card.draft.cron = cron.trim().to_string();
            changed = true;
        }
        if let Some(prompt) = &body.prompt {
            card.draft.prompt = prompt.trim().to_string();
            changed = true;
        }
        if let Some(bot) = &body.assignee_bot_id {
            card.draft.assignee_bot_id = bot.clone();
            changed = true;
        }
        if !changed {
            return Err(ApiError::BadRequest("nothing_to_change".into()));
        }
        card.revision += 1;
        Ok(card.clone())
    }

    fn accept_routine_proposal(
        &self,
        id: &str,
        body: &robroz_contract::AcceptRoutineProposalBody,
    ) -> Result<robroz_contract::AcceptRoutineProposalResponse, ApiError> {
        let mut guard = self
            .routine_proposals
            .lock()
            .expect("fake routine_proposals lock");
        let card = guard
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| ApiError::NotFound("routine_proposal_not_found".into()))?;
        if card.status == robroz_contract::RoutineProposalStatus::Superseded {
            return Err(ApiError::RoutineProposalStale);
        }
        if card.status != robroz_contract::RoutineProposalStatus::Pending {
            return Err(ApiError::Conflict(
                "routine_proposal_already_answered".into(),
            ));
        }
        if let Some(rev) = body.revision {
            if rev != card.revision {
                return Err(ApiError::RoutineProposalStale);
            }
        }
        let sched_id = format!("sch-{}", card.id);
        card.status = robroz_contract::RoutineProposalStatus::Accepted;
        card.schedule_id = Some(sched_id.clone());
        card.answered_at = Some(chrono::Utc::now().to_rfc3339());
        let entry = ScheduleEntry {
            schedule: robroz_contract::Schedule {
                id: sched_id,
                group_id: card.group_id.clone(),
                assignee_bot_id: card.draft.assignee_bot_id.clone(),
                cron: card.draft.cron.clone(),
                prompt: card.draft.prompt.clone(),
                next_run_at: "2026-12-30T09:00:00Z".into(),
                last_task_id: None,
            },
            paused: false,
        };
        self.schedules
            .lock()
            .expect("fake schedules lock")
            .push(entry.clone());
        Ok(robroz_contract::AcceptRoutineProposalResponse {
            proposal: card.clone(),
            schedule: entry,
        })
    }

    fn dismiss_routine_proposal(
        &self,
        id: &str,
    ) -> Result<robroz_contract::RoutineProposalCard, ApiError> {
        let mut guard = self
            .routine_proposals
            .lock()
            .expect("fake routine_proposals lock");
        let card = guard
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| ApiError::NotFound("routine_proposal_not_found".into()))?;
        if card.status == robroz_contract::RoutineProposalStatus::Superseded {
            return Err(ApiError::RoutineProposalStale);
        }
        if card.status != robroz_contract::RoutineProposalStatus::Pending {
            return Err(ApiError::Conflict(
                "routine_proposal_already_answered".into(),
            ));
        }
        card.status = robroz_contract::RoutineProposalStatus::Dismissed;
        card.answered_at = Some(chrono::Utc::now().to_rfc3339());
        Ok(card.clone())
    }

    fn list_triggers(&self, group_id: Option<&str>) -> Result<robroz_contract::Triggers, ApiError> {
        let triggers = self
            .triggers
            .lock()
            .expect("fake triggers lock")
            .iter()
            .filter(|t| group_id.is_none_or(|g| t.group_id == g))
            .cloned()
            .collect();
        Ok(robroz_contract::Triggers { triggers })
    }

    fn create_trigger(
        &self,
        body: &robroz_contract::CreateTrigger,
    ) -> Result<robroz_contract::CreateTriggerResponse, ApiError> {
        // Owner check: only owner of assignee_bot_id may create.
        let bros = self.bros.lock().expect("fake bros lock");
        if let Some(bro) = bros.iter().find(|b| b.id == body.assignee_bot_id) {
            if bro.owner_user_id.as_deref() != Some(FAKE_ME_ID) {
                return Err(ApiError::NotBroOwner { owner: None });
            }
        }
        drop(bros);
        if let Some(qh) = &body.quiet_hours {
            if qh.start == qh.end || qh.start.len() != 5 || qh.end.len() != 5 {
                return Err(ApiError::BadRequest("quiet_hours_invalid".into()));
            }
        }
        let mut guard = self.triggers.lock().expect("fake triggers lock");
        let n = guard.len() + 1;
        let id = format!("trg-fake-{n}");
        let secret = format!("whsec_demo_placeholder_{n:04}_9f3a");
        let trigger = robroz_contract::Trigger {
            id: id.clone(),
            group_id: body.group_id.clone(),
            assignee_bot_id: body.assignee_bot_id.clone(),
            kind: body.kind,
            prompt: body.prompt.clone(),
            name: body.name.clone(),
            schedule_id: body.schedule_id.clone(),
            quiet_hours: body.quiet_hours.clone(),
            enabled: true,
            webhook_path: Some(format!("/api/hooks/{id}")),
            secret_last4: Some("9f3a".into()),
            created_at: chrono::Utc::now().to_rfc3339(),
            last_fired_at: None,
        };
        guard.push(trigger.clone());
        Ok(robroz_contract::CreateTriggerResponse {
            trigger,
            secret: Some(secret),
        })
    }

    fn patch_trigger(
        &self,
        id: &str,
        body: &robroz_contract::PatchTrigger,
    ) -> Result<robroz_contract::Trigger, ApiError> {
        let mut guard = self.triggers.lock().expect("fake triggers lock");
        let trg = guard
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| ApiError::NotFound("trigger_not_found".into()))?;
        let bros = self.bros.lock().expect("fake bros lock");
        if let Some(bro) = bros.iter().find(|b| b.id == trg.assignee_bot_id) {
            if bro.owner_user_id.as_deref() != Some(FAKE_ME_ID) {
                return Err(ApiError::NotBroOwner { owner: None });
            }
        }
        trg.enabled = body.enabled;
        Ok(trg.clone())
    }

    fn delete_trigger(&self, id: &str) -> Result<(), ApiError> {
        let mut guard = self.triggers.lock().expect("fake triggers lock");
        let idx = guard
            .iter()
            .position(|t| t.id == id)
            .ok_or_else(|| ApiError::NotFound("trigger_not_found".into()))?;
        let bros = self.bros.lock().expect("fake bros lock");
        if let Some(bro) = bros.iter().find(|b| b.id == guard[idx].assignee_bot_id) {
            if bro.owner_user_id.as_deref() != Some(FAKE_ME_ID) {
                return Err(ApiError::NotBroOwner { owner: None });
            }
        }
        guard.remove(idx);
        Ok(())
    }

    fn get_group_settings(
        &self,
        group_id: &str,
    ) -> Result<robroz_contract::GroupSettings, ApiError> {
        let map = self
            .group_settings
            .lock()
            .expect("fake group_settings lock");
        Ok(map
            .get(group_id)
            .cloned()
            .unwrap_or_else(|| robroz_contract::GroupSettings::defaults(group_id)))
    }

    fn patch_group_settings(
        &self,
        group_id: &str,
        body: &robroz_contract::PatchGroupSettings,
    ) -> Result<robroz_contract::GroupSettings, ApiError> {
        if self
            .non_creator_groups
            .lock()
            .expect("fake non_creator_groups lock")
            .contains(group_id)
        {
            return Err(ApiError::Status(403, copy_for_code("not_group_creator")));
        }
        if body.instructions.is_none() && body.workdir.is_none() && body.reply_policy.is_none() {
            return Err(ApiError::BadRequest(copy_for_code("nothing_to_change")));
        }
        let mut map = self
            .group_settings
            .lock()
            .expect("fake group_settings lock");
        let entry = map
            .entry(group_id.to_string())
            .or_insert_with(|| robroz_contract::GroupSettings::defaults(group_id));
        if let Some(inst) = &body.instructions {
            match inst.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                None => entry.instructions = None,
                Some(s) => {
                    if s.chars().count() > robroz_contract::GROUP_INSTRUCTIONS_MAX_CHARS {
                        return Err(ApiError::BadRequest(copy_for_code("instruction_too_long")));
                    }
                    entry.instructions = Some(s.to_string());
                }
            }
        }
        if let Some(wd) = &body.workdir {
            match wd.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                None => entry.workdir = None,
                Some(s) => {
                    if !robroz_contract::validate_relative_workdir(s) {
                        return Err(ApiError::GroupWorkdirInvalid);
                    }
                    entry.workdir = Some(s.to_string());
                }
            }
        }
        if let Some(policy) = body.reply_policy {
            entry.reply_policy = policy;
        }
        Ok(entry.clone())
    }

    fn list_draft_cards(
        &self,
        group_id: &str,
        status: Option<robroz_contract::DraftStatus>,
    ) -> Result<robroz_contract::DraftCards, ApiError> {
        let guard = self.drafts.lock().expect("fake drafts lock");
        let drafts = guard
            .iter()
            .filter(|d| d.group_id == group_id && status.is_none_or(|s| d.status == s))
            .cloned()
            .collect();
        Ok(robroz_contract::DraftCards {
            drafts,
            next_cursor: None,
        })
    }

    fn create_draft_card(
        &self,
        group_id: &str,
        body: &robroz_contract::CreateDraft,
    ) -> Result<robroz_contract::DraftCard, ApiError> {
        let recipients: Vec<String> = body
            .recipients
            .iter()
            .map(|r| r.trim().to_string())
            .filter(|r| !r.is_empty())
            .collect();
        let text_body = body.body.trim().to_string();
        if recipients.is_empty() || text_body.is_empty() {
            return Err(ApiError::BadRequest(copy_for_code("need_text")));
        }
        let mut guard = self.drafts.lock().expect("fake drafts lock");
        let id = format!("d-{}", guard.len() + 1);
        let card = robroz_contract::DraftCard {
            id,
            group_id: group_id.to_string(),
            bot_id: body.bot_id.clone(),
            bot_name: body.bot_id.clone(),
            content: robroz_contract::DraftContent {
                channel: body.channel,
                recipients,
                subject: body
                    .subject
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string),
                body: text_body,
            },
            status: robroz_contract::DraftStatus::Pending,
            revision: 1,
            owner_user_id: Some(FAKE_ME_ID.into()),
            owner_name: Some(FAKE_ME_NAME.into()),
            created_at: "2026-12-29T10:00:00Z".into(),
            updated_at: "2026-12-29T10:00:00Z".into(),
            finalized_at: None,
        };
        guard.insert(0, card.clone());
        Ok(card)
    }

    fn patch_draft_card(
        &self,
        id: &str,
        body: &robroz_contract::PatchDraft,
    ) -> Result<robroz_contract::DraftCard, ApiError> {
        let mut guard = self.drafts.lock().expect("fake drafts lock");
        let card = guard
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or(ApiError::DraftNotFound)?;
        if card.owner_user_id.as_deref() != Some(FAKE_ME_ID) {
            return Err(ApiError::NotBroOwner {
                owner: card.owner_name.clone(),
            });
        }
        if card.status.is_final() {
            return Err(ApiError::DraftAlreadyFinalized);
        }
        if body.revision != card.revision {
            return Err(ApiError::DraftStale);
        }
        if body.channel.is_none()
            && body.recipients.is_none()
            && body.subject.is_none()
            && body.body.is_none()
        {
            return Err(ApiError::BadRequest(copy_for_code("nothing_to_change")));
        }
        if let Some(ch) = body.channel {
            card.content.channel = ch;
        }
        if let Some(recs) = &body.recipients {
            let cleaned: Vec<String> = recs
                .iter()
                .map(|r| r.trim().to_string())
                .filter(|r| !r.is_empty())
                .collect();
            if cleaned.is_empty() {
                return Err(ApiError::BadRequest(copy_for_code("need_text")));
            }
            card.content.recipients = cleaned;
        }
        if let Some(subj) = &body.subject {
            card.content.subject = subj
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
        }
        if let Some(b) = &body.body {
            let trimmed = b.trim();
            if trimmed.is_empty() {
                return Err(ApiError::BadRequest(copy_for_code("need_text")));
            }
            card.content.body = trimmed.to_string();
        }
        card.revision += 1;
        card.updated_at = "2026-12-29T10:15:00Z".into();
        Ok(card.clone())
    }

    fn send_draft_card(
        &self,
        id: &str,
        body: &robroz_contract::SendDraftBody,
    ) -> Result<robroz_contract::DraftCard, ApiError> {
        let mut guard = self.drafts.lock().expect("fake drafts lock");
        let card = guard
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or(ApiError::DraftNotFound)?;
        if card.owner_user_id.as_deref() != Some(FAKE_ME_ID) {
            return Err(ApiError::NotBroOwner {
                owner: card.owner_name.clone(),
            });
        }
        if card.status.is_final() {
            return Err(ApiError::DraftAlreadyFinalized);
        }
        if let Some(rev) = body.revision {
            if rev != card.revision {
                return Err(ApiError::DraftStale);
            }
        }
        card.status = robroz_contract::DraftStatus::Sent;
        card.finalized_at = Some("2026-12-29T10:20:00Z".into());
        card.updated_at = "2026-12-29T10:20:00Z".into();
        Ok(card.clone())
    }

    fn discard_draft_card(
        &self,
        id: &str,
        body: &robroz_contract::DiscardDraftBody,
    ) -> Result<robroz_contract::DraftCard, ApiError> {
        let mut guard = self.drafts.lock().expect("fake drafts lock");
        let card = guard
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or(ApiError::DraftNotFound)?;
        if card.owner_user_id.as_deref() != Some(FAKE_ME_ID) {
            return Err(ApiError::NotBroOwner {
                owner: card.owner_name.clone(),
            });
        }
        if card.status.is_final() {
            return Err(ApiError::DraftAlreadyFinalized);
        }
        if let Some(rev) = body.revision {
            if rev != card.revision {
                return Err(ApiError::DraftStale);
            }
        }
        card.status = robroz_contract::DraftStatus::Discarded;
        card.finalized_at = Some("2026-12-29T10:21:00Z".into());
        card.updated_at = "2026-12-29T10:21:00Z".into();
        Ok(card.clone())
    }

    fn get_bro_runtime(
        &self,
        bot_id: &str,
    ) -> Result<robroz_contract::BroRuntimeSettings, ApiError> {
        let bros = self.bros.lock().expect("fake bros lock");
        if !bros.iter().any(|b| b.id == bot_id) {
            return Err(ApiError::NotFound(copy_for_code("bro_not_found")));
        }
        drop(bros);
        let map = self.bro_runtimes.lock().expect("fake bro_runtimes lock");
        let isolation = map.get(bot_id).copied().unwrap_or_default();
        let accept = self
            .bro_delegation_settings
            .lock()
            .expect("fake bro_delegation_settings lock")
            .get(bot_id)
            .copied()
            .unwrap_or(false);
        Ok(robroz_contract::BroRuntimeSettings {
            runtime: robroz_contract::BroRuntime {
                bot_id: bot_id.to_string(),
                isolation,
            },
            accept_delegations_from_others: Some(accept),
        })
    }

    fn patch_bro_runtime(
        &self,
        bot_id: &str,
        body: &robroz_contract::PatchBroRuntime,
    ) -> Result<robroz_contract::BroRuntime, ApiError> {
        let bros = self.bros.lock().expect("fake bros lock");
        let bro = bros
            .iter()
            .find(|b| b.id == bot_id)
            .ok_or_else(|| ApiError::NotFound(copy_for_code("bro_not_found")))?;
        if bro.owner_user_id.as_deref() != Some(FAKE_ME_ID) {
            return Err(ApiError::NotBroOwner { owner: None });
        }
        drop(bros);
        self.bro_runtimes
            .lock()
            .expect("fake bro_runtimes lock")
            .insert(bot_id.to_string(), body.isolation);
        Ok(robroz_contract::BroRuntime {
            bot_id: bot_id.to_string(),
            isolation: body.isolation,
        })
    }

    fn patch_bro_delegation_settings(
        &self,
        bot_id: &str,
        body: &robroz_contract::PatchBroDelegationSettings,
    ) -> Result<robroz_contract::BroDelegationSettings, ApiError> {
        let bros = self.bros.lock().expect("fake bros lock");
        let bro = bros
            .iter()
            .find(|b| b.id == bot_id)
            .ok_or_else(|| ApiError::NotFound(copy_for_code("bro_not_found")))?;
        if bro.owner_user_id.as_deref() != Some(FAKE_ME_ID) {
            return Err(ApiError::NotBroOwner { owner: None });
        }
        drop(bros);
        self.bro_delegation_settings
            .lock()
            .expect("fake bro_delegation_settings lock")
            .insert(bot_id.to_string(), body.accept_delegations_from_others);
        Ok(robroz_contract::BroDelegationSettings {
            bot_id: bot_id.to_string(),
            accept_delegations_from_others: body.accept_delegations_from_others,
        })
    }

    fn list_task_delegations(
        &self,
        task_id: &str,
    ) -> Result<robroz_contract::Delegations, ApiError> {
        let list = self
            .delegations
            .lock()
            .expect("fake delegations lock")
            .iter()
            .filter(|d| d.parent_task_id == task_id)
            .cloned()
            .collect();
        Ok(robroz_contract::Delegations { delegations: list })
    }

    fn create_task_delegation(
        &self,
        task_id: &str,
        body: &robroz_contract::CreateDelegation,
    ) -> Result<robroz_contract::Delegation, ApiError> {
        if body.prompt.chars().count() > robroz_contract::DELEGATION_PROMPT_MAX {
            return Err(ApiError::DelegationPromptTooLong);
        }
        let mut list = self.delegations.lock().expect("fake delegations lock");
        let child_id = format!("t-del-{}", list.len() + 1);
        let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let d = robroz_contract::Delegation {
            id: format!("delegation:{child_id}"),
            parent_task_id: task_id.to_string(),
            from_bot_id: "bot-ada".to_string(),
            to_bot_id: body.to_bot_id.clone(),
            task_id: child_id,
            state: robroz_contract::TaskState::Queued,
            brief: robroz_contract::delegation_brief(&body.prompt),
            depth: 1,
            created_at: now.clone(),
            updated_at: now,
        };
        list.push(d.clone());
        Ok(d)
    }

    fn list_users(&self) -> Result<robroz_contract::Users, ApiError> {
        if *self
            .admin_forbidden
            .lock()
            .expect("fake admin_forbidden lock")
        {
            return Err(ApiError::NotAdmin);
        }
        let users = self.users.lock().expect("fake users lock").clone();
        Ok(robroz_contract::Users { users })
    }

    fn create_user(
        &self,
        body: &robroz_contract::CreateUser,
    ) -> Result<robroz_contract::User, ApiError> {
        if *self
            .admin_forbidden
            .lock()
            .expect("fake admin_forbidden lock")
        {
            return Err(ApiError::NotAdmin);
        }
        let name = body.name.trim();
        if name.is_empty() {
            return Err(ApiError::BadRequest(copy_for_code("need_text")));
        }
        if name.chars().count() > robroz_contract::USER_NAME_MAX_CHARS {
            return Err(ApiError::BadRequest(copy_for_code("name_too_long")));
        }
        let mut users = self.users.lock().expect("fake users lock");
        if users.iter().any(|u| u.name == name) {
            return Err(ApiError::UserNameTaken);
        }
        let user = robroz_contract::User {
            id: format!("u-fake-{}", users.len() + 1),
            name: name.to_string(),
            role: body.role.unwrap_or(robroz_contract::UserRole::Member),
            created_at: "2026-12-30T00:00:00Z".into(),
        };
        users.push(user.clone());
        Ok(user)
    }

    fn list_user_tokens(&self, user_id: &str) -> Result<robroz_contract::UserTokens, ApiError> {
        if *self
            .admin_forbidden
            .lock()
            .expect("fake admin_forbidden lock")
        {
            return Err(ApiError::NotAdmin);
        }
        let users = self.users.lock().expect("fake users lock");
        if !users.iter().any(|u| u.id == user_id) {
            return Err(ApiError::UserNotFound);
        }
        drop(users);
        let tokens = self.user_tokens.lock().expect("fake user_tokens lock");
        let list = tokens
            .iter()
            .filter(|t| t.user_id == user_id)
            .cloned()
            .collect();
        Ok(robroz_contract::UserTokens { tokens: list })
    }

    fn create_user_token(
        &self,
        user_id: &str,
        body: &robroz_contract::CreateUserToken,
    ) -> Result<robroz_contract::CreatedUserToken, ApiError> {
        if *self
            .admin_forbidden
            .lock()
            .expect("fake admin_forbidden lock")
        {
            return Err(ApiError::NotAdmin);
        }
        let users = self.users.lock().expect("fake users lock");
        if !users.iter().any(|u| u.id == user_id) {
            return Err(ApiError::UserNotFound);
        }
        drop(users);
        let label = body
            .label
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if label
            .as_deref()
            .is_some_and(|l| l.chars().count() > robroz_contract::USER_TOKEN_LABEL_MAX_CHARS)
        {
            return Err(ApiError::BadRequest(copy_for_code("bad_request")));
        }
        let mut tokens = self.user_tokens.lock().expect("fake user_tokens lock");
        let seq = tokens.len() + 1;
        // Obviously fake token for offline/screenshot mode only (never realistic).
        let fake_token = format!("rbzu_FAKE_DO_NOT_USE_DEMO_{seq:04}");
        let last4 = fake_token
            .chars()
            .rev()
            .take(4)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let meta = robroz_contract::UserToken {
            id: format!("tok-fake-{seq}"),
            user_id: user_id.to_string(),
            label,
            last4,
            created_at: "2026-12-30T00:05:00Z".into(),
            expires_at: body.expires_at.clone(),
            last_used_at: None,
            revoked_at: None,
        };
        tokens.insert(0, meta.clone());
        Ok(robroz_contract::CreatedUserToken {
            meta,
            token: fake_token,
        })
    }

    fn revoke_token(&self, token_id: &str) -> Result<(), ApiError> {
        if *self
            .admin_forbidden
            .lock()
            .expect("fake admin_forbidden lock")
        {
            return Err(ApiError::NotAdmin);
        }
        let mut tokens = self.user_tokens.lock().expect("fake user_tokens lock");
        let tok = tokens
            .iter_mut()
            .find(|t| t.id == token_id)
            .ok_or(ApiError::TokenNotFound)?;
        if tok.revoked_at.is_none() {
            tok.revoked_at = Some("2026-12-30T00:10:00Z".into());
        }
        Ok(())
    }

    fn list_my_tokens(&self) -> Result<robroz_contract::UserTokens, ApiError> {
        if std::env::var("ROBROZ_FAKE_NO_USER_RECORD").as_deref() == Ok("1") {
            return Err(ApiError::NotTokenOwner);
        }
        let tokens = self.user_tokens.lock().expect("fake user_tokens lock");
        let list = tokens
            .iter()
            .filter(|t| t.user_id == FAKE_ME_ID)
            .cloned()
            .collect();
        Ok(robroz_contract::UserTokens { tokens: list })
    }

    fn create_my_token(
        &self,
        body: &robroz_contract::CreateMyToken,
    ) -> Result<robroz_contract::CreatedUserToken, ApiError> {
        if std::env::var("ROBROZ_FAKE_NO_USER_RECORD").as_deref() == Ok("1") {
            return Err(ApiError::NotTokenOwner);
        }
        let active = {
            let tokens = self.user_tokens.lock().expect("fake user_tokens lock");
            tokens
                .iter()
                .filter(|t| t.user_id == FAKE_ME_ID && t.revoked_at.is_none())
                .count()
        };
        if robroz_contract::self_token_limit_reached(active) {
            return Err(ApiError::TokenLimitReached);
        }
        let admin_body = robroz_contract::CreateUserToken {
            label: body.label.clone(),
            expires_at: body.expires_at.clone(),
        };
        self.create_user_token(FAKE_ME_ID, &admin_body)
    }

    fn configured_token_last4(&self) -> Option<String> {
        Some("9f2a".into())
    }
    fn bro_detail(&self, bot_id: &str) -> Result<robroz_contract::BroDetail, ApiError> {
        let bro = self
            .bros
            .lock()
            .expect("fake bros lock")
            .iter()
            .find(|b| b.id == bot_id)
            .cloned()
            .ok_or_else(|| ApiError::NotFound(copy_for_code("bro_not_found")))?;
        let description = self
            .bro_descriptions
            .lock()
            .expect("fake desc")
            .get(bot_id)
            .cloned();
        let paused = self
            .bro_paused
            .lock()
            .expect("fake paused")
            .contains(bot_id);
        let runtime = self
            .bro_runtimes
            .lock()
            .expect("fake rt")
            .get(bot_id)
            .copied()
            .unwrap_or_default();
        let pref = self
            .bro_prefs
            .lock()
            .expect("fake prefs")
            .get(bot_id)
            .cloned();
        let routine_count = self
            .schedules
            .lock()
            .expect("fake sched")
            .iter()
            .filter(|s| s.schedule.assignee_bot_id == bot_id)
            .count() as u64;
        let groups = vec![
            robroz_contract::BroGroup {
                id: format!("dm-{bot_id}"),
                name: bro.name.clone(),
                dm: true,
            },
            robroz_contract::BroGroup {
                id: "g-demo".into(),
                name: "进度".into(),
                dm: false,
            },
        ];
        Ok(robroz_contract::BroDetail {
            bro,
            description,
            paused,
            paused_at: paused.then(|| "2026-12-30T00:00:00Z".into()),
            groups,
            routine_count,
            runtime,
            pinned: pref.as_ref().is_some_and(|p| p.pinned),
            hidden: pref.as_ref().is_some_and(|p| p.hidden),
        })
    }
    fn patch_bro_profile(
        &self,
        bot_id: &str,
        body: &robroz_contract::PatchBroProfile,
    ) -> Result<robroz_contract::BroDetail, ApiError> {
        if let Some(desc) = &body.description {
            let norm = robroz_contract::normalize_bro_description(Some(desc.clone()))
                .map_err(|_| ApiError::BroDescriptionTooLong)?;
            let mut descs = self.bro_descriptions.lock().expect("fake desc");
            match norm {
                Some(Some(text)) => {
                    descs.insert(bot_id.to_string(), text);
                }
                Some(None) => {
                    descs.remove(bot_id);
                }
                None => {}
            }
        }
        if let Some(name) = &body.name {
            if let Some(b) = self
                .bros
                .lock()
                .expect("fake bros")
                .iter_mut()
                .find(|b| b.id == bot_id)
            {
                b.name = name.clone();
            }
        }
        self.bro_detail(bot_id)
    }
    fn bros_prefs(&self) -> Result<robroz_contract::BroPrefsList, ApiError> {
        let bros = self.bros.lock().expect("fake bros");
        let prefs = self.bro_prefs.lock().expect("fake prefs");
        let list = bros
            .iter()
            .map(|b| {
                let p = prefs.get(&b.id);
                robroz_contract::BroPrefsEntry {
                    bro_id: b.id.clone(),
                    pinned: p.is_some_and(|x| x.pinned),
                    hidden: p.is_some_and(|x| x.hidden),
                }
            })
            .collect();
        Ok(robroz_contract::BroPrefsList { prefs: list })
    }
    fn patch_bro_prefs(
        &self,
        bot_id: &str,
        body: &robroz_contract::PatchBroPrefs,
    ) -> Result<robroz_contract::BroPrefs, ApiError> {
        let mut prefs = self.bro_prefs.lock().expect("fake prefs");
        let cur = prefs
            .get(bot_id)
            .cloned()
            .unwrap_or(robroz_contract::BroPrefs {
                bot_id: bot_id.to_string(),
                pinned: false,
                hidden: false,
            });
        let next = cur.apply(*body);
        prefs.insert(bot_id.to_string(), next.clone());
        Ok(next)
    }
    fn pause_bro(&self, bot_id: &str) -> Result<(), ApiError> {
        self.bro_paused
            .lock()
            .expect("fake paused")
            .insert(bot_id.to_string());
        Ok(())
    }
    fn resume_bro(&self, bot_id: &str) -> Result<(), ApiError> {
        self.bro_paused.lock().expect("fake paused").remove(bot_id);
        Ok(())
    }
    fn pause_all_bros(&self) -> Result<(), ApiError> {
        let bros = self.bros.lock().expect("fake bros");
        let mut paused = self.bro_paused.lock().expect("fake paused");
        for b in bros.iter() {
            if b.owner_user_id.as_deref() == Some(FAKE_ME_ID) {
                paused.insert(b.id.clone());
            }
        }
        Ok(())
    }
    fn resume_all_bros(&self) -> Result<(), ApiError> {
        self.bro_paused.lock().expect("fake paused").clear();
        Ok(())
    }
    fn copy_bro(&self, bot_id: &str) -> Result<robroz_contract::BroDetail, ApiError> {
        let mut bros = self.bros.lock().expect("fake bros");
        let orig = bros
            .iter()
            .find(|b| b.id == bot_id)
            .cloned()
            .ok_or_else(|| ApiError::NotFound(copy_for_code("bro_not_found")))?;
        let taken: Vec<String> = bros.iter().map(|b| b.name.clone()).collect();
        let name = robroz_contract::copied_bro_name(&orig.name, taken.iter().map(String::as_str));
        let new_id = format!("{bot_id}-copy-{}", bros.len() + 1);
        bros.push(Bro {
            id: new_id.clone(),
            name,
            dm_group_id: Some(format!("dm-{new_id}")),
            owner_user_id: Some(FAKE_ME_ID.into()),
            avatar: orig.avatar,
        });
        drop(bros);
        let desc = self
            .bro_descriptions
            .lock()
            .expect("fake desc")
            .get(bot_id)
            .cloned();
        if let Some(desc) = desc {
            self.bro_descriptions
                .lock()
                .expect("fake desc")
                .insert(new_id.clone(), desc);
        }
        self.bro_detail(&new_id)
    }
    fn delete_bro(&self, bot_id: &str) -> Result<(), ApiError> {
        self.bros
            .lock()
            .expect("fake bros")
            .retain(|b| b.id != bot_id);
        Ok(())
    }
}

fn fake_mcp_tools() -> Vec<McpTool> {
    vec![
        McpTool {
            name: "ping".into(),
            description: Some("Check the server is up".into()),
            needs_approval: false,
        },
        McpTool {
            name: "write_note".into(),
            description: None,
            needs_approval: true,
        },
    ]
}

fn fake_mcp_from_save(save: &McpSave, id: String, now: String) -> McpServer {
    use robroz_contract::McpSecretPublic;
    let secrets = save
        .secrets
        .iter()
        .filter_map(|s| match &s.key {
            Some(None) => None,
            Some(Some(k)) => Some(McpSecretPublic {
                name: s.name.clone(),
                placement: s.placement,
                has_key: true,
                key_last4: last4(k),
            }),
            None => Some(McpSecretPublic {
                name: s.name.clone(),
                placement: s.placement,
                has_key: false,
                key_last4: None,
            }),
        })
        .collect();
    McpServer {
        id,
        name: save.name.clone(),
        transport: save.transport.as_str().into(),
        command: save.command.clone(),
        args: save.args.clone(),
        url: save.url.clone(),
        secrets,
        enabled: true,
        tool_count: None,
        created_at: now.clone(),
        updated_at: now,
        command_approved: if save.transport.as_str() == "stdio" {
            Some(false)
        } else {
            None
        },
        command_approved_at: None,
    }
}

fn fake_mcp_unapproved(s: &McpServer) -> Option<ApiError> {
    if s.transport.eq_ignore_ascii_case("stdio") && s.command_approved != Some(true) {
        Some(ApiError::CommandNotApproved(McpCommandNotApproved::new(
            s.command.clone().unwrap_or_default(),
            s.args.clone().unwrap_or_default(),
        )))
    } else {
        None
    }
}

fn last4(value: &str) -> Option<String> {
    if value.is_empty() {
        return None;
    }
    let n = value.chars().count();
    Some(value.chars().skip(n.saturating_sub(4)).collect())
}

struct FakeRuleApproval {
    id: String,
    text: String,
    delete_id: Option<String>,
    decided: bool,
    created_at: String,
}

fn decide_fake_review_rule(
    api: &FakeApi,
    id: &str,
    approve: bool,
) -> Result<Option<(Event, Option<ApprovalExtras>)>, ApiError> {
    let mut pending = api.pending_review.lock().expect("fake pending review lock");
    let Some(idx) = pending.iter().position(|p| p.id == id) else {
        return Ok(None);
    };
    if pending[idx].decided {
        return Err(ApiError::Conflict(review_rules::ALREADY_ANSWERED.into()));
    }
    pending[idx].decided = true;
    let text = pending[idx].text.clone();
    let delete_id = pending[idx].delete_id.clone();
    drop(pending);
    if approve {
        let mut rules = api.review_rules.lock().expect("fake review rules lock");
        if let Some(del) = &delete_id {
            rules.retain(|r| &r.id != del);
        } else {
            let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
            rules.push(review_rules::Rule {
                id: format!("r-{}", uuid_ish()),
                text: text.clone(),
                created_at: now,
            });
        }
    }
    let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    Ok(Some((
        fake_review_event(id, &text, delete_id.is_some(), &now, Some(approve)),
        None,
    )))
}

fn fake_review_event(
    id: &str,
    text: &str,
    delete: bool,
    now: &str,
    approve: Option<bool>,
) -> Event {
    let expires = chrono::Utc::now() + chrono::Duration::seconds(86_400);
    Event::Approval {
        status: None,
        expired_at: None,
        expire_cause: None,
        reason_code: None,
        subject: None,
        summary_kind: None,
        id: id.to_string(),
        bot_id: SETTINGS_APPROVAL_BOT_ID.into(),
        bot_name: SETTINGS_APPROVAL_BOT_NAME.into(),
        action: if delete {
            ApprovalAction::RuleDelete
        } else {
            ApprovalAction::RuleAdd
        },
        summary: text.to_string(),
        path: None,
        decision: approve.map(|ok| {
            if ok {
                ApprovalDecision::Approved
            } else {
                ApprovalDecision::Denied
            }
        }),
        created_at: now.to_string(),
        answered_at: approve.map(|_| now.to_string()),
        answered_by: approve.map(|_| "我".into()),
        task_id: None,
        mcp_server: None,
        mcp_tool: None,
        reason: None,
        expires_at: Some(expires.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
        owner_name: None,
        owner_user_id: None,
    }
}

/// Unique-enough id for fake echoes.
fn uuid_ish() -> u128 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    nanos ^ u128::from(N.fetch_add(1, Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_403_is_told_apart_by_code_and_reason() {
        let body = |reason: &str| {
            format!(
                r#"{{"error":"x","code":"approval_forbidden","reason":"{reason}","ownerName":"Lin"}}"#
            )
        };
        assert_eq!(
            coded_error(&body("not_owner")).map(|e| e.note()),
            Some(Note::OnlyOwner(Some("Lin".into())))
        );
        for settled in ["decided", "expired"] {
            assert_eq!(
                coded_error(&body(settled)).map(|e| e.note()),
                Some(Note::Settled)
            );
        }
        // Any other code, or not JSON: left to the HTTP-status mapping.
        assert!(coded_error(r#"{"error":"x","code":"other"}"#).is_none());
        assert!(coded_error("nope").is_none());
        // No owner name: the note's copy falls back to "its owner".
        let none = r#"{"error":"x","code":"approval_forbidden","reason":"not_owner"}"#;
        assert_eq!(
            coded_error(none).map(|e| e.note()),
            Some(Note::OnlyOwner(None))
        );
        assert_eq!(
            Note::OnlyOwner(None).text(),
            "Only its owner can approve this."
        );
    }

    #[test]
    fn a_coded_error_never_shows_the_host_message() {
        let not_owner =
            r#"{"error":"只有这个 bro 的主人能这样做","code":"not_bro_owner","ownerName":"Lin"}"#;
        match coded_error(not_owner) {
            Some(ApiError::NotBroOwner { owner }) => {
                assert_eq!(owner.as_deref(), Some("Lin"));
                assert_eq!(
                    ApiError::NotBroOwner { owner }.reason(),
                    "Only Lin can change this bro."
                );
            }
            other => panic!("{other:?}"),
        }
        let missing = r#"{"error":"只有这个 bro 的主人能这样做","code":"not_bro_owner"}"#;
        assert_eq!(
            coded_error(missing).map(|e| e.reason()).as_deref(),
            Some("Only its owner can change this bro.")
        );
        let token = r#"{"error":"缺少或错误的令牌","code":"token_rejected"}"#;
        match coded_error(token) {
            Some(ApiError::TokenRejected) => {
                assert_eq!(
                    ApiError::TokenRejected.reason(),
                    "The host rejected the token. Check ROBROZ_TOKEN."
                );
                assert!(!ApiError::TokenRejected.reason().contains("令牌"));
            }
            other => panic!("{other:?}"),
        }
        let other = r#"{"error":"这句主机文案绝不能出现","code":"group_not_found"}"#;
        assert!(
            coded_error(other).is_none(),
            "ordinary codes stay on the HTTP variant"
        );
        assert_eq!(error_code(other).as_deref(), Some("group_not_found"));
        assert_eq!(copy_for_code("group_not_found"), "Group not found");
        assert!(!copy_for_code("group_not_found").contains("绝不能"));
        assert_eq!(copy_for_code("no_such_code"), "The request failed.");
        assert!(!copy_for_code("no_such_code").contains("主机"));
        assert!(coded_error("not json").is_none());
        assert!(coded_error(r#"{"error":"x"}"#).is_none());
    }

    #[test]
    fn the_fake_api_signs_in_as_the_fake_owner() {
        let me = FakeApi::new(Vec::new()).me().unwrap();
        assert_eq!(me.id, FAKE_ME_ID);
    }

    use super::*;

    #[test]
    fn paths_follow_backend_and_spec() {
        assert_eq!(paths::answer_choice("c1"), "/api/choices/c1/answer");
        assert_eq!(paths::group_schedules("g1"), "/api/groups/g1/schedules");
        assert_eq!(paths::schedule("s1"), "/api/schedules/s1");
        assert_eq!(
            paths::approval_decision("a1", true),
            "/api/approvals/a1/approve"
        );
        assert_eq!(
            paths::approval_decision("a1", false),
            "/api/approvals/a1/deny"
        );
        assert_eq!(paths::send_draft("d1"), "/api/cards/d1/send");
        assert_eq!(paths::SKILLS, "/api/skills");
        assert_eq!(paths::skill("weekly-report"), "/api/skills/weekly-report");
        assert_eq!(
            paths::group_skill("g1", "weekly-report"),
            "/api/groups/g1/skills/weekly-report"
        );
        assert_eq!(paths::group_skills("g1"), "/api/groups/g1/skills");
        assert_eq!(paths::MCP_SERVERS, "/api/mcp/servers");
        assert_eq!(paths::mcp_server("s1"), "/api/mcp/servers/s1");
        assert_eq!(paths::mcp_tools("s1"), "/api/mcp/servers/s1/tools");
        assert_eq!(paths::mcp_test("s1"), "/api/mcp/servers/s1/test");
        assert_eq!(
            paths::mcp_approve_command("s1"),
            "/api/mcp/servers/s1/approve-command"
        );
        assert_eq!(paths::group_mcp("g1"), "/api/groups/g1/mcp");
        assert_eq!(paths::group_mcp_server("g1", "s1"), "/api/groups/g1/mcp/s1");
        assert_eq!(paths::UNREAD, "/api/unread");
        assert_eq!(paths::mark_read("g1"), "/api/groups/g1/read");
        assert_eq!(paths::BROS, "/api/bros");
        assert_eq!(paths::say("g1"), "/api/groups/g1/say");
        assert_eq!(paths::bro("b1"), "/api/bros/b1");
        assert_eq!(bodies::rename("Ada"), r#"{"name":"Ada"}"#);
        assert_eq!(paths::SEARCH_SETTINGS, "/api/settings/search");
        assert_eq!(paths::SEARCH_TEST, "/api/settings/search/test");

        assert_eq!(paths::REVIEW_RULES, "/api/settings/review-rules");
        assert_eq!(
            paths::REVIEW_RULES_PENDING,
            "/api/settings/review-rules/pending"
        );
        assert_eq!(paths::review_rule("r1"), "/api/settings/review-rules/r1");
        assert_eq!(paths::approval("apr-1"), "/api/approvals/apr-1");
        assert_eq!(paths::MODEL_SETTINGS, "/api/settings/model");
        assert_eq!(paths::MODEL_TEST, "/api/settings/model/test");
    }

    #[test]
    fn review_rules_decode_and_approval_id() {
        let rules = decode_review_rules(
            r#"{"rules":[{"id":"r1","text":"允许发周报","createdAt":"2026-11-20T08:00:00Z"}]}"#,
        )
        .unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].id, "r1");
        assert_eq!(rules[0].text, "允许发周报");
        assert_eq!(rules[0].created_at, "2026-11-20T08:00:00Z");
        assert_eq!(
            decode_approval_id(r#"{"approvalId":"apr-1"}"#).unwrap(),
            "apr-1"
        );
        assert!(decode_approval_id(r#"{"id":"apr-1"}"#).is_err());
        assert!(
            decode_review_rules(r#"[{"id":"r1","text":"允许发周报"}]"#).is_err(),
            "bare array is not the contract wrapper"
        );
    }

    #[test]
    fn fake_review_rules_confirm_then_apply() {
        let api = FakeApi::new(Vec::new()).with_review_rules(vec![review_rules::Rule {
            id: "r1".into(),
            text: "允许发周报".into(),
            created_at: "2026-11-20T08:00:00Z".into(),
        }]);
        assert_eq!(api.review_rules().unwrap().len(), 1);

        let add_id = api.propose_review_rule("允许合并 CI 全绿的 PR").unwrap();
        assert!(add_id.starts_with("apr-add-"));
        assert_eq!(
            api.review_rules().unwrap().len(),
            1,
            "unconfirmed add stays off the list"
        );

        let event = api.approval(&add_id).unwrap();
        assert!(event_decode::is_settings_approval(&event));
        assert!(matches!(
            event,
            Event::Approval {
                action: ApprovalAction::RuleAdd,
                bot_id,
                task_id: None,
                ..
            } if bot_id == SETTINGS_APPROVAL_BOT_ID
        ));

        let (event, extras) = api.decide(&add_id, true).unwrap().unwrap();
        assert!(extras.is_none());
        assert!(matches!(
            event,
            Event::Approval {
                decision: Some(ApprovalDecision::Approved),
                action: ApprovalAction::RuleAdd,
                ..
            }
        ));
        let rules = api.review_rules().unwrap();
        assert_eq!(rules.len(), 2);
        assert!(api.pending_review_rules().unwrap().is_empty());
        assert!(rules.iter().any(|r| r.text == "允许合并 CI 全绿的 PR"));
        assert!(matches!(
            api.decide(&add_id, true),
            Err(ApiError::Conflict(_))
        ));

        let del_id = api.propose_delete_review_rule("r1").unwrap();
        assert_eq!(api.review_rules().unwrap().len(), 2);
        api.decide(&del_id, false).unwrap();
        assert_eq!(
            api.review_rules().unwrap().len(),
            2,
            "denied delete leaves the rule"
        );
        let del_id = api.propose_delete_review_rule("r1").unwrap();
        api.decide(&del_id, true).unwrap();
        let rules = api.review_rules().unwrap();
        assert_eq!(rules.len(), 1);
        assert!(!rules.iter().any(|r| r.id == "r1"));

        assert!(matches!(
            api.propose_review_rule(&"字".repeat(review_rules::REVIEW_RULE_MAX + 1)),
            Err(ApiError::BadRequest(msg)) if msg == review_rules::too_long_note(1)
        ));
    }

    #[test]
    fn search_source_env_settings_or_absent() {
        let env = decode_search(
            r#"{"provider":"brave","url":null,"hasKey":true,"keyLast4":"XXXX","source":"env"}"#,
        )
        .unwrap();
        assert_eq!(env.source, Some(search::Source::Env));
        assert_eq!(env.provider, Some(search::Provider::Brave));
        assert_eq!(env.key_last4.as_deref(), Some("XXXX"));
        let saved = decode_search(
            r#"{"provider":"searxng","url":"http://s","hasKey":false,"keyLast4":null,"source":"settings"}"#,
        )
        .unwrap();
        assert_eq!(saved.source, Some(search::Source::Settings));
        // Today's host (#76): no `source` at all, so no label.
        let old =
            decode_search(r#"{"provider":"brave","url":null,"hasKey":true,"keyLast4":"XXXX"}"#)
                .unwrap();
        assert_eq!(old.source, None);
        let none = decode_search(r#"{"provider":null,"url":null,"hasKey":false,"keyLast4":null}"#)
            .unwrap();
        assert_eq!(none, search::Current::default());
    }

    #[test]
    fn search_put_body_key_rules() {
        use search::{Provider, Put};
        let p = |key| {
            search_body::put(&Put {
                provider: Provider::Brave,
                url: None,
                key,
                clear: false,
            })
        };
        assert_eq!(p(None), r#"{"provider":"brave"}"#);
        assert_eq!(p(Some(None)), r#"{"key":null,"provider":"brave"}"#);
        assert_eq!(
            p(Some(Some("k1".into()))),
            r#"{"key":"k1","provider":"brave"}"#
        );
        let sx = search_body::put(&Put {
            provider: Provider::Searxng,
            url: Some("http://s".into()),
            key: None,
            clear: false,
        });
        assert_eq!(sx, r#"{"provider":"searxng","url":"http://s"}"#);
        assert_eq!(
            search_body::put(&Put::clear()),
            r#"{"key":null,"provider":null,"url":null}"#
        );
    }

    #[test]
    fn model_source_env_settings_or_absent() {
        let env = decode_model(
            r#"{"baseUrl":"https://generativelanguage.googleapis.com/v1beta/openai","model":"gemini-3.8-flash","hasKey":true,"keyLast4":"ABCD","source":"env"}"#,
        )
        .unwrap();
        assert_eq!(env.source, Some(model_page::Source::Env));
        assert_eq!(
            env.base_url.as_deref(),
            Some("https://generativelanguage.googleapis.com/v1beta/openai")
        );
        assert_eq!(env.model.as_deref(), Some("gemini-3.8-flash"));
        assert_eq!(env.key_last4.as_deref(), Some("ABCD"));
        let saved = decode_model(
            r#"{"baseUrl":"http://localhost:11434/v1","model":"llama3.2","hasKey":true,"keyLast4":"lama","source":"settings"}"#,
        )
        .unwrap();
        assert_eq!(saved.source, Some(model_page::Source::Settings));
        let old = decode_model(
            r#"{"baseUrl":"http://localhost:11434/v1","model":"llama3.2","hasKey":false,"keyLast4":null}"#,
        )
        .unwrap();
        assert_eq!(old.source, None);
        let none = decode_model(r#"{"baseUrl":null,"model":null,"hasKey":false,"keyLast4":null}"#)
            .unwrap();
        assert_eq!(none, model_page::Current::default());
    }

    #[test]
    fn model_put_body_key_rules() {
        use model_page::Put;
        let p = |key| {
            model_body::put(&Put {
                base_url: Some(Some("https://api.groq.com/openai/v1".into())),
                model: Some(Some("llama".into())),
                key,
            })
        };
        assert_eq!(
            p(None),
            r#"{"baseUrl":"https://api.groq.com/openai/v1","model":"llama"}"#
        );
        assert_eq!(
            p(Some(None)),
            r#"{"baseUrl":"https://api.groq.com/openai/v1","key":null,"model":"llama"}"#
        );
        assert_eq!(
            p(Some(Some("k1".into()))),
            r#"{"baseUrl":"https://api.groq.com/openai/v1","key":"k1","model":"llama"}"#
        );
        assert_eq!(
            model_body::put(&Put {
                base_url: None,
                model: None,
                key: Some(None)
            }),
            r#"{"key":null}"#
        );
    }

    #[test]
    fn fake_model_put_and_test() {
        let api = FakeApi::new(Vec::new());
        assert_eq!(
            api.model_settings().unwrap(),
            model_page::Current::default()
        );
        assert_eq!(
            api.test_model().unwrap(),
            (false, Some(model_page::NOT_SET.into()))
        );
        let saved = api
            .put_model(&model_page::Put {
                base_url: Some(Some("https://api.groq.com/openai/v1/".into())),
                model: Some(Some("llama-3.1-8b-instant".into())),
                key: Some(Some("gsk_xxxx".into())),
            })
            .unwrap();
        assert_eq!(
            saved.base_url.as_deref(),
            Some("https://api.groq.com/openai/v1")
        );
        assert_eq!(saved.key_last4.as_deref(), Some("xxxx"));
        assert_eq!(saved.source, Some(model_page::Source::Settings));
        assert_eq!(api.test_model().unwrap(), (true, None));
        let cleared_key = api
            .put_model(&model_page::Put {
                base_url: None,
                model: None,
                key: Some(None),
            })
            .unwrap();
        assert!(!cleared_key.has_key);
        assert_eq!(
            api.test_model().unwrap(),
            (true, None),
            "url + model is enough; key is optional"
        );
        let without_key = api
            .put_model(&model_page::Put {
                base_url: Some(Some("http://localhost:11434/v1".into())),
                model: Some(Some("llama3.2".into())),
                key: None,
            })
            .unwrap();
        assert!(!without_key.has_key);
        assert_eq!(api.test_model().unwrap(), (true, None));
        assert!(matches!(
            api.put_model(&model_page::Put {
                base_url: Some(Some("not-a-url".into())),
                model: None,
                key: None,
            }),
            Err(ApiError::BadRequest(m)) if m == model_page::BAD_URL
        ));
        let seeded = FakeApi::new(Vec::new()).with_model(model_page::Current {
            base_url: Some("https://api.groq.com/openai/v1".into()),
            model: Some("llama".into()),
            has_key: true,
            key_last4: Some("SEED".into()),
            source: Some(model_page::Source::Env),
        });
        let cur = seeded.model_settings().unwrap();
        assert_eq!(cur.key_last4.as_deref(), Some("SEED"));
        assert_eq!(cur.source, Some(model_page::Source::Env));
    }

    #[test]
    fn bodies() {
        assert_eq!(
            bodies::answer(&["cargo".into()], None),
            r#"{"choice":["cargo"]}"#
        );
        assert_eq!(
            bodies::answer(&["cargo".into()], Some("Mac")),
            r#"{"choice":["cargo"],"answeredBy":"Mac"}"#
        );
        assert_eq!(bodies::decision(None), None);
        assert_eq!(
            bodies::decision(Some("Mac")).as_deref(),
            Some(r#"{"answeredBy":"Mac"}"#)
        );
        assert_eq!(
            bodies::answer(&["a".into(), "b".into()], None),
            r#"{"choice":["a","b"]}"#
        );
        assert_eq!(bodies::paused(false), r#"{"paused":false}"#);
    }

    #[test]
    fn fake_say_routes_like_the_host() {
        let bro = |id: &str, name: &str| Bro {
            avatar: None,
            id: id.into(),
            name: name.into(),
            dm_group_id: Some(format!("dm-{id}")),
            owner_user_id: None,
        };
        let api = FakeApi::new(Vec::new())
            .with_chats(Vec::new(), vec![bro("b1", "bro"), bro("b2", "bro 2")]);
        let said = api.say("dm-b1", " 整理周报 ").unwrap();
        assert_eq!(said.message.body, "整理周报");
        let task = said.task.unwrap();
        assert_eq!(
            (task.assignee_bot_id.as_str(), task.prompt.as_str()),
            ("b1", "整理周报")
        );
        let task = api.say("g1", "@bro 2 写 README").unwrap().task.unwrap();
        assert_eq!(
            (task.assignee_bot_id.as_str(), task.prompt.as_str()),
            ("b2", "写 README")
        );
        assert_eq!(api.say("g1", "大家早").unwrap().task, None);
        assert!(matches!(api.say("g1", "  "), Err(ApiError::BadRequest(_))));
    }

    #[test]
    fn memory_refusal_codes_become_typed_errors() {
        use robroz_ui::cards::about::Refusal;
        for (code, want) in [
            ("profile_memory_full", Refusal::ProfileFull),
            ("profile_scope_kind", Refusal::ProfileScopeKind),
            ("memory_too_long", Refusal::TooLong),
        ] {
            let body = format!(r#"{{"error":"主机原文","code":"{code}"}}"#);
            assert!(
                matches!(coded_error(&body), Some(ApiError::MemoryRefused(r)) if r == want),
                "{code}"
            );
        }
        assert!(coded_error(r#"{"error":"x","code":"bad_scope"}"#).is_none());
    }

    #[test]
    fn fake_host_refuses_like_the_real_one() {
        use robroz_ui::cards::about::Refusal;
        let api = FakeApi::new(Vec::new());
        let refused = |r: Result<Memory, ApiError>| match r {
            Err(ApiError::MemoryRefused(why)) => Some(why),
            _ => None,
        };
        assert_eq!(
            refused(api.create_memory("user", MemoryKind::Habit, "x")),
            Some(Refusal::ProfileScopeKind)
        );
        assert_eq!(
            refused(api.create_memory("shared", MemoryKind::Habit, &"字".repeat(2001))),
            Some(Refusal::TooLong)
        );
        assert!(api
            .create_memory("shared", MemoryKind::Habit, &"字".repeat(2000))
            .is_ok());
        let big = api
            .create_memory("user", MemoryKind::Profile, &"😀".repeat(900))
            .unwrap();
        assert_eq!(
            refused(api.create_memory("user", MemoryKind::Profile, &"字".repeat(101))),
            Some(Refusal::ProfileFull)
        );
        assert!(api
            .create_memory("user", MemoryKind::Profile, &"字".repeat(100))
            .is_ok());
        // The entry being edited does not count against itself.
        assert!(api.update_memory(&big.id, &"😀".repeat(900)).is_ok());
        assert_eq!(
            refused(api.update_memory(&big.id, &"😀".repeat(901))),
            Some(Refusal::ProfileFull)
        );
    }

    #[test]
    fn errors_map_to_notes() {
        assert_eq!(ApiError::Conflict("x".into()).note(), Note::AlreadyAnswered);
        assert_eq!(
            ApiError::BadRequest("没有这个选项".into()).note(),
            Note::Rejected("没有这个选项".into())
        );
        assert_eq!(ApiError::Transport("down".into()).note(), Note::Retry);
    }

    #[test]
    fn as_conn_error_maps_401_and_transport() {
        use crate::conn::ConnError;
        assert_eq!(
            ApiError::Status(401, "缺少或错误的令牌".into()).as_conn_error(),
            ConnError::Unauthorized
        );
        let err =
            ApiError::Transport("io: Connection refused (os error 111)".into()).as_conn_error();
        assert_eq!(
            err,
            ConnError::Unreachable(Text::ClientConnectionRefused.to_string())
        );
    }

    #[test]
    fn plain_reasons() {
        let _zh = robroz_ui::i18n::scoped(robroz_ui::i18n::Locale::Zh);
        assert_eq!(ApiError::BadRequest("名字太长".into()).reason(), "名字太长");
        assert_eq!(ApiError::Transport("refused".into()).reason(), "连不上主机");
    }

    #[test]
    fn host_down_is_transport_error() {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let api = HttpApi::new(Conn::new(format!("http://127.0.0.1:{port}")));
        assert!(matches!(
            api.answer_choice("c", &["a".into()]),
            Err(ApiError::Transport(_))
        ));
    }

    /// The real host router in-process (robroz#15 endpoints).
    mod against_host {
        use super::*;
        use robroz_contract::{
            AddMember, ChoiceOption, CreateChoice, CreateGroup, CreateSchedule, Group, Schedule,
        };

        fn spawn_host() -> String {
            crate::source::http_test_host()
        }

        fn post<T: serde::Serialize, R: serde::de::DeserializeOwned>(
            base: &str,
            path: &str,
            body: &T,
        ) -> R {
            let mut response = ureq::post(&format!("{base}{path}"))
                .header("content-type", "application/json")
                .send(serde_json::to_string(body).unwrap())
                .unwrap();
            serde_json::from_str(&response.body_mut().read_to_string().unwrap()).unwrap()
        }

        fn group_with_bot(base: &str) -> Group {
            let group: Group = post(
                base,
                "/api/groups",
                &CreateGroup {
                    name: "官网".into(),
                },
            );
            let _: serde_json::Value = post(
                base,
                &format!("/api/groups/{}/members", group.id),
                &AddMember {
                    bot_id: "bot-doc".into(),
                    name: "文档哥".into(),
                },
            );
            group
        }

        #[test]
        fn memories_list_write_edit_forget() {
            let base = spawn_host();
            let _ = group_with_bot(&base);
            let api = HttpApi::new(Conn::new(&base));
            assert!(api.memories().unwrap().is_empty());

            let mine = api
                .create_memory("user", MemoryKind::Profile, "我在伦敦，用英国时间")
                .unwrap();
            assert_eq!(mine.status, MemoryStatus::Kept);
            let doc = api
                .create_memory("bot:bot-doc", MemoryKind::Habit, "周报写短一点")
                .unwrap();
            assert!(matches!(
                api.create_memory("bot:nobody", MemoryKind::Habit, "x"),
                Err(ApiError::BadRequest(_))
            ));
            assert!(matches!(
                api.create_memory("user", MemoryKind::Habit, &"字".repeat(2001)),
                Err(ApiError::MemoryRefused(
                    robroz_ui::cards::about::Refusal::TooLong
                ))
            ));
            assert_eq!(api.memories().unwrap().len(), 2);

            let edited = api.update_memory(&mine.id, "我在伦敦").unwrap();
            assert_eq!(edited.text, "我在伦敦");
            assert_eq!(edited.scope, "user");

            api.forget_memory(&doc.id).unwrap();
            api.forget_memory(&doc.id).unwrap();
            assert!(matches!(
                api.forget_memory("nope"),
                Err(ApiError::NotFound(_))
            ));
            let left = api.memories().unwrap();
            assert_eq!(left.len(), 1);
            assert_eq!(left[0].id, mine.id);
        }

        #[test]
        fn skills_list_write_edit_forget_toggle_and_409() {
            let base = spawn_host();
            let group = group_with_bot(&base);
            let api = HttpApi::new(Conn::new(&base));
            assert!(api.skills().unwrap().is_empty());

            let weekly = api
                .create_skill("user", "weekly-report", "写周报", "先列三点")
                .unwrap();
            assert_eq!(weekly.status, MemoryStatus::Kept);
            let ada = api
                .create_skill("bot:bot-doc", "ada-notes", "Ada 的笔记", "写短一点")
                .unwrap();
            assert!(matches!(
                api.create_skill("bot:nobody", "x", "x", "x"),
                Err(ApiError::BadRequest(_))
            ));
            assert!(matches!(
                api.create_skill("user", "Weekly", "x", "x"),
                Err(ApiError::BadRequest(_))
            ));
            assert!(matches!(
                api.create_skill("user", "weekly-report", "又一条", "说明"),
                Err(ApiError::Conflict(_))
            ));
            assert_eq!(api.skills().unwrap().len(), 2);

            let edited = api
                .update_skill(&weekly.slug, "周报", "用中文，先结论")
                .unwrap();
            assert_eq!(edited.title, "周报");
            assert_eq!(edited.instruction, "用中文，先结论");
            assert_eq!(edited.scope, "user");

            assert!(api.group_skills(&group.id).unwrap().is_empty());
            api.set_skill_enabled(&group.id, &weekly.slug, true)
                .unwrap();
            api.set_skill_enabled(&group.id, &weekly.slug, true)
                .unwrap();
            let on = api.group_skills(&group.id).unwrap();
            assert_eq!(on.len(), 1);
            assert_eq!(on[0].slug, weekly.slug);
            api.set_skill_enabled(&group.id, &weekly.slug, false)
                .unwrap();
            assert!(api.group_skills(&group.id).unwrap().is_empty());
            assert!(matches!(
                api.set_skill_enabled(&group.id, "nope", true),
                Err(ApiError::NotFound(_))
            ));
            assert!(matches!(
                api.group_skills("missing"),
                Err(ApiError::NotFound(_))
            ));

            api.forget_skill(&ada.slug).unwrap();
            api.forget_skill(&ada.slug).unwrap();
            assert!(matches!(
                api.forget_skill("nope"),
                Err(ApiError::NotFound(_))
            ));
            let left = api.skills().unwrap();
            assert_eq!(left.len(), 1);
            assert_eq!(left[0].slug, weekly.slug);
        }

        #[test]
        fn mcp_crud_secrets_group_enable_and_test() {
            use robroz_contract::McpSecretIn;
            use robroz_ui::cards::mcp::{Save as McpSave, SecretPut, Transport};

            let base = spawn_host();
            let group = group_with_bot(&base);
            let api = HttpApi::new(Conn::new(&base));
            assert!(api.mcp_servers().unwrap().is_empty());

            let key = "secret-key-WXYZ";
            let save = McpSave {
                id: None,
                name: "文档".into(),
                transport: Transport::Stdio,
                command: Some("/bin/true".into()),
                args: Some(vec!["--ok".into()]),
                url: None,
                secrets: vec![SecretPut {
                    name: "TOKEN".into(),
                    placement: McpSecretIn::Env,
                    key: Some(Some(key.into())),
                }],
            };
            let created = api.create_mcp_server(&save).unwrap();
            assert_eq!(created.name, "文档");
            assert!(created.enabled);
            assert_eq!(created.command_approved, Some(false));
            assert!(created.secrets[0].has_key);
            assert_eq!(created.secrets[0].key_last4.as_deref(), Some("WXYZ"));
            let raw = serde_json::to_string(&created).unwrap();
            assert!(!raw.contains(key), "{raw}");

            let id = created.id.clone();
            let mut patch = save.clone();
            patch.id = Some(id.clone());
            patch.name = "文档工具".into();
            patch.secrets[0].key = None;
            let edited = api.update_mcp_server(&patch).unwrap();
            assert_eq!(edited.name, "文档工具");
            assert_eq!(edited.secrets[0].key_last4.as_deref(), Some("WXYZ"));
            let raw = serde_json::to_string(&edited).unwrap();
            assert!(!raw.contains(key), "{raw}");

            assert!(api.group_mcp(&group.id).unwrap().is_empty());
            api.set_group_mcp(&group.id, &id, true).unwrap();
            assert_eq!(api.group_mcp(&group.id).unwrap()[0].id, id);
            api.set_group_mcp(&group.id, &id, false).unwrap();
            assert!(api.group_mcp(&group.id).unwrap().is_empty());
            assert!(matches!(
                api.group_mcp("missing"),
                Err(ApiError::NotFound(_))
            ));

            match api.test_mcp_server(&id) {
                Err(ApiError::CommandNotApproved(denied)) => {
                    assert_eq!(denied.command, "/bin/true");
                    assert_eq!(denied.args, vec!["--ok"]);
                }
                other => panic!("expected command_not_approved, got {other:?}"),
            }
            let approved = api.approve_mcp_command(&id).unwrap();
            assert_eq!(approved.command_approved, Some(true));
            assert!(approved.command_approved_at.is_some());

            let test = api.test_mcp_server(&id).unwrap();
            assert!(!test.ok, " /bin/true is not an MCP server");
            assert!(test.error.as_ref().is_some());

            let mut changed = patch.clone();
            changed.args = Some(vec!["--ok".into(), "--again".into()]);
            let after = api.update_mcp_server(&changed).unwrap();
            assert_eq!(after.command_approved, Some(false));
            assert!(matches!(
                api.test_mcp_server(&id),
                Err(ApiError::CommandNotApproved(_))
            ));
            api.approve_mcp_command(&id).unwrap();

            assert!(!api.set_mcp_enabled(&id, false).unwrap().enabled);
            api.delete_mcp_server(&id).unwrap();
            assert!(api.mcp_servers().unwrap().is_empty());
            let a = api.create_mcp_server(&save).unwrap();
            assert!(matches!(
                api.create_mcp_server(&save),
                Err(ApiError::Conflict(_))
            ));
            api.delete_mcp_server(&a.id).unwrap();
        }

        #[test]
        fn answer_choice_then_409_and_400() {
            let base = spawn_host();
            let group = group_with_bot(&base);
            let option = |id: &str| ChoiceOption {
                id: id.into(),
                label: id.into(),
                primary: false,
            };
            let created: Event = post(
                &base,
                &format!("/api/groups/{}/choices", group.id),
                &CreateChoice {
                    bot_id: "bot-doc".into(),
                    prompt: "先写哪一种？".into(),
                    options: vec![option("docker"), option("cargo")],
                    multi: false,
                },
            );
            let Event::Choice { id, .. } = created else {
                panic!("expected choice event");
            };
            let api = HttpApi::new(Conn::new(&base));
            assert!(matches!(
                api.answer_choice(&id, &["nope".into()]),
                Err(ApiError::BadRequest(_))
            ));
            let answered = api.answer_choice(&id, &["cargo".into()]).unwrap();
            match answered {
                Some(Event::Choice { choice, .. }) => {
                    assert_eq!(choice, Some(vec!["cargo".to_string()]))
                }
                other => panic!("expected answered choice, got {other:?}"),
            }
            assert!(matches!(
                api.answer_choice(&id, &["docker".into()]),
                Err(ApiError::Conflict(_))
            ));
        }

        #[test]
        fn answers_carry_answered_by() {
            let base = spawn_host();
            let group = group_with_bot(&base);
            let approval = |summary: &str| -> String {
                let created: Event = post(
                    &base,
                    &format!("/api/groups/{}/approvals", group.id),
                    &serde_json::json!({
                        "botId": "bot-doc", "action": "send", "summary": summary
                    }),
                );
                let Event::Approval { id, .. } = created else {
                    panic!("expected approval event");
                };
                id
            };
            let named = HttpApi::new(Conn::new(&base)).answering_as("Panda 的 Mac");
            let a1 = approval("一");
            match named.decide(&a1, true).unwrap() {
                Some((Event::Approval { answered_by, .. }, _)) => {
                    assert_eq!(answered_by.as_deref(), Some("Panda 的 Mac"))
                }
                other => panic!("expected answered approval, got {other:?}"),
            }
            // No name: the old empty request, `answeredBy` stays null.
            let a2 = approval("二");
            match HttpApi::new(Conn::new(&base)).decide(&a2, false).unwrap() {
                Some((Event::Approval { answered_by, .. }, _)) => assert_eq!(answered_by, None),
                other => panic!("expected answered approval, got {other:?}"),
            }
            let created: Event = post(
                &base,
                &format!("/api/groups/{}/choices", group.id),
                &CreateChoice {
                    bot_id: "bot-doc".into(),
                    prompt: "先写哪一种？".into(),
                    options: ["docker", "cargo"]
                        .map(|o| ChoiceOption {
                            id: o.into(),
                            label: o.into(),
                            primary: false,
                        })
                        .to_vec(),
                    multi: false,
                },
            );
            let Event::Choice { id, .. } = created else {
                panic!("expected choice event");
            };
            match named.answer_choice(&id, &["cargo".into()]).unwrap() {
                Some(Event::Choice { answered_by, .. }) => {
                    assert_eq!(answered_by.as_deref(), Some("Panda 的 Mac"))
                }
                other => panic!("expected answered choice, got {other:?}"),
            }
        }

        #[test]
        fn list_and_pause_schedules() {
            let base = spawn_host();
            let group = group_with_bot(&base);
            let created: Schedule = post(
                &base,
                "/api/schedules",
                &CreateSchedule {
                    group_id: group.id.clone(),
                    assignee_bot_id: "bot-doc".into(),
                    cron: "0 8 * * *".into(),
                    prompt: "每日简报".into(),
                },
            );
            let api = HttpApi::new(Conn::new(&base));
            let list = api.schedules(&group.id).unwrap();
            assert_eq!(list.len(), 1);
            assert_eq!(list[0].schedule.id, created.id);
            assert!(!list[0].paused);
            let paused = api.set_paused(&created.id, true).unwrap();
            assert!(paused.paused);
            assert!(api.schedules(&group.id).unwrap()[0].paused);
            assert!(matches!(
                api.set_paused("missing", true),
                Err(ApiError::NotFound(_))
            ));
        }

        #[test]
        fn unread_list_and_mark_read() {
            let base = spawn_host();
            let quiet = group_with_bot(&base);
            std::thread::sleep(std::time::Duration::from_millis(5));
            let busy = group_with_bot(&base);
            // A choice card from a bro counts as unread.
            let _: Event = post(
                &base,
                &format!("/api/groups/{}/choices", busy.id),
                &CreateChoice {
                    bot_id: "bot-doc".into(),
                    prompt: "装法？".into(),
                    options: vec![
                        ChoiceOption {
                            id: "a".into(),
                            label: "A".into(),
                            primary: false,
                        },
                        ChoiceOption {
                            id: "b".into(),
                            label: "B".into(),
                            primary: false,
                        },
                    ],
                    multi: false,
                },
            );
            let api = HttpApi::new(Conn::new(&base));
            let list = api.unread().unwrap();
            assert_eq!(list.len(), 2);
            assert_eq!(list[0].group_id, busy.id, "most recently active first");
            assert_eq!(list[0].unread, 1);
            assert_eq!(list[1].group_id, quiet.id);
            assert_eq!(list[1].unread, 0);

            let read = api.mark_read(&busy.id).unwrap();
            assert_eq!(read.unread, 0);
            assert!(read.read_at.is_some());
            assert_eq!(api.unread().unwrap()[0].unread, 0);
            assert!(matches!(
                api.mark_read("missing"),
                Err(ApiError::NotFound(_))
            ));
        }

        #[test]
        fn new_bro_gets_default_name_and_a_dm_in_the_list() {
            let base = spawn_host();
            let api = HttpApi::new(Conn::new(&base));
            let first = api.create_bro(None, None).unwrap();
            let second = api.create_bro(None, None).unwrap();
            assert_eq!(first.name, "bro");
            assert_eq!(second.name, "bro 2");
            let dm = first.dm_group_id.clone().expect("DM created");
            // The DM is an ordinary group: listed, in unread, readable.
            let mut source = crate::source::HttpSource::new(Conn::new(&base), Vec::new());
            use crate::source::EventSource;
            let groups = source.groups().unwrap();
            assert!(groups.iter().any(|g| g.id == dm && g.name == "bro"));
            assert!(api.unread().unwrap().iter().any(|u| u.group_id == dm));
            assert_eq!(api.mark_read(&dm).unwrap().unread, 0);
            let bros = api.bros().unwrap();
            assert_eq!(bros.len(), 2);
            assert_eq!(bros[0].dm_group_id.as_deref(), Some(dm.as_str()));
        }

        /// Events of a group as raw JSON (`type` + fields).
        fn events(base: &str, group: &str) -> Vec<serde_json::Value> {
            let source = crate::source::HttpSource::new(Conn::new(base), Vec::new());
            source
                .events(group, None)
                .unwrap()
                .events
                .into_iter()
                .map(|e| serde_json::to_value(e).unwrap())
                .collect()
        }

        #[test]
        fn composer_says_and_the_host_routes() {
            let base = spawn_host();
            let group = group_with_bot(&base);
            let api = HttpApi::new(Conn::new(&base));
            // Group, no @: stored. Host 0.2 routes it to the only bro in the
            // group (single responder), so that bro gets the task. A group of
            // its own, so the @ message below does not join this open task.
            let other = group_with_bot(&base);
            let said = api.say(&other.id, "大家早").unwrap();
            assert_eq!(said.message.body, "大家早");
            let routed = said.task.expect("the only bro answers");
            assert_eq!(routed.assignee_bot_id, "bot-doc");
            assert_eq!(routed.prompt, "大家早");
            // Group, @member: stored as typed, the rest queued for that bro.
            let said = api.say(&group.id, "  @文档哥 写 README ").unwrap();
            assert_eq!(said.message.body, "@文档哥 写 README");
            let task = said.task.expect("task for the mentioned bro");
            assert_eq!(task.assignee_bot_id, "bot-doc");
            assert_eq!(task.prompt, "写 README");
            assert_eq!(task.state, TaskState::Queued);
            // @ someone not in the group names nobody here, so the single
            // responder hands it to the only bro (no task for 路人).
            let stranger = api.say(&group.id, "@路人 帮忙").unwrap();
            assert_eq!(stranger.message.body, "@路人 帮忙");
            assert_eq!(
                stranger.task.map(|t| t.assignee_bot_id).as_deref(),
                Some("bot-doc")
            );
            let err = api.say(&group.id, "  ").unwrap_err();
            assert!(matches!(err, ApiError::BadRequest(_)));
            // The host's own constant, shown in the active (default) language.
            assert_eq!(err.reason(), "Enter some text");
            assert!(matches!(&err, ApiError::BadRequest(r) if r == Text::HostNeedText.as_str()));
            assert!(matches!(
                api.say("no-such-group", "hi"),
                Err(ApiError::NotFound(_))
            ));
            let seen = events(&base, &group.id);
            assert!(seen
                .iter()
                .any(|e| e["type"] == "message" && e["body"] == "@文档哥 写 README"));
            assert!(seen
                .iter()
                .any(|e| e["type"] == "status" && e["botId"] == "bot-doc"));

            // DM: the bro behind it gets the task.
            let bro = api.create_bro(None, None).unwrap();
            let dm = bro.dm_group_id.clone().unwrap();
            let said = api.say(&dm, "整理一下周报").unwrap();
            let task = said.task.expect("a DM always asks its bro");
            assert_eq!(task.assignee_bot_id, bro.id);
            assert_eq!(task.prompt, "整理一下周报");
            let seen = events(&base, &dm);
            assert!(seen
                .iter()
                .any(|e| e["type"] == "message" && e["body"] == "整理一下周报"));
            assert!(seen
                .iter()
                .any(|e| e["type"] == "status" && e["botId"] == bro.id.as_str()));
        }

        #[test]
        fn rename_bro_renames_its_dm() {
            let base = spawn_host();
            let api = HttpApi::new(Conn::new(&base));
            let bro = api.create_bro(None, None).unwrap();
            let dm = bro.dm_group_id.clone().unwrap();
            let renamed = api.rename_bro(&bro.id, "  文档哥 ").unwrap();
            assert_eq!(renamed.name, "文档哥");
            assert_eq!(renamed.dm_group_id.as_deref(), Some(dm.as_str()));
            // The list and the header read the DM group's name.
            let mut source = crate::source::HttpSource::new(Conn::new(&base), Vec::new());
            use crate::source::EventSource;
            let groups = source.groups().unwrap();
            assert!(groups.iter().any(|g| g.id == dm && g.name == "文档哥"));
            assert_eq!(api.bros().unwrap()[0].name, "文档哥");
            // The next default name is free again.
            assert_eq!(api.create_bro(None, None).unwrap().name, "bro");
            assert!(matches!(
                api.rename_bro(&bro.id, "   "),
                Err(ApiError::BadRequest(_))
            ));
            assert!(matches!(
                api.rename_bro("nope", "x"),
                Err(ApiError::NotFound(_))
            ));
        }

        #[test]
        fn approve_once_then_409_deny_and_404() {
            let base = spawn_host();
            let group = group_with_bot(&base);
            let created: Event = post(
                &base,
                &format!("/api/groups/{}/approvals", group.id),
                &serde_json::json!({
                    "botId": "bot-doc", "action": "send", "summary": "把周报发给团队"
                }),
            );
            let Event::Approval { id, decision, .. } = created else {
                panic!("expected approval event");
            };
            assert_eq!(decision, None);
            let api = HttpApi::new(Conn::new(&base));
            match api.decide(&id, false).unwrap() {
                Some((
                    Event::Approval {
                        decision,
                        answered_at,
                        ..
                    },
                    _,
                )) => {
                    assert_eq!(decision, Some(robroz_contract::ApprovalDecision::Denied));
                    assert!(answered_at.is_some());
                }
                other => panic!("expected answered approval, got {other:?}"),
            }
            assert!(matches!(
                api.decide(&id, true),
                Err(ApiError::ApprovalSettled)
            ));
            assert!(matches!(
                api.decide("missing", true),
                Err(ApiError::NotFound(_))
            ));
            // Polling (`?since=` path) sees the answered card too.
            let seen = events(&base, &group.id);
            assert!(seen
                .iter()
                .any(|e| e["type"] == "approval" && e["decision"] == "denied"));
        }

        #[test]
        fn token_is_sent_on_every_call() {
            let token = "client-test-token-0123456789";
            let base = crate::source::http_test_host_with_token(token);
            let without = HttpApi::new(Conn::new(&base));
            match without.unread() {
                Err(ApiError::TokenRejected) => {
                    assert_eq!(
                        without.unread().unwrap_err().reason(),
                        Text::ClientTokenRejected.as_str()
                    );
                }
                other => panic!("expected token_rejected, got {other:?}"),
            }
            let api = HttpApi::new(Conn::new(&base).with_token(Some(token.into())));
            let bro = api.create_bro(None, None).unwrap();
            let dm = bro.dm_group_id.unwrap();
            assert_eq!(api.mark_read(&dm).unwrap().unread, 0);
            let mut source = crate::source::HttpSource::new(
                Conn::new(&base).with_token(Some(token.into())),
                Vec::new(),
            );
            use crate::source::EventSource;
            assert!(source.groups().unwrap().iter().any(|g| g.id == dm));
            assert!(source.poll().is_ok());

            // The live SSE stream uses the same Conn auth. Stop as soon as
            // it is up, so we don't sit on an idle stream.
            let mut last_id = None;
            let stream = Conn::new(&base).with_token(Some(token.into())).streaming();
            let up = crate::source::stream::read_once(&stream, &dm, &mut last_id, &mut |item| {
                !matches!(item, crate::source::stream::StreamItem::Connected)
            });
            assert_eq!(up, Ok(true), "{up:?}");

            let no_token = Conn::new(&base).streaming();
            let down =
                crate::source::stream::read_once(&no_token, &dm, &mut last_id, &mut |_| true);
            assert_eq!(
                down,
                Err(crate::source::stream::StreamDown::Error(
                    crate::conn::unauthorized_message(),
                )),
            );
        }
    }

    #[test]
    fn say_append_omits_field_when_none_and_serializes_when_some() {
        let plain: serde_json::Value =
            serde_json::from_str(&bodies::say_append("hi", None)).unwrap();
        assert_eq!(plain, serde_json::json!({ "body": "hi" }));

        let appended: serde_json::Value =
            serde_json::from_str(&bodies::say_append("more", Some("t-7"))).unwrap();
        assert_eq!(
            appended,
            serde_json::json!({ "body": "more", "appendToTaskId": "t-7" })
        );
    }

    #[test]
    fn queue_and_append_409_codes_decode_cleanly() {
        assert!(matches!(
            coded_error(r#"{"code":"append_target_closed"}"#),
            Some(ApiError::AppendTargetClosed)
        ));
        assert!(matches!(
            coded_error(r#"{"code":"queue_item_not_queued"}"#),
            Some(ApiError::QueueItemNotQueued)
        ));
        assert_eq!(
            paths::queue_remove("queue:m1"),
            "/api/queue/queue:m1/remove"
        );
    }

    #[test]
    fn global_tasks_paths_and_fake_api() {
        assert_eq!(paths::tasks(None, None, None), "/api/tasks");
        assert_eq!(
            paths::tasks(Some("running,blocked"), Some(25), Some("cur1")),
            "/api/tasks?status=running,blocked&limit=25&cursor=cur1"
        );
        let api = FakeApi::new(vec![]);
        let all = api.list_tasks(None, None, None).unwrap();
        assert_eq!(all.tasks.len(), 3);
        let blocked = api.list_tasks(Some("blocked"), Some(10), None).unwrap();
        assert_eq!(blocked.tasks.len(), 1);
        assert_eq!(
            blocked.tasks[0].deep_link,
            "robroz://task/task-demo-blocked"
        );
    }

    #[test]
    fn skill_scripts_paths_and_fake_api_crud() {
        assert_eq!(paths::skill_scripts("deploy"), "/api/skills/deploy/scripts");
        assert_eq!(
            paths::skill_script("deploy", "check.sh"),
            "/api/skills/deploy/scripts/check.sh"
        );
        let api = FakeApi::new(vec![]);
        api.create_skill("user", "deploy", "Deploy", "Run deploy")
            .unwrap();
        let saved = api
            .upsert_skill_script(
                "deploy",
                "check.sh",
                &robroz_contract::UpsertSkillScript {
                    runtime: robroz_contract::SkillScriptRuntime::Sh,
                    content: "echo ok".into(),
                },
            )
            .unwrap();
        assert_eq!(saved.meta.name, "check.sh");
        assert_eq!(saved.meta.size_bytes, 7);
        let listed = api.list_skill_scripts("deploy").unwrap();
        assert_eq!(listed.scripts.len(), 1);
        api.delete_skill_script("deploy", "check.sh").unwrap();
        assert!(api.list_skill_scripts("deploy").unwrap().scripts.is_empty());
    }

    #[test]
    fn group_protocol_status_and_leader_paths_and_fake_api() {
        assert_eq!(
            paths::group_protocol_status("g-1"),
            "/api/groups/g-1/protocol-status"
        );
        assert_eq!(paths::group_leader("g-1"), "/api/groups/g-1/leader");

        let api = FakeApi::new(vec![]).with_chats(
            vec![],
            vec![
                Bro {
                    id: "bot-a".into(),
                    name: "Alpha".into(),
                    dm_group_id: None,
                    avatar: None,
                    owner_user_id: Some(FAKE_ME_ID.into()),
                },
                Bro {
                    id: "bot-b".into(),
                    name: "Beta".into(),
                    dm_group_id: None,
                    avatar: None,
                    owner_user_id: Some(FAKE_ME_ID.into()),
                },
            ],
        );
        let init = api.group_protocol_status("g-1").expect("initial status");
        assert_eq!(init.leader_bot_id.as_deref(), Some("bot-a"));
        assert_eq!(init.participants.len(), 2);

        let updated = api
            .set_group_leader("g-1", Some("bot-b"))
            .expect("set leader");
        assert_eq!(updated.leader_bot_id.as_deref(), Some("bot-b"));

        let cleared = api.set_group_leader("g-1", None).expect("clear leader");
        assert_eq!(cleared.leader_bot_id, None);
    }

    #[test]
    fn wave3_v046_paths_and_fake_api_round_trip() {
        assert_eq!(
            paths::group_secret_requests("g-1"),
            "/api/groups/g-1/secret-requests"
        );
        assert_eq!(
            paths::secret_request_submit("sr-1"),
            "/api/secret-requests/sr-1/submit"
        );
        assert_eq!(
            paths::secret_request_cancel("sr-1"),
            "/api/secret-requests/sr-1/cancel"
        );
        assert_eq!(
            paths::group_mcp_proposals("g-1"),
            "/api/groups/g-1/mcp-proposals"
        );
        assert_eq!(
            paths::mcp_proposal_accept("mp-1"),
            "/api/mcp-proposals/mp-1/accept"
        );
        assert_eq!(
            paths::mcp_proposal_dismiss("mp-1"),
            "/api/mcp-proposals/mp-1/dismiss"
        );
        assert_eq!(
            paths::group_voice_transcribe("g-1"),
            "/api/groups/g-1/voice/transcribe"
        );

        let sr = robroz_contract::SecretRequestCard {
            id: "sr-1".into(),
            group_id: "g-1".into(),
            bot_id: "b-1".into(),
            bot_name: "DocsBot".into(),
            label: "API Key".into(),
            description: None,
            target: robroz_contract::SecretRequestTarget::EnvSecret {
                env_name: "MY_API_KEY".into(),
            },
            status: robroz_contract::SecretRequestStatus::Pending,
            owner_user_id: None,
            owner_name: None,
            key_last4: None,
            created_at: "2026-12-24T21:00:00Z".into(),
            answered_at: None,
            expires_at: None,
        };
        let mp = robroz_contract::McpProposalCard {
            id: "mp-1".into(),
            group_id: "g-1".into(),
            bot_id: "b-1".into(),
            bot_name: "DocsBot".into(),
            name: "LocalTool".into(),
            transport: "stdio".into(),
            command: Some("npx".into()),
            args: Some(vec!["-y".into(), "demo-mcp".into()]),
            url: None,
            secret_specs: vec![],
            summary: Some("Local MCP".into()),
            status: robroz_contract::McpProposalStatus::Pending,
            server_id: None,
            owner_user_id: None,
            owner_name: None,
            created_at: "2026-12-24T21:00:00Z".into(),
            answered_at: None,
        };

        let api = FakeApi::new(vec![])
            .with_secret_requests(vec![sr])
            .with_mcp_proposals(vec![mp]);

        assert_eq!(api.list_secret_requests("g-1").unwrap().requests.len(), 1);
        let done = api.submit_secret_request("sr-1", "sk-live-9f2a").unwrap();
        assert_eq!(done.status, robroz_contract::SecretRequestStatus::Submitted);
        assert_eq!(done.key_last4.as_deref(), Some("9f2a"));

        // stdio proposal requires approve_stdio_command = Some(true)
        assert!(api
            .accept_mcp_proposal("mp-1", &robroz_contract::AcceptMcpProposalBody::default())
            .is_err());
        let accepted = api
            .accept_mcp_proposal(
                "mp-1",
                &robroz_contract::AcceptMcpProposalBody {
                    secrets: None,
                    attach_to_group: Some(true),
                    approve_stdio_command: Some(true),
                },
            )
            .unwrap();
        assert_eq!(
            accepted.proposal.status,
            robroz_contract::McpProposalStatus::Installed
        );

        let tr = api
            .transcribe_voice("g-1", "audio/webm", Some(1200), vec![1, 2, 3, 4])
            .unwrap();
        assert_eq!(tr.text, "Test voice transcript");
        assert!(api
            .transcribe_voice("g-1", "text/plain", Some(1200), vec![1, 2, 3])
            .is_err());
    }
}

#[cfg(test)]
mod wave4_tests {
    use super::*;
    use crate::source;

    fn api() -> FakeApi {
        let (unread, bros) = source::fake_chats();
        FakeApi::new(source::fake_schedules())
            .with_chats(unread, bros)
            .with_schedule_runs(source::fake_schedule_runs())
            .with_active_schedule_runs(source::fake_active_schedule_runs())
            .with_rerunnable_tasks(source::fake_rerunnable_tasks())
            .with_routine_proposals(source::fake_routine_proposals())
            .with_triggers(source::fake_triggers())
    }

    #[test]
    fn wave4_history_is_paginated_newest_first() {
        let api = api();
        let first = api.schedule_runs("s-brief", 3, None).unwrap();
        assert_eq!(first.runs.len(), 3);
        let second = api
            .schedule_runs("s-brief", 3, first.next_cursor.as_deref())
            .unwrap();
        assert_eq!(second.runs.len(), 3);
        assert!(second.next_cursor.is_none());
        let all: Vec<_> = first.runs.iter().chain(&second.runs).collect();
        assert_eq!(
            all.iter()
                .map(|r| r.id.as_str())
                .collect::<std::collections::HashSet<_>>()
                .len(),
            6
        );
        for pair in all.windows(2) {
            assert!(
                chrono::DateTime::parse_from_rfc3339(&pair[0].started_at).unwrap()
                    >= chrono::DateTime::parse_from_rfc3339(&pair[1].started_at).unwrap()
            );
        }
        assert_eq!(
            paths::schedule_runs("s-brief", 3, Some("3")),
            "/api/schedules/s-brief/runs?limit=3&cursor=3"
        );
    }

    #[test]
    fn wave4_run_now_preserves_paused_schedule_and_rejects_conflicts() {
        let api = api();
        assert_eq!(
            api.run_schedule_now("s-deps").unwrap_err(),
            ApiError::ScheduleRunInProgress
        );
        let before = api
            .schedules
            .lock()
            .unwrap()
            .iter()
            .find(|s| s.schedule.id == "s-weekly")
            .unwrap()
            .clone();
        let run = api.run_schedule_now("s-weekly").unwrap();
        assert_eq!(run.run.source, robroz_contract::ScheduleRunSource::Manual);
        assert_eq!(run.task_id, run.run.task_id);
        let after = api
            .schedules(&before.schedule.group_id)
            .unwrap()
            .into_iter()
            .find(|s| s.schedule.id == "s-weekly")
            .unwrap();
        assert!(after.paused);
        assert_eq!(after.schedule.next_run_at, before.schedule.next_run_at);
        assert_eq!(
            api.run_schedule_now("s-weekly").unwrap_err(),
            ApiError::ScheduleRunInProgress
        );
    }

    #[test]
    fn wave4_patch_schedule_changes_all_editable_fields() {
        let api = api();
        let patch = robroz_contract::PatchSchedule {
            paused: Some(true),
            cron: Some("0 10 * * 1".into()),
            prompt: Some("Updated routine".into()),
            assignee_bot_id: Some("bot-ada".into()),
        };
        let updated = api.patch_schedule("s-brief", &patch).unwrap();
        assert!(updated.paused);
        assert_eq!(updated.schedule.cron, "0 10 * * 1");
        assert_eq!(updated.schedule.prompt, "Updated routine");
        assert_eq!(updated.schedule.assignee_bot_id, "bot-ada");
        assert!(matches!(
            api.patch_schedule("s-brief", &Default::default()),
            Err(ApiError::BadRequest(_))
        ));
    }

    #[test]
    fn wave4_rerun_requeues_only_interrupted_tasks() {
        let api = api();
        let result = api.rerun_task("t-crawl").unwrap();
        assert_eq!(result.task_id, "t-crawl");
        assert_eq!(result.state, TaskState::Queued);
        assert_eq!(result.rerun_count, 1);
        assert_eq!(
            api.rerun_task("t-crawl").unwrap_err(),
            ApiError::TaskNotRerunnable
        );
    }

    #[test]
    fn wave4_proposals_edit_in_place_and_reject_stale_revisions() {
        let api = api();
        let fixture_group = source::fake_routine_proposals()[0].group_id.clone();
        let all = api
            .list_routine_proposals(&fixture_group, true)
            .unwrap()
            .proposals;
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].superseded_by_card_id.as_deref(), Some("rp-2"));
        let group = all[0].group_id.clone();
        assert_eq!(
            api.list_routine_proposals(&group, false)
                .unwrap()
                .proposals
                .len(),
            1
        );
        let edited = api
            .edit_routine_proposal(
                "rp-2",
                &robroz_contract::EditRoutineProposalBody {
                    prompt: Some("Edited proposal".into()),
                    revision: Some(2),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(edited.id, "rp-2");
        assert_eq!(edited.revision, 3);
        for id in ["rp-1", "rp-2"] {
            assert_eq!(
                api.accept_routine_proposal(
                    id,
                    &robroz_contract::AcceptRoutineProposalBody { revision: Some(2) }
                )
                .unwrap_err(),
                ApiError::RoutineProposalStale
            );
        }
        let accepted = api
            .accept_routine_proposal(
                "rp-2",
                &robroz_contract::AcceptRoutineProposalBody { revision: Some(3) },
            )
            .unwrap();
        assert_eq!(accepted.schedule.schedule.prompt, "Edited proposal");

        let created = api
            .create_routine_proposal(
                &group,
                &robroz_contract::CreateRoutineProposal {
                    bot_id: "bot-ada".into(),
                    assignee_bot_id: "bot-ada".into(),
                    cron: "0 9 * * *".into(),
                    prompt: "Another routine".into(),
                    expires_in_secs: None,
                },
            )
            .unwrap();
        let dismissed = api.dismiss_routine_proposal(&created.id).unwrap();
        assert_eq!(
            dismissed.status,
            robroz_contract::RoutineProposalStatus::Dismissed
        );
    }

    #[test]
    fn wave4_triggers_enforce_owner_and_return_secret_only_once() {
        let api = api();
        let mut form = robroz_ui::cards::v047::CreateTriggerForm::with_defaults(
            "g-1".into(),
            "bot-ada".into(),
        );
        form.prompt = "Handle webhook".into();
        let created = api.create_trigger(&form.build_request()).unwrap();
        let secret = created.secret.clone().expect("one-time placeholder");
        let id = created.trigger.id.clone();
        assert_eq!(
            created.trigger.webhook_path.as_deref(),
            Some(format!("/api/hooks/{id}").as_str())
        );
        let listed = api.list_triggers(Some("g-1")).unwrap();
        assert_eq!(listed.triggers.len(), 1);
        assert!(!serde_json::to_string(&listed).unwrap().contains(&secret));
        let toggled = api
            .patch_trigger(&id, &robroz_contract::PatchTrigger { enabled: false })
            .unwrap();
        assert!(!toggled.enabled);
        api.delete_trigger(&id).unwrap();
        assert!(api.list_triggers(Some("g-1")).unwrap().triggers.is_empty());

        form.assignee_bot_id = "bot-bea".into();
        assert!(matches!(
            api.create_trigger(&form.build_request()),
            Err(ApiError::NotBroOwner { .. })
        ));
        assert!(matches!(
            api.patch_trigger("trg-ops", &robroz_contract::PatchTrigger { enabled: false }),
            Err(ApiError::NotBroOwner { .. })
        ));
        assert!(matches!(
            api.delete_trigger("trg-ops"),
            Err(ApiError::NotBroOwner { .. })
        ));
    }

    #[test]
    fn wave4_error_codes_have_localized_user_facing_copy() {
        let codes = [
            ("schedule_run_in_progress", Text::HostScheduleRunInProgress),
            ("task_not_rerunnable", Text::HostTaskNotRerunnable),
            (
                "routine_proposal_not_found",
                Text::HostRoutineProposalNotFound,
            ),
            (
                "routine_proposal_already_answered",
                Text::HostRoutineProposalAlreadyAnswered,
            ),
            ("routine_proposal_stale", Text::HostRoutineProposalStale),
            ("trigger_not_found", Text::HostTriggerNotFound),
            ("trigger_disabled", Text::HostTriggerDisabled),
            ("quiet_hours_invalid", Text::HostQuietHoursInvalid),
            ("webhook_bad_signature", Text::HostWebhookBadSignature),
            (
                "webhook_timestamp_outside_window",
                Text::HostWebhookTimestampOutsideWindow,
            ),
            ("webhook_replay", Text::HostWebhookReplay),
            ("webhook_body_too_large", Text::HostWebhookBodyTooLarge),
        ];
        for locale in [robroz_ui::i18n::Locale::En, robroz_ui::i18n::Locale::Zh] {
            let _guard = robroz_ui::i18n::scoped(locale);
            let generic = robroz_ui::i18n::text_in(locale, Text::ClientRequestFailed);
            for (code, key) in codes {
                let copy = copy_for_code(code);
                assert_eq!(copy, robroz_ui::i18n::text_in(locale, key));
                assert_ne!(copy, generic);
                assert!(!copy.contains(code));
            }
        }
        for (code, expected) in [
            ("schedule_run_in_progress", ApiError::ScheduleRunInProgress),
            ("task_not_rerunnable", ApiError::TaskNotRerunnable),
            ("routine_proposal_stale", ApiError::RoutineProposalStale),
        ] {
            let body = serde_json::json!({"code":code,"error":"internal detail","requestId":"internal-request"});
            assert_eq!(coded_error(&body.to_string()), Some(expected));
        }
        let forbidden = r#"{"code":"not_bro_owner","error":"internal detail"}"#;
        assert!(matches!(
            coded_error(forbidden),
            Some(ApiError::NotBroOwner { .. })
        ));
    }

    #[test]
    fn wave5_error_codes_have_localized_user_facing_copy() {
        let codes = [
            ("group_workdir_invalid", Text::HostGroupWorkdirInvalid),
            ("draft_not_found", Text::HostDraftNotFound),
            ("draft_stale", Text::HostDraftStale),
            ("draft_already_finalized", Text::HostDraftAlreadyFinalized),
            ("instruction_too_long", Text::HostInstructionTooLong),
            ("not_group_creator", Text::HostNotGroupCreator),
            ("not_group_member", Text::HostNotGroupMember),
        ];
        for locale in [robroz_ui::i18n::Locale::En, robroz_ui::i18n::Locale::Zh] {
            let _guard = robroz_ui::i18n::scoped(locale);
            let generic = robroz_ui::i18n::text_in(locale, Text::ClientRequestFailed);
            for (code, key) in codes {
                let copy = copy_for_code(code);
                assert_eq!(copy, robroz_ui::i18n::text_in(locale, key));
                assert_ne!(copy, generic);
                assert!(!copy.contains(code));
            }
        }
        for (code, expected) in [
            ("group_workdir_invalid", ApiError::GroupWorkdirInvalid),
            ("draft_not_found", ApiError::DraftNotFound),
            ("draft_stale", ApiError::DraftStale),
            ("draft_already_finalized", ApiError::DraftAlreadyFinalized),
        ] {
            let body = serde_json::json!({
                "code": code,
                "error": "raw backend detail",
                "requestId": "req-secret-123"
            });
            let parsed = coded_error(&body.to_string()).expect("coded error");
            assert_eq!(parsed, expected);
            let reason = parsed.reason();
            assert!(!reason.contains("raw backend detail"));
            assert!(!reason.contains("req-secret-123"));
        }
    }

    #[test]
    fn wave5_fake_api_group_settings_validation_and_permissions() {
        use robroz_contract::{GroupSettings, PatchGroupSettings, ReplyPolicy};
        let api = FakeApi::new(vec![])
            .with_group_settings(vec![GroupSettings::defaults("g-1")])
            .with_non_creator_groups(vec!["g-ro".into()]);

        let s = api.get_group_settings("g-1").unwrap();
        assert_eq!(s.reply_policy, ReplyPolicy::AutoRoute);

        // Invalid workdir -> GroupWorkdirInvalid
        let bad = api.patch_group_settings(
            "g-1",
            &PatchGroupSettings {
                workdir: Some(Some("../escape".into())),
                ..Default::default()
            },
        );
        assert_eq!(bad, Err(ApiError::GroupWorkdirInvalid));

        // Valid update
        let ok = api
            .patch_group_settings(
                "g-1",
                &PatchGroupSettings {
                    instructions: Some(Some("Keep answers crisp".into())),
                    workdir: Some(Some("docs/site".into())),
                    reply_policy: Some(ReplyPolicy::LeaderFirst),
                },
            )
            .unwrap();
        assert_eq!(ok.workdir.as_deref(), Some("docs/site"));
        assert_eq!(ok.reply_policy, ReplyPolicy::LeaderFirst);

        // Non-creator -> 403
        let ro = api.patch_group_settings(
            "g-ro",
            &PatchGroupSettings {
                reply_policy: Some(ReplyPolicy::MentionOnly),
                ..Default::default()
            },
        );
        assert!(matches!(ro, Err(ApiError::Status(403, _))));
    }

    #[test]
    fn wave5_fake_api_draft_lifecycle_stale_and_finalized() {
        use robroz_contract::{
            CreateDraft, DiscardDraftBody, DraftChannel, DraftStatus, PatchDraft, SendDraftBody,
        };
        let api = FakeApi::new(vec![]);
        let created = api
            .create_draft_card(
                "g-1",
                &CreateDraft {
                    bot_id: "bot-ada".into(),
                    channel: DraftChannel::Email,
                    recipients: vec!["ops@example.com".into()],
                    subject: Some("Hello".into()),
                    body: "Plain text body".into(),
                },
            )
            .unwrap();
        assert_eq!(created.revision, 1);
        assert_eq!(created.status, DraftStatus::Pending);

        // Edit bumps revision to 2
        let edited = api
            .patch_draft_card(
                &created.id,
                &PatchDraft {
                    revision: 1,
                    channel: None,
                    recipients: None,
                    subject: None,
                    body: Some("Edited body".into()),
                },
            )
            .unwrap();
        assert_eq!(edited.revision, 2);

        // Stale revision -> DraftStale
        let stale = api.patch_draft_card(
            &created.id,
            &PatchDraft {
                revision: 1,
                channel: None,
                recipients: None,
                subject: None,
                body: Some("Outdated".into()),
            },
        );
        assert_eq!(stale, Err(ApiError::DraftStale));

        // Send once -> Sent
        let sent = api
            .send_draft_card(&created.id, &SendDraftBody { revision: Some(2) })
            .unwrap();
        assert_eq!(sent.status, DraftStatus::Sent);

        // Second send or discard -> DraftAlreadyFinalized
        assert_eq!(
            api.send_draft_card(&created.id, &SendDraftBody { revision: Some(2) }),
            Err(ApiError::DraftAlreadyFinalized)
        );
        assert_eq!(
            api.discard_draft_card(&created.id, &DiscardDraftBody { revision: Some(2) }),
            Err(ApiError::DraftAlreadyFinalized)
        );

        // Unknown draft -> DraftNotFound
        assert_eq!(
            api.send_draft_card("no-such-draft", &SendDraftBody::default()),
            Err(ApiError::DraftNotFound)
        );
    }

    #[test]
    fn wave5_fake_api_bro_runtime_owner_only() {
        use robroz_contract::{Bro, PatchBroRuntime, RuntimeIsolation};
        let bros = vec![
            Bro {
                id: "bot-ada".into(),
                name: "Ada".into(),
                dm_group_id: Some("dm-ada".into()),
                avatar: None,
                owner_user_id: Some(FAKE_ME_ID.into()),
            },
            Bro {
                id: "bot-bea".into(),
                name: "Bea".into(),
                dm_group_id: Some("dm-bea".into()),
                avatar: None,
                owner_user_id: Some("u-other".into()),
            },
        ];
        let api = FakeApi::new(vec![]).with_chats(vec![], bros);
        assert_eq!(
            api.get_bro_runtime("bot-ada").unwrap().runtime.isolation,
            RuntimeIsolation::GroupShared
        );
        let updated = api
            .patch_bro_runtime(
                "bot-ada",
                &PatchBroRuntime {
                    isolation: RuntimeIsolation::PerBot,
                },
            )
            .unwrap();
        assert_eq!(updated.isolation, RuntimeIsolation::PerBot);

        let forbidden = api.patch_bro_runtime(
            "bot-bea",
            &PatchBroRuntime {
                isolation: RuntimeIsolation::PerBot,
            },
        );
        assert!(matches!(forbidden, Err(ApiError::NotBroOwner { .. })));
    }

    #[test]
    fn wave5_stale_draft_disables_send_and_edit_until_refreshed() {
        use robroz_contract::{DraftStatus, PatchDraft, SendDraftBody};
        use robroz_ui::cards::v048::DraftCardFormState;

        let api = FakeApi::new(vec![]).with_drafts(crate::source::fake_draft_cards());
        let card = api
            .list_draft_cards("g-ops", Some(DraftStatus::Pending))
            .unwrap()
            .drafts
            .into_iter()
            .find(|d| d.id == "dr-1")
            .unwrap();
        let mut form = DraftCardFormState::default();
        assert!(form.can_send_or_edit(&card));

        // Another client changes the draft first.
        api.patch_draft_card(
            &card.id,
            &PatchDraft {
                revision: card.revision,
                channel: None,
                recipients: None,
                subject: None,
                body: Some("Changed elsewhere".into()),
            },
        )
        .unwrap();
        let err = api
            .send_draft_card(
                &card.id,
                &SendDraftBody {
                    revision: Some(card.revision),
                },
            )
            .unwrap_err();
        assert_eq!(err, ApiError::DraftStale);
        form.mark_stale();

        assert!(form.stale);
        assert!(!form.can_send_or_edit(&card));
        assert!(form.can_discard(&card));
        form.start_edit(&card);
        assert!(!form.editing);

        // Still disabled while the refresh is in flight.
        form.request_refresh();
        assert!(!form.can_send_or_edit(&card));

        let refreshed = api
            .list_draft_cards("g-ops", None)
            .unwrap()
            .drafts
            .into_iter()
            .find(|d| d.id == card.id)
            .unwrap();
        form.finish_refresh();
        assert!(!form.stale);
        assert_eq!(refreshed.revision, card.revision + 1);
        assert!(form.can_send_or_edit(&refreshed));
        assert!(form.can_discard(&refreshed));
        form.start_edit(&refreshed);
        assert!(form.editing);
    }

    #[test]
    #[ignore = "requires live Wave 5 robroz-host via ROBROZ_LIVE_HOST"]
    fn wave5_http_api_against_real_host() {
        use robroz_contract::{
            CreateDraft, DiscardDraftBody, DraftChannel, DraftStatus, PatchBroRuntime, PatchDraft,
            PatchGroupSettings, ReplyPolicy, RuntimeIsolation, SendDraftBody,
            GROUP_INSTRUCTIONS_MAX_CHARS,
        };
        let host = std::env::var("ROBROZ_LIVE_HOST").expect("ROBROZ_LIVE_HOST");
        let owner_token =
            std::env::var("ROBROZ_LIVE_OWNER_TOKEN").expect("ROBROZ_LIVE_OWNER_TOKEN");
        let foreign_draft =
            std::env::var("ROBROZ_LIVE_FOREIGN_DRAFT").expect("ROBROZ_LIVE_FOREIGN_DRAFT");
        let foreign_bot =
            std::env::var("ROBROZ_LIVE_FOREIGN_BOT").expect("ROBROZ_LIVE_FOREIGN_BOT");
        let group_id = std::env::var("ROBROZ_LIVE_GROUP_ID").expect("ROBROZ_LIVE_GROUP_ID");
        let bot_id = std::env::var("ROBROZ_LIVE_BOT_ID").expect("ROBROZ_LIVE_BOT_ID");

        let owner_api = HttpApi::new(crate::conn::Conn::new(host).with_token(Some(owner_token)));

        // --- P4-1: Group settings ---
        let defaults = owner_api
            .get_group_settings(&group_id)
            .expect("GET settings");
        assert_eq!(defaults.group_id, group_id);
        assert_eq!(defaults.reply_policy, ReplyPolicy::AutoRoute);

        let patched = owner_api
            .patch_group_settings(
                &group_id,
                &PatchGroupSettings {
                    instructions: Some(Some("Keep responses concise".into())),
                    workdir: Some(Some("docs/wave5".into())),
                    reply_policy: Some(ReplyPolicy::LeaderFirst),
                },
            )
            .expect("PATCH settings");
        assert_eq!(
            patched.instructions.as_deref(),
            Some("Keep responses concise")
        );
        assert_eq!(patched.workdir.as_deref(), Some("docs/wave5"));
        assert_eq!(patched.reply_policy, ReplyPolicy::LeaderFirst);

        // Invalid workdir -> 400 group_workdir_invalid
        let bad_wd = owner_api.patch_group_settings(
            &group_id,
            &PatchGroupSettings {
                workdir: Some(Some("../escape".into())),
                ..Default::default()
            },
        );
        assert_eq!(bad_wd, Err(ApiError::GroupWorkdirInvalid));

        // Instructions > 8000 -> 400 instruction_too_long
        let too_long = owner_api.patch_group_settings(
            &group_id,
            &PatchGroupSettings {
                instructions: Some(Some("x".repeat(GROUP_INSTRUCTIONS_MAX_CHARS + 1))),
                ..Default::default()
            },
        );
        assert!(
            matches!(too_long, Err(ApiError::BadRequest(_))),
            "got {too_long:?}"
        );

        // Clear both optional fields with JSON null.
        let cleared = owner_api
            .patch_group_settings(
                &group_id,
                &PatchGroupSettings {
                    instructions: Some(None),
                    workdir: Some(None),
                    reply_policy: None,
                },
            )
            .expect("PATCH settings clear");
        assert_eq!(cleared.instructions, None);
        assert_eq!(cleared.workdir, None);
        assert_eq!(owner_api.get_group_settings(&group_id).unwrap(), cleared);
        println!("LIVE P4-1 ok");

        // --- P4-2: Draft cards ---
        let created = owner_api
            .create_draft_card(
                &group_id,
                &CreateDraft {
                    bot_id: bot_id.clone(),
                    channel: DraftChannel::Email,
                    recipients: vec!["ops@example.com".into()],
                    subject: Some("Wave 5 Live Check".into()),
                    body: "Hello from live HttpApi test".into(),
                },
            )
            .expect("POST draft");
        assert_eq!(created.revision, 1);
        assert_eq!(created.status, DraftStatus::Pending);

        let listed = owner_api
            .list_draft_cards(&group_id, None)
            .expect("GET drafts");
        assert!(listed.drafts.iter().any(|d| d.id == created.id));

        // Draft belonging to a second user's bot -> 403 not_bro_owner
        let foreign_edit = owner_api.patch_draft_card(
            &foreign_draft,
            &PatchDraft {
                revision: 1,
                channel: None,
                recipients: None,
                subject: None,
                body: Some("Not permitted".into()),
            },
        );
        assert!(
            matches!(foreign_edit, Err(ApiError::NotBroOwner { .. })),
            "got {foreign_edit:?}"
        );
        assert!(matches!(
            owner_api.send_draft_card(&foreign_draft, &SendDraftBody { revision: Some(1) }),
            Err(ApiError::NotBroOwner { .. })
        ));
        assert!(matches!(
            owner_api.discard_draft_card(&foreign_draft, &DiscardDraftBody { revision: Some(1) }),
            Err(ApiError::NotBroOwner { .. })
        ));

        // Owner edit -> revision 2
        let edited = owner_api
            .patch_draft_card(
                &created.id,
                &PatchDraft {
                    revision: 1,
                    channel: None,
                    recipients: None,
                    subject: None,
                    body: Some("Edited live body".into()),
                },
            )
            .expect("PATCH draft");
        assert_eq!(edited.revision, 2);

        // Stale revision -> 409 draft_stale
        let stale = owner_api.patch_draft_card(
            &created.id,
            &PatchDraft {
                revision: 1,
                channel: None,
                recipients: None,
                subject: None,
                body: Some("stale".into()),
            },
        );
        assert_eq!(stale, Err(ApiError::DraftStale));

        // Send once -> Sent
        let sent = owner_api
            .send_draft_card(&created.id, &SendDraftBody { revision: Some(2) })
            .expect("POST draft send");
        assert_eq!(sent.status, DraftStatus::Sent);

        // Second send -> 409 draft_already_finalized
        let send_again =
            owner_api.send_draft_card(&created.id, &SendDraftBody { revision: Some(2) });
        assert_eq!(send_again, Err(ApiError::DraftAlreadyFinalized));

        // Create second draft and discard -> Discarded, then send -> 409 draft_already_finalized
        let d2 = owner_api
            .create_draft_card(
                &group_id,
                &CreateDraft {
                    bot_id: bot_id.clone(),
                    channel: DraftChannel::Slack,
                    recipients: vec!["#ops".into()],
                    subject: None,
                    body: "Will be discarded".into(),
                },
            )
            .expect("POST draft 2");
        let discarded = owner_api
            .discard_draft_card(&d2.id, &DiscardDraftBody { revision: Some(1) })
            .expect("POST draft discard");
        assert_eq!(discarded.status, DraftStatus::Discarded);
        assert_eq!(
            owner_api.send_draft_card(&d2.id, &SendDraftBody { revision: Some(1) }),
            Err(ApiError::DraftAlreadyFinalized)
        );

        // Unknown draft -> 404 draft_not_found
        assert_eq!(
            owner_api.send_draft_card("nonexistent-draft-id", &SendDraftBody::default()),
            Err(ApiError::DraftNotFound)
        );

        // --- P4-3: Bro runtime isolation ---
        let rt0 = owner_api.get_bro_runtime(&bot_id).expect("GET bro runtime");
        assert_eq!(rt0.runtime.isolation, RuntimeIsolation::GroupShared);

        let rt1 = owner_api
            .patch_bro_runtime(
                &bot_id,
                &PatchBroRuntime {
                    isolation: RuntimeIsolation::PerBot,
                },
            )
            .expect("PATCH bro runtime -> per_bot");
        assert_eq!(rt1.isolation, RuntimeIsolation::PerBot);

        // Non-owner PATCH -> 403 not_bro_owner
        let rt_forbidden = owner_api.patch_bro_runtime(
            &foreign_bot,
            &PatchBroRuntime {
                isolation: RuntimeIsolation::GroupShared,
            },
        );
        assert!(
            matches!(rt_forbidden, Err(ApiError::NotBroOwner { .. })),
            "got {rt_forbidden:?}"
        );
    }

    #[test]
    #[ignore = "requires live robroz host (contract-v0.4.10) via ROBROZ_LIVE_HOST + ROBROZ_TOKEN"]
    fn v0410_my_tokens_against_real_host() {
        let host = std::env::var("ROBROZ_LIVE_HOST").expect("ROBROZ_LIVE_HOST");
        let admin_token = std::env::var("ROBROZ_TOKEN").expect("ROBROZ_TOKEN");
        let admin = HttpApi::new(
            crate::conn::Conn::new(host.clone()).with_token(Some(admin_token.clone())),
        );

        // Env admin token maps to bootstrap local-admin, which has no user
        // record on a fresh host: friendly 403 not_token_owner, not a crash.
        let admin_self = admin.list_my_tokens();
        println!("admin GET /api/me/tokens -> {admin_self:?}");

        let b = admin
            .create_user(&robroz_contract::CreateUser {
                name: format!(
                    "user-b-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_nanos()
                ),
                role: None,
            })
            .expect("create user B");
        let b_first = admin
            .create_user_token(
                &b.id,
                &robroz_contract::CreateUserToken {
                    label: Some("B laptop".into()),
                    expires_at: None,
                },
            )
            .expect("admin issues B token");
        let b_plain = b_first.token.clone();
        let b_api =
            HttpApi::new(crate::conn::Conn::new(host.clone()).with_token(Some(b_plain.clone())));
        assert_eq!(b_api.me().expect("B me").id, b.id);
        let last4 = b_api.configured_token_last4().expect("B last4");
        assert_eq!(last4, b_first.meta.last4);
        assert!(b_api.configured_token_equals(&b_plain));

        // list own
        let list = b_api.list_my_tokens().expect("B list own").tokens;
        assert_eq!(list.len(), 1);
        println!("B list own: {} token(s)", list.len());

        // create own
        let mine = b_api
            .create_my_token(&robroz_contract::CreateMyToken {
                label: Some("B phone".into()),
                expires_at: None,
            })
            .expect("B create own");
        assert!(mine.token.starts_with(robroz_contract::USER_TOKEN_PREFIX));
        let list = b_api.list_my_tokens().unwrap().tokens;
        assert_eq!(list.len(), 2);
        println!("B create own ok; list now {} token(s)", list.len());

        // revoke own (not the current one)
        b_api.revoke_token(&mine.meta.id).expect("B revoke own");
        let list = b_api.list_my_tokens().unwrap().tokens;
        assert!(list
            .iter()
            .any(|t| t.id == mine.meta.id && t.revoked_at.is_some()));
        println!("B revoke own ok");

        // revoke someone else's token -> 403 not_token_owner
        let admin_list_before = admin.list_users().unwrap();
        let other = admin_list_before
            .users
            .iter()
            .find(|u| u.id != b.id)
            .map(|u| u.id.clone());
        if let Some(other) = other {
            if let Ok(created) =
                admin.create_user_token(&other, &robroz_contract::CreateUserToken::default())
            {
                let r = b_api.revoke_token(&created.meta.id);
                assert_eq!(r, Err(ApiError::NotTokenOwner));
                println!("B revoke other user's token -> {r:?}");
            }
        }
        let r = b_api.revoke_token("no-such-token");
        assert_eq!(r, Err(ApiError::NotTokenOwner));
        println!("B revoke unknown id -> {r:?}");

        // fill up to 20 active (admin-issued included), then the 21st -> 409
        loop {
            let active = b_api
                .list_my_tokens()
                .unwrap()
                .tokens
                .iter()
                .filter(|t| t.revoked_at.is_none())
                .count();
            if active >= robroz_contract::SELF_TOKEN_ACTIVE_MAX {
                println!("B active tokens: {active}");
                break;
            }
            b_api
                .create_my_token(&robroz_contract::CreateMyToken::default())
                .expect("B create under limit");
        }
        let over = b_api.create_my_token(&robroz_contract::CreateMyToken::default());
        assert_eq!(over.err(), Some(ApiError::TokenLimitReached));
        println!("B 21st create -> 409 token_limit_reached");

        // revoke the token B is signed in with -> later requests 401
        b_api
            .revoke_token(&b_first.meta.id)
            .expect("B revoke current");
        let after = b_api.list_my_tokens();
        println!("after revoking current token: {after:?}");
        assert!(matches!(
            after,
            Err(ApiError::TokenRejected) | Err(ApiError::Status(401, _))
        ));
        assert!(b_api.me().is_err());
    }

    #[test]
    fn v0410_coded_errors_map_to_client_copy() {
        let _zh = robroz_ui::i18n::scoped(robroz_ui::i18n::Locale::Zh);
        assert_eq!(
            coded_error(r#"{"code":"not_token_owner","error":"raw"}"#),
            Some(ApiError::NotTokenOwner)
        );
        assert_eq!(
            coded_error(r#"{"code":"token_limit_reached","error":"raw"}"#),
            Some(ApiError::TokenLimitReached)
        );
        assert_eq!(
            ApiError::TokenLimitReached.reason(),
            "已达上限，最多 20 个有效令牌，先吊销不用的"
        );
        assert_eq!(ApiError::NotTokenOwner.reason(), "只能管理自己的令牌");
    }

    #[test]
    fn v0410_fake_my_tokens_limit_and_unavailable() {
        let api = FakeApi::new(vec![]);
        let mine = api.list_my_tokens().unwrap().tokens;
        assert!(mine.iter().all(|t| t.user_id == FAKE_ME_ID));
        assert_eq!(api.configured_token_last4().as_deref(), Some("9f2a"));
        let body = robroz_contract::CreateMyToken::default();
        loop {
            let active = api
                .list_my_tokens()
                .unwrap()
                .tokens
                .iter()
                .filter(|t| t.revoked_at.is_none())
                .count();
            if active >= robroz_contract::SELF_TOKEN_ACTIVE_MAX {
                break;
            }
            let created = api.create_my_token(&body).unwrap();
            assert!(created.token.starts_with("rbzu_FAKE_"));
        }
        assert_eq!(
            api.create_my_token(&body).err(),
            Some(ApiError::TokenLimitReached)
        );
    }

    #[test]
    fn v049_coded_errors_map_without_raw_host_text() {
        let _zh = robroz_ui::i18n::scoped(robroz_ui::i18n::Locale::Zh);
        assert_eq!(
            coded_error(r#"{"code":"not_admin","error":"raw","requestId":"r1"}"#),
            Some(ApiError::NotAdmin)
        );
        assert_eq!(
            coded_error(r#"{"code":"user_name_taken","error":"raw","requestId":"r2"}"#),
            Some(ApiError::UserNameTaken)
        );
        assert_eq!(
            coded_error(r#"{"code":"user_not_found","error":"raw"}"#),
            Some(ApiError::UserNotFound)
        );
        assert_eq!(
            coded_error(r#"{"code":"token_not_found","error":"raw"}"#),
            Some(ApiError::TokenNotFound)
        );
        assert_eq!(ApiError::UserNameTaken.reason(), "用户名已被占用");
        assert_eq!(ApiError::NotAdmin.reason(), "只有管理员能这样做");
    }

    #[test]
    fn v049_fake_api_users_and_tokens_lifecycle() {
        let api = FakeApi::new(vec![]);
        let users = api.list_users().unwrap().users;
        assert!(users.len() >= 3);

        // Duplicate name returns 409 UserNameTaken.
        let dup = api.create_user(&robroz_contract::CreateUser {
            name: "alice".into(),
            role: None,
        });
        assert_eq!(dup, Err(ApiError::UserNameTaken));

        // New user creation succeeds.
        let bob = api
            .create_user(&robroz_contract::CreateUser {
                name: "bob".into(),
                role: Some(robroz_contract::UserRole::Member),
            })
            .unwrap();
        assert_eq!(bob.name, "bob");

        // Create token returns obviously fake token and shows in list.
        let created = api
            .create_user_token(
                &bob.id,
                &robroz_contract::CreateUserToken {
                    label: Some("ci-runner".into()),
                    expires_at: None,
                },
            )
            .unwrap();
        assert!(created.token.starts_with("rbzu_FAKE_"));
        let listed = api.list_user_tokens(&bob.id).unwrap().tokens;
        assert_eq!(listed.len(), 1);
        assert!(listed[0].revoked_at.is_none());

        // Revoke is idempotent and marks revoked_at.
        api.revoke_token(&created.meta.id).unwrap();
        api.revoke_token(&created.meta.id).unwrap();
        let listed_after = api.list_user_tokens(&bob.id).unwrap().tokens;
        assert!(listed_after[0].revoked_at.is_some());
    }

    #[test]
    fn v0411_coded_errors_map_without_raw_host_text() {
        let _zh = robroz_ui::i18n::scoped(robroz_ui::i18n::Locale::Zh);
        assert_eq!(
            coded_error(r#"{"code":"bro_has_active_tasks","error":"raw"}"#),
            Some(ApiError::BroHasActiveTasks)
        );
        assert_eq!(
            coded_error(r#"{"code":"bro_description_too_long","error":"raw"}"#),
            Some(ApiError::BroDescriptionTooLong)
        );
        assert_eq!(
            coded_error(r#"{"code":"bro_paused","error":"raw"}"#),
            Some(ApiError::BroPaused)
        );
        assert_eq!(
            coded_error(r#"{"code":"bro_id_reserved","error":"raw"}"#),
            Some(ApiError::BroIdReserved)
        );
        assert!(!ApiError::BroHasActiveTasks.reason().contains("raw"));
        assert!(!ApiError::BroPaused.reason().contains("raw"));
    }

    #[test]
    fn v0411_fake_api_bro_contacts_lifecycle() {
        let api = FakeApi::new(vec![]);
        let ada = api.create_bro(Some("Ada"), None).unwrap();
        let bid = ada.id.as_str();
        let det = api.bro_detail(bid).unwrap();
        assert_eq!(det.bro.id, bid);
        assert!(!det.paused);

        // Description > 500 chars fails with BroDescriptionTooLong.
        let too_long = "a".repeat(501);
        let err = api.patch_bro_profile(
            bid,
            &robroz_contract::PatchBroProfile {
                name: None,
                avatar: None,
                description: Some(Some(too_long)),
            },
        );
        assert_eq!(err, Err(ApiError::BroDescriptionTooLong));

        // Valid description updates detail.
        let updated = api
            .patch_bro_profile(
                bid,
                &robroz_contract::PatchBroProfile {
                    name: None,
                    avatar: None,
                    description: Some(Some("负责发版和值班".into())),
                },
            )
            .unwrap();
        assert_eq!(updated.description.as_deref(), Some("负责发版和值班"));

        // Prefs patch + batch list.
        let prefs = api
            .patch_bro_prefs(
                bid,
                &robroz_contract::PatchBroPrefs {
                    pinned: Some(true),
                    hidden: Some(false),
                },
            )
            .unwrap();
        assert!(prefs.pinned);
        let all = api.bros_prefs().unwrap();
        assert!(all.prefs.iter().any(|p| p.bro_id == bid && p.pinned));

        // Pause / resume + pause-all / resume-all.
        api.pause_bro(bid).unwrap();
        assert!(api.bro_detail(bid).unwrap().paused);
        api.resume_bro(bid).unwrap();
        assert!(!api.bro_detail(bid).unwrap().paused);
        api.pause_all_bros().unwrap();
        assert!(api.bro_detail(bid).unwrap().paused);
        api.resume_all_bros().unwrap();
        assert!(!api.bro_detail(bid).unwrap().paused);

        // Copy + delete.
        let copied = api.copy_bro(bid).unwrap();
        assert!(copied.bro.name.ends_with(" 副本"));
        api.delete_bro(&copied.bro.id).unwrap();
    }

    #[test]
    #[ignore = "requires ROBROZ_LIVE_HOST and ROBROZ_TOKEN against a live v0.4.12 host"]
    fn v0411_bro_contacts_against_real_host() {
        let base = std::env::var("ROBROZ_LIVE_HOST").expect("ROBROZ_LIVE_HOST");
        let token = std::env::var("ROBROZ_TOKEN").ok();
        let api = HttpApi::new(Conn::new(base).with_token(token));

        // Create a fresh bro for isolated testing.
        let bro = api
            .create_bro(Some("测试联系人"), None)
            .expect("create_bro");
        let dm = bro.dm_group_id.clone().expect("dm_group_id");

        // 1. Detail + description update + >500 rejection.
        let det = api.bro_detail(&bro.id).expect("bro_detail");
        assert_eq!(det.bro.id, bro.id);
        assert!(!det.paused);
        let too_long = "测".repeat(501);
        assert_eq!(
            api.patch_bro_profile(
                &bro.id,
                &robroz_contract::PatchBroProfile {
                    name: None,
                    avatar: None,
                    description: Some(Some(too_long)),
                },
            ),
            Err(ApiError::BroDescriptionTooLong)
        );
        let updated = api
            .patch_bro_profile(
                &bro.id,
                &robroz_contract::PatchBroProfile {
                    name: None,
                    avatar: None,
                    description: Some(Some("真实 host 联调说明".into())),
                },
            )
            .expect("patch description");
        assert_eq!(updated.description.as_deref(), Some("真实 host 联调说明"));

        // 2. Prefs (PATCH + batch GET /api/bros/prefs).
        let p = api
            .patch_bro_prefs(
                &bro.id,
                &robroz_contract::PatchBroPrefs {
                    pinned: Some(true),
                    hidden: Some(true),
                },
            )
            .expect("patch prefs");
        assert!(p.pinned && p.hidden);
        let prefs_list = api.bros_prefs().expect("bros_prefs");
        assert!(prefs_list
            .prefs
            .iter()
            .any(|x| x.bro_id == bro.id && x.pinned && x.hidden));

        // 3. Pause -> 409 bro_paused on POST /api/groups/{id}/tasks, and say() returns task: None -> Resume.
        api.pause_bro(&bro.id).expect("pause_bro");
        assert!(api.bro_detail(&bro.id).expect("detail paused").paused);
        let create_task_body = serde_json::json!({
            "prompt": "paused test",
            "assigneeBotId": bro.id,
        })
        .to_string();
        let task_paused = api.post(&format!("/api/groups/{dm}/tasks"), Some(create_task_body));
        assert_eq!(task_paused, Err(ApiError::BroPaused));
        let said_paused = api.say(&dm, "paused dm note").expect("say while paused");
        assert!(said_paused.task.is_none());
        api.resume_bro(&bro.id).expect("resume_bro");
        assert!(!api.bro_detail(&bro.id).expect("detail resumed").paused);

        // 4. Pause-all / Resume-all.
        api.pause_all_bros().expect("pause_all_bros");
        assert!(
            api.bro_detail(&bro.id)
                .expect("detail after pause-all")
                .paused
        );
        api.resume_all_bros().expect("resume_all_bros");
        assert!(
            !api.bro_detail(&bro.id)
                .expect("detail after resume-all")
                .paused
        );

        // 5. Copy -> name ends with " 副本" -> Delete copy.
        let copied = api.copy_bro(&bro.id).expect("copy_bro");
        assert_eq!(copied.bro.name, "测试联系人 副本");
        assert_eq!(copied.description.as_deref(), Some("真实 host 联调说明"));
        api.delete_bro(&copied.bro.id).expect("delete copy");

        // 6. Delete original bro cleanly.
        api.delete_bro(&bro.id).expect("delete bro");
    }
    #[test]
    fn v0413_coded_errors_map_without_raw_host_text() {
        let _zh = robroz_ui::i18n::scoped(robroz_ui::i18n::Locale::Zh);
        let cases = [
            (
                r#"{"code":"delegation_not_accepted","error":"raw backend msg","requestId":"req-secret-1"}"#,
                ApiError::DelegationNotAccepted,
            ),
            (
                r#"{"code":"delegation_cycle","error":"raw backend msg","requestId":"req-secret-2"}"#,
                ApiError::DelegationCycle,
            ),
            (
                r#"{"code":"delegation_limit_reached","error":"raw backend msg","requestId":"req-secret-3"}"#,
                ApiError::DelegationLimitReached,
            ),
            (
                r#"{"code":"delegation_depth_exceeded","error":"raw backend msg","requestId":"req-secret-4"}"#,
                ApiError::DelegationDepthExceeded,
            ),
            (
                r#"{"code":"delegation_prompt_too_long","error":"raw backend msg","requestId":"req-secret-5"}"#,
                ApiError::DelegationPromptTooLong,
            ),
        ];
        for (raw, expected) in cases {
            assert_eq!(coded_error(raw), Some(expected.clone()), "raw={raw}");
            let reason = expected.reason();
            assert!(!reason.is_empty());
            assert!(!reason.contains("raw backend msg"));
            assert!(!reason.contains("req-secret"));
        }

        // 403 approval_forbidden for delegated child task approval card (A's owner vs B's owner).
        let forb = coded_error(
            r#"{"error":"raw secret","code":"approval_forbidden","reason":"not_owner","ownerName":"B的主人","message":"raw msg","requestId":"req-999"}"#,
        );
        assert_eq!(
            forb,
            Some(ApiError::NotApprovalOwner {
                owner: Some("B的主人".into())
            })
        );
        let reason = forb.unwrap().reason();
        assert!(!reason.contains("raw secret"));
        assert!(!reason.contains("req-999"));
    }

    #[test]
    fn v0413_thread_events_decode_per_event_skips_unknown_kinds() {
        let body = r#"{
            "groupId": "g-1",
            "rootMessage": {
                "id": "m-root",
                "kind": "text",
                "body": "Root",
                "createdAt": "2026-12-30T01:00:00Z"
            },
            "events": [
                {"type":"message","id":"m-1","kind":"text","body":"before","createdAt":"2026-12-30T01:00:01Z"},
                {"type":"future_event_v99","id":"f-1","payload":123},
                {"type":"delegation","id":"delegation:t2","parentTaskId":"t1","fromBotId":"b1","toBotId":"b2","taskId":"t2","state":"running","brief":"check"},
                {"type":"message","id":"bad-missing-fields"},
                {"type":"message","id":"m-2","kind":"text","body":"after","createdAt":"2026-12-30T01:00:02Z"}
            ],
            "replyCount": 2,
            "nextCursor": "cur-2"
        }"#;
        let page = decode_thread_events(body).expect("per-event decode succeeds");
        assert_eq!(page.group_id, "g-1");
        assert_eq!(page.root_message.id, "m-root");
        assert_eq!(page.reply_count, 2);
        assert_eq!(page.next_cursor.as_deref(), Some("cur-2"));
        assert_eq!(page.events.len(), 2, "unknown and malformed events skipped");
        let ids: Vec<&str> = page
            .events
            .iter()
            .filter_map(|e| match e {
                robroz_contract::Event::Message { id, .. } => Some(id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(ids, vec!["m-1", "m-2"]);

        // Invalid top-level envelope still errors.
        assert!(matches!(
            decode_thread_events("{not json"),
            Err(ApiError::Decode(_))
        ));
    }

    #[test]
    fn v0413_fake_api_delegation_settings_owner_only() {
        let bros = vec![
            Bro {
                id: "bot-ada".into(),
                name: "Ada".into(),
                dm_group_id: Some("dm-ada".into()),
                avatar: None,
                owner_user_id: Some(FAKE_ME_ID.into()),
            },
            Bro {
                id: "bot-bea".into(),
                name: "Bea".into(),
                dm_group_id: Some("dm-bea".into()),
                avatar: None,
                owner_user_id: Some("u-other".into()),
            },
        ];
        let api = FakeApi::new(vec![]).with_chats(vec![], bros);
        assert!(!api
            .get_bro_runtime("bot-ada")
            .unwrap()
            .accepts_delegations_from_others());
        let saved = api
            .patch_bro_delegation_settings(
                "bot-ada",
                &robroz_contract::PatchBroDelegationSettings {
                    accept_delegations_from_others: true,
                },
            )
            .unwrap();
        assert!(saved.accept_delegations_from_others);
        assert!(api
            .get_bro_runtime("bot-ada")
            .unwrap()
            .accepts_delegations_from_others());

        // Non-owner PATCH -> 403 not_bro_owner.
        let err = api.patch_bro_delegation_settings(
            "bot-bea",
            &robroz_contract::PatchBroDelegationSettings {
                accept_delegations_from_others: true,
            },
        );
        assert!(matches!(err, Err(ApiError::NotBroOwner { .. })));

        // Create & list task delegations + prompt length check.
        let created = api
            .create_task_delegation(
                "t-parent",
                &robroz_contract::CreateDelegation {
                    to_bot_id: "bot-bea".into(),
                    prompt: "Check logs".into(),
                },
            )
            .unwrap();
        assert_eq!(created.parent_task_id, "t-parent");
        assert_eq!(created.to_bot_id, "bot-bea");
        let listed = api.list_task_delegations("t-parent").unwrap();
        assert_eq!(listed.delegations.len(), 1);
        let too_long = api.create_task_delegation(
            "t-parent",
            &robroz_contract::CreateDelegation {
                to_bot_id: "bot-bea".into(),
                prompt: "x".repeat(robroz_contract::DELEGATION_PROMPT_MAX + 1),
            },
        );
        assert_eq!(too_long, Err(ApiError::DelegationPromptTooLong));
    }
}

#[cfg(test)]
mod thread_card_tests {
    use super::*;
    use robroz_contract::Event;
    use robroz_ui::cards::threads::ThreadDrawer;
    use serde_json::json;

    fn board(answered: bool) -> serde_json::Value {
        let summary = if answered {
            "线程里选哪个？\n已选：方案甲"
        } else {
            "线程里选哪个？"
        };
        json!({
            "type": "delivery",
            "id": "ob-thread",
            "summary": summary,
            "path": "",
            "briefing": false,
            "createdAt": "2026-12-30T00:00:00.000Z",
            "botId": "bot-a",
            "botName": "A",
            "threadRootId": "m-root",
            "component": {
                "kind": "option_board",
                "fallbackText": summary,
                "botId": "bot-a",
                "botName": "A",
                "question": "线程里选哪个？",
                "multi": false,
                "options": [{"id": "a", "label": "方案甲"}, {"id": "b", "label": "方案乙"}],
                "answer": if answered { json!(["a"]) } else { serde_json::Value::Null },
                "answeredAt": null,
                "answeredBy": null
            }
        })
    }

    fn page(event: serde_json::Value) -> String {
        json!({
            "groupId": "g1",
            "rootMessage": {
                "id": "m-root",
                "kind": "text",
                "body": "root",
                "createdAt": "2026-12-30T00:00:00.000Z"
            },
            "events": [event],
            "replyCount": 1
        })
        .to_string()
    }

    #[test]
    fn thread_cards_decoded_on_a_background_thread_reach_the_drawer() {
        let body = page(board(false));
        let loaded = std::thread::spawn(move || decode_thread_page(&body).expect("decode"))
            .join()
            .expect("thread");
        assert_eq!(loaded.components.len(), 1);
        assert_eq!(loaded.components[0].id, "ob-thread");
        assert!(!loaded.components[0].is_answered());

        let mut drawer = ThreadDrawer::open("g1".into(), "m-root".into());
        drawer.loaded(loaded.page, loaded.components);
        assert_eq!(drawer.components.len(), 1);
        assert_eq!(drawer.events.len(), 1);
    }

    #[test]
    fn repushed_thread_board_updates_the_open_drawer_in_place() {
        let loaded = decode_thread_page(&page(board(false))).unwrap();
        let mut drawer = ThreadDrawer::open("g1".into(), "m-root".into());
        drawer.loaded(loaded.page, loaded.components);

        let answered_raw = board(true);
        let answered_card = robroz_ui::cards::v0414::read_card(&answered_raw);
        let answered: Event = serde_json::from_value(answered_raw).unwrap();
        drawer.apply_delivery(&answered, answered_card);
        assert_eq!(drawer.events.len(), 1, "re-push must not duplicate");
        assert_eq!(drawer.components.len(), 1);
        assert!(drawer.components[0].is_answered());
        assert_eq!(
            drawer.components[0].chosen_labels(),
            vec!["方案甲".to_string()]
        );

        // A delivery that is not in this thread leaves the drawer alone.
        let other = json!({
            "type": "delivery",
            "id": "other",
            "summary": "别的",
            "path": "",
            "briefing": false,
            "createdAt": "2026-12-30T00:00:00.000Z"
        });
        let other: Event = serde_json::from_value(other).unwrap();
        drawer.apply_delivery(&other, None);
        assert_eq!(drawer.events.len(), 1);
        assert!(drawer.components[0].is_answered());
    }
}
