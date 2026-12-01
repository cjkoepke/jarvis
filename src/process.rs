use std::io;
use std::process::{Child, Command, ExitStatus};
use std::thread;
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Spawns `command` in its own process group on Unix so a timeout reaps its grandchildren too.
/// A group of its own no longer gets the signals that stop jarvis, such as Ctrl-C at the
/// terminal, so until `wait_within` returns jarvis passes its own end on to the group.
pub fn spawn(command: &mut Command) -> io::Result<Child> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
        stopping::spawn(command)
    }
    #[cfg(not(unix))]
    command.spawn()
}

/// Waits for `child` up to `limit`, killing its process group and reaping it past that.
/// Returns `Ok(None)` when the time limit was reached.
pub fn wait_within(child: &mut Child, limit: Duration) -> io::Result<Option<ExitStatus>> {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait()? {
            #[cfg(unix)]
            stopping::leave_behind();
            return Ok(Some(status));
        }
        if Instant::now() >= deadline {
            kill_tree(child);
            child.wait().ok();
            #[cfg(unix)]
            stopping::leave_behind();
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

#[cfg(unix)]
mod stopping {
    use std::io;
    use std::mem::MaybeUninit;
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};
    use std::ptr;
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::sync::Once;

    const STOPS_JARVIS: [libc::c_int; 4] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT];
    const NO_GROUP: libc::pid_t = 0;

    static RUNNING_GROUP: AtomicI32 = AtomicI32::new(NO_GROUP);

    /// Holds the signals back while the child starts, so one that arrives then finds the
    /// child's group. A child inherits what its parent holds back, so it puts back what jarvis
    /// held before.
    pub fn spawn(command: &mut Command) -> io::Result<Child> {
        watch();
        // SAFETY: both sets are initialised by the calls that take them before they are read,
        // and `pthread_sigmask` is async-signal-safe, as a call between fork and exec must be.
        unsafe {
            let mut stops = MaybeUninit::<libc::sigset_t>::uninit();
            let mut held_before = MaybeUninit::<libc::sigset_t>::uninit();
            libc::sigemptyset(stops.as_mut_ptr());
            for signal in STOPS_JARVIS {
                libc::sigaddset(stops.as_mut_ptr(), signal);
            }
            libc::pthread_sigmask(libc::SIG_BLOCK, stops.as_ptr(), held_before.as_mut_ptr());
            let held_before = held_before.assume_init();
            command.pre_exec(move || {
                libc::pthread_sigmask(libc::SIG_SETMASK, &held_before, ptr::null_mut());
                Ok(())
            });
            let child = command.spawn();
            if let Ok(child) = &child {
                take_along(child);
            }
            libc::pthread_sigmask(libc::SIG_SETMASK, &held_before, ptr::null_mut());
            child
        }
    }

    /// A signal the caller had ignored stays ignored.
    fn watch() {
        static WATCHING: Once = Once::new();
        WATCHING.call_once(|| {
            for signal in STOPS_JARVIS {
                // SAFETY: `end_with_the_group` only calls async-signal-safe functions.
                unsafe {
                    let stop = end_with_the_group as extern "C" fn(libc::c_int) as libc::sighandler_t;
                    if libc::signal(signal, stop) == libc::SIG_IGN {
                        libc::signal(signal, libc::SIG_IGN);
                    }
                }
            }
        });
    }

    fn take_along(child: &Child) {
        if let Ok(group) = libc::pid_t::try_from(child.id()) {
            RUNNING_GROUP.store(group, Ordering::SeqCst);
        }
    }

    /// Called once the child is reaped, so a signal after that never reaches a group that
    /// took over its id.
    pub fn leave_behind() {
        RUNNING_GROUP.store(NO_GROUP, Ordering::SeqCst);
    }

    /// Kills the running group, then lets the signal end jarvis the way it would have.
    extern "C" fn end_with_the_group(signal: libc::c_int) {
        let group = RUNNING_GROUP.load(Ordering::SeqCst);
        // SAFETY: `kill`, `signal` and `raise` are async-signal-safe, and `group` is a process
        // group jarvis started and has not reaped.
        unsafe {
            if group != NO_GROUP {
                libc::kill(-group, libc::SIGKILL);
            }
            libc::signal(signal, libc::SIG_DFL);
            libc::raise(signal);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read};
    use std::process::Stdio;
    use std::sync::mpsc;

    #[test]
    fn a_child_starts_with_no_signal_held_back() {
        use std::os::unix::process::ExitStatusExt;
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "kill -TERM $$; sleep 30"]);
        let mut child = spawn(&mut command).unwrap();

        let status = wait_within(&mut child, Duration::from_secs(5)).unwrap().unwrap();
        assert_eq!(status.signal(), Some(libc::SIGTERM));
    }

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
