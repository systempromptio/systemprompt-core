//! The admin CLI gateway route: streams `systemprompt` subprocess output over
//! SSE.
//!
//! [`cli_routes_with`] declares `POST /api/v1/admin/cli`, which validates and
//! forwards an argv to the CLI binary it was given, propagating the caller's
//! session/context/auth into the child's environment and relaying stdout/stderr
//! as [`CliOutputEvent`] frames. The child runs in its own process group and is
//! killed, with its output forwarders aborted, when the SSE stream is dropped —
//! a client that disconnects does not leave the command running.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::Extension;
use axum::http::Method;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures::stream::Stream;
use systemprompt_events::ToSse;
use systemprompt_extension::router::{ApiBase, ApiHttpError, BasePath, RouteCondition, RouteSet};
use systemprompt_extension::{FromState, MissingDependency, Resolved, RouteGroup};
use systemprompt_logging::sanitize::redact_argv;
use systemprompt_models::RequestContext;
use systemprompt_models::api::{ApiError, CliExecuteRequest, CliOutputEvent};
use systemprompt_traits::OwnedTask;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use super::ADMIN;

fn cli_event_to_sse(event: &CliOutputEvent) -> Event {
    event
        .to_sse()
        .unwrap_or_else(|_| Event::default().event("cli").data("{}"))
}

const MAX_TIMEOUT_SECS: u64 = 600;
const DEFAULT_CLI_BINARY_PATH: &str = "/app/bin/systemprompt";
const MAX_CLI_ARGS: usize = 32;

#[derive(Clone, Debug)]
pub struct CliBinaryPath(Arc<str>);

impl CliBinaryPath {
    pub fn new(path: impl AsRef<str>) -> Self {
        Self(Arc::from(path.as_ref()))
    }

    fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for CliBinaryPath {
    fn default() -> Self {
        Self::new(DEFAULT_CLI_BINARY_PATH)
    }
}
const MAX_CLI_ARG_LEN: usize = 256;

fn validate_cli_args(args: &[String]) -> Result<(), Box<ApiError>> {
    if args.is_empty() {
        return Err(Box::new(ApiError::bad_request(
            "cli args must not be empty",
        )));
    }
    if args.len() > MAX_CLI_ARGS {
        return Err(Box::new(ApiError::bad_request(format!(
            "too many cli args (max {MAX_CLI_ARGS})"
        ))));
    }
    for (i, arg) in args.iter().enumerate() {
        if arg.len() > MAX_CLI_ARG_LEN {
            return Err(Box::new(ApiError::bad_request(format!(
                "cli arg #{i} exceeds {MAX_CLI_ARG_LEN} bytes"
            ))));
        }
        if arg
            .chars()
            .any(|c| c.is_control() || matches!(c, '`' | '$' | '|' | ';' | '&' | '\n' | '\r'))
        {
            return Err(Box::new(ApiError::bad_request(format!(
                "cli arg #{i} contains forbidden character"
            ))));
        }
    }
    let first = &args[0];
    let first_ok = first.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && first
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !first_ok {
        return Err(Box::new(ApiError::bad_request(
            "first cli arg must be a lowercase subcommand",
        )));
    }
    Ok(())
}

/// Router-scoped state of the CLI route, which reads none.
#[derive(Debug, Clone, Copy)]
pub struct AdminCliState;

impl FromState for AdminCliState {
    fn from_state(_r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self)
    }
}

#[must_use]
pub fn cli_routes_with(binary: CliBinaryPath) -> RouteSet {
    RouteSet::at::<AdminCliState>(BasePath::Api(ApiBase::AdminCli), RouteGroup::ContentAndMisc)
        .when(RouteCondition::TokenRevocations)
        .route(
            Method::POST,
            "/",
            move |Extension(req_ctx): Extension<RequestContext>,
                  Json(request): Json<CliExecuteRequest>| {
                let binary = binary.clone();
                async move { execute_cli(binary, &req_ctx, request) }
            },
            ADMIN,
        )
        .build()
}

