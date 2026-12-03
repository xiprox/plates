//! Pairing two computers over `plates/pair/1`, and asking a copy for its name.
//!
//! The computer you start on, the asker, shows a 4-digit code, and you type it on the other, the
//! asked. Each try runs SPAKE2 with the code as the password and both endpoint IDs as the
//! identities, so a computer that doesn't know the code can test one guess per try (documented,
//! RFC 9382). spake2 leaves the proof that both ends got the same key to us, so each end sends an
//! HMAC of the key, and each pairs only once the other's proof matches
//! (record/areas/link/01-link.md, "Why a typed code").

use std::time::Duration;

use hmac::{Hmac, Mac};
use iroh::{
    Endpoint, EndpointId,
    endpoint::{Connection, SendStream},
};
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};
use tokio::{
    sync::{mpsc, oneshot},
    time::{Instant, sleep_until, timeout},
};

use crate::{
    Os,
    wire::{self, PAIR_ALPN, PairMsg},
};

/// How long a pairing waits for you before it ends on both computers.
pub const PAIRING_LASTS: Duration = Duration::from_secs(5 * 60);
/// How many codes the asked computer takes before the pairing ends.
pub const TRIES: u8 = 3;
/// How long a dial may take before it counts as failed, for a pairing and for a link.
pub const DIAL_WAIT: Duration = Duration::from_secs(20);
/// How long the side that wrote a connection's last message waits for the other side, which read
/// it, to close the connection.
const CLOSE_WAIT: Duration = Duration::from_secs(2);

/// This computer's name and OS, which it tells the other.
#[derive(Clone, Debug)]
pub struct Me {
    pub name: String,
    pub os: Os,
}

/// How a pairing the asker started ended.
#[derive(Debug)]
pub enum AskEnd {
    Paired { name: String, os: Os },
    Ended(String),
}

/// What you did on the asked computer's request tile.
#[derive(Debug)]
pub enum Answer {
    Typed(String),
    Decline,
}

/// Why the asked computer turns a request away.
#[derive(Debug)]
pub enum Refusal {
    /// It already shows a request.
    Busy,
    /// You declined the asker in the last 10 minutes.
    Declined,
}

/// What the asked computer's handler tells the link's loop.
#[derive(Debug)]
pub enum Asked {
    /// A request arrived. The loop answers with the request's ID and the channel your typing
    /// comes on, or why it turns the request away.
    Open {
        peer: EndpointId,
        name: String,
        os: Os,
        reply: oneshot::Sender<Result<(u64, mpsc::UnboundedReceiver<Answer>), Refusal>>,
    },
    /// The code typed into request `id` was wrong.
    Wrong {
        id: u64,
        tries_left: u8,
    },
    /// Both proofs matched. The handler sends `Done` only once the loop says through `added` that
    /// it let the asker in, since the asker dials as soon as `Done` arrives, and the endpoint's
    /// gate would turn away an endpoint it doesn't know yet with the code that means unpaired.
    Paired {
        id: u64,
        peer: EndpointId,
        name: String,
        os: Os,
        added: oneshot::Sender<()>,
    },
    Declined {
        id: u64,
        peer: EndpointId,
    },
    Ended {
        id: u64,
    },
}

