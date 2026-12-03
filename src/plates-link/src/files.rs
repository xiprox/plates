//! The link's two files in Plates' data folder: `link.key`, the secret key that is this
//! computer's identity, and `paired.json`, the computers you paired.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use iroh::SecretKey;
use plates_core::store::write_whole;
use serde::{Deserialize, Serialize};

use crate::Peer;

/// The version `paired.json` is written in, which a later format checks before reading.
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    peers: Vec<Peer>,
}

pub fn key_path(dir: &Path) -> PathBuf {
    dir.join("link.key")
}

pub fn paired_path(dir: &Path) -> PathBuf {
    dir.join("paired.json")
}

/// Reads the secret key, making one at the first start. A copy that loses its key gets a new
/// identity, and you pair it again (record/decisions/005-share-sessions-between-computers.md).
pub fn key(path: &Path) -> io::Result<SecretKey> {
    match fs::read(path) {
        Ok(bytes) => {
            let bytes: [u8; 32] = bytes.try_into().map_err(|_| {
                io::Error::other(format!("{} should hold 32 bytes", path.display()))
            })?;
            Ok(SecretKey::from_bytes(&bytes))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let key = SecretKey::generate();
            write_whole(path, &key.to_bytes())?;
            Ok(key)
        }
        Err(e) => Err(e),
    }
}

/// Reads the paired computers. A missing file is none, and a file that doesn't parse is renamed
/// `paired.json.broken`, so the next save can't overwrite what you had.
pub fn load_paired(path: &Path) -> Vec<Peer> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            eprintln!("Couldn't read {}: {e}", path.display());
            return Vec::new();
        }
    };
    match serde_json::from_slice::<Saved>(&bytes) {
        Ok(saved) if saved.version == VERSION => saved.peers,
        _ => {
            let broken = path.with_extension("json.broken");
            if let Err(e) = fs::rename(path, &broken) {
                eprintln!("Couldn't move {} aside: {e}", path.display());
            }
            Vec::new()
        }
    }
}

pub fn save_paired(path: &Path, peers: &[Peer]) {
    let saved = Saved {
        version: VERSION,
        peers: peers.to_vec(),
    };
    let result = serde_json::to_vec_pretty(&saved)
        .map_err(io::Error::other)
        .and_then(|json| write_whole(path, &json));
    if let Err(e) = result {
        eprintln!("Couldn't save {}: {e}", path.display());
    }
}
