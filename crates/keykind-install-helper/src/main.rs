//! The steps of the installer that Windows Installer can't do itself (reneo-docs installer/msi-SPEC.md). The MSI
//! carries this program in its Binary table and runs it; it is never installed. It has no keyboard hook, so an
//! installer step can never start remapping keys by accident.
//!
//! - `prepare`: remove ReNeo and a Keykind installed by the old setup program (settings stay), then `stop`
//! - `stop`: end Keykind and its settings window, which keep their files locked
//! - `task-register <folder>`, `task-delete`: the sign-in task for every account of the PC
//! - `start <folder> [--if-on]`: Keykind now, through the task if there is one; `--if-on` leaves accounts out that have
//!   it off at sign-in
//! - `remove-drivers <folder>`: the Neo drivers Keykind installed
//!
//! `prepare`, the task and the drivers need administrator rights; the MSI only runs them when it installs for the whole
//! PC. A step that isn't needed succeeds. Failing steps that Keykind works without don't stop the installation.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

#[cfg(windows)]
mod registry;
#[cfg(windows)]
mod steps;
#[cfg(windows)]
mod task;

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("The install helper only runs on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let folder = args.get(1).map(|folder| steps::folder(folder));
    let result = match (args.first().map(String::as_str), folder) {
        (Some("prepare"), _) => {
            steps::remove_old_versions();
            steps::stop();
            Ok(())
        }
        (Some("stop"), _) => {
            steps::stop();
            Ok(())
        }
        (Some("task-register"), Some(folder)) => task::register(&folder),
        (Some("task-delete"), _) => task::delete(task::NAME),
        (Some("start"), Some(folder)) => steps::start(&folder, args.get(2).map(String::as_str) != Some("--if-on")),
        (Some("remove-drivers"), Some(folder)) => steps::remove_drivers(&folder),
        _ => Err("usage: prepare | stop | task-register <folder> | task-delete | start <folder> [--if-on] | remove-drivers <folder>".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
