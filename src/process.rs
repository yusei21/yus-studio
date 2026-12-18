use tokio::{
    process::{Child, Command},
    sync::watch,
    time::{Duration, sleep},
};
/// Put owned subprocesses in their own process group on Unix.
pub fn isolate(cmd: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.as_std_mut().process_group(0);
    }
    cmd.kill_on_drop(true);
}
pub async fn cancelled(rx: &mut watch::Receiver<bool>) {
    if *rx.borrow() {
        return;
    }
    while rx.changed().await.is_ok() {
        if *rx.borrow() {
            return;
        }
    }
    std::future::pending::<()>().await;
}
/// Stop the owned process group, not unrelated processes. Descendants that
/// explicitly detach may outlive it; no success is claimed for detached jobs.
pub async fn terminate(child: &mut Child) {
    #[cfg(unix)]
    {
        if let Some(id) = child.id().and_then(|id| i32::try_from(id).ok()) {
            if id > 1 {
                // SAFETY: process group was created for this child at spawn.
                unsafe {
                    libc::kill(-id, libc::SIGTERM);
                }
                sleep(Duration::from_millis(250)).await;
                unsafe {
                    libc::kill(-id, libc::SIGKILL);
                }
            }
        }
    }
    let _ = child.kill().await;
    let _ = child.wait().await;
}
