//! The whole of a headless invocation: arguments in, exit status out.
//!
//! A binary hands over its argument list without the program name, its three
//! standard streams and a cancellation token it fires on interrupt. `run`
//! writes its event stream to the output and, under `--control`, reads its
//! control stream from the input; `remote` is always controlled and writes
//! the session projection, its agent running the prompt `--agent-prompt-file`
//! names in place of its own when one is given and taking the owner's
//! override `--agent-override-file` names, read only when that is the
//! override file of the run's data root, and handed the engine changes file
//! `--engine-changes-file` names, taken only when that is the engine changes
//! file of the run's data root; `serve` writes its `serving` and
//! `stopped` lines; `login` reads the token from the input and
//! writes one JSON line. A usage error is written to the error
//! stream with the usage text. `run --mode sandboxed` reads the instance token
//! first and then its control stream, and launches `runtime`, which reads
//! the token, its launch and its control stream from its launcher.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::{BufRead, Write};
use std::path::Path;

use systemprompt_traits::CancellationToken;

use crate::command::agent_override::read_agent_override;
use crate::command::args::{Command, LoginArgs, RemoteArgs, SandboxedArgs, parse};
use crate::command::control::{read_bound_controls, read_controls};
use crate::command::engine_changes::handed_engine_changes;
use crate::command::event::EventWriter;
use crate::command::exit::ExitStatus;
use crate::command::host::HeadlessHost;
use crate::command::login::{login, read_token};
use crate::command::remote::{confinement, refuse, run_remote};
use crate::command::role_hook;
use crate::command::run::{RunRequest, run, run_replied};
use crate::command::runtime::run_runtime;
use crate::command::sandboxed::{RuntimeProgram, SandboxedRequest, ceiling, run_sandboxed};
use crate::command::serve::serve;
use crate::command::usage::{USAGE, UsageError};

/// The three standard streams of an invocation.
#[derive(Debug)]
pub struct Streams<R, W, E> {
    pub input: R,
    pub output: W,
    pub errors: E,
}

fn usage(errors: &mut impl Write, error: &UsageError) -> ExitStatus {
    if let Err(failure) = writeln!(errors, "{error}\n\n{USAGE}") {
        tracing::warn!(error = %failure, "the usage error could not be written");
    }
    ExitStatus::Usage
}

fn agent_prompt_text(path: &Path) -> Result<String, UsageError> {
    std::fs::read_to_string(path).map_err(|source| UsageError::Unreadable {
        path: path.to_path_buf(),
        source,
    })
}

fn remote_request(args: RemoteArgs) -> Result<(RunRequest, String), UsageError> {
    let RemoteArgs {
        run,
        instance,
        resume,
        agent_prompt,
        agent_override,
        engine_changes,
    } = args;
    let data_root = run.data_root.clone();
    let agent_prompt = agent_prompt.as_deref().map(agent_prompt_text).transpose()?;
    let agent_override = agent_override
        .as_deref()
        .map(|path| read_agent_override(path, data_root.as_deref()))
        .transpose()?;
    let engine_changes = engine_changes
        .as_deref()
        .map(|path| handed_engine_changes(path, data_root.as_deref()))
        .transpose()?;
    let request = run.load()?;
    Ok((
        RunRequest {
            resume,
            agent_prompt,
            agent_override,
            engine_changes,
            ..request
        },
        instance,
    ))
}

async fn remote_role<R, W, E>(
    host: &HeadlessHost,
    args: RemoteArgs,
    streams: Streams<R, W, E>,
    cancel: &CancellationToken,
) -> ExitStatus
where
    R: BufRead + Send + 'static,
    W: Write + Send,
    E: Write + Send,
{
    let Streams {
        mut input,
        output,
        mut errors,
    } = streams;
    let (request, instance) = match remote_request(args) {
        Ok(handed) => handed,
        Err(error) => return usage(&mut errors, &error),
    };
    let data_root = request.data_root.clone();
    let mut out = EventWriter::session(output);
    if let Err(reason) = confinement(&request.workspace) {
        return refuse(&mut out, reason);
    }
    match read_token(&mut input) {
        Err(error) => usage(&mut errors, &error),
        Ok(line) => {
            let (token, hook) = role_hook::split(&line);
            let login = LoginArgs {
                instance,
                fingerprint: None,
                data_root,
            };
            let (controls, _reader) = read_bound_controls(input);
            Box::pin(run_remote(
                host,
                (login.request(token), request),
                (cancel, controls),
                hook,
                &mut out,
            ))
            .await
        },
    }
}

