use std::io::Cursor;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;
use systemprompt_harness::command::{
    Command, DEFAULT_SYNC_TIMEOUT, ExitStatus, ServeArgs, Streams, UsageError, execute, parse,
};
use systemprompt_traits::CancellationToken;

use crate::command::support::host;

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|argument| (*argument).to_owned()).collect()
}

#[test]
fn serve_with_no_arguments_takes_the_defaults() {
    assert_eq!(
        parse(args(&["serve"])).unwrap(),
        Command::Serve(ServeArgs {
            data_root: None,
            sync_timeout: DEFAULT_SYNC_TIMEOUT,
        })
    );
}

#[test]
fn serve_reads_its_data_root_and_sync_timeout_in_either_spelling() {
    assert_eq!(
        parse(args(&[
            "serve",
            "--data-root=/var/lib/sp",
            "--sync-timeout",
            "5"
        ]))
        .unwrap(),
        Command::Serve(ServeArgs {
            data_root: Some(PathBuf::from("/var/lib/sp")),
            sync_timeout: Duration::from_secs(5),
        })
    );
}

#[test]
fn serve_refuses_the_arguments_of_a_run() {
    assert!(matches!(
        parse(args(&["serve", "--workspace", "/work"])).unwrap_err(),
        UsageError::UnknownArgument { command: "serve", argument } if argument == "--workspace"
    ));
    assert!(matches!(
        parse(args(&["serve", "--sync-timeout", "0"])).unwrap_err(),
        UsageError::Invalid {
            flag: "--sync-timeout",
            ..
        }
    ));
}

#[tokio::test]
async fn serve_with_no_account_ends_not_signed_in_with_one_stopped_line() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path());
    let mut output = Vec::new();
    let mut errors = Vec::new();

    let status = execute(
        &host,
        args(&["serve"]),
        Streams {
            input: Cursor::new(String::new()),
            output: &mut output,
            errors: &mut errors,
        },
        &CancellationToken::new(),
    )
    .await;

    assert_eq!(status, ExitStatus::NotSignedIn);
    assert!(errors.is_empty());
    let output = String::from_utf8(output).unwrap();
    assert_eq!(output.lines().count(), 1);
    let line: Value = serde_json::from_str(output.trim_end()).unwrap();
    assert_eq!(line["type"], "stopped");
    assert_eq!(line["outcome"], "not_signed_in");
    assert_eq!(line["exit_code"], 5);
}