fn execute_cli(
    binary: CliBinaryPath,
    req_ctx: &RequestContext,
    request: CliExecuteRequest,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>> + use<>>, ApiHttpError> {
    let args = request.args;
    validate_cli_args(&args).map_err(|e| ApiHttpError::from(*e))?;
    let timeout_secs = request.timeout_secs.min(MAX_TIMEOUT_SECS);
    let timeout = Duration::from_secs(timeout_secs);

    tracing::info!(
        user_id = %req_ctx.user_id(),
        args = ?redact_argv(&args),
        timeout_secs = timeout_secs,
        "CLI gateway: executing command"
    );

    let auth_token = req_ctx.auth_token().map(|token| token.as_str().to_owned());
    let context_id = req_ctx.context_id().to_string();
    let session_env = SessionEnv {
        session: req_ctx.session_id().to_string(),
        context: context_id,
        user: req_ctx.user_id().to_string(),
        auth_token,
    };

    let stream = create_cli_stream(binary, args, timeout, session_env);

    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

struct SessionEnv {
    session: String,
    context: String,
    user: String,
    auth_token: Option<String>,
}

fn build_cli_command(binary: &CliBinaryPath, args: &[String], session_env: &SessionEnv) -> Command {
    let mut cmd = Command::new(binary.as_str());
    cmd.args(args)
        .env("SYSTEMPROMPT_CLI_REMOTE", "1")
        .env("SYSTEMPROMPT_SESSION_ID", &session_env.session)
        .env("SYSTEMPROMPT_CONTEXT_ID", &session_env.context)
        .env("SYSTEMPROMPT_USER_ID", &session_env.user)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    systemprompt_loader::subprocess::place_in_own_process_group(cmd.as_std_mut());

    if let Some(token) = &session_env.auth_token {
        cmd.env("SYSTEMPROMPT_AUTH_TOKEN", token);
    }
    cmd
}

fn spawn_line_forwarder<R>(
    reader: R,
    tx: tokio::sync::mpsc::Sender<CliOutputEvent>,
    make_event: fn(String) -> CliOutputEvent,
) -> OwnedTask<()>
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    OwnedTask::spawn("cli_output_forwarder", async move {
        let mut lines = BufReader::new(reader).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if tx.send(make_event(format!("{line}\n"))).await.is_err() {
                break;
            }
        }
    })
}

async fn kill_on_timeout(
    child: &mut tokio::process::Child,
    timeout: Duration,
) -> [CliOutputEvent; 2] {
    tracing::warn!(timeout_secs = timeout.as_secs(), "CLI command timed out");
    if let Err(e) = child.kill().await {
        tracing::error!(error = %e, "Failed to kill CLI process");
    }
    [
        CliOutputEvent::Error {
            message: format!("Timeout after {}s", timeout.as_secs()),
        },
        CliOutputEvent::ExitCode { code: -1 },
    ]
}

async fn wait_exit_events(mut child: tokio::process::Child) -> Vec<CliOutputEvent> {
    match child.wait().await {
        Ok(status) => {
            let code = status.code().unwrap_or_else(|| {
                tracing::debug!("Process terminated by signal");
                -1
            });
            tracing::info!(exit_code = code, "CLI command completed");
            vec![CliOutputEvent::ExitCode { code }]
        },
        Err(e) => {
            tracing::error!(error = %e, "Failed to wait for CLI process");
            vec![
                CliOutputEvent::Error {
                    message: e.to_string(),
                },
                CliOutputEvent::ExitCode { code: -1 },
            ]
        },
    }
}

fn create_cli_stream(
    binary: CliBinaryPath,
    args: Vec<String>,
    timeout: Duration,
    session_env: SessionEnv,
) -> impl Stream<Item = Result<Event, Infallible>> {
    async_stream::stream! {
        let mut child = match build_cli_command(&binary, &args, &session_env).spawn() {
            Ok(c) => c,
            Err(e) => {
                tracing::error!(error = %e, "Failed to spawn CLI process");
                yield Ok(cli_event_to_sse(&CliOutputEvent::Error { message: e.to_string() }));
                yield Ok(cli_event_to_sse(&CliOutputEvent::ExitCode { code: 1 }));
                return;
            }
        };

        let pid = child.id().unwrap_or_else(|| {
            tracing::debug!("Child process has no PID (already exited?)");
            0
        });
        yield Ok(cli_event_to_sse(&CliOutputEvent::Started { pid }));

        let (tx, mut rx) = tokio::sync::mpsc::channel::<CliOutputEvent>(100);
        let _stdout_forwarder = child.stdout.take().map(|stdout| {
            spawn_line_forwarder(stdout, tx.clone(), |data| CliOutputEvent::Stdout { data })
        });
        let _stderr_forwarder = child.stderr.take().map(|stderr| {
            spawn_line_forwarder(stderr, tx.clone(), |data| CliOutputEvent::Stderr { data })
        });
        drop(tx);

        let deadline = tokio::time::Instant::now() + timeout;

        loop {
            tokio::select! {
                event = rx.recv() => {
                    match event {
                        Some(ref e) => yield Ok(cli_event_to_sse(e)),
                        None => break,
                    }
                }
                () = tokio::time::sleep_until(deadline) => {
                    for event in kill_on_timeout(&mut child, timeout).await {
                        yield Ok(cli_event_to_sse(&event));
                    }
                    return;
                }
            }
        }

        for event in wait_exit_events(child).await {
            yield Ok(cli_event_to_sse(&event));
        }
    }
}