async fn sandboxed<R, W, E>(
    host: &HeadlessHost,
    (args, given): (SandboxedArgs, usize),
    streams: Streams<R, W, E>,
    cancel: &CancellationToken,
) -> ExitStatus
where
    R: BufRead + Send + 'static,
    W: Write + Send,
    E: Write + Send,
{
    let Streams {
        mut input,
        output,
        mut errors,
    } = streams;
    let SandboxedArgs {
        run,
        instance,
        preset,
        ceiling_write,
    } = args;
    let run = match run.load() {
        Ok(run) => run,
        Err(error) => return usage(&mut errors, &error),
    };
    let Some(ceiling) = ceiling(&ceiling_write) else {
        let error = UsageError::Invalid {
            flag: "--ceiling-write",
            value: format!("{ceiling_write:?}"),
            expected: "absolute directories",
        };
        return usage(&mut errors, &error);
    };
    let Ok(program) = RuntimeProgram::this_binary(given) else {
        return ExitStatus::Internal;
    };
    let token = match read_token(&mut input) {
        Ok(token) => token,
        Err(error) => return usage(&mut errors, &error),
    };
    let request = SandboxedRequest {
        run,
        instance,
        token,
        preset,
        ceiling,
    };
    let mut out = EventWriter::new(output);
    let (controls, _reader) = read_controls(input);
    Box::pin(run_sandboxed(
        host,
        request,
        &program,
        (cancel, controls),
        &mut out,
    ))
    .await
    .status
}

pub async fn execute<R, W, E>(
    host: &HeadlessHost,
    args: Vec<String>,
    streams: Streams<R, W, E>,
    cancel: &CancellationToken,
) -> ExitStatus
where
    R: BufRead + Send + 'static,
    W: Write + Send,
    E: Write + Send,
{
    let Streams {
        mut input,
        mut output,
        mut errors,
    } = streams;
    let given = args.len();
    match parse(args) {
        Err(error) => usage(&mut errors, &error),
        Ok(Command::Sandboxed(args)) => {
            let streams = Streams {
                input,
                output,
                errors,
            };
            Box::pin(sandboxed(host, (*args, given), streams, cancel)).await
        },
        Ok(Command::Runtime) => {
            let mut out = EventWriter::recording(output);
            Box::pin(run_runtime(host, input, cancel, &mut out)).await
        },
        Ok(Command::Run(args)) => {
            let controlled = args.control;
            match args.load() {
                Err(error) => usage(&mut errors, &error),
                Ok(request) if controlled => {
                    let mut out = EventWriter::new(output);
                    let (controls, _reader) = read_controls(input);
                    let control = (cancel, controls);
                    Box::pin(run_replied(host, request, control, &mut out))
                        .await
                        .status
                },
                Ok(request) => {
                    let mut out = EventWriter::new(output);
                    Box::pin(run(host, request, cancel, &mut out)).await.status
                },
            }
        },
        Ok(Command::Remote(args)) => {
            let streams = Streams {
                input,
                output,
                errors,
            };
            Box::pin(remote_role(host, *args, streams, cancel)).await
        },
        Ok(Command::Serve(args)) => Box::pin(serve(host, &args, cancel, &mut output)).await,
        Ok(Command::Login(args)) => match read_token(&mut input) {
            Err(error) => usage(&mut errors, &error),
            Ok(token) => {
                let report = login(host, args.request(token)).await;
                match report.encode() {
                    Ok(line) => {
                        if let Err(failure) = writeln!(output, "{line}") {
                            tracing::warn!(error = %failure, "the login line could not be written");
                        }
                    },
                    Err(failure) => {
                        tracing::warn!(error = %failure, "the login line could not be encoded");
                    },
                }
                report.status
            },
        },
    }
}
