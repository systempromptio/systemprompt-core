//! The arguments a Remote role is started with, after the launcher's own.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsString;

use systemprompt_agent_runs::remote::RoleLaunch;

use super::files::RoleFiles;

pub(super) fn role(instance_url: &str, launch: &RoleLaunch<'_>, files: RoleFiles) -> Vec<OsString> {
    let mut role: Vec<OsString> = vec![
        "remote".into(),
        "--instance".into(),
        instance_url.into(),
        "--workspace".into(),
        launch.workspace.as_os_str().to_owned(),
        "--data-root".into(),
        launch.data_root.as_os_str().to_owned(),
        "--agent".into(),
        launch.agent.as_str().into(),
        "--timeout".into(),
        launch.wall_clock.as_secs().max(1).to_string().into(),
    ];
    role.extend(["--prompt-file".into(), files.prompt.into_os_string()]);
    if let Some(model) = launch.model {
        role.extend(["--model".into(), model.as_str().into()]);
    }
    if let Some(effort) = launch.effort {
        role.extend(["--effort".into(), effort.as_str().into()]);
    }
    if let Some(approval) = launch.approval {
        role.extend(["--approval".into(), approval.as_str().into()]);
    }
    if let Some(agent) = launch.resume_agent {
        role.extend(["--resume-agent".into(), agent.as_str().into()]);
    }
    if let Some(session) = launch.resume {
        role.extend(["--resume".into(), session.as_str().into()]);
    }
    if let Some(path) = files.agent_prompt {
        role.extend(["--agent-prompt-file".into(), path.into_os_string()]);
    }
    if let Some(path) = files.agent_override {
        role.extend(["--agent-override-file".into(), path.into_os_string()]);
    }
    if let Some(path) = files.engine_changes {
        role.extend(["--engine-changes-file".into(), path.into_os_string()]);
    }
    for pattern in launch.activate {
        role.extend(["--activate".into(), pattern.into()]);
    }
    role
}
