//! `assist listen`: spoken commands to the daemon, spoken replies back. The daemon gives this
//! connection voice trust (PLAN.md section 3.6). Audio, recognition and speech run on their
//! own thread; this task only talks to the daemon.
//!
//! Wake word, awake window and barge-in are `assist_voice::Attention`. With a voiceprint from
//! `assist listen --enroll`, each utterance is checked against it, and only the owner's "yes"
//! confirms.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Result};
use assist_core::replies::{Line, Replies};
use assist_proto::{JobUpdate, Reply, Stream};
use assist_voice::{Attention, Mic, Speaker, SpeakerModel, VoiceError, Voiceprint, SPEAKER_MODEL};
use tokio::sync::mpsc as async_mpsc;

use crate::client::{Client, Pushed};
use crate::display::{ended_line, output_line, printable};
use crate::repl::{prompt, Input, LineReader, MAX_INPUT};
use crate::setup::Paths;

/// What the voice thread reports.
enum Heard {
    /// Models loaded and the microphone is open.
    Ready(String),
    /// The wake word alone; the command comes next.
    Woke,
    /// A finished utterance addressed to the assistant, with how close the voice is to the
    /// owner's voiceprint (when there is one).
    Text(String, Option<f32>),
    /// Voice stopped working.
    Failed(String),
}

/// What the voice thread needs.
struct Setup {
    models: PathBuf,
    device: Option<String>,
    wake: Vec<String>,
    awake: Duration,
    owner: Option<Voiceprint>,
}

/// Listens until Ctrl+C, with a prompt for typed requests; Enter alone pauses and resumes the
/// microphone.
pub async fn run(paths: &Paths, device: Option<String>) -> Result<()> {
    let config = crate::setup::load_config(paths)?;
    let replies = Replies::new(&config);
    let threshold = config.voice.speaker_threshold;
    let setup = Setup {
        models: crate::models::ensure(paths.data()).await?,
        device,
        wake: config.persona.wake_phrases(),
        awake: config.voice.awake,
        owner: crate::enroll::load(paths.data())?,
    };
    let hint = setup.wake.first().cloned().unwrap_or_default();
    if setup.owner.is_none() {
        println!(
            "No voiceprint: confirm calls and messages on screen, or run assist listen --enroll."
        );
    }
    let mut client = Client::connect(paths.data(), true).await?;
    client.subscribe(&["notices"]).await?;
    // Typed lines get keyboard trust, so they go over a connection of their own.
    // shortcut: a question asked by voice is answered by voice or in the dashboard, not by
    // typing; share one conversation if typed answers are wanted.
    let mut typed = Client::connect(paths.data(), false).await?;
    println!("Loading voice models...");

    let paused = Arc::new(AtomicBool::new(false));
    let (heard_tx, mut heard) = async_mpsc::channel(4);
    let (say_tx, say_rx) = mpsc::sync_channel::<String>(4);
    let thread_paused = Arc::clone(&paused);
    let voice = std::thread::Builder::new()
        .name("assist-voice".into())
        .spawn(move || {
            let result = voice_loop(&setup, &thread_paused, &heard_tx, &say_rx);
            if let Err(e) = result {
                let _ = heard_tx.blocking_send(Heard::Failed(e.to_string()));
            }
        })?;

    let mut stdin = LineReader::new(tokio::io::stdin());
    let mut stdin_open = true;
    let result = loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break Ok(()),
            line = stdin.next(), if stdin_open => match line {
                Ok(Input::Line(line)) if line.trim().is_empty() => {
                    let pause = !paused.load(Ordering::Relaxed);
                    paused.store(pause, Ordering::Relaxed);
                    println!("{}", if pause { "Paused. Enter resumes." } else { "Listening." });
                }
                Ok(Input::Line(line)) => show(&typed.say(line.trim()).await?),
                Ok(Input::TooLong) => println!("Line too long (max {MAX_INPUT} bytes)."),
                Ok(Input::End) | Err(_) => stdin_open = false,
            },
            pushed = client.pushed() => match pushed {
                Ok(Pushed::Notice(notice)) => {
                    println!("\r{}", printable(&notice.text));
                    let _ = say_tx.try_send(notice.text);
                }
                Ok(Pushed::Job(update)) => show_update(&update),
                Err(err) => break Err(err),
            },
            update = typed.update() => match update {
                Ok(update) => show_update(&update),
                Err(err) => break Err(err),
            },
            heard = heard.recv() => match heard {
                Some(Heard::Ready(mic)) => {
                    println!("Listening on {mic}. Say \"{}\" first or type; Enter alone pauses, Ctrl+C stops.", printable(&hint));
                    let greeting = replies.line(Line::Greeting, &[]);
                    println!("{}", printable(&greeting));
                    let _ = say_tx.try_send(greeting);
                }
                Some(Heard::Woke) => {
                    let line = replies.line(Line::Wake, &[]);
                    println!("\r{}", printable(&line));
                    let _ = say_tx.try_send(line);
                }
                Some(Heard::Text(text, score)) => {
                    let verified = score.is_some_and(|score| score >= threshold);
                    // `\r` writes over the waiting prompt.
                    match score {
                        Some(score) => println!("\r> {}  [voice {score:.2}]", printable(&text)),
                        None => println!("\r> {}", printable(&text)),
                    }
                    let reply = client.say_as(&text, verified).await?;
                    show(&reply);
                    // A full queue means replies pile up faster than they are spoken; skip.
                    if !reply.say.is_empty() {
                        let _ = say_tx.try_send(reply.say.join(" "));
                    }
                }
                Some(Heard::Failed(error)) => break Err(anyhow::anyhow!("voice: {error}")),
                None => break Ok(()),
            },
        }
        if stdin_open {
            prompt();
        }
    };
    drop(say_tx);
    if voice.join().is_err() {
        bail!("the voice thread panicked");
    }
    result
}

