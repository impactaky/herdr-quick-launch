//! Cancellation for subprocesses owned by a Linux plugin pane.
use std::{
    io,
    os::unix::process::CommandExt,
    process::{Child, Command},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

static CLOSING: AtomicBool = AtomicBool::new(false);

extern "C" fn close(_: libc::c_int) {
    CLOSING.store(true, Ordering::Relaxed);
}

#[derive(Clone, Default)]
pub struct Lifetime(Arc<AtomicBool>);

impl Lifetime {
    pub fn watch_signals() -> io::Result<()> {
        for signal in [libc::SIGHUP, libc::SIGTERM, libc::SIGINT] {
            if unsafe { libc::signal(signal, close as *const () as libc::sighandler_t) }
                == libc::SIG_ERR
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn cancelled(&self) -> bool {
        CLOSING.load(Ordering::Relaxed) || self.0.load(Ordering::Relaxed)
    }

    pub fn spawn(&self, command: &mut Command) -> io::Result<Child> {
        if self.cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Plugin pane closed",
            ));
        }
        let parent = std::process::id() as libc::pid_t;
        command.process_group(0);
        // Keep helpers killable as a group. On Linux the kernel also stops the
        // direct child if the pane is killed before it can handle its close
        // signal; other platforms rely on the close signal and the group kill.
        unsafe {
            command.pre_exec(move || {
                #[cfg(target_os = "linux")]
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) == -1 {
                    return Err(io::Error::last_os_error());
                }
                if libc::getppid() != parent {
                    return Err(io::Error::from_raw_os_error(libc::EINTR));
                }
                Ok(())
            });
        }
        command.spawn()
    }
}

pub(crate) fn kill_group(child: &Child) {
    unsafe { libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL) };
}
