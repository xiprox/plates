//! Saving your own tiles and their timers in `rack.json`, and session tiles in `sessions.json`,
//! and loading them back. Session tiles are saved because a session that finished before Plates
//! restarted sends no event to bring its tile back (user, 2026-11-15).

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::{
    rack::{OwnPlace, Rack},
    session::{BackgroundTask, Remote, Session, SessionState, WrapUp},
    tasks::TaskList,
    timer::Timer,
};

/// Plates' data folder, `%APPDATA%\Plates\` on Windows and
/// `~/Library/Application Support/Plates/` on macOS, as record/areas/rack/02-tiles.md gives it.
/// The task lists are in `tasks::folder`, which is here only on macOS.
pub fn data_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Plates")
}

/// Writes `bytes` to the JSON file at `path` through a new file beside it, which it renames over
/// the old one, so a crash mid-save, or a reader mid-read, finds the old file whole rather than
/// half the new one.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("json.new");
    fs::write(&temp, bytes)?;
    fs::rename(&temp, path)
}

/// The version `rack.json` is written in, which a later format checks before reading.
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    own_tiles: Vec<SavedTile>,
}

#[derive(Serialize, Deserialize)]
struct SavedTile {
    title: String,
    timer: Timer,
    /// A file without it, such as one an older Plates wrote, loads every tile on the rack.
    #[serde(default)]
    snoozed: bool,
    /// When you removed the tile to the archive, in milliseconds since 1970, or none for a tile
    /// on the rack or snoozed. A file without it, such as one an older Plates wrote, has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    archived: Option<u64>,
}

/// What loading found: the rack, and where a file that didn't parse was moved to.
#[derive(Debug)]
pub struct Loaded {
    pub rack: Rack,
    pub broken: Option<PathBuf>,
}

/// Writes your own tiles to `path`.
pub fn save(rack: &Rack, path: &Path) -> io::Result<()> {
    let saved = Saved {
        version: VERSION,
        own_tiles: rack
            .own_tiles()
            .map(|(title, timer, place)| SavedTile {
                title: title.to_string(),
                timer,
                snoozed: place == OwnPlace::Snoozed,
                archived: match place {
                    OwnPlace::Archived(at) => Some(ms(at)),
                    _ => None,
                },
            })
            .collect(),
    };
    let json = serde_json::to_vec_pretty(&saved).map_err(io::Error::other)?;
    write_whole(path, &json)
}

/// Reads your own tiles from `path`.
/// A missing file is an empty rack. A file that doesn't parse is renamed `rack.json.broken`, so
/// the next save can't overwrite what you had, and the rack starts empty.
pub fn load(path: &Path) -> io::Result<Loaded> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Loaded {
                rack: Rack::new(),
                broken: None,
            });
        }
        Err(e) => return Err(e),
    };
    match serde_json::from_slice::<Saved>(&bytes) {
        Ok(saved) if saved.version == VERSION => Ok(Loaded {
            rack: Rack::with_own_tiles(saved.own_tiles.into_iter().map(|t| {
                let place = match (t.archived, t.snoozed) {
                    (Some(at), _) => OwnPlace::Archived(time(at)),
                    (None, true) => OwnPlace::Snoozed,
                    (None, false) => OwnPlace::Shown,
                };
                (t.title, t.timer, place)
            })),
            broken: None,
        }),
        _ => {
            let broken = path.with_extension("json.broken");
            fs::rename(path, &broken)?;
            Ok(Loaded {
                rack: Rack::new(),
                broken: Some(broken),
            })
        }
    }
}

#[derive(Serialize, Deserialize)]
struct SavedSessions {
    version: u32,
    sessions: Vec<SavedSession>,
}

