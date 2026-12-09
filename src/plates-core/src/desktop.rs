//! The Claude desktop app's own file for each of its sessions, which holds the title its sidebar
//! shows, generated or given, the app's own ID for the session, and the Claude Code session IDs
//! the hooks carry.
//!
//! The app doesn't document these files (record/areas/hooks/log.md), so what Plates reads from
//! them is a nicety: when a file is missing or unreadable, the tile falls back to its other
//! titles, and clicking it opens nothing.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::Value;

use crate::pulls::{self, PullLink};

/// How long a session ID that no file names waits before another search: `FIRST_RETRY` after its
/// first miss, doubling after each miss up to `RETRY_AFTER`. A new sub-session's file names its
/// parent only after the session's first hook events (record/areas/hooks/log.md, 2026-11-16), so
/// the first retries come soon, and a session the app doesn't keep, such as one in a terminal,
/// soon searches only every 30s rather than on every event.
const FIRST_RETRY: Duration = Duration::from_secs(2);
const RETRY_AFTER: Duration = Duration::from_secs(30);

/// The folder of the app's session files: on Windows,
/// `%LOCALAPPDATA%\Claude-Data\claude_<package id>\claude-code-sessions\`, for the app installed
/// as a Windows package (measured on Windows 11 25H2, 2026-11-15), and on macOS,
/// `~/Library/Application Support/Claude/claude-code-sessions/` (measured on macOS 26.5.2,
/// 2026-11-16). Both hold each session's file a few folders down.
pub fn sessions_folder() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        let folder = dirs::config_dir()?
            .join("Claude")
            .join("claude-code-sessions");
        return folder.is_dir().then_some(folder);
    }
    if !cfg!(windows) {
        return None;
    }
    let data = dirs::data_local_dir()?.join("Claude-Data");
    fs::read_dir(&data)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("claude_"))
        .map(|e| e.path().join("claude-code-sessions"))
        .find(|p| p.is_dir())
}

/// What the app's file says about one session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppSession {
    /// The title the app shows for the session.
    pub title: Option<String>,
    /// The app's own ID for the session, such as `local_e4c2b1b0-16ce-4c53-be73-25a5e5fc8bd2`.
    pub id: Option<String>,
    /// When you last opened the session in the app, its `lastFocusedAt`. The app sets it each
    /// time the session becomes visible, and not while you keep watching it (read in the Claude
    /// desktop app 5.11492.5.0, app.asar, the handler that logs
    /// `desktop_ccd_session_visibility_changed`).
    pub focused_at: Option<SystemTime>,
    /// The app's own ID for the session the app's sidebar shows this one under. A session you
    /// put under another with the sidebar's "Nest under" has that one's ID in
    /// `displayParentSessionId`, which "Detach to top level" clears
    /// (read in the Claude desktop app 18.35363.2 for macOS, app.asar, `setDisplayParent`; seen
    /// by the user on macOS 27.2.1, 2026-12-09, record/areas/hooks/log.md). Otherwise it's the
    /// session this one was started from, its `spawnedFrom.sessionId` (measured on Windows 11
    /// 25H2, 2026-11-15, the same log), unless its `lineageDetached` is true, which the sidebar
    /// shows on its own (seen by the user on Windows 11 25H2, 2026-11-16, the same log).
    pub parent: Option<String>,
    /// The Claude Code session the app runs the session in, its `cliSessionId`. The app can move a
    /// session to a new Claude Code session, and then lists the earlier one in
    /// `priorCliSessionIds` (measured on Windows 11 25H2, 2026-11-16, record/areas/hooks/log.md).
    pub cli_id: Option<String>,
    /// The pull requests the app links to the session, in the order the app linked them.
    pub pulls: Vec<PullLink>,
    /// Whether the app archived the session, its `isArchived`.
    pub archived: bool,
    /// The session's Remote Control IDs, its `bridgeSessionIds`, which another computer's app
    /// opens it by.
    pub control_ids: Vec<String>,
}

