//! Running child processes: output streamed line by line, the whole process tree killed when
//! the job stops (Job Object on Windows, process group on Unix).

use std::future::Future;
use std::io;
use std::path::Path;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use assist_core::action::{ActionError, Chunk, Output};
use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, Command};

#[cfg(unix)]
#[path = "process_unix.rs"]
mod os;
#[cfg(windows)]
#[path = "process_windows.rs"]
mod os;

pub(crate) use os::shell_command;

/// The ffmpeg program, run as an external process (recording, audio conversion).
pub(crate) const FFMPEG: &str = if cfg!(windows) {
    "ffmpeg.exe"
} else {
    "ffmpeg"
};
/// How to install ffmpeg on this OS, for error messages.
pub(crate) const FFMPEG_INSTALL: &str = if cfg!(windows) {
    "winget install ffmpeg"
} else {
    "your package manager, e.g. apt install ffmpeg"
};

/// Longer output lines are split, so a process that never prints a newline cannot grow memory.
const MAX_LINE: usize = 16 * 1024;

/// How to ask a process to finish its work before it is killed.
#[derive(Clone, Copy)]
pub(crate) struct Quit {
    /// Written to the process's stdin, e.g. `q` for ffmpeg.
    pub(crate) input: &'static [u8],
    /// How long it may take to exit after that.
    pub(crate) grace: Duration,
}

/// The process tree of a job. Dropped (on stop, timeout, or when the job ends) it is killed,
/// or first asked to quit when it has a [`Quit`].
struct Running {
    child: Option<Box<dyn ChildWrapper>>,
    quit: Option<(Quit, ChildStdin)>,
}

impl Drop for Running {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        if let (Some((quit, stdin)), Ok(runtime)) =
            (self.quit.take(), tokio::runtime::Handle::try_current())
        {
            // The kill-on-drop wrapper ends the tree when the task drops the child.
            drop(runtime.spawn(async move { finish(child.as_mut(), quit, stdin).await }));
            return;
        }
        // Already exited is fine.
        let _ = child.start_kill();
    }
}

/// Asks the process to quit, waits up to its grace time, then kills it.
async fn finish(child: &mut dyn ChildWrapper, quit: Quit, mut stdin: ChildStdin) {
    let _ = stdin.write_all(quit.input).await;
    drop(stdin);
    if tokio::time::timeout(quit.grace, child.wait())
        .await
        .is_err()
    {
        let _ = child.start_kill();
    }
}

/// Runs `command` in `cwd`, streams stdout as [`Chunk::Line`] and stderr as
/// [`Chunk::Error`], and fails with the exit code if it is not 0.
pub(crate) async fn run(command: Command, cwd: &Path, out: &Output) -> Result<(), ActionError> {
    run_until(command, cwd, out, None, std::future::pending()).await
}

