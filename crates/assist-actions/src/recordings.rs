//! The recordings in progress on this device, and "stop recording", which ends them. Each
//! device's `record` action lists its recording here (the computer's ffmpeg, the phone's
//! app) and finishes the file when it is told to stop.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use assist_core::action::{
    Action, ActionError, BoxFuture, Chunk, Input, JobCtx, Lane, Manifest, Output, PipeShape,
};
use assist_core::policy::Capability;
use assist_core::scheduler::JobId;
use tokio::sync::Notify;

/// The recordings in progress, by job, each with the signal that ends it.
#[derive(Default, Clone)]
pub struct Recordings(Arc<Mutex<HashMap<JobId, Arc<Notify>>>>);

impl Recordings {
    /// Lists the recording of `job` until the returned guard is dropped; the signal fires when
    /// it is to stop.
    pub fn add(&self, job: JobId) -> (Arc<Notify>, Listed) {
        let stop = Arc::new(Notify::new());
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(job, Arc::clone(&stop));
        let listed = Listed {
            recordings: self.clone(),
            job,
        };
        (stop, listed)
    }

    /// Ends every recording; returns how many.
    fn stop_all(&self) -> usize {
        let mut running = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        for stop in running.values() {
            // Kept as a permit when the recording is not waiting yet.
            stop.notify_one();
        }
        let stopped = running.len();
        running.clear();
        stopped
    }

    /// The "stop recording" action for these recordings.
    pub fn stop_action(&self) -> Arc<dyn Action> {
        Arc::new(StopRecording(self.clone()))
    }
}

/// Takes a recording off the list however its job ends.
pub struct Listed {
    recordings: Recordings,
    job: JobId,
}

impl Drop for Listed {
    fn drop(&mut self) {
        self.recordings
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.job);
    }
}

/// "stop recording": ends every recording on this device; each saves its file.
struct StopRecording(Recordings);

static STOP_RECORDING: Manifest = Manifest {
    name: "stop_recording",
    capabilities: &[Capability::Read],
    owner_defined: false,
    lane: Lane::Interactive,
    pipe: PipeShape::NONE,
};

impl Action for StopRecording {
    fn manifest(&self) -> &Manifest {
        &STOP_RECORDING
    }

    fn run(&self, _ctx: JobCtx, _input: Input, out: Output) -> BoxFuture<Result<(), ActionError>> {
        let stopped = self.0.stop_all();
        Box::pin(async move {
            let text = match stopped {
                0 => "Nothing is recording.".to_owned(),
                1 => "Stopped the recording.".to_owned(),
                n => format!("Stopped {n} recordings."),
            };
            let _ = out.send(Chunk::Line(text)).await;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time::timeout;

    use super::*;

    #[tokio::test]
    async fn stop_ends_every_listed_recording_once() {
        let wait = Duration::from_millis(50);
        let recordings = Recordings::default();
        let (first, listed) = recordings.add(1);
        let (second, _kept) = recordings.add(2);
        drop(listed);
        assert_eq!(recordings.stop_all(), 1);
        assert!(timeout(wait, second.notified()).await.is_ok());
        assert!(
            timeout(wait, first.notified()).await.is_err(),
            "a finished recording is off the list"
        );
        assert_eq!(recordings.stop_all(), 0);
    }
}
