//! The Telegram login, kept in `<data dir>/telegram.session` (user-only): the data
//! centres with their authorization keys, the peers seen, and where the update stream is.
//! The authorization key is full access to the owner's account, so the file is written
//! with `private_fs` and removed by `assist telegram logout`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use assist_core::private_fs;
use grammers_client::session::types::{
    ChannelState, DcOption, PeerId, PeerInfo, UpdateState, UpdatesState,
};
use grammers_client::session::{BoxFuture, Session, SessionData};
use serde::{Deserialize, Serialize};

/// The session file's name in the data directory.
pub const FILE: &str = "telegram.session";
/// Most peers remembered; more are dropped, which only costs a lookup later.
const MAX_PEERS: usize = 5000;

#[derive(Serialize, Deserialize)]
struct Stored {
    home_dc: i32,
    dc_options: HashMap<i32, DcOption>,
    peers: HashMap<PeerId, PeerInfo>,
    updates: UpdatesState,
}

impl Default for Stored {
    fn default() -> Self {
        // Telegram's known data centres, with no login yet.
        let fresh = SessionData::default();
        Self {
            home_dc: fresh.home_dc,
            dc_options: fresh.dc_options,
            peers: HashMap::new(),
            updates: fresh.updates_state,
        }
    }
}

/// Why the session file could not be read or written.
#[derive(Debug, thiserror::Error)]
#[error("telegram session: {0}")]
pub struct SessionError(String);

/// A Telegram session saved to a file whenever the login or the update position changes.
pub struct FileSession {
    path: PathBuf,
    data: Mutex<Stored>,
}

impl FileSession {
    /// The session in `data`; a new, logged-out one when there is no file.
    pub fn open(data: &Path) -> Result<Self, SessionError> {
        let path = data.join(FILE);
        let stored = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| SessionError(e.to_string()))?,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Stored::default(),
            Err(err) => return Err(SessionError(err.to_string())),
        };
        Ok(Self {
            path,
            data: Mutex::new(stored),
        })
    }

    /// Whether a login was saved in `data`.
    pub fn exists(data: &Path) -> bool {
        data.join(FILE).is_file()
    }

    /// Removes the saved login from `data`.
    pub fn remove(data: &Path) -> std::io::Result<()> {
        match std::fs::remove_file(data.join(FILE)) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Stored> {
        self.data.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes the session; called after each change that matters for staying logged in.
    pub fn save(&self) -> Result<(), SessionError> {
        let json = serde_json::to_vec(&*self.lock()).map_err(|e| SessionError(e.to_string()))?;
        if let Some(dir) = self.path.parent() {
            private_fs::create_dir(dir).map_err(|e| SessionError(e.to_string()))?;
        }
        private_fs::write_atomic(&self.path, &json).map_err(|e| SessionError(e.to_string()))
    }
}

impl Session for FileSession {
    type Error = SessionError;

    fn home_dc_id(&self) -> Result<i32, SessionError> {
        Ok(self.lock().home_dc)
    }

    fn set_home_dc_id(&self, dc_id: i32) -> BoxFuture<'_, Result<(), SessionError>> {
        Box::pin(async move {
            self.lock().home_dc = dc_id;
            self.save()
        })
    }

    fn dc_option(&self, dc_id: i32) -> Result<Option<DcOption>, SessionError> {
        Ok(self.lock().dc_options.get(&dc_id).cloned())
    }

    fn set_dc_option(&self, dc_option: &DcOption) -> BoxFuture<'_, Result<(), SessionError>> {
        let dc_option = dc_option.clone();
        Box::pin(async move {
            self.lock().dc_options.insert(dc_option.id, dc_option);
            self.save()
        })
    }

    fn peer(&self, peer: PeerId) -> BoxFuture<'_, Result<Option<PeerInfo>, SessionError>> {
        Box::pin(async move { Ok(self.lock().peers.get(&peer).cloned()) })
    }

    fn cache_peer(&self, peer: PeerInfo) -> BoxFuture<'_, Result<(), SessionError>> {
        // Kept in memory; written with the next update position or login change.
        Box::pin(async move {
            let mut data = self.lock();
            if data.peers.len() < MAX_PEERS || data.peers.contains_key(&peer.id()) {
                data.peers
                    .entry(peer.id())
                    .or_insert_with(|| peer.clone())
                    .extend_info(&peer);
            }
            Ok(())
        })
    }

    fn updates_state(&self) -> BoxFuture<'_, Result<UpdatesState, SessionError>> {
        Box::pin(async move { Ok(self.lock().updates.clone()) })
    }

    fn set_update_state(&self, update: UpdateState) -> BoxFuture<'_, Result<(), SessionError>> {
        Box::pin(async move {
            {
                let mut data = self.lock();
                let state = &mut data.updates;
                match update {
                    UpdateState::All(all) => *state = all,
                    UpdateState::Primary { pts, date, seq } => {
                        state.pts = pts;
                        state.date = date;
                        state.seq = seq;
                    }
                    UpdateState::Secondary { qts } => state.qts = qts,
                    UpdateState::Channel { id, pts } => {
                        state.channels.retain(|c| c.id != id);
                        state.channels.push(ChannelState { id, pts });
                    }
                }
            }
            self.save()
        })
    }
}