fn show(reply: &Reply) {
    for line in &reply.say {
        println!("{}", printable(line));
    }
    for job in &reply.jobs {
        println!("[#{}] {}", job.id, printable(&job.title));
    }
}

/// A job's output line or its end, written over the waiting prompt.
fn show_update(update: &JobUpdate) {
    let line = match update {
        JobUpdate::Output { id, stream, text } => {
            Some(output_line(*id, *stream == Stream::Err, text))
        }
        JobUpdate::State { id, state, error } => ended_line(*id, *state, error.as_deref()),
    };
    if let Some(line) = line {
        println!("\r{line}");
    }
}

/// Mic, wake word, VAD, recognition, speaker check and speech, until `say` is closed or the
/// receiver is gone.
fn voice_loop(
    setup: &Setup,
    paused: &AtomicBool,
    heard: &async_mpsc::Sender<Heard>,
    say: &Receiver<String>,
) -> Result<(), VoiceError> {
    let models: &Path = &setup.models;
    let check = match &setup.owner {
        Some(owner) => Some((SpeakerModel::new(&models.join(SPEAKER_MODEL))?, owner)),
        None => None,
    };
    let mut attention = Attention::new(models, &setup.wake, setup.awake, check.is_some())?;
    let mut speaker = Speaker::new()?;
    let mic = Mic::open(setup.device.as_deref())?;
    if heard
        .blocking_send(Heard::Ready(mic.name().to_owned()))
        .is_err()
    {
        return Ok(());
    }

    loop {
        match say.try_recv() {
            Ok(text) => speaker.say(&text)?,
            Err(TryRecvError::Disconnected) => return Ok(()),
            Err(TryRecvError::Empty) => {}
        }
        let Some(chunk) = mic.recv(Duration::from_millis(50))? else {
            continue;
        };
        if paused.load(Ordering::Relaxed) {
            attention.drop_utterance();
            continue;
        }
        let mut interrupt = false;
        let mut message = None;
        attention.push(&chunk, speaker.is_speaking(), |event| match event {
            assist_voice::Heard::Interrupt => interrupt = true,
            assist_voice::Heard::Woke => message = Some(Heard::Woke),
            assist_voice::Heard::Text(text, audio) => {
                let score = check.as_ref().map(|(model, owner)| {
                    model
                        .voiceprint(audio)
                        .map_or(0.0, |print| owner.score(&print))
                });
                message = Some(Heard::Text(text.to_owned(), score));
            }
        });
        if interrupt {
            speaker.stop()?;
        }
        if message.is_some_and(|m| heard.blocking_send(m).is_err()) {
            return Ok(());
        }
    }
}
