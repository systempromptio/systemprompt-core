//! Subprocess coverage for the `admin agents` and `infra services` trees.
//!
//! The shared full-bootstrap fixture ships one disabled agent (`covagent`)
//! and one enabled external MCP server (`fixture_mcp`), so list/show/status/
//! validate/tools and the service lifecycle commands all operate on real
//! loader entries. Lifecycle mutations (create/edit/delete) run inside a
//! single test with a dedicated agent name so ordering is self-contained.
//!
//! Tests accept success or failure exit codes; the goal is driving handler
//! bodies under the instrumented binary. A service stop signals only a
//! process this installation provably owns: a listener on the fixture's API
//! port that carries another installation's API marker survives `stop --all`.

use systemprompt_cli_integration_tests::full_bootstrap::{
    cli_command, fixture_mcp_server, full_fixture, run, run_with_formats,
};

#[test]
fn agents_show_fixture() {
    run_with_formats(&["admin", "agents", "show", "covagent"]);
}

#[test]
fn agents_status_fixture() {
    run_with_formats(&["admin", "agents", "status", "covagent"]);
}

#[test]
fn agents_validate_fixture() {
    run_with_formats(&["admin", "agents", "validate", "covagent"]);
}

#[test]
fn agents_validate_all() {
    run(&["admin", "agents", "validate"]);
}

#[test]
fn agents_tools_fixture() {
    run_with_formats(&["admin", "agents", "tools", "covagent"]);
}

#[test]
fn agents_logs_fixture() {
    run(&["admin", "agents", "logs", "covagent"]);
    run(&["admin", "agents", "logs", "covagent", "--limit", "5"]);
}

#[test]
fn agents_registry_variants() {
    run_with_formats(&["admin", "agents", "registry"]);
    run(&["admin", "agents", "registry", "--running"]);
    run(&["admin", "agents", "registry", "--verbose"]);
}

#[test]
fn agents_task_trees() {
    run_with_formats(&["admin", "agents", "task", "list"]);
    run(&["admin", "agents", "task", "list", "--limit", "3"]);
    run(&["admin", "agents", "task", "show", "no-such-task"]);
}

#[test]
fn agents_lifecycle_create_edit_delete() {
    run(&[
        "admin",
        "agents",
        "create",
        "--name",
        "covcli_created_agent",
        "--display-name",
        "Created Agent",
        "--description",
        "lifecycle fixture",
        "--port",
        "4778",
    ]);
    run(&["admin", "agents", "show", "covcli_created_agent"]);
    run(&[
        "admin",
        "agents",
        "edit",
        "covcli_created_agent",
        "--disable",
    ]);
    run(&[
        "admin",
        "agents",
        "edit",
        "covcli_created_agent",
        "--set",
        "description=edited",
    ]);
    run(&["admin", "agents", "delete", "covcli_created_agent", "--yes"]);
}

#[test]
fn agents_create_invalid_port() {
    run(&[
        "admin",
        "agents",
        "create",
        "--name",
        "covcli_bad_agent",
        "--port",
        "99999",
    ]);
}

#[test]
fn agents_delete_missing_with_force() {
    run(&[
        "admin",
        "agents",
        "delete",
        "no_such_agent",
        "--yes",
        "--force",
    ]);
}

#[test]
fn services_status_variants() {
    run_with_formats(&["infra", "services", "status"]);
}

#[test]
fn services_stop_agent_fixture() {
    run(&["infra", "services", "stop", "agent", "covagent"]);
    run(&["infra", "services", "stop", "agent", "covagent", "--force"]);
}

#[test]
fn services_stop_mcp_fixture() {
    run(&["infra", "services", "stop", "mcp", fixture_mcp_server()]);
}

#[cfg(unix)]
struct ForeignApiListener(std::process::Child);

#[cfg(unix)]
impl ForeignApiListener {
    fn spawn(port: u16) -> Self {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};

        let mut child = Command::new("python3")
            .args([
                "-c",
                "import socket,sys,time\ns=socket.socket()\ns.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)\ns.bind(('127.0.0.1',int(sys.argv[1])))\ns.listen(1)\nprint('ready',flush=True)\ntime.sleep(300)",
                &port.to_string(),
            ])
            .env(
                systemprompt_models::subprocess::API_SERVER_ENV,
                "/nonexistent/another-installation/system",
            )
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn the foreign API port listener");
        let stdout = child.stdout.take().expect("listener stdout");
        let mut line = String::new();
        BufReader::new(stdout)
            .read_line(&mut line)
            .expect("listener reports ready");
        assert_eq!(
            line.trim(),
            "ready",
            "the foreign listener must hold port {port}"
        );
        Self(child)
    }

    fn is_alive(&mut self) -> bool {
        self.0
            .try_wait()
            .expect("poll the foreign listener")
            .is_none()
    }
}

#[cfg(unix)]
impl Drop for ForeignApiListener {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(unix)]
#[test]
fn services_stop_groups() {
    let mut foreign = ForeignApiListener::spawn(full_fixture().api_port);

    run(&["infra", "services", "stop", "--agents"]);
    run(&["infra", "services", "stop", "--mcp"]);

    let mut stop_all = cli_command();
    stop_all.args(["infra", "services", "stop", "--all"]);
    let output = stop_all.output().expect("spawn systemprompt");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        foreign.is_alive(),
        "stop --all signalled a listener it does not own: {stdout}{stderr}"
    );
    assert_eq!(
        output.status.code(),
        Some(0),
        "stop --all with nothing of ours running exits 0: {stdout}{stderr}"
    );
    assert!(
        !stdout.contains("Stopped API server") && !stderr.contains("Stopped API server"),
        "no API server of this installation was running: {stdout}{stderr}"
    );
}

#[test]
fn services_restart_failed_only() {
    run(&["infra", "services", "restart", "--failed"]);
}

#[test]
fn services_restart_agent_fixture() {
    run(&["infra", "services", "restart", "agent", "covagent"]);
}

#[test]
fn services_restart_mcp_fixture() {
    run(&["infra", "services", "restart", "mcp", fixture_mcp_server()]);
}

#[test]
fn mcp_status_and_list() {
    run_with_formats(&["plugins", "mcp", "status"]);
    run_with_formats(&["plugins", "mcp", "list"]);
}

#[test]
fn mcp_validate_fixture() {
    run_with_formats(&["plugins", "mcp", "validate", fixture_mcp_server()]);
    run(&["plugins", "mcp", "validate"]);
}

#[test]
fn mcp_logs_fixture() {
    run(&["plugins", "mcp", "logs", fixture_mcp_server()]);
    run(&[
        "plugins",
        "mcp",
        "logs",
        fixture_mcp_server(),
        "--limit",
        "5",
    ]);
}

#[test]
fn mcp_tools_and_call() {
    run(&["plugins", "mcp", "tools"]);
    run(&[
        "plugins",
        "mcp",
        "call",
        fixture_mcp_server(),
        "no_such_tool",
        "--args",
        "{}",
        "--timeout",
        "3",
    ]);
}

#[test]
fn mcp_list_packages() {
    run(&["plugins", "mcp", "list-packages"]);
}