/// The link that opens a session running on another computer, `claude://code/session_<id>`, by
/// the last of its Remote Control IDs. An earlier ID opens an archived copy of the session, and
/// the app adds an ID to the end of the list each time Remote Control turns on for the session,
/// so the last is the one in use (measured on macOS 27.2.1, 2026-12-04; that it opens the session
/// live is unverified, as record/areas/hooks/log.md says).
/// The app takes an ID that starts `session_` or `cse_` (read in the Claude desktop app 18.19841.1
/// for macOS), and any other text makes no link, so a file's odd entry can't make one that opens
/// something else.
pub fn remote_link(control_ids: &[String]) -> Option<String> {
    let control_id = control_ids.last()?;
    let rest = control_id
        .strip_prefix("session_")
        .or_else(|| control_id.strip_prefix("cse_"))?;
    let ok =
        !rest.is_empty() && rest.len() <= 64 && rest.chars().all(|c| c.is_ascii_alphanumeric());
    ok.then(|| format!("claude://code/{control_id}"))
}

/// The link that opens a session in the app by its own ID:
/// `claude://code/continue?session=local_<id>`. The app takes only an ID that matches
/// `^local_[A-Za-z0-9-]{1,64}$`, and opens the session unless it's archived (read in the Claude
/// desktop app 5.11492.5.0, app.asar, its `claude://` link handler; measured on Windows 11 25H2,
/// 2026-11-15, record/areas/hooks/log.md).
pub fn session_link(app_id: &str) -> Option<String> {
    let rest = app_id.strip_prefix("local_")?;
    let valid = (1..=64).contains(&rest.len())
        && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    valid.then(|| format!("claude://code/continue?session={app_id}"))
}

/// The link that opens the app's page for a new Claude Code session, `claude://code/new`, with
/// `folder` chosen for the session when there's one, as in `claude://code/new?folder=/Users/x/app`.
/// The app takes a folder inside a worktree, `<repo>/.claude/worktrees/<name>`, as the
/// repository's own, so a new session from a worktree session's tile opens on its project (read in
/// the Claude desktop app 6.28899.6 for macOS, app.asar, its `claude://` link handler and the
/// function it maps a worktree's folder with).
pub fn new_session_link(folder: Option<&Path>) -> String {
    // An event without a `cwd` leaves a session's folder empty, and the app passes a relative
    // folder on unmapped, so only an absolute one goes in the link.
    match folder.filter(|f| f.is_absolute()).and_then(Path::to_str) {
        Some(folder) => format!("claude://code/new?folder={}", query_value(folder)),
        None => "claude://code/new".to_string(),
    }
}

