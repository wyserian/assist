//! Recording with ffmpeg, run as an external process (PLAN.md section 4):
//! `record screen|audio [for 30s] [to file]`, into Matroska (`.mkv` / `.mka`). Without `for`
//! it runs until "stop recording" or until the job is stopped. Either way ffmpeg gets `q` on
//! its stdin and a few seconds to finish the file; a killed ffmpeg leaves an unplayable one.
//!
//! shortcut: a recording also ends at `[jobs] timeout` (10 minutes by default); upgrade to
//! a per-command timeout when long recordings are needed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use assist_core::action::{
    Action, ActionError, BoxFuture, Chunk, DataKind, Input, JobCtx, Lane, Manifest, Output,
    PipeShape,
};
use assist_core::policy::Capability;
use assist_core::scheduler::JobId;
use tokio::process::Command;
use tokio::sync::Notify;

use crate::process::{self, Quit};
use crate::record_spec::{Kind, Spec};

#[cfg(unix)]
#[path = "record_unix.rs"]
mod os;
#[cfg(windows)]
#[path = "record_windows.rs"]
mod os;

/// `record` and `stop_recording`, sharing the list of running recordings.
pub fn all() -> Vec<Arc<dyn Action>> {
    let running = Running::default();
    vec![
        Arc::new(Record(running.clone())),
        Arc::new(StopRecording(running)),
    ]
}

/// How ffmpeg is asked to finish the file.
const QUIT: Quit = Quit {
    input: b"q",
    grace: Duration::from_secs(5),
};

/// The recordings in progress, by job, each with the signal that ends it.
#[derive(Default, Clone)]
struct Running(Arc<Mutex<HashMap<JobId, Arc<Notify>>>>);

impl Running {
    /// Adds `job`; the recording is listed until the returned guard is dropped.
    fn add(&self, job: JobId) -> (Arc<Notify>, Listed) {
        let stop = Arc::new(Notify::new());
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(job, Arc::clone(&stop));
        let listed = Listed {
            running: self.clone(),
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
}

/// Takes a recording off the list however its job ends.
struct Listed {
    running: Running,
    job: JobId,
}

impl Drop for Listed {
    fn drop(&mut self) {
        self.running
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.job);
    }
}

/// Records the screen or the microphone.
pub struct Record(Running);

static RECORD: Manifest = Manifest {
    name: "record",
    capabilities: &[Capability::Record],
    owner_defined: false,
    lane: Lane::Background,
    pipe: PipeShape {
        input: DataKind::Empty,
        output: DataKind::Empty,
        arg: Some("spec"),
        untrusted: false,
    },
};

impl Action for Record {
    fn manifest(&self) -> &Manifest {
        &RECORD
    }

    fn run(&self, ctx: JobCtx, _input: Input, out: Output) -> BoxFuture<Result<(), ActionError>> {
        let running = self.0.clone();
        Box::pin(async move {
            let spec = Spec::parse(ctx.plan.slots.get("spec").map_or("", String::as_str))
                .map_err(ActionError::new)?;
            if !process::on_path(process::FFMPEG) {
                return Err(ActionError::new(format!(
                    "ffmpeg is not installed; install it ({}) and try again",
                    process::FFMPEG_INSTALL
                )));
            }
            let path = match &spec.file {
                Some(file) => ctx.cwd.join(crate::expand_home(file)),
                None => default_path(spec.kind, ctx.job)?,
            };
            let mut args = vec!["-hide_banner".into(), "-loglevel".into(), "error".into()];
            args.extend(os::input(spec.kind).await.map_err(ActionError::new)?);
            if let Some(length) = spec.length {
                args.extend(["-t".to_owned(), length.as_secs().to_string()]);
            }
            args.extend(encode(spec.kind));
            args.push("-y".into());
            args.push(path.display().to_string());
            let what = match spec.kind {
                Kind::Screen => "the screen",
                Kind::Audio => "audio",
            };
            let _ = out
                .send(Chunk::Info(format!(
                    "Recording {what} to {}; say \"stop recording\" to end it.",
                    path.display()
                )))
                .await;
            let mut command = Command::new(process::FFMPEG);
            command.args(&args);
            let (stop, _listed) = running.add(ctx.job);
            process::run_until(command, &ctx.cwd, &out, Some(QUIT), stop.notified()).await?;
            let _ = out
                .send(Chunk::Info(format!("Saved {}.", path.display())))
                .await;
            Ok(())
        })
    }
}

/// "stop recording": ends every recording, keeping the files.
pub struct StopRecording(Running);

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

/// Codecs per kind: fast H.264 for the screen, plain PCM for audio.
fn encode(kind: Kind) -> Vec<String> {
    let args: &[&str] = match kind {
        Kind::Screen => &[
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
        ],
        Kind::Audio => &["-c:a", "pcm_s16le"],
    };
    args.iter().map(|a| (*a).to_owned()).collect()
}

/// `Videos/assist-<job>.mkv` or `Music/assist-<job>.mka`.
fn default_path(kind: Kind, job: u64) -> Result<PathBuf, ActionError> {
    let dirs = directories::UserDirs::new().ok_or_else(|| ActionError::new("no home folder"))?;
    let (dir, ext) = match kind {
        Kind::Screen => (dirs.video_dir(), "mkv"),
        Kind::Audio => (dirs.audio_dir(), "mka"),
    };
    let dir: &Path =
        dir.ok_or_else(|| ActionError::new("no Videos or Music folder; give a file name"))?;
    Ok(dir.join(format!("assist-{job}.{ext}")))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time::timeout;

    use super::*;

    #[tokio::test]
    async fn stop_ends_every_listed_recording_once() {
        let wait = Duration::from_millis(50);
        let running = Running::default();
        let (first, listed) = running.add(1);
        let (second, _kept) = running.add(2);
        drop(listed);
        assert_eq!(running.stop_all(), 1);
        assert!(timeout(wait, second.notified()).await.is_ok());
        assert!(
            timeout(wait, first.notified()).await.is_err(),
            "a finished recording is off the list"
        );
        assert_eq!(running.stop_all(), 0);
    }
}
