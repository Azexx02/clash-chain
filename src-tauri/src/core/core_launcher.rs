use crate::{config::IVerge, logging, utils::dirs};
use anyhow::{Context as _, Result};
use clash_verge_logging::Type;
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt as _, AsyncRead, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};

const CORE_DIR_NAME: &str = "cores";
const EVENT_CHANNEL_CAPACITY: usize = 256;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug)]
pub enum CoreProcessEvent {
    Stdout(String),
    Stderr(String),
    Terminated { code: Option<i32>, signal: Option<i32> },
}

#[derive(Debug)]
pub struct StandaloneCoreHandle {
    pid: u32,
    kill_tx: Mutex<Option<oneshot::Sender<()>>>,
}

impl StandaloneCoreHandle {
    pub const fn pid(&self) -> u32 {
        self.pid
    }

    pub fn kill(&self) {
        let tx = self.kill_tx.lock().take();
        if let Some(tx) = tx {
            let _ = tx.send(());
        }
    }
}

pub fn core_binary_file_name(clash_core: &str) -> Result<String> {
    anyhow::ensure!(
        IVerge::VALID_CLASH_CORES.contains(&clash_core),
        "unsupported clash core {clash_core:?}"
    );
    Ok(format!("{clash_core}{}", std::env::consts::EXE_SUFFIX))
}

fn bundled_core_candidates(file_name: &str) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if crate::APP_HANDLE.get().is_some()
        && let Ok(res_dir) = dirs::app_resources_dir()
    {
        candidates.push(res_dir.join(CORE_DIR_NAME).join(file_name));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        candidates.push(exe_dir.join("resources").join(CORE_DIR_NAME).join(file_name));
    }
    #[cfg(debug_assertions)]
    candidates.push(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join(CORE_DIR_NAME)
            .join(file_name),
    );
    candidates
}

pub fn bundled_core_path(clash_core: &str) -> Result<PathBuf> {
    let file_name = core_binary_file_name(clash_core)?;
    let candidates = bundled_core_candidates(&file_name);
    if let Some(existing) = candidates.iter().find(|path| path.is_file()) {
        return Ok(existing.clone());
    }
    candidates
        .into_iter()
        .next()
        .with_context(|| format!("failed to resolve standalone core directory for {file_name}"))
}

pub fn user_override_core_path(clash_core: &str) -> Result<PathBuf> {
    Ok(dirs::app_home_dir()?
        .join(CORE_DIR_NAME)
        .join(core_binary_file_name(clash_core)?))
}

pub fn resolve_core_binary(clash_core: &str, allow_user_override: bool) -> Result<PathBuf> {
    if allow_user_override
        && let Ok(override_path) = user_override_core_path(clash_core)
        && override_path.is_file()
    {
        logging!(
            info,
            Type::Core,
            "using user override core binary: {}",
            override_path.display()
        );
        return Ok(override_path);
    }

    let bundled = bundled_core_path(clash_core)?;
    anyhow::ensure!(
        bundled.is_file(),
        "standalone core binary not found at {}",
        bundled.display()
    );
    Ok(bundled)
}

fn build_hidden_command(core_path: &Path) -> Command {
    let mut cmd = Command::new(core_path);
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn spawn_line_reader<R>(
    stream: Option<R>,
    tx: mpsc::Sender<CoreProcessEvent>,
    is_stderr: bool,
) -> tokio::task::JoinHandle<()>
where
    R: AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let Some(stream) = stream else {
            return;
        };
        let mut reader = BufReader::new(stream);
        let mut buf = Vec::with_capacity(256);
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    while matches!(buf.last(), Some(b'\n' | b'\r')) {
                        buf.pop();
                    }
                    let line = String::from_utf8_lossy(&buf).into_owned();
                    let event = if is_stderr {
                        CoreProcessEvent::Stderr(line)
                    } else {
                        CoreProcessEvent::Stdout(line)
                    };
                    if tx.send(event).await.is_err() {
                        break;
                    }
                }
            }
        }
    })
}

#[cfg(unix)]
fn exit_signal(status: Option<&std::process::ExitStatus>) -> Option<i32> {
    use std::os::unix::process::ExitStatusExt as _;
    status.and_then(ExitStatusExt::signal)
}

#[cfg(not(unix))]
const fn exit_signal(_status: Option<&std::process::ExitStatus>) -> Option<i32> {
    None
}

pub fn spawn_standalone_core(
    core_path: &Path,
    args: &[&str],
    envs: &[(&str, &str)],
) -> Result<(mpsc::Receiver<CoreProcessEvent>, StandaloneCoreHandle)> {
    let mut cmd = build_hidden_command(core_path);
    cmd.args(args)
        .envs(envs.iter().copied())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(false);

    let mut child = cmd
        .spawn()
        .with_context(|| format!("failed to spawn standalone core {}", core_path.display()))?;
    let pid = child
        .id()
        .with_context(|| format!("spawned core {} has no OS process ID", core_path.display()))?;

    let (tx, rx) = mpsc::channel(EVENT_CHANNEL_CAPACITY);
    let stdout_task = spawn_line_reader(child.stdout.take(), tx.clone(), false);
    let stderr_task = spawn_line_reader(child.stderr.take(), tx.clone(), true);
    let (kill_tx, mut kill_rx) = oneshot::channel();

    tokio::spawn(async move {
        let status = tokio::select! {
            result = child.wait() => result,
            _ = &mut kill_rx => {
                let _ = child.start_kill();
                child.wait().await
            }
        };
        let _ = tokio::join!(stdout_task, stderr_task);
        let status = status.ok();
        let _ = tx
            .send(CoreProcessEvent::Terminated {
                code: status.as_ref().and_then(std::process::ExitStatus::code),
                signal: exit_signal(status.as_ref()),
            })
            .await;
    });

    Ok((
        rx,
        StandaloneCoreHandle {
            pid,
            kill_tx: Mutex::new(Some(kill_tx)),
        },
    ))
}

pub async fn run_core_validation(core_path: &Path, app_dir: &Path, config_path: &str) -> Result<std::process::Output> {
    let mut cmd = build_hidden_command(core_path);
    cmd.args(["-t", "-d", dirs::path_to_str(app_dir)?, "-f", config_path]);
    cmd.output()
        .await
        .with_context(|| format!("failed to execute validation core {}", core_path.display()))
}

#[cfg(test)]
mod tests {
    use super::core_binary_file_name;

    #[test]
    fn core_binary_file_name_allows_only_known_cores() -> anyhow::Result<()> {
        let suffix = std::env::consts::EXE_SUFFIX;
        assert_eq!(core_binary_file_name("chain-mihomo")?, format!("chain-mihomo{suffix}"));
        assert_eq!(
            core_binary_file_name("chain-mihomo-alpha")?,
            format!("chain-mihomo-alpha{suffix}")
        );
        assert!(core_binary_file_name("verge-mihomo").is_err());
        assert!(core_binary_file_name("../evil").is_err());
        assert!(core_binary_file_name("").is_err());
        Ok(())
    }
}