// `text` as a value in a link's query, with each byte but a letter, a digit, or one of - . _ ~ /
// written as %XX, so a folder's spaces, and Windows' \ and :, reach the app as they are.
fn query_value(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Finds and reads the app's file for a Claude Code session ID.
pub struct AppSessions {
    folder: Option<PathBuf>,
    files: HashMap<String, PathBuf>,
    misses: HashMap<String, Miss>,
    read: HashMap<PathBuf, (SystemTime, Option<AppSession>)>,
}

/// A search that found no file for a session ID.
struct Miss {
    at: Instant,
    /// The wall-clock time the search began, since a file last modified before then was read in
    /// that search and can't name the ID.
    began: SystemTime,
    /// How long until the next search.
    wait: Duration,
}

impl AppSessions {
    pub fn new(folder: Option<PathBuf>) -> Self {
        AppSessions {
            folder,
            files: HashMap::new(),
            misses: HashMap::new(),
            read: HashMap::new(),
        }
    }

    /// What the app's file says about the session, or `None` when no file of the app's names it.
    pub fn get(&mut self, session_id: &str) -> Option<AppSession> {
        let file = match self.files.get(session_id) {
            Some(file) => file.clone(),
            None => {
                let file = self.find(session_id)?;
                self.files.insert(session_id.to_string(), file.clone());
                file
            }
        };
        let modified = fs::metadata(&file).and_then(|m| m.modified()).ok()?;
        if let Some((at, session)) = self.read.get(&file)
            && *at == modified
        {
            return session.clone();
        }
        let session = read_session(&file, session_id);
        self.read.insert(file, (modified, session.clone()));
        session
    }

    fn find(&mut self, session_id: &str) -> Option<PathBuf> {
        let (since, wait) = match self.misses.get(session_id) {
            Some(miss) if miss.at.elapsed() < miss.wait => return None,
            Some(miss) => (Some(miss.began), (miss.wait * 2).min(RETRY_AFTER)),
            None => (None, FIRST_RETRY),
        };
        let began = SystemTime::now();
        let found = self
            .folder
            .as_deref()
            .and_then(|folder| search(folder, session_id, since));
        if found.is_none() {
            let at = Instant::now();
            self.misses
                .insert(session_id.to_string(), Miss { at, began, wait });
        }
        found
    }
}

// The app keeps hundreds of files of about 300KB each, 101MB in all on our PC, so reading them
// all takes about 200ms (measured on Windows 11 25H2, 2026-11-15). The app writes a session's
// file as the session runs, so the search reads the newest first, and after a miss it reads only
// the files changed since. It looks for the ID in each file's bytes, and parses only a file that
// holds it, to check the ID is the session's own.
fn search(folder: &Path, session_id: &str, since: Option<SystemTime>) -> Option<PathBuf> {
    let needle = session_id.as_bytes();
    if needle.is_empty() {
        return None;
    }
    let mut files = Vec::new();
    let mut dirs = vec![folder.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !(name.starts_with("local_") && name.ends_with(".json")) {
                continue;
            }
            let Ok(modified) = entry.metadata().and_then(|m| m.modified()) else {
                continue;
            };
            if since.is_none_or(|since| modified >= since) {
                files.push((modified, path));
            }
        }
    }
    files.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    files.into_iter().map(|(_, path)| path).find(|path| {
        fs::read(path).is_ok_and(|bytes| {
            bytes.windows(needle.len()).any(|w| w == needle) && names_session(&bytes, session_id)
        })
    })
}

fn names_session(bytes: &[u8], session_id: &str) -> bool {
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else {
        return false;
    };
    v.get("cliSessionId").and_then(Value::as_str) == Some(session_id)
        || v.get("priorCliSessionIds")
            .and_then(Value::as_array)
            .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(session_id)))
}

