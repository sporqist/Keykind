//! The sign-in task, through Task Scheduler's own interface.

use std::path::Path;

use windows::core::{Interface, Result, BSTR};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::TaskScheduler::{IExecAction, ITaskFolder, ITaskService, TaskScheduler, TASK_ACTION_EXEC, TASK_CREATE_OR_UPDATE, TASK_LOGON_GROUP};
use windows::Win32::System::Variant::VARIANT;

pub const NAME: &str = "Keykind";

/// Who may do what with the task: administrators and the system everything; every account may read and run it, which
/// starts Keykind for that account, as signing in does. That's how "start Keykind now" works without an admin prompt.
const ACCESS: &str = "D:P(A;;FA;;;BA)(A;;FA;;;SY)(A;;GRGX;;;BU)";

fn root() -> Result<ITaskFolder> {
    // SAFETY: COM is initialized first; the objects are released when dropped
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let none = VARIANT::default();
        service.Connect(&none, &none, &none, &none)?;
        service.GetFolder(&BSTR::from("\\"))
    }
}

/// For every account of the PC (group Users) at sign-in, with the highest rights the account has, never stopped on
/// battery or after a time limit (the defaults would end Keykind when the laptop is unplugged, or after three days).
/// `$(Arg0)` is filled in by [`start`]; at sign-in Keykind gets it as it stands and ignores it.
fn definition(folder: &Path) -> String {
    let folder = escape(&folder.to_string_lossy());
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><LogonTrigger><Enabled>true</Enabled></LogonTrigger></Triggers>
  <Principals><Principal id="Users"><GroupId>S-1-5-32-545</GroupId><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <RestartOnFailure><Interval>PT1M</Interval><Count>3</Count></RestartOnFailure>
  </Settings>
  <Actions Context="Users"><Exec>
    <Command>{folder}\keykind.exe</Command>
    <Arguments>--at-sign-in $(Arg0)</Arguments>
    <WorkingDirectory>{folder}</WorkingDirectory>
  </Exec></Actions>
</Task>"#
    )
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn register(folder: &Path) -> std::result::Result<(), String> {
    let (xml, none) = (BSTR::from(definition(folder)), VARIANT::default());
    // SAFETY: plain COM call with valid arguments
    root()
        .and_then(|root| unsafe { root.RegisterTask(&BSTR::from(NAME), &xml, TASK_CREATE_OR_UPDATE.0, &none, &none, TASK_LOGON_GROUP, &VARIANT::from(ACCESS)) })
        .map(|_| ())
        .map_err(|e| format!("sign-in task: {e}"))
}

pub fn delete(name: &str) -> std::result::Result<(), String> {
    // SAFETY: plain COM calls with valid arguments
    unsafe {
        let root = root().map_err(|e| format!("Task Scheduler: {e}"))?;
        if root.GetTask(&BSTR::from(name)).is_err() {
            return Ok(());
        }
        root.DeleteTask(&BSTR::from(name), 0).map_err(|e| format!("task {name}: {e}"))
    }
}

pub fn end(name: &str) -> Result<()> {
    // SAFETY: plain COM calls with valid arguments
    unsafe { root()?.GetTask(&BSTR::from(name))?.Stop(0) }
}

/// Runs the task now. `always`: also if the account has Keykind off at sign-in (`--now`).
pub fn start(name: &str, always: bool) -> Result<()> {
    // SAFETY: plain COM calls with valid arguments
    unsafe {
        let task = root()?.GetTask(&BSTR::from(name))?;
        // An older setup's task has no place for the argument and always starts
        task.Run(&if always { VARIANT::from("--now") } else { VARIANT::default() }).map(|_| ())
    }
}

/// Whether there is a task `name` that starts the program `file`
pub fn runs_program(name: &str, file: &str) -> bool {
    let check = || -> Result<bool> {
        // SAFETY: plain COM calls with valid arguments; collections count from 1
        unsafe {
            let actions = root()?.GetTask(&BSTR::from(name))?.Definition()?.Actions()?;
            let mut count = 0;
            actions.Count(&mut count)?;
            for i in 1..=count {
                let action = actions.get_Item(i)?;
                let mut kind = Default::default();
                action.Type(&mut kind)?;
                if kind == TASK_ACTION_EXEC {
                    let mut path = BSTR::new();
                    action.cast::<IExecAction>()?.Path(&mut path)?;
                    if path.to_string().to_lowercase().contains(file) {
                        return Ok(true);
                    }
                }
            }
            Ok(false)
        }
    };
    check().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_scheduler_accepts_the_definition() {
        const TASK_VALIDATE_ONLY: i32 = 1;
        // Only validates, nothing is registered. Then there is no task to return, which the bindings report as an error
        // with a success code.
        let valid = |xml: &str| {
            let none = VARIANT::default();
            // SAFETY: plain COM call with valid arguments
            let result = unsafe { root().unwrap().RegisterTask(&BSTR::from("KeykindValidation"), &BSTR::from(xml), TASK_VALIDATE_ONLY, &none, &none, TASK_LOGON_GROUP, &VARIANT::from(ACCESS)) };
            result.map_or_else(|e| e.code().is_ok(), |_| true)
        };
        let xml = definition(Path::new(r"C:\Program Files\Tom & Jerry"));
        assert!(xml.contains(r"<Command>C:\Program Files\Tom &amp; Jerry\keykind.exe</Command>"));
        assert!(valid(&xml));
        assert!(!valid(&xml.replace("HighestAvailable", "Everything")));
    }

    #[test]
    fn missing_tasks_are_no_problem() {
        assert!(!runs_program("Keykind no such task", "reneo.exe"));
        assert!(delete("Keykind no such task").is_ok());
        assert!(start("Keykind no such task", true).is_err());
    }
}
