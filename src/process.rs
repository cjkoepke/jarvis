use std::io;
use std::process::{Child, Command, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Spawns `command` in its own process group on Unix so a timeout reaps its grandchildren too.
pub fn spawn(command: &mut Command) -> io::Result<Child> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command.spawn()
}

/// Waits for `child` up to `limit`, killing its process group and reaping it past that.
/// Returns `Ok(None)` when the time limit was reached.
pub fn wait_within(child: &mut Child, limit: Duration) -> io::Result<Option<ExitStatus>> {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if Instant::now() >= deadline {
            kill_tree(child);
            child.wait().ok();
            return Ok(None);
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    if let Ok(pgid) = libc::pid_t::try_from(child.id()) {
        // SAFETY: `child` was started in process group `pgid` and has not been reaped yet.
        unsafe {
            libc::kill(-pgid, libc::SIGKILL);
        }
    }
    child.kill().ok();
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read};
    use std::process::Stdio;
    use std::sync::mpsc;

    #[test]
    fn timeout_closes_the_output_pipe_held_by_the_grandchild() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "sleep 30 & echo ready; wait"]).stdout(Stdio::piped());
        let mut child = spawn(&mut command).unwrap();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let mut ready = String::new();
        assert!(stdout.read_line(&mut ready).unwrap() > 0);

        assert!(wait_within(&mut child, Duration::from_millis(50)).unwrap().is_none());
        let (closed, eof) = mpsc::channel();
        thread::spawn(move || {
            let _ = closed.send(stdout.read(&mut [0]));
        });
        assert_eq!(eof.recv_timeout(Duration::from_secs(2)).unwrap().unwrap(), 0);
    }
}