fn read_session(file: &Path, session_id: &str) -> Option<AppSession> {
    let bytes = fs::read(file).ok()?;
    if !names_session(&bytes, session_id) {
        return None;
    }
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    let text = |key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
    };
    Some(AppSession {
        title: text("title"),
        id: text("sessionId"),
        focused_at: v
            .get("lastFocusedAt")
            .and_then(Value::as_u64)
            .map(|ms| UNIX_EPOCH + Duration::from_millis(ms)),
        parent: v
            .get("displayParentSessionId")
            .and_then(Value::as_str)
            .filter(|id| id.starts_with("local_"))
            .or_else(|| {
                v.get("spawnedFrom")
                    .and_then(|s| s.get("sessionId"))
                    .and_then(Value::as_str)
                    .filter(|id| id.starts_with("local_"))
                    .filter(|_| v.get("lineageDetached").and_then(Value::as_bool) != Some(true))
            })
            .map(str::to_string),
        cli_id: text("cliSessionId"),
        pulls: pulls::links(v.get("prs")),
        archived: v.get("isArchived").and_then(Value::as_bool) == Some(true),
        control_ids: v
            .get("bridgeSessionIds")
            .and_then(Value::as_array)
            .map(|ids| {
                ids.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("plates-core-desktop-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("account").join("org")).unwrap();
        dir
    }

    fn write(dir: &Path, name: &str, body: Value) -> PathBuf {
        let path = dir.join("account").join("org").join(name);
        fs::write(&path, body.to_string()).unwrap();
        path
    }

    fn title(sessions: &mut AppSessions, session_id: &str) -> Option<String> {
        sessions.get(session_id).and_then(|s| s.title)
    }

    #[test]
    fn a_new_session_link_carries_its_folder_as_a_query_value() {
        assert_eq!(new_session_link(None), "claude://code/new");
        assert_eq!(
            new_session_link(Some(Path::new(""))),
            "claude://code/new",
            "a relative folder stays out"
        );
        // An absolute folder needs a drive on Windows, so each OS writes its own.
        let (folder, query) = if cfg!(windows) {
            (
                r"C:\dev\a+b#c%d&e\my çay",
                "C%3A%5Cdev%5Ca%2Bb%23c%25d%26e%5Cmy%20%C3%A7ay",
            )
        } else {
            (
                "/dev/a+b#c%d&e/my çay",
                "/dev/a%2Bb%23c%25d%26e/my%20%C3%A7ay",
            )
        };
        assert_eq!(
            new_session_link(Some(Path::new(folder))),
            format!("claude://code/new?folder={query}")
        );
    }

    #[test]
    fn a_session_gives_its_app_id_and_a_link_that_opens_it() {
        let dir = folder("id");
        write(
            &dir,
            "local_7.json",
            json!({ "cliSessionId": "abc", "sessionId": "local_e4c2b1b0-16ce", "title": "Plates",
                    "lastFocusedAt": 1794772321608u64 }),
        );
        let session = AppSessions::new(Some(dir.clone())).get("abc").unwrap();
        assert_eq!(session.id.as_deref(), Some("local_e4c2b1b0-16ce"));
        assert_eq!(
            session.focused_at,
            Some(UNIX_EPOCH + Duration::from_millis(1794772321608))
        );
        assert_eq!(
            session_link("local_e4c2b1b0-16ce").as_deref(),
            Some("claude://code/continue?session=local_e4c2b1b0-16ce")
        );
        assert_eq!(session.parent, None);
        write(
            &dir,
            "local_8.json",
            json!({ "cliSessionId": "child", "sessionId": "local_f00d",
                    "spawnedFrom": { "sessionId": "local_e4c2b1b0-16ce", "taskId": "task_25ace5e8",
                                     "sideSession": true } }),
        );
        let child = AppSessions::new(Some(dir.clone())).get("child").unwrap();
        assert_eq!(child.parent.as_deref(), Some("local_e4c2b1b0-16ce"));
        write(
            &dir,
            "local_9.json",
            json!({ "cliSessionId": "detached", "sessionId": "local_d00d",
                    "spawnedFrom": { "sessionId": "local_e4c2b1b0-16ce", "sideSession": true },
                    "lineageDetached": true, "lineageDetachedBy": "user" }),
        );
        let detached = AppSessions::new(Some(dir.clone())).get("detached").unwrap();
        assert_eq!(detached.parent, None, "the app shows it on its own");
        write(
            &dir,
            "local_10.json",
            json!({ "cliSessionId": "moved", "sessionId": "local_beef",
                    "spawnedFrom": { "sessionId": "local_e4c2b1b0-16ce", "sideSession": true },
                    "lineageDetached": true, "lineageDetachedBy": "user",
                    "displayParentSessionId": "local_9ddad71c" }),
        );
        let moved = AppSessions::new(Some(dir)).get("moved").unwrap();
        assert_eq!(
            moved.parent.as_deref(),
            Some("local_9ddad71c"),
            "Nest under puts it under the session you chose"
        );
        assert_eq!(session_link("local_"), None);
        assert_eq!(session_link("local_a&b=c"), None);
        assert_eq!(session_link("cse_abc"), None);
    }

    #[test]
    fn a_session_takes_the_title_of_the_file_that_names_it() {
        let dir = folder("title");
        write(
            &dir,
            "local_1.json",
            json!({ "cliSessionId": "other", "title": "Other", "note": "mentions abc only here" }),
        );
        write(
            &dir,
            "local_2.json",
            json!({ "cliSessionId": "abc", "title": "Dock tuning", "titleSource": "auto" }),
        );
        let mut titles = AppSessions::new(Some(dir));
        assert_eq!(title(&mut titles, "abc").as_deref(), Some("Dock tuning"));
        assert_eq!(title(&mut titles, "missing"), None);
    }

    #[test]
    fn a_cleared_sessions_earlier_id_finds_the_same_file() {
        let dir = folder("prior");
        write(
            &dir,
            "local_3.json",
            json!({ "cliSessionId": "new", "priorCliSessionIds": ["old"], "title": "Hooks" }),
        );
        let mut titles = AppSessions::new(Some(dir));
        assert_eq!(title(&mut titles, "old").as_deref(), Some("Hooks"));
        let session = titles.get("old").unwrap();
        assert_eq!(
            session.cli_id.as_deref(),
            Some("new"),
            "the session it runs in now"
        );
    }

    #[test]
    fn a_changed_file_is_read_again() {
        let dir = folder("changed");
        let path = write(
            &dir,
            "local_4.json",
            json!({ "cliSessionId": "abc", "title": "First" }),
        );
        let mut titles = AppSessions::new(Some(dir));
        assert_eq!(title(&mut titles, "abc").as_deref(), Some("First"));
        std::thread::sleep(Duration::from_millis(20));
        fs::write(
            &path,
            json!({ "cliSessionId": "abc", "title": "Second" }).to_string(),
        )
        .unwrap();
        let later = SystemTime::now() + Duration::from_secs(5);
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(later).unwrap();
        assert_eq!(title(&mut titles, "abc").as_deref(), Some("Second"));
    }

    #[test]
    fn an_empty_title_and_no_folder_give_none() {
        let dir = folder("empty");
        write(
            &dir,
            "local_5.json",
            json!({ "cliSessionId": "abc", "title": "  " }),
        );
        assert_eq!(title(&mut AppSessions::new(Some(dir.clone())), "abc"), None);
        assert_eq!(title(&mut AppSessions::new(Some(dir)), ""), None);
        assert_eq!(title(&mut AppSessions::new(None), "abc"), None);
    }

    #[test]
    fn a_search_after_a_miss_reads_only_the_files_changed_since() {
        let dir = folder("since");
        let path = write(
            &dir,
            "local_6.json",
            json!({ "cliSessionId": "abc", "title": "Old" }),
        );
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(60))
            .unwrap();
        let since = SystemTime::now() - Duration::from_secs(30);
        assert_eq!(search(&dir, "abc", Some(since)), None);
        assert_eq!(search(&dir, "abc", None), Some(path));
    }

    #[test]
    fn a_remote_link_takes_only_a_remote_control_id() {
        let link = |id: &str| remote_link(&[id.to_string()]);
        assert_eq!(
            link("session_01HR2gEwX5UpopN3YBYbFR7H").as_deref(),
            Some("claude://code/session_01HR2gEwX5UpopN3YBYbFR7H")
        );
        assert!(link("cse_01HR2gEw").is_some());
        assert_eq!(link("local_e4c2b1b0-16ce"), None);
        assert_eq!(link("session_"), None);
        assert_eq!(link("session_x/../new"), None);
        assert_eq!(remote_link(&[]), None);
    }

    #[test]
    fn a_remote_link_opens_the_last_remote_control_id() {
        let ids = [
            "session_01HR2gEyk6chAsaM2Yqa8jJz",
            "session_01HR2gEvPo9xWVqELynZKKRi",
        ]
        .map(str::to_string);
        assert_eq!(
            remote_link(&ids).as_deref(),
            Some("claude://code/session_01HR2gEvPo9xWVqELynZKKRi")
        );
    }
}
