//! A holder and Leon's connection to it, with `cat` as the CLI: what Leon
//! sends comes back as the CLI's output. Temporary folders only.

use std::path::Path;

use super::{Holders, Opening, discard, ended, find, turn_ended, turn_started};
use crate::holder::{EXIT, hold};

/// Holders with their runs in `data`.
fn holders(data: &Path) -> Holders {
    Holders {
        exe: "leon".into(),
        runs: data.join("runs"),
    }
}

/// A holder for `cli` for conversation `key`, run in this test's runtime
/// (Leon starts a separate `leon hold` process; the logic is the same).
fn holding(
    holders: &Holders,
    key: &str,
    cli: &str,
) -> tokio::task::JoinHandle<std::io::Result<()>> {
    let (dir, cli) = (holders.dir(key), cli.to_owned());
    tokio::spawn(async move { hold(&dir, &[cli]).await })
}

/// Leon's side of conversation `key`'s holder, from the start of its output.
fn opening(holders: &Holders, key: &str) -> Opening {
    Opening::Held {
        dir: holders.dir(key),
        from: 0,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn lines_go_through_the_holder_and_back() {
    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let holder = holding(&holders, "7", "cat");
    let (mut input, mut output) = opening(&holders, "7").connect().await.unwrap();
    assert!(input.send(r#"{"n":1}"#).await);
    assert!(input.send(r#"{"n":2}"#).await);
    assert_eq!(output.next_line().await.as_deref(), Some(r#"{"n":1}"#));
    assert_eq!(output.next_line().await.as_deref(), Some(r#"{"n":2}"#));
    // Stopped: the CLI ends, the holder marks it, nothing more to read.
    input.stop().await;
    assert_eq!(output.next_line().await, None);
    holder.await.unwrap().unwrap();
    assert!(holders.dir("7").join(EXIT).exists());
    let (ok, _) = ended(input, output).await;
    assert!(!ok, "a stopped CLI did not succeed");
}

#[tokio::test(flavor = "multi_thread")]
async fn coming_back_replays_the_turn_that_was_running() {
    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let dir = holders.dir("7");
    let holder = holding(&holders, "7", "cat");
    {
        // Leon, before it quits: one turn done, a second one running.
        let (mut input, mut output) = opening(&holders, "7").connect().await.unwrap();
        turn_started(&dir);
        input.send("first turn").await;
        assert_eq!(output.next_line().await.as_deref(), Some("first turn"));
        turn_ended(&dir);
        turn_started(&dir);
        input.send("second turn").await;
        assert_eq!(output.next_line().await.as_deref(), Some("second turn"));
    }
    // Leon is back: the holder still runs, its turn too.
    let back = self::holders(data.path());
    let (opening, busy) = find(&back, "7").expect("the holder is found");
    assert!(busy);
    let (mut input, mut output) = opening.connect().await.unwrap();
    assert_eq!(output.next_line().await.as_deref(), Some("second turn"));
    assert!(input.send("third").await, "the CLI still takes input");
    assert_eq!(output.next_line().await.as_deref(), Some("third"));
    input.stop().await;
    holder.await.unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_idle_cli_ends_when_leon_goes_away() {
    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let dir = holders.dir("8");
    let holder = holding(&holders, "8", "cat");
    let (mut input, mut output) = opening(&holders, "8").connect().await.unwrap();
    input.send("done").await;
    assert_eq!(output.next_line().await.as_deref(), Some("done"));
    // Leon quits between turns: the holder ends the CLI, then itself.
    drop((input, output));
    holder.await.unwrap().unwrap();
    assert!(dir.join(EXIT).exists());
    // Nothing to come back to: forgotten, its folder removed.
    assert!(find(&holders, "8").is_none());
    assert!(!dir.exists());
}

/// A deleted conversation's holder ends its CLI, even mid-turn, and its
/// folder goes (NAV-8).
#[tokio::test(flavor = "multi_thread")]
async fn a_discarded_conversation_stops_and_leaves_no_folder() {
    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let dir = holders.dir("7");
    let holder = holding(&holders, "7", "cat");
    for _ in 0..200 {
        if leon_core::ipc::exists(&dir.join(super::SOCK)) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    turn_started(&dir);
    discard(&holders, "7");
    assert!(!dir.exists());
    // It ends (failing to note its end in the folder now gone).
    tokio::time::timeout(std::time::Duration::from_secs(5), holder)
        .await
        .expect("the holder ends")
        .unwrap()
        .ok();
    // Nothing left to discard: nothing happens.
    discard(&holders, "8");
}

/// Deleting waits for the holder to end — its exit mark, written last —
/// before removing its folder: a holder still writing there would leave it
/// behind (seen on macOS CI under load).
#[tokio::test(flavor = "multi_thread")]
async fn discarding_waits_for_the_holder_to_end() {
    use tokio::io::AsyncBufReadExt as _;
    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let dir = holders.dir("9");
    std::fs::create_dir_all(&dir).unwrap();
    // A holder that ends 100 ms after it is told to stop.
    let mut listener = leon_core::ipc::Listener::bind(&dir.join(super::SOCK)).unwrap();
    let ended = tokio::spawn({
        let dir = dir.clone();
        async move {
            let stream = listener.accept().await.unwrap();
            let mut line = String::new();
            tokio::io::BufReader::new(stream)
                .read_line(&mut line)
                .await
                .unwrap();
            assert_eq!(line, "!stop\n");
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            std::fs::write(dir.join(EXIT), "0")
        }
    });
    tokio::task::spawn_blocking(move || discard(&holders, "9"))
        .await
        .unwrap();
    assert!(
        ended.await.unwrap().is_ok(),
        "the holder ended in its folder"
    );
    assert!(!dir.exists());
}

/// A CLI that cannot start says why at once, not after Leon's wait for a
/// holder to listen.
#[tokio::test(flavor = "multi_thread")]
async fn a_cli_that_cannot_start_says_why_at_once() {
    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let held = holding(&holders, "7", "leon-test-no-such-cli")
        .await
        .unwrap();
    assert!(held.is_err());
    let (ok, err) = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        let (input, output) = opening(&holders, "7").connect().await.unwrap();
        ended(input, output).await
    })
    .await
    .expect("known at once");
    assert!(!ok);
    assert!(
        err.starts_with("could not start leon-test-no-such-cli"),
        "{err}"
    );
}

/// A `.cmd` CLI (npm's) given a line break, as Claude Code's instructions
/// are, cannot start on Windows: Leon says why and what to do, not Rust's
/// own words.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn an_npm_cli_given_lines_says_to_install_it_natively() {
    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let cli = data.path().join("claude.cmd");
    std::fs::write(&cli, "@echo off\r\n").unwrap();
    let dir = holders.dir("7");
    let cli = [cli.display().to_string(), "one\ntwo".to_owned()];
    assert!(hold(&dir, &cli).await.is_err());
    let (input, output) = opening(&holders, "7").connect().await.unwrap();
    let (ok, err) = ended(input, output).await;
    assert!(!ok);
    assert!(err.contains(crate::process::NPM_CMD), "{err}");
    assert!(err.contains(crate::process::NPM_CMD_FIX), "{err}");
}

/// Stopping a `.cmd` CLI (as npm installs them) ends what it started too:
/// the holder notes the end, nothing keeps running.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn stopping_a_cmd_cli_ends_what_it_started() {
    use std::time::Duration;
    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let ticks = data.path().join("ticks");
    // The CLI starts a second `cmd.exe`, which adds a line every second.
    let tick = data.path().join("tick.cmd");
    std::fs::write(
        &tick,
        format!(
            "@echo off\r\n:loop\r\necho x>>\"{}\"\r\nping -n 2 127.0.0.1 >nul\r\ngoto loop\r\n",
            ticks.display()
        ),
    )
    .unwrap();
    let cli = data.path().join("cli.cmd");
    std::fs::write(
        &cli,
        format!("@echo off\r\ncmd /c \"{}\"\r\n", tick.display()),
    )
    .unwrap();
    let holder = holding(&holders, "7", &cli.display().to_string());
    let (mut input, _output) = opening(&holders, "7").connect().await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while !ticks.exists() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the CLI started its own process");
    input.stop().await;
    tokio::time::timeout(Duration::from_secs(5), holder)
        .await
        .expect("the holder ends")
        .unwrap()
        .unwrap();
    assert!(holders.dir("7").join(EXIT).exists());
    let before = std::fs::read_to_string(&ticks).unwrap();
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(
        std::fs::read_to_string(&ticks).unwrap(),
        before,
        "what the CLI started still runs"
    );
}
