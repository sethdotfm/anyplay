//! Unix tree control: the child leads its own process group and the guard kills the group.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};

use crate::Priority;

const LOW_NICE: libc::c_int = 10;

pub struct Tree {
    pgid: libc::pid_t,
}

pub fn prepare(cmd: &mut Command, priority: Priority) {
    // Own group so one killpg reaches every descendant and Ctrl-C in a terminal does not.
    cmd.process_group(0);
    if priority == Priority::Low {
        // SAFETY: setpriority is async-signal-safe and the closure allocates nothing.
        // Failure is ignored: the job then runs at normal priority, which is still correct.
        unsafe {
            cmd.pre_exec(|| {
                libc::setpriority(libc::PRIO_PROCESS, 0, LOW_NICE);
                Ok(())
            });
        }
    }
}

pub fn attach(child: &Child) -> io::Result<Tree> {
    let pgid = libc::pid_t::try_from(child.id()).map_err(io::Error::other)?;
    Ok(Tree { pgid })
}

impl Tree {
    // ESRCH after the group is gone is expected, so the result is ignored.
    pub fn kill(&self, _child: &mut Child) {
        // SAFETY: plain syscall on a group id this guard created.
        unsafe {
            libc::killpg(self.pgid, libc::SIGKILL);
        }
    }
}
