use leon_core::ports::{BackendCommand, BackendEvent};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::{Protocol, session};
use crate::conn::Opening;
use crate::holder::{ERR, EXIT, OUT, SOCK};

#[derive(Default)]
struct Recorder;

impl Protocol for Recorder {
    fn handle(&mut self, message: &Value) -> (Vec<BackendEvent>, Vec<Value>) {
        (
            vec![BackendEvent::Notice(
                message["method"].as_str().unwrap_or("unknown").to_owned(),
            )],
            Vec::new(),
        )
    }

    fn command(&mut self, command: BackendCommand) -> (Vec<BackendEvent>, Vec<Value>) {
        match command {
            BackendCommand::Send(_) => (Vec::new(), vec![json!({"method": "reply"})]),
            BackendCommand::Interrupt => (vec![BackendEvent::Notice("stopped".into())], Vec::new()),
            BackendCommand::Answer { .. } => (Vec::new(), Vec::new()),
        }
    }
}

fn held(dir: &std::path::Path) -> Opening {
    Opening::Held {
        dir: dir.to_owned(),
        from: 0,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_holder_replays_events_and_reports_success() {
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("run");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(OUT), "{\"method\":\"answer\"}\n").unwrap();
    std::fs::write(dir.join(EXIT), "0").unwrap();

    let channel = session(held(&dir), "Fake", Recorder, Vec::new());
    let mut events = channel.events;
    assert_eq!(
        events.recv().await,
        Some(BackendEvent::Notice("answer".into()))
    );
    assert_eq!(events.recv().await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_holder_reports_its_error_after_the_last_event() {
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("run");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(OUT), "{\"method\":\"answer\"}\n").unwrap();
    std::fs::write(dir.join(EXIT), "17").unwrap();
    std::fs::write(dir.join(ERR), "connection lost\n").unwrap();

    let channel = session(held(&dir), "Fake", Recorder, Vec::new());
    let mut events = channel.events;
    assert_eq!(
        events.recv().await,
        Some(BackendEvent::Notice("answer".into()))
    );
    assert_eq!(
        events.recv().await,
        Some(BackendEvent::Failed("connection lost".into()))
    );
    assert_eq!(events.recv().await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_holder_file_reports_which_backend_failed() {
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("run");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(EXIT), "failed").unwrap();

    let channel = session(held(&dir), "Fake", Recorder, Vec::new());
    let mut events = channel.events;
    let Some(BackendEvent::Failed(error)) = events.recv().await else {
        panic!("the missing output should fail the session");
    };
    assert!(error.starts_with("Fake: "), "{error}");
    assert_eq!(events.recv().await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn live_holder_forwards_initial_and_command_messages_and_events() {
    let data = tempfile::tempdir().unwrap();
    let dir = data.path().join("run");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(OUT), "").unwrap();
    let mut listener = leon_core::ipc::Listener::bind(&dir.join(SOCK)).unwrap();
    let out = dir.join(OUT);
    let exit = dir.join(EXIT);
    let server = tokio::spawn(async move {
        let stream = listener.accept().await.unwrap();
        let (read, mut write) = tokio::io::split(stream);
        let mut lines = BufReader::new(read).lines();
        while let Some(line) = lines.next_line().await.unwrap() {
            if line == "!stop" {
                tokio::fs::write(&exit, "0").await.unwrap();
                break;
            }
            // Like the real holder: only `>` lines reach the CLI.
            let Some(message) = line.strip_prefix('>') else {
                continue;
            };
            let method = serde_json::from_str::<Value>(message)
                .ok()
                .and_then(|message| message["method"].as_str().map(str::to_owned))
                .unwrap_or_else(|| "unknown".to_owned());
            let mut file = tokio::fs::OpenOptions::new()
                .append(true)
                .open(&out)
                .await
                .unwrap();
            file.write_all(format!("{{\"method\":\"{method}\"}}\n").as_bytes())
                .await
                .unwrap();
            file.flush().await.unwrap();
            write.write_all(b"ok\n").await.unwrap();
        }
    });

    let channel = session(
        held(&dir),
        "Fake",
        Recorder,
        vec![json!({"method": "hello"})],
    );
    let commands = channel.commands;
    let mut events = channel.events;
    assert_eq!(
        events.recv().await,
        Some(BackendEvent::Notice("hello".into()))
    );
    commands.send(BackendCommand::Send("next".into())).unwrap();
    assert_eq!(
        events.recv().await,
        Some(BackendEvent::Notice("reply".into()))
    );
    commands.send(BackendCommand::Interrupt).unwrap();
    assert_eq!(
        events.recv().await,
        Some(BackendEvent::Notice("stopped".into()))
    );
    drop(commands);
    assert_eq!(events.recv().await, None);
    server.await.unwrap();
}
