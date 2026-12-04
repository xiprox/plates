//! What the two protocols send: JSON messages, one per line, each with a `type`.

use iroh::endpoint::{RecvStream, SendStream};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tokio::io::{AsyncBufReadExt, BufReader, Lines};

use crate::Os;

/// Asks a copy for its computer's name, and pairs two computers. Any endpoint may open it.
pub const PAIR_ALPN: &[u8] = b"plates/pair/1";
/// Carries sessions between paired computers.
pub const LINK_ALPN: &[u8] = b"plates/link/1";

/// The code a connection closes with when this end doesn't count the other as paired, as after
/// an Unpair, which tells the other end to forget this one.
pub const NOT_PAIRED: u32 = 403;
/// The code a connection closes with when it's the second of two between the same computers.
pub const DUPLICATE: u32 = 409;

/// What `plates/link/1` carries, on a stream each side opens toward the other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum LinkMsg {
    /// First, and again when the sender's switch for the other computer changes.
    Hello {
        name: String,
        os: Os,
        wants: bool,
    },
    /// Every session the sender has, after a hello that wants them.
    Sessions {
        sessions: Vec<(String, serde_json::Value)>,
    },
    Session {
        id: String,
        session: serde_json::Value,
    },
    Gone {
        id: String,
    },
    /// The sender read the turn of one of the receiver's sessions: the turn the session took its
    /// state at, `turned_at`, in milliseconds since 1970 on the receiver's clock. A Plates that
    /// doesn't know it skips the line, as it skips any it can't read.
    Read {
        id: String,
        turned_at: u64,
    },
}

/// What `plates/pair/1` carries, both ways on one stream. The computer you start on is the
/// asker, and the other the asked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PairMsg {
    /// The asker wants the asked's name, for the Pair a computer page.
    Name,
    /// The asked's name, in answer to `Name`, or to `Pair` once it shows the request.
    Me {
        name: String,
        os: Os,
    },
    /// The asker asks to pair.
    Pair {
        name: String,
        os: Os,
    },
    /// The asked already shows a request.
    Busy,
    /// The asker's SPAKE2 message for one try, in hex.
    Spake {
        msg: String,
    },
    /// The asked's SPAKE2 message for the code you typed, and its proof of the key, in hex.
    Try {
        msg: String,
        proof: String,
    },
    /// The asker's proof of the key, after the asked's proved the same key.
    Ok {
        proof: String,
    },
    /// The asked's proof didn't match, so the code was wrong.
    Wrong,
    /// The asked checked the asker's proof, and both are paired.
    Done,
    Decline,
    /// Either end ended the pairing, such as with Cancel, after 3 wrong codes, at 5 minutes, or
    /// because you declined the asker in the last 10 minutes.
    End {
        why: String,
    },
}

pub type Reader = Lines<BufReader<RecvStream>>;

pub fn reader(recv: RecvStream) -> Reader {
    BufReader::new(recv).lines()
}

/// Reads the next message, or `None` once the stream ends or sends something unreadable.
pub async fn read<T: DeserializeOwned>(lines: &mut Reader) -> Option<T> {
    let line = lines.next_line().await.ok()??;
    serde_json::from_str(&line).ok()
}

pub async fn write<T: Serialize>(send: &mut SendStream, msg: &T) -> bool {
    let Ok(mut line) = serde_json::to_vec(msg) else {
        return false;
    };
    line.push(b'\n');
    send.write_all(&line).await.is_ok()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_goes_both_ways() {
        let bytes = [0u8, 15, 16, 255];
        assert_eq!(hex(&bytes), "000f10ff");
        assert_eq!(unhex("000f10ff"), Some(bytes.to_vec()));
        assert_eq!(unhex("0g"), None);
        assert_eq!(unhex("abc"), None);
    }

    #[test]
    fn messages_carry_their_type() {
        let json = serde_json::to_string(&PairMsg::Spake { msg: "ab".into() }).unwrap();
        assert_eq!(json, r#"{"type":"spake","msg":"ab"}"#);
        let json = serde_json::to_string(&LinkMsg::Gone { id: "s".into() }).unwrap();
        assert_eq!(json, r#"{"type":"gone","id":"s"}"#);
        let json = serde_json::to_string(&LinkMsg::Read {
            id: "s".into(),
            turned_at: 5,
        })
        .unwrap();
        assert_eq!(json, r#"{"type":"read","id":"s","turned_at":5}"#);
    }
}
