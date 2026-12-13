//! Child-process helpers and the shared async runtime used by provider backends.

use std::{
    io::{Read, Write},
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};

/// Drain a child pipe to completion, returning what was read. Run it on a
/// helper thread while polling `try_wait` so a chatty child can't deadlock
/// on a full pipe (see [`run_command_with_timeout`]).
pub(crate) fn drain_pipe(pipe: Option<impl Read>) -> Vec<u8> {
    pipe.map(|mut p| {
        let mut buf = Vec::new();
        let _ = p.read_to_end(&mut buf);
        buf
    })
    .unwrap_or_default()
}

/// Run a child process to completion, killing it when it exceeds `timeout`.
/// `stdin_input`, when present, is fed to the child's stdin on its own
/// thread. stdout/stderr are drained on helper threads so a chatty child
/// can't deadlock on a full pipe while we poll `try_wait`.
pub(crate) fn run_command_with_stdin_and_timeout(
    cmd: &mut Command,
    stdin_input: Option<Vec<u8>>,
    timeout: Duration,
) -> Result<Output> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let mut child = cmd
        .stdin(if stdin_input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("Failed to run {program}"))?;

    // Feed stdin on its own thread; the payload is small (a URL list), so
    // this never blocks, and a child that exits early just breaks the pipe.
    let stdin_handle = stdin_input.map(|input| {
        let stdin = child.stdin.take();
        thread::spawn(move || {
            if let Some(mut stdin) = stdin {
                let _ = stdin.write_all(&input);
            }
        })
    });

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_handle = thread::spawn(move || drain_pipe(stdout));
    let stderr_handle = thread::spawn(move || drain_pipe(stderr));

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    anyhow::bail!(
                        "{program} timed out after {}s",
                        timeout.as_secs_f32().round()
                    );
                }
                thread::sleep(Duration::from_millis(100));
            }
            Err(e) => anyhow::bail!("Failed to wait for {program}: {e}"),
        }
    };

    let stdout = stdout_handle.join().unwrap_or_default();
    let stderr = stderr_handle.join().unwrap_or_default();
    if let Some(handle) = stdin_handle {
        let _ = handle.join();
    }
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

/// Run a short-lived child process with no stdin to completion, killing it
/// when it exceeds `timeout`. Thin wrapper over
/// [`run_command_with_stdin_and_timeout`].
pub(crate) fn run_command_with_timeout(cmd: &mut Command, timeout: Duration) -> Result<Output> {
    run_command_with_stdin_and_timeout(cmd, None, timeout)
}

/// Shared multi-thread tokio runtime for async provider backends
/// (`rsoundcloud`, `bandcamp`, `opensubsonic`, innertube-rs). One runtime for
/// all providers instead of one per provider.
///
/// Two workers suffice: provider fetches enter this runtime through
/// [`block_on`], which runs the future on the calling thread, so the workers
/// only serve `tokio::spawn`ed children (`SoundCloud`'s per-kind fan-out).
pub(crate) fn shared_runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("Failed to build provider runtime")
    })
}

/// Ceiling for one provider request: the caller thread is parked on it, so a
/// server that never answers must not hold it forever.
const BLOCK_ON_TIMEOUT: Duration = Duration::from_mins(1);

/// Drive an async provider call to completion on [`shared_runtime`], with a
/// timeout. `what` names the backend in the error text.
pub(crate) fn block_on<F, T, E>(what: &str, future: F) -> Result<T>
where
    F: std::future::Future<Output = std::result::Result<T, E>>,
    E: std::fmt::Display,
{
    shared_runtime()
        .block_on(async move { tokio::time::timeout(BLOCK_ON_TIMEOUT, future).await })
        .map_err(|_| anyhow::anyhow!("{what} request timed out"))?
        .map_err(|error| anyhow::anyhow!("{what}: {error}"))
}

/// Ensure `dir` exists and join `{id}.mp3` — the shared download-path preamble.
pub(crate) fn download_file_path(dir: &std::path::Path, id: &str) -> std::path::PathBuf {
    let _ = std::fs::create_dir_all(dir);
    dir.join(format!("{id}.mp3"))
}

/// Stream a request's body into `path`, rejecting an empty download. `what`
/// names the source backend in the error text.
pub(crate) fn download_to_file(
    request: ureq::RequestBuilder<ureq::typestate::WithoutBody>,
    path: &std::path::Path,
    what: &str,
) -> Result<()> {
    let mut response = request
        .call()
        .with_context(|| format!("{what} download failed"))?;
    let mut file = std::fs::File::create(path).context("download file not writable")?;
    std::io::copy(&mut response.body_mut().as_reader(), &mut file)
        .with_context(|| format!("{what} download failed"))?;
    file.flush().context("download flush failed")?;
    if file.metadata().is_ok_and(|meta| meta.len() == 0) {
        let _ = std::fs::remove_file(path);
        anyhow::bail!("{what} download was empty");
    }
    Ok(())
}