/// A session tile as `sessions.json` holds it: what the tile shows between turns. What changes
/// within a turn, such as the activity line, isn't kept, since the session's next event brings
/// it again.
#[derive(Serialize, Deserialize)]
struct SavedSession {
    id: String,
    folder: PathBuf,
    transcript: Option<PathBuf>,
    app_title: Option<String>,
    app_id: Option<String>,
    custom_title: Option<String>,
    first_prompt: Option<String>,
    state: SessionState,
    /// Milliseconds since 1970, as `rack.json` writes its times.
    state_since: u64,
    /// When the session took its state other than by your reading it, which the link sends, so
    /// a restart doesn't make a turn you read look like a new one to the other computer. A file
    /// without it, such as one an older Plates wrote, counts `state_since`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    turned_at: Option<u64>,
    /// The `turned_at` of the last turn a `read` from another computer read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    link_read: Option<u64>,
    summary: Option<String>,
    /// A file without these, such as one an older Plates wrote, loads with them empty.
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    wrap_up: Option<WrapUp>,
    #[serde(default)]
    background: Vec<BackgroundTask>,
    #[serde(default)]
    app_parent: Option<String>,
    #[serde(default)]
    question: bool,
    asks: Option<bool>,
    read: bool,
    ended_at: Option<u64>,
    timer: Timer,
    dismissed: bool,
    /// When you dismissed the session, which puts it in the archive, in milliseconds since 1970.
    /// A file without it, such as one an older Plates wrote, leaves a dismissed session out of the
    /// archive.
    #[serde(default)]
    dismissed_at: Option<u64>,
    /// A file without it, such as one an older Plates wrote, has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    control_ids: Vec<String>,
    /// Where a remote session runs, and what its tile shows that the session's next message
    /// brings again. A file without it, such as one an older Plates wrote, holds only this
    /// computer's sessions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    remote: Option<SavedRemote>,
}

#[derive(Serialize, Deserialize)]
struct SavedRemote {
    computer: String,
    name: String,
    id: String,
    line: Option<String>,
    branch: Option<String>,
    tasks: Option<TaskList>,
    /// Whether you pinned the session to the rack. A file without it, from before pinning, holds
    /// only the sessions that were on the rack.
    #[serde(default = "pinned_before")]
    pinned: bool,
    /// The state the other computer last sent, and when the session turned to it on that
    /// computer's clock, so its first message after a restart, about the same turn, leaves what
    /// you did to the tile here alone. A file without it reads that message as news.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sent: Option<(SessionState, u64)>,
    /// The last turn the other computer said you read there, so after a restart its next
    /// message about that turn doesn't read again a tile you marked unread here, and this
    /// computer doesn't send that read back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    read_there: Option<u64>,
    /// The last turn you read here, so after a restart the other computer's word that you read
    /// it doesn't read again a tile you marked unread here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    read_here: Option<u64>,
}

fn pinned_before() -> bool {
    true
}

