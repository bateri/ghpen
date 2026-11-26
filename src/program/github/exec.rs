//! Running `gh`, GitHub's command, as the person signed in to it: the program holds no key of
//! GitHub's. The child is run with no shell, its arguments a list, and what is not a command-line
//! option (a query, the words a person wrote) on its stdin.

use std::io::{self, Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::work::runner::Ran;

/// What `gh` is run with: it asks the person nothing, tells of no update, draws no spinner and writes
/// no colours.
pub const QUIET: [(&str, &str); 5] = [
    ("GH_PROMPT_DISABLED", "1"),
    ("GH_NO_UPDATE_NOTIFIER", "1"),
    ("GH_SPINNER_DISABLED", "1"),
    ("NO_COLOR", "1"),
    ("CLICOLOR", "0"),
];

/// How long `gh` is given to say its version, and to list (it asks GitHub).
pub const VERSION_SECONDS: u64 = 3;
pub const LIST_SECONDS: u64 = 20;

/// One run of `gh`.
pub struct Call<'a> {
    pub args: &'a [String],
    /// What `gh` is given on its stdin (the body of a GraphQL call), where it takes any.
    pub stdin: Option<&'a str>,
    pub limit: Duration,
}

/// The way `gh` is run: a trait so that a test says what `gh` answers without running the system's.
pub trait Gh: Send + Sync {
    /// Runs `gh` to its end, stopping it where `limit` is over (`ErrorKind::TimedOut`) or `stopped`
    /// says so (the page let the call go: `ErrorKind::Interrupted`).
    ///
    /// # Errors
    ///
    /// `gh` could not be started (`ErrorKind::NotFound` where it is not there), or was stopped.
    fn run(&self, call: &Call<'_>, stopped: &dyn Fn() -> bool) -> io::Result<Ran>;
}

/// The system's `gh`, found in the `PATH`.
pub struct System;

/// A `gh` that is not there: what a test gives where it says nothing of `gh`, so that no test runs the
/// system's, which is the person's.
#[cfg(test)]
pub struct Absent;

#[cfg(test)]
impl Gh for Absent {
    fn run(&self, _: &Call<'_>, _: &dyn Fn() -> bool) -> io::Result<Ran> {
        Err(io::Error::new(io::ErrorKind::NotFound, "gh is not there"))
    }
}

impl Gh for System {
    fn run(&self, call: &Call<'_>, stopped: &dyn Fn() -> bool) -> io::Result<Ran> {
        let mut command = Command::new("gh");
        command
            .args(call.args)
            .stdin(if call.stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (name, value) in QUIET {
            command.env(name, value);
        }
        let mut child = command.spawn()?;
        // The body goes in on a thread of its own, so that a child that writes before it has read
        // all of it is not waited on by both.
        let writer = match (call.stdin, child.stdin.take()) {
            (Some(body), Some(mut pipe)) => {
                let body = body.to_owned().into_bytes();
                Some(std::thread::spawn(move || {
                    let _ = pipe.write_all(&body);
                }))
            }
            _ => None,
        };
        // Each pipe is read as it fills, so that a child that writes much is not held on a full pipe.
        let read = |pipe: Option<Box<dyn Read + Send>>| {
            std::thread::spawn(move || {
                let mut bytes = Vec::new();
                if let Some(mut pipe) = pipe {
                    let _ = pipe.read_to_end(&mut bytes);
                }
                bytes
            })
        };
        let out = read(
            child
                .stdout
                .take()
                .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
        );
        let err = read(
            child
                .stderr
                .take()
                .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
        );
        let deadline = Instant::now() + call.limit;
        loop {
            if let Some(status) = child.try_wait()? {
                let text = |reader: std::thread::JoinHandle<Vec<u8>>| {
                    String::from_utf8_lossy(&reader.join().unwrap_or_default()).into_owned()
                };
                if let Some(writer) = writer {
                    let _ = writer.join();
                }
                return Ok(Ran {
                    ok: status.success(),
                    out: text(out),
                    err: text(err),
                });
            }
            let late = Instant::now() >= deadline;
            if late || stopped() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if late {
                    io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!("gh did not end in {} seconds", call.limit.as_secs()),
                    )
                } else {
                    io::Error::new(io::ErrorKind::Interrupted, "gh was stopped")
                });
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