/// [`run`] for a process that saves its work on the way out: with `quit`, it is asked to quit
/// when `stop` resolves or when the job drops it, and killed only after the grace time.
pub(crate) async fn run_until(
    mut command: Command,
    cwd: &Path,
    out: &Output,
    quit: Option<Quit>,
    stop: impl Future<Output = ()>,
) -> Result<(), ActionError> {
    command
        .current_dir(cwd)
        .stdin(if quit.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut wrap = CommandWrap::from(command);
    os::contain(&mut wrap);
    wrap.wrap(KillOnDrop);
    let mut child = wrap
        .spawn()
        .map_err(|err| ActionError::new(format!("cannot start: {err}")))?;
    if let Some(pid) = child.id() {
        // Lets the scheduler pause and measure the process tree.
        let _ = out.send(Chunk::Process(pid)).await;
    }
    let stdout = child.stdout().take();
    let stderr = child.stderr().take();
    let stdin = child.stdin().take();
    let mut running = Running {
        child: Some(child),
        quit: quit.zip(stdin),
    };
    let Running {
        child: Some(child),
        quit,
    } = &mut running
    else {
        return Err(ActionError::new("the process is gone"));
    };
    let (_, _, status) = tokio::join!(
        forward(stdout, out, Chunk::Line),
        forward(stderr, out, Chunk::Error),
        wait(child.as_mut(), quit, stop),
    );
    let status = status.map_err(|err| ActionError::new(format!("cannot wait: {err}")))?;
    match status.code() {
        Some(0) => Ok(()),
        Some(code) => Err(ActionError::exit(code)),
        None => Err(ActionError::new("stopped by a signal")),
    }
}

/// Waits for the process to exit; when `stop` resolves first, asks it to quit (or kills it
/// when it has no [`Quit`]) and waits for that.
async fn wait(
    child: &mut dyn ChildWrapper,
    quit: &mut Option<(Quit, ChildStdin)>,
    stop: impl Future<Output = ()>,
) -> io::Result<ExitStatus> {
    tokio::select! {
        status = child.wait() => return status,
        () = stop => {}
    }
    match quit.take() {
        Some((quit, stdin)) => finish(child, quit, stdin).await,
        None => child.start_kill()?,
    }
    child.wait().await
}

/// Whether `program` (with extension on Windows) is in a `PATH` directory.
pub(crate) fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

/// Sends each line of `reader` (at most [`MAX_LINE`] bytes) until it ends or nobody listens.
async fn forward<R: AsyncRead + Unpin>(reader: Option<R>, out: &Output, make: fn(String) -> Chunk) {
    let Some(reader) = reader else { return };
    let mut reader = BufReader::new(reader);
    let mut line = Vec::new();
    loop {
        let available = match reader.fill_buf().await {
            Ok([]) | Err(_) => break,
            Ok(bytes) => bytes,
        };
        let newline = available.iter().position(|&b| b == b'\n');
        let take = newline
            .map_or(available.len(), |at| at + 1)
            .min(MAX_LINE - line.len());
        line.extend_from_slice(&available[..take]);
        reader.consume(take);
        let complete = line.last() == Some(&b'\n') || line.len() >= MAX_LINE;
        if complete && !send(out, make, &mut line).await {
            return;
        }
    }
    if !line.is_empty() {
        send(out, make, &mut line).await;
    }
}

/// Sends `line` without its line ending and clears it; false once nobody listens.
async fn send(out: &Output, make: fn(String) -> Chunk, line: &mut Vec<u8>) -> bool {
    // Non-UTF-8 output (e.g. an OEM code page) is shown, not dropped.
    let text = plain(String::from_utf8_lossy(line).trim_end_matches(['\r', '\n']));
    line.clear();
    out.send(make(text)).await.is_ok()
}

/// `text` without terminal escape sequences (colors, cursor moves, window titles): output is
/// shown as plain text in the shell, the dashboard and the phone.
fn plain(text: &str) -> String {
    if !text.contains('\x1b') {
        return text.to_owned();
    }
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            plain.push(c);
            continue;
        }
        match chars.next() {
            // CSI: parameters, then one final character in @..~.
            Some('[') => {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            // OSC: up to BEL or ESC \.
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\x07' {
                        break;
                    }
                    if c == '\x1b' {
                        chars.next();
                        break;
                    }
                }
            }
            // A two-character sequence.
            _ => {}
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;

    async fn lines(input: &[u8]) -> Vec<Chunk> {
        let (out, mut rx) = mpsc::channel(64);
        forward(Some(input), &out, Chunk::Line).await;
        drop(out);
        let mut chunks = Vec::new();
        while let Some(chunk) = rx.recv().await {
            chunks.push(chunk);
        }
        chunks
    }

    #[tokio::test]
    async fn splits_lines_and_caps_their_length() {
        let line = |s: &str| Chunk::Line(s.to_owned());
        assert_eq!(lines(b"a\r\nb\nc").await, [line("a"), line("b"), line("c")]);
        let long = vec![b'x'; MAX_LINE + 10];
        let chunks = lines(&long).await;
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[1], line("xxxxxxxxxx"));
    }

    #[tokio::test]
    async fn drops_terminal_escape_sequences() {
        let colored = b"\x1b[32;1mMode\x1b[0m \x1b[44;1m.cargo\x1b[0m\x1b]0;title\x07!\x1b=\n";
        assert_eq!(
            lines(colored).await,
            [Chunk::Line("Mode .cargo!".to_owned())]
        );
        assert_eq!(plain("no escapes"), "no escapes");
    }
}
