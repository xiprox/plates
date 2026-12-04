//! What a copy of Plates sends over the link for each of its sessions, and what the other
//! computer's rack makes of it (record/areas/link/01-link.md). The other computer can read none of
//! the session's files, so the message carries everything the tile, its hover card, and its task
//! list show.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    pulls::PullLink,
    session::{BackgroundTask, Recent, Session, SessionState, Step, StepStatus, WrapUp},
    tasks::TaskList,
};

/// One session, as the computer it runs on sends it. A field an older Plates didn't send reads
/// as empty, so the two computers can run different versions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shared {
    pub id: String,
    pub folder: PathBuf,
    pub title: String,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub parent: Option<String>,
    pub state: SessionState,
    /// Milliseconds since 1970 on the sending computer's clock.
    pub state_since: u64,
    /// When the session turned to `state`, other than by a read, as the sending computer's clock
    /// gave it, or 0 from a Plates that didn't send it, which then counts `state_since`.
    #[serde(default)]
    pub turned_at: u64,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub line: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub wrap_up: Option<WrapUp>,
    #[serde(default)]
    pub background: Vec<BackgroundTask>,
    #[serde(default)]
    pub plan: Vec<SharedStep>,
    #[serde(default)]
    pub recent: Vec<SharedRecent>,
    #[serde(default)]
    pub question: bool,
    #[serde(default)]
    pub asks: Option<bool>,
    /// Whether the turn the tile shows ended with a ping, which rings the tone here too.
    #[serde(default)]
    pub pinged: bool,
    #[serde(default)]
    pub ended_at: Option<u64>,
    #[serde(default)]
    pub pulls: Vec<SharedPull>,
    #[serde(default)]
    pub control_ids: Vec<String>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub tasks: Option<TaskList>,
    /// Whether you read the turn on the sending computer: its session is done, or at your turn
    /// after a look. A Plates that didn't send it reads as false.
    #[serde(default)]
    pub read: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedStep {
    pub text: String,
    /// `pending`, `in_progress`, or `completed`.
    pub status: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedRecent {
    pub text: String,
    pub failed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedPull {
    pub url: String,
    pub repo: String,
    pub number: u64,
    pub open: bool,
    pub dismissed: bool,
}

pub(crate) use crate::store::{ms, time};

/// The JSON this computer sends for one of its own sessions, with the branch it read for the
/// session's folder and the session's task list.
pub fn share(s: &Session, branch: Option<String>, tasks: Option<&TaskList>) -> Value {
    let shared = Shared {
        id: s.id.clone(),
        folder: s.folder.clone(),
        title: s.title(),
        app_id: s.app_id.clone(),
        parent: s.app_parent.clone(),
        // A done turn is an unread one read on this computer. It goes as unread with `read`
        // set, so a Plates from before 0.14.0, which doesn't know `read`, shows it unread.
        state: match s.state {
            SessionState::Done => SessionState::Unread,
            state => state,
        },
        state_since: ms(s.state_since),
        turned_at: ms(s.turned_at),
        summary: s.summary.clone(),
        line: s.line.clone(),
        message: s.message.clone(),
        wrap_up: s.wrap_up.clone(),
        background: s.background.clone(),
        plan: s
            .plan
            .iter()
            .map(|step| SharedStep {
                text: step.text.clone(),
                status: match step.status {
                    StepStatus::Pending => "pending",
                    StepStatus::InProgress => "in_progress",
                    StepStatus::Completed => "completed",
                }
                .to_string(),
            })
            .collect(),
        recent: s
            .recent
            .iter()
            .map(|r| SharedRecent {
                text: r.text.clone(),
                failed: r.failed,
            })
            .collect(),
        question: s.question,
        asks: s.asks,
        pinged: s.state == SessionState::YourTurn && s.pinged_at == Some(s.state_since),
        ended_at: s.ended_at.map(ms),
        pulls: s
            .pulls
            .iter()
            .map(|p| SharedPull {
                url: p.url.clone(),
                repo: p.repo.clone(),
                number: p.number,
                open: p.open,
                dismissed: p.dismissed,
            })
            .collect(),
        control_ids: s.control_ids.clone(),
        branch,
        tasks: tasks.cloned(),
        read: s.turn_read(),
    };
    serde_json::to_value(shared).unwrap_or(Value::Null)
}

/// Reads one session the other computer sent, or `None` for JSON that isn't one.
pub fn read(value: &Value) -> Option<Shared> {
    serde_json::from_value(value.clone()).ok()
}

/// The ID a remote session's tile goes by on this computer: the other computer's endpoint ID and
/// the session's own ID, so it can't match a session of this computer's, whose hook events name
/// sessions by their own IDs alone.
pub fn tile_id(computer: &str, id: &str) -> String {
    format!("{computer}/{id}")
}

impl Shared {
    pub(crate) fn steps(&self) -> Vec<Step> {
        self.plan
            .iter()
            .map(|step| Step {
                text: step.text.clone(),
                status: match step.status.as_str() {
                    "completed" => StepStatus::Completed,
                    "in_progress" => StepStatus::InProgress,
                    _ => StepStatus::Pending,
                },
            })
            .collect()
    }

    pub(crate) fn recents(&self) -> Vec<Recent> {
        self.recent
            .iter()
            .map(|r| Recent {
                text: r.text.clone(),
                failed: r.failed,
            })
            .collect()
    }

    pub(crate) fn pull_links(&self) -> Vec<PullLink> {
        self.pulls
            .iter()
            .map(|p| PullLink {
                url: p.url.clone(),
                repo: p.repo.clone(),
                number: p.number,
                open: p.open,
                dismissed: p.dismissed,
            })
            .collect()
    }
}
