use std::io::{self, Write};
use std::time::Duration;

use serde_json::Value;
use systemprompt_harness::command::{ExitStatus, ServeArgs, serve};
use systemprompt_scripted_instance::ModelScript;
use systemprompt_traits::CancellationToken;

use crate::fixture::Signed;

/// Keeps every line written and stops the command once it reports serving.
struct StopWhenServing {
    written: Vec<u8>,
    cancel: CancellationToken,
}

impl Write for StopWhenServing {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.written.extend_from_slice(bytes);
        if String::from_utf8_lossy(&self.written).contains("\"type\":\"serving\"") {
            self.cancel.cancel();
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn serve_applies_the_instance_then_stops_cleanly_when_cancelled() {
    let signed = Signed::start(ModelScript::from_turns([])).await;
    let cancel = CancellationToken::new();
    let mut out = StopWhenServing {
        written: Vec::new(),
        cancel: cancel.clone(),
    };
    let args = ServeArgs {
        data_root: Some(signed.root.clone()),
        sync_timeout: Duration::from_secs(30),
    };

    let status = tokio::time::timeout(
        Duration::from_secs(60),
        serve(&signed.host, &args, &cancel, &mut out),
    )
    .await
    .expect("serve did not stop after it was cancelled");

    assert_eq!(status, ExitStatus::Completed);
    let lines: Vec<Value> = String::from_utf8(out.written)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0]["type"], "serving");
    assert_eq!(lines[0]["data_root"], signed.root.to_str().unwrap());
    assert_eq!(lines[1]["type"], "stopped");
    assert_eq!(lines[1]["exit_code"], 0);
    assert!(signed.instance.unscripted_requests().is_empty());
    signed.accounts.shutdown();
}
