//! Windows tree control: one job object for each child, with kill-on-close.
//!
//! The kernel closes the handle when AnyPlay dies, so a crash kills the tree too.
//! A grandchild started in the instant between spawn and assignment escapes the job.

use std::io;
use std::mem;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::ptr;

use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject,
};

use crate::Priority;

const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct Tree {
    job: OwnedHandle,
}

pub fn prepare(cmd: &mut Command, priority: Priority) {
    let mut flags = CREATE_NO_WINDOW;
    if priority == Priority::Low {
        flags |= BELOW_NORMAL_PRIORITY_CLASS;
    }
    cmd.creation_flags(flags);
}

pub fn attach(child: &Child) -> io::Result<Tree> {
    // SAFETY: null attributes and name are valid; the returned handle is owned below.
    let raw = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: CreateJobObjectW returned a fresh handle that nothing else owns.
    let job = unsafe { OwnedHandle::from_raw_handle(raw as RawHandle) };

    // SAFETY: the struct is plain data, and zero is the documented "no limit" value.
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { mem::zeroed() };
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: info outlives the call and the size matches the info class.
    let ok = unsafe {
        SetInformationJobObject(
            job.as_raw_handle() as _,
            JobObjectExtendedLimitInformation,
            ptr::addr_of!(info).cast(),
            mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: both handles are live; the child handle comes from std and stays owned by it.
    let ok =
        unsafe { AssignProcessToJobObject(job.as_raw_handle() as _, child.as_raw_handle() as _) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Tree { job })
}

impl Tree {
    pub fn kill(&self, child: &mut Child) {
        // SAFETY: the job handle is live for the lifetime of self.
        unsafe {
            TerminateJobObject(self.job.as_raw_handle() as _, 1);
        }
        let _ = child.kill();
    }
}
