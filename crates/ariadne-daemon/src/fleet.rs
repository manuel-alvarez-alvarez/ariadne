//! The fleet states this daemon keeps for the sources that push them
//! (daemon-link, part C, daemon-link, "One fleet state for each source", "File
//! of the fleet states").
//!
//! One state for each source daemon ID: the one with the highest revision.
//! The states are in `fleet.json` under the home, so a restart keeps them.
//! Nothing but [`FleetStates::put`] changes one, and only the route of
//! `PUT /v1/fleet` calls it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ariadne_api::fleet::{FleetStateDto, FleetStatesResponse, ReceivedFleetStateDto};
use tracing::warn;

/// The file under the home that holds the states.
const FILE: &str = "fleet.json";

pub struct FleetStates {
    path: PathBuf,
    states: Mutex<BTreeMap<String, ReceivedFleetStateDto>>,
}

impl FleetStates {
    /// The states in `fleet.json` under `home`, none where the file is
    /// absent or cannot be read.
    pub fn open(home: &Path) -> Self {
        let path = home.join(FILE);
        let states = match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<FleetStatesResponse>(&bytes) {
                Ok(read) => read
                    .states
                    .into_iter()
                    .map(|state| (state.state.source.daemon_id.clone(), state))
                    .collect(),
                Err(error) => {
                    warn!(path = %path.display(), %error, "ignoring an unreadable fleet file");
                    BTreeMap::new()
                }
            },
            Err(_) => BTreeMap::new(),
        };
        Self {
            path,
            states: Mutex::new(states),
        }
    }

    /// The states, sorted by source daemon ID.
    pub fn list(&self) -> FleetStatesResponse {
        FleetStatesResponse {
            states: self.states.lock().unwrap().values().cloned().collect(),
        }
    }

    /// Keep `state` where its revision is higher than the one kept for its
    /// source. Answers the state the host keeps afterwards, and whether
    /// `state` replaced one.
    pub fn put(&self, state: FleetStateDto) -> std::io::Result<(ReceivedFleetStateDto, bool)> {
        let mut states = self.states.lock().unwrap();
        if let Some(kept) = states.get(&state.source.daemon_id)
            && kept.state.revision >= state.revision
        {
            return Ok((kept.clone(), false));
        }
        let received = ReceivedFleetStateDto {
            received_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            state,
        };
        let mut next = states.clone();
        next.insert(received.state.source.daemon_id.clone(), received.clone());
        self.write(&next)?;
        *states = next;
        Ok((received, true))
    }

    /// Write the states to a temporary file and move it over `fleet.json`,
    /// so a crash leaves the old file or the new one, never half of one.
    fn write(&self, states: &BTreeMap<String, ReceivedFleetStateDto>) -> std::io::Result<()> {
        let body = serde_json::to_vec(&FleetStatesResponse {
            states: states.values().cloned().collect(),
        })?;
        let temporary = self.path.with_extension("json.tmp");
        std::fs::write(&temporary, body)?;
        std::fs::rename(&temporary, &self.path)
    }
}