/// A time in milliseconds since 1970, as Plates' files hold it.
pub fn ms(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The time `ms` milliseconds after 1970, or 1970 itself for one past what the OS's clock can
/// hold, as another computer's message could send, since adding past it panics.
pub(crate) fn time(ms: u64) -> SystemTime {
    UNIX_EPOCH
        .checked_add(Duration::from_millis(ms))
        .unwrap_or(UNIX_EPOCH)
}

/// Writes the rack's session tiles, shown and dismissed, to `path`, as `save` writes your own.
pub fn save_sessions(rack: &Rack, path: &Path) -> io::Result<()> {
    // A remote session you haven't pinned is saved too, so the remote badge counts it while the
    // link opens again.
    let unpinned = rack.all_unpinned().map(|t| (t, false, false));
    // A session visiting the rack is saved as one you haven't pinned, so it waits in the remote
    // list after Plates starts again.
    let sessions = rack
        .session_tiles()
        .map(|(t, dismissed)| (t, dismissed, rack.visiting() != Some(t.id)))
        .chain(unpinned)
        .filter_map(|(tile, dismissed, pinned)| {
            let s = tile.session()?;
            Some(SavedSession {
                id: s.id.clone(),
                folder: s.folder.clone(),
                transcript: s.transcript.clone(),
                app_title: s.app_title.clone(),
                app_id: s.app_id.clone(),
                custom_title: s.custom_title.clone(),
                first_prompt: s.first_prompt.clone(),
                state: s.state,
                state_since: ms(s.state_since),
                turned_at: Some(ms(s.turned_at)),
                link_read: s.link_read,
                summary: s.summary.clone(),
                message: s.message.clone(),
                wrap_up: s.wrap_up.clone(),
                background: s.background.clone(),
                app_parent: s.app_parent.clone(),
                question: s.question,
                asks: s.asks,
                read: s.read,
                ended_at: s.ended_at.map(ms),
                timer: tile.timer,
                dismissed,
                dismissed_at: s.dismissed_at.map(ms),
                control_ids: s.control_ids.clone(),
                remote: s.remote.as_ref().map(|r| SavedRemote {
                    computer: r.computer.clone(),
                    name: r.name.clone(),
                    id: r.id.clone(),
                    line: s.line.clone(),
                    branch: r.branch.clone(),
                    tasks: r.tasks.clone(),
                    pinned,
                    sent: r.sent,
                    read_there: r.read_there,
                    read_here: r.read_here,
                }),
            })
        })
        .collect();
    let saved = SavedSessions {
        version: VERSION,
        sessions,
    };
    let json = serde_json::to_vec_pretty(&saved).map_err(io::Error::other)?;
    write_whole(path, &json)
}

/// Puts the session tiles saved in `path` back on the rack, and returns where a file that didn't
/// parse was moved to. A missing file restores nothing.
pub fn load_sessions(rack: &mut Rack, path: &Path, now: SystemTime) -> io::Result<Option<PathBuf>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let saved = match serde_json::from_slice::<SavedSessions>(&bytes) {
        Ok(saved) if saved.version == VERSION => saved,
        _ => {
            let broken = path.with_extension("json.broken");
            fs::rename(path, &broken)?;
            return Ok(Some(broken));
        }
    };
    for s in saved.sessions {
        let mut session = Session::new(&s.id, &s.folder, time(s.state_since));
        session.transcript = s.transcript;
        session.app_title = s.app_title;
        session.app_id = s.app_id;
        session.custom_title = s.custom_title;
        session.first_prompt = s.first_prompt;
        session.state = s.state;
        session.turned_at = s.turned_at.map_or(session.state_since, time);
        session.link_read = s.link_read;
        session.summary = s.summary;
        session.message = s.message;
        session.wrap_up = s.wrap_up;
        session.background = s.background;
        session.app_parent = s.app_parent;
        session.question = s.question;
        session.asks = s.asks;
        session.read = s.read;
        session.ended_at = s.ended_at.map(time);
        session.dismissed_at = s.dismissed_at.filter(|_| s.dismissed).map(time);
        session.control_ids = s.control_ids;
        // A remote session's tile shows unreachable from the start, until the link to its
        // computer opens and that computer sends the session again.
        let mut pinned = true;
        if let Some(r) = s.remote {
            pinned = r.pinned;
            session.line = r.line;
            session.remote = Some(Remote {
                computer: r.computer,
                name: r.name,
                id: r.id,
                branch: r.branch,
                tasks: r.tasks,
                unreachable_since: Some(now),
                sent: r.sent,
                read_there: r.read_there,
                read_here: r.read_here,
                ping_arrived: None,
            });
        }
        session.refresh_line(now);
        if !pinned {
            rack.restore_unpinned(session, now);
            continue;
        }
        rack.restore_session(session, s.timer, s.dismissed, now);
    }
    rack.gather_families();
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Tile, remote::Shared, session::SessionEvent};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    // A folder of the test's own under the OS's temporary folder, emptied first.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("plates-core-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn at(ms: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_millis(1_800_000_000_000 + ms)
    }

    #[test]
    fn a_saved_rack_loads_back_the_same() {
        let path = folder("round-trip").join("rack.json");
        let mut rack = Rack::new();
        rack.apply(
            "a",
            Path::new("/work"),
            SessionEvent::Started {
                title: None,
                resumed: false,
            },
            at(0),
        );
        let ci = rack.add_own("Check release CI", at(0));
        rack.start_timer(ci, 10, at(1_234));
        let domain = rack.add_own("Renew the domain", at(0));
        rack.start_timer(domain, 5, at(0));
        rack.tick(at(400_000));
        rack.add_own("Waiting on review", at(0));
        let later = rack.add_own("Call the bank", at(0));
        rack.snooze(later, Timer::later(at(400_000), 2), at(400_000));
        let gone = rack.add_own("Order the cables", at(0));
        rack.remove(gone, at(450_000));

        save(&rack, &path).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.broken, None);
        let saved: Vec<_> = rack.own_tiles().collect();
        let back: Vec<_> = loaded.rack.own_tiles().collect();
        assert_eq!(back, saved);
        assert_eq!(loaded.rack.tiles().len(), 3, "session tiles aren't saved");
        assert_eq!(
            loaded.rack.snoozed().count(),
            1,
            "a snoozed tile stays snoozed"
        );
        assert_eq!(
            loaded.rack.archived().len(),
            1,
            "a removed tile stays in the archive"
        );
    }

    #[test]
    fn saved_sessions_load_back_shown_and_dismissed() {
        let path = folder("sessions").join("sessions.json");
        let mut rack = Rack::new();
        let a = rack.apply(
            "a",
            Path::new("/work/a"),
            SessionEvent::TurnEnded {
                last_message: Some("Commit it?".into()),
                background: Vec::new(),
            },
            at(1_000),
        );
        rack.set_transcript("a", Path::new("/t/a.jsonl"));
        let b = rack.apply(
            "b",
            Path::new("/work/b"),
            SessionEvent::Started {
                title: None,
                resumed: false,
            },
            at(0),
        );
        rack.remove(b, at(1_500));
        rack.add_own("Check release CI", at(0));
        save_sessions(&rack, &path).unwrap();

        let mut back = Rack::new();
        assert_eq!(load_sessions(&mut back, &path, at(2_000)).unwrap(), None);
        let archived: Vec<_> = back.archived().into_iter().map(|(_, at)| at).collect();
        assert_eq!(
            archived,
            vec![at(1_500)],
            "a dismissed session stays in the archive"
        );
        let shown: Vec<_> = back.session_tiles().filter(|(_, d)| !d).collect();
        assert_eq!(shown.len(), 1);
        let s = shown[0].0.session().unwrap();
        assert_eq!(s.id, "a");
        assert_eq!(s.state, SessionState::YourTurn);
        assert_eq!(s.summary.as_deref(), Some("Commit it?"));
        assert_eq!(s.message.as_deref(), Some("Commit it?"));
        assert_eq!(s.state_since, at(1_000));
        assert_eq!(s.transcript.as_deref(), Some(Path::new("/t/a.jsonl")));
        assert_eq!(shown[0].0.timer, rack.tile(a).unwrap().timer);
        assert!(back.knows("b"), "a dismissed session stays dismissed");
        assert_eq!(back.tiles().len(), 1);
    }

    #[test]
    fn a_missing_file_is_an_empty_rack() {
        let loaded = load(&folder("missing").join("rack.json")).unwrap();
        assert!(loaded.rack.tiles().is_empty());
        assert_eq!(loaded.broken, None);
    }

    #[test]
    fn a_file_that_doesnt_parse_is_moved_aside_and_kept() {
        let dir = folder("broken");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("rack.json");
        fs::write(&path, b"{ not json").unwrap();
        let loaded = load(&path).unwrap();
        assert!(loaded.rack.tiles().is_empty());
        let broken = loaded.broken.unwrap();
        assert_eq!(broken, dir.join("rack.json.broken"));
        assert_eq!(fs::read(&broken).unwrap(), b"{ not json");
        assert!(!path.exists());
    }

    #[test]
    fn a_time_up_timer_saved_while_closed_needs_you_from_the_first_tick() {
        let path = folder("closed").join("rack.json");
        let mut rack = Rack::new();
        let id = rack.add_own("Check release CI", at(0));
        rack.start_timer(id, 5, at(0));
        save(&rack, &path).unwrap();

        let mut back = load(&path).unwrap().rack;
        assert!(back.tick(at(3_600_000)));
        let tile = &back.tiles()[0];
        assert_eq!(tile.timer, Timer::TimeUp { since: at(300_000) });
        assert!(tile.need.is_some());
    }

    #[test]
    fn a_remote_session_comes_back_unreachable() {
        let dir = folder("remote-session");
        let path = dir.join("sessions.json");
        let mut rack = Rack::new();
        let shared = crate::remote::read(&crate::remote::share(
            &{
                let mut s = Session::new("a", Path::new("C:\\work"), UNIX_EPOCH);
                s.app_title = Some("Dataset export".into());
                s.control_ids = vec!["session_01abc".into()];
                s.line = Some("Reading schema.sql".into());
                s
            },
            Some("main".into()),
            None,
        ))
        .unwrap();
        let id = rack.mirror("pc", "PC", shared.clone(), UNIX_EPOCH).unwrap();
        rack.pin(id, UNIX_EPOCH);
        let mut other = shared;
        other.id = "b".into();
        rack.mirror("pc", "PC", other, UNIX_EPOCH);
        save_sessions(&rack, &path).unwrap();

        let mut loaded = Rack::new();
        let now = UNIX_EPOCH + Duration::from_secs(60);
        load_sessions(&mut loaded, &path, now).unwrap();
        assert_eq!(loaded.tiles().len(), 1, "the pinned one is on the rack");
        assert_eq!(loaded.unpinned("pc").count(), 1, "the other waits off it");
        let s = loaded.tiles()[0].session().unwrap();
        let r = s.remote.as_ref().unwrap();
        assert_eq!((r.computer.as_str(), r.id.as_str()), ("pc", "a"));
        assert_eq!(r.branch.as_deref(), Some("main"));
        assert_eq!(r.unreachable_since, Some(now));
        assert_eq!(s.line.as_deref(), Some("Reading schema.sql"));
        assert_eq!(s.control_ids, ["session_01abc"]);
        assert_eq!(loaded.local_sessions().count(), 0);
    }

    #[test]
    fn a_turn_you_read_keeps_the_time_it_turned_through_a_restart() {
        let dir = folder("turned-at");
        let path = dir.join("sessions.json");
        let at = |s: u64| UNIX_EPOCH + Duration::from_secs(1_800_000_000 + s);
        let mut rack = Rack::new();
        let work = Path::new("C:\\work");
        let prompt = SessionEvent::PromptSubmitted {
            title: None,
            prompt: Some("Go".into()),
        };
        let id = rack.apply("a", work, prompt, at(0));
        let wrapped = SessionEvent::WrappedUp(WrapUp {
            recap: Some("Built it.".into()),
            ..WrapUp::default()
        });
        rack.apply("a", work, wrapped, at(4));
        let ended = SessionEvent::TurnEnded {
            last_message: Some("All pushed.".into()),
            background: Vec::new(),
        };
        rack.apply("a", work, ended, at(5));
        let s = rack.tile(id).unwrap().session().unwrap();
        assert_eq!(s.state, SessionState::Unread);
        let turned = s.turned_at;
        assert!(
            rack.mark_read(id, at(9)),
            "reading it moves when it changed state"
        );
        save_sessions(&rack, &path).unwrap();

        let mut loaded = Rack::new();
        load_sessions(&mut loaded, &path, at(60)).unwrap();
        let s = loaded.local_sessions().next().unwrap();
        assert_eq!(s.turned_at, turned, "the other computer sees the same turn");
    }

    #[test]
    fn a_remote_tile_keeps_its_reads_through_a_restart() {
        let dir = folder("remote-reads");
        let path = dir.join("sessions.json");
        let at = |s: u64| UNIX_EPOCH + Duration::from_secs(1_800_000_000 + s);
        let mut session = Session::new("a", Path::new("C:\\work"), at(0));
        session.state = SessionState::Unread;
        session.state_since = at(5);
        session.turned_at = at(5);
        let unread = crate::remote::read(&crate::remote::share(&session, None, None)).unwrap();
        let mut rack = Rack::new();
        let a = rack.mirror("pc", "PC", unread.clone(), at(5)).unwrap();
        rack.pin(a, at(5));
        let b = rack
            .mirror(
                "pc",
                "PC",
                Shared {
                    id: "b".into(),
                    ..unread.clone()
                },
                at(5),
            )
            .unwrap();
        rack.pin(b, at(5));
        // You read one turn here while the link was closed, and the other there.
        assert!(rack.mark_read(a, at(6)));
        rack.mirror(
            "pc",
            "PC",
            Shared {
                id: "b".into(),
                read: true,
                ..unread.clone()
            },
            at(7),
        );
        assert!(rack.mark_unread(b, at(8)));
        save_sessions(&rack, &path).unwrap();

        let mut loaded = Rack::new();
        load_sessions(&mut loaded, &path, at(60)).unwrap();
        // The other computer sends both again as the link opens.
        loaded.mirror("pc", "PC", unread.clone(), at(61));
        loaded.mirror(
            "pc",
            "PC",
            Shared {
                id: "b".into(),
                read: true,
                ..unread
            },
            at(61),
        );
        let state = |id: &str| {
            loaded
                .tiles()
                .iter()
                .filter_map(Tile::session)
                .find(|s| s.remote.as_ref().is_some_and(|r| r.id == id))
                .map(|s| s.state)
        };
        assert_eq!(state("a"), Some(SessionState::Done), "your read here holds");
        assert_eq!(
            state("b"),
            Some(SessionState::Unread),
            "your unread here holds"
        );
        assert!(
            loaded.reads_for_others()["pc"].contains_key("a"),
            "your read here still goes to the other computer"
        );
    }
}