/// The proof of the key that `who` sends, bound to both endpoint IDs.
fn proof(key: &[u8], who: &[u8], asker: &EndpointId, asked: &EndpointId) -> Vec<u8> {
    let mut mac =
        <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes a key of any length");
    mac.update(who);
    mac.update(asker.as_bytes());
    mac.update(asked.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

fn proof_matches(
    key: &[u8],
    who: &[u8],
    asker: &EndpointId,
    asked: &EndpointId,
    sent: &str,
) -> bool {
    let Some(sent) = wire::unhex(sent) else {
        return false;
    };
    let mut mac =
        <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes a key of any length");
    mac.update(who);
    mac.update(asker.as_bytes());
    mac.update(asked.as_bytes());
    mac.verify_slice(&sent).is_ok()
}

const ASKER: &[u8] = b"plates pair asker";
const ASKED: &[u8] = b"plates pair asked";

/// 4 random digits, such as "0482".
pub fn new_code() -> String {
    format!("{:04}", rand::random_range(0..10_000u32))
}

/// Whether `digits` is a code you could have typed: four of 0 to 9.
pub fn is_code(digits: &str) -> bool {
    digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Asks `peer` for its name and OS, for the Pair a computer page.
pub async fn ask_name(ep: &Endpoint, peer: EndpointId) -> Option<(String, Os)> {
    let conn = timeout(DIAL_WAIT, ep.connect(peer, PAIR_ALPN))
        .await
        .ok()?
        .ok()?;
    let (mut send, recv) = conn.open_bi().await.ok()?;
    let mut lines = wire::reader(recv);
    wire::write(&mut send, &PairMsg::Name).await.then_some(())?;
    let answer = timeout(DIAL_WAIT, wire::read::<PairMsg>(&mut lines))
        .await
        .ok()??;
    conn.close(0u32.into(), b"done");
    match answer {
        PairMsg::Me { name, os } => Some((name, os)),
        _ => None,
    }
}

/// What the asker hears while it waits: a message, Cancel, or the end of the 5 minutes.
enum Heard {
    Msg(Option<PairMsg>),
    Cancel,
    Late,
}

/// Waits for the next message, as long as no Cancel comes and the 5 minutes last. A dropped
/// Cancel channel counts as Cancel, since the loop drops it only for a pairing that's over.
async fn hear(
    lines: &mut wire::Reader,
    cancel: &mut mpsc::UnboundedReceiver<()>,
    deadline: Instant,
) -> Heard {
    tokio::select! {
        _ = cancel.recv() => Heard::Cancel,
        _ = sleep_until(deadline) => Heard::Late,
        msg = wire::read::<PairMsg>(lines) => Heard::Msg(msg),
    }
}

/// Ends the pairing from this side with `why`, as the connection's last message.
async fn end_with(send: &mut SendStream, why: &str) -> (AskEnd, bool) {
    wire::write(send, &PairMsg::End { why: why.into() }).await;
    (AskEnd::Ended(why.to_string()), true)
}

/// Closes a pairing's connection once its last message is sent. The side that wrote it finishes
/// its stream and waits for the other side, which closes as soon as it has read it, so neither
/// waits out `CLOSE_WAIT` on a pairing that ended normally.
async fn close(conn: &Connection, send: Option<&mut SendStream>, wrote_last: bool) {
    if wrote_last {
        if let Some(send) = send {
            let _ = send.finish();
        }
        let _ = timeout(CLOSE_WAIT, conn.closed()).await;
    } else {
        conn.close(0u32.into(), b"done");
    }
}

/// The asker's side of a pairing, from the dial to the end. `cancel` carries Cancel.
pub async fn ask(
    ep: Endpoint,
    me: Me,
    peer: EndpointId,
    code: String,
    mut cancel: mpsc::UnboundedReceiver<()>,
) -> AskEnd {
    let deadline = Instant::now() + PAIRING_LASTS;
    let conn = match timeout(DIAL_WAIT, ep.connect(peer, PAIR_ALPN)).await {
        Ok(Ok(conn)) => conn,
        _ => return AskEnd::Ended("unreachable".to_string()),
    };
    let Ok((mut send, recv)) = conn.open_bi().await else {
        conn.close(0u32.into(), b"done");
        return AskEnd::Ended("unreachable".to_string());
    };
    let mut lines = wire::reader(recv);
    let (end, wrote_last) = ask_on(
        &mut send,
        &mut lines,
        (ep.id(), peer),
        me,
        &code,
        &mut cancel,
        deadline,
    )
    .await;
    close(&conn, Some(&mut send), wrote_last).await;
    end
}

// The asker's messages on an open stream, which returns how the pairing ended and whether this
// side wrote the last message.
async fn ask_on(
    send: &mut SendStream,
    lines: &mut wire::Reader,
    (me_id, peer): (EndpointId, EndpointId),
    me: Me,
    code: &str,
    cancel: &mut mpsc::UnboundedReceiver<()>,
    deadline: Instant,
) -> (AskEnd, bool) {
    let unreachable = || (AskEnd::Ended("unreachable".to_string()), false);
    let pair = PairMsg::Pair {
        name: me.name.clone(),
        os: me.os,
    };
    if !wire::write(send, &pair).await {
        return unreachable();
    }
    let (name, os) = match hear(lines, cancel, deadline).await {
        Heard::Cancel => return end_with(send, "canceled").await,
        Heard::Late => return end_with(send, "5 minutes").await,
        Heard::Msg(Some(PairMsg::Me { name, os })) => (name, os),
        Heard::Msg(Some(PairMsg::Busy)) => return (AskEnd::Ended("busy".to_string()), false),
        Heard::Msg(Some(PairMsg::End { why })) => return (AskEnd::Ended(why), false),
        Heard::Msg(_) => return unreachable(),
    };
    let password = Password::new(code.as_bytes());
    let (id_a, id_b) = (
        Identity::new(me_id.as_bytes()),
        Identity::new(peer.as_bytes()),
    );
    let mut wrong = 0;
    loop {
        let (spake, outbound) = Spake2::<Ed25519Group>::start_a(&password, &id_a, &id_b);
        let spake_msg = PairMsg::Spake {
            msg: wire::hex(&outbound),
        };
        if !wire::write(send, &spake_msg).await {
            return unreachable();
        }
        let reply = match hear(lines, cancel, deadline).await {
            Heard::Cancel => return end_with(send, "canceled").await,
            Heard::Late => return end_with(send, "5 minutes").await,
            Heard::Msg(reply) => reply,
        };
        match reply {
            Some(PairMsg::Try { msg, proof: sent }) => {
                let key = wire::unhex(&msg).and_then(|m| spake.finish(&m).ok());
                match key {
                    Some(key) if proof_matches(&key, ASKED, &me_id, &peer, &sent) => {
                        let ok = PairMsg::Ok {
                            proof: wire::hex(&proof(&key, ASKER, &me_id, &peer)),
                        };
                        if !wire::write(send, &ok).await {
                            return unreachable();
                        }
                        return match hear(lines, cancel, deadline).await {
                            Heard::Cancel => end_with(send, "canceled").await,
                            Heard::Late => end_with(send, "5 minutes").await,
                            Heard::Msg(Some(PairMsg::Done)) => (AskEnd::Paired { name, os }, false),
                            Heard::Msg(Some(PairMsg::End { why })) => (AskEnd::Ended(why), false),
                            Heard::Msg(_) => unreachable(),
                        };
                    }
                    _ => {
                        wrong += 1;
                        if wrong >= TRIES {
                            return end_with(send, &format!("{TRIES} wrong codes")).await;
                        }
                        if !wire::write(send, &PairMsg::Wrong).await {
                            return unreachable();
                        }
                    }
                }
            }
            Some(PairMsg::Decline) => return (AskEnd::Ended("declined".to_string()), false),
            Some(PairMsg::End { why }) => return (AskEnd::Ended(why), false),
            _ => return unreachable(),
        }
    }
}

/// The asked computer's side of a connection on `plates/pair/1`: a name to give, or a request
/// to pair, which it reports to the link's loop through `asked`.
pub async fn answer(
    conn: Connection,
    me: Me,
    me_id: EndpointId,
    asked: mpsc::UnboundedSender<Asked>,
) {
    let peer = conn.remote_id();
    let Ok((mut send, recv)) = conn.accept_bi().await else {
        return;
    };
    let mut lines = wire::reader(recv);
    let wrote_last = answer_on(&mut send, &mut lines, peer, me, me_id, &asked).await;
    close(&conn, Some(&mut send), wrote_last).await;
}

// The asked computer's messages on an open stream, which returns whether this side wrote the
// last message.
async fn answer_on(
    send: &mut SendStream,
    lines: &mut wire::Reader,
    peer: EndpointId,
    me: Me,
    me_id: EndpointId,
    asked: &mpsc::UnboundedSender<Asked>,
) -> bool {
    let (name, os) = match wire::read::<PairMsg>(lines).await {
        Some(PairMsg::Name) => {
            let me = PairMsg::Me {
                name: me.name,
                os: me.os,
            };
            return wire::write(send, &me).await;
        }
        Some(PairMsg::Pair { name, os }) => (name, os),
        _ => return false,
    };
    let (reply, opened) = oneshot::channel();
    let open = Asked::Open {
        peer,
        name: name.clone(),
        os,
        reply,
    };
    if asked.send(open).is_err() {
        return false;
    }
    let (id, mut answers) = match opened.await {
        Ok(Ok(opened)) => opened,
        // A computer you declined in the last 10 minutes hears that you declined it, so its page
        // says why, rather than that this one is busy.
        Ok(Err(Refusal::Declined)) => {
            let end = PairMsg::End {
                why: "declined".into(),
            };
            return wire::write(send, &end).await;
        }
        Ok(Err(Refusal::Busy)) | Err(_) => return wire::write(send, &PairMsg::Busy).await,
    };
    let ended = |asked: &mpsc::UnboundedSender<Asked>| {
        let _ = asked.send(Asked::Ended { id });
    };
    let me_msg = PairMsg::Me {
        name: me.name,
        os: me.os,
    };
    if !wire::write(send, &me_msg).await {
        ended(asked);
        return false;
    }
    let deadline = Instant::now() + PAIRING_LASTS;
    let (id_a, id_b) = (
        Identity::new(peer.as_bytes()),
        Identity::new(me_id.as_bytes()),
    );
    let mut tries_left = TRIES;
    // The asker's SPAKE2 message for this try, and the code you typed for it. Either can come
    // first, since you can type before the asker's message arrives, and the try goes once both
    // have.
    let mut theirs: Option<Vec<u8>> = None;
    let mut typed: Option<String> = None;
    // The key of the try sent, which the asker's answer to it proves.
    let mut sent_key: Option<Vec<u8>> = None;
    loop {
        tokio::select! {
            _ = sleep_until(deadline) => {
                ended(asked);
                let end = PairMsg::End { why: "5 minutes".into() };
                return wire::write(send, &end).await;
            }
            msg = wire::read::<PairMsg>(lines) => match msg {
                Some(PairMsg::Spake { msg }) => theirs = wire::unhex(&msg),
                Some(PairMsg::Ok { proof: sent }) => {
                    let proven = sent_key
                        .take()
                        .is_some_and(|key| proof_matches(&key, ASKER, &peer, &me_id, &sent));
                    if proven {
                        let (added, was_added) = oneshot::channel();
                        let paired = Asked::Paired { id, peer, name, os, added };
                        if asked.send(paired).is_ok() {
                            let _ = timeout(Duration::from_secs(5), was_added).await;
                        }
                        return wire::write(send, &PairMsg::Done).await;
                    }
                    // Only a computer that didn't run SPAKE2 with the code sends a proof that
                    // doesn't match, so the pairing ends.
                    ended(asked);
                    let end = PairMsg::End { why: "the proof didn't match".into() };
                    return wire::write(send, &end).await;
                }
                Some(PairMsg::Wrong) => {
                    sent_key = None;
                    tries_left = tries_left.saturating_sub(1);
                    if tries_left == 0 {
                        ended(asked);
                        return false;
                    }
                    let _ = asked.send(Asked::Wrong { id, tries_left });
                }
                // The asker ended the pairing, or its stream ended.
                _ => {
                    ended(asked);
                    return false;
                }
            },
            answer = answers.recv() => match answer {
                Some(Answer::Typed(digits)) if is_code(&digits) && sent_key.is_none() => {
                    typed = Some(digits);
                }
                Some(Answer::Typed(_)) => {}
                Some(Answer::Decline) => {
                    let _ = asked.send(Asked::Declined { id, peer });
                    return wire::write(send, &PairMsg::Decline).await;
                }
                // The loop dropped the request, as when another took its place.
                None => {
                    ended(asked);
                    let end = PairMsg::End { why: "ended".into() };
                    return wire::write(send, &end).await;
                }
            },
        }
        if sent_key.is_none()
            && let (Some(digits), Some(outbound_a)) = (&typed, &theirs)
        {
            let password = Password::new(digits.as_bytes());
            let (spake, outbound) = Spake2::<Ed25519Group>::start_b(&password, &id_a, &id_b);
            let Ok(key) = spake.finish(outbound_a) else {
                ended(asked);
                return false;
            };
            let attempt = PairMsg::Try {
                msg: wire::hex(&outbound),
                proof: wire::hex(&proof(&key, ASKED, &peer, &me_id)),
            };
            if !wire::write(send, &attempt).await {
                ended(asked);
                return false;
            }
            (typed, theirs) = (None, None);
            sent_key = Some(key);
        }
    }
}
