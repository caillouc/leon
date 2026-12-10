//! A holder and Leon's connection to it, with `cat` as the CLI: what Leon
//! sends comes back as the CLI's output. Temporary folders only.

use std::path::Path;

use super::{Holders, Launch, Opening, discard, ended, find, open, turn_ended, turn_started};
use crate::holder::{ERR, EXIT, OUT, SOCK, hold};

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

#[cfg(windows)]
async fn cleanup_cmd_holder(
    holders: &Holders,
    holder: &mut Option<tokio::task::JoinHandle<std::io::Result<()>>>,
) {
    let holders = holders.clone();
    let _ = tokio::task::spawn_blocking(move || discard(&holders, "7")).await;
    if let Some(holder) = holder.take() {
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), holder).await;
    }
}

#[cfg(windows)]
async fn wait_cmd_holder(
    holders: &Holders,
    holder: &mut Option<tokio::task::JoinHandle<std::io::Result<()>>>,
) -> Result<(), String> {
    let Some(mut task) = holder.take() else {
        return Err("holder task was already taken".to_owned());
    };
    match tokio::time::timeout(std::time::Duration::from_secs(5), &mut task).await {
        Ok(Ok(Ok(()))) => Ok(()),
        Ok(Ok(Err(error))) => Err(format!("holder returned an error: {error}")),
        Ok(Err(error)) => Err(format!("holder task failed: {error}")),
        Err(_) => {
            *holder = Some(task);
            cleanup_cmd_holder(holders, holder).await;
            Err("holder did not end within five seconds".to_owned())
        }
    }
}

#[test]
fn opening_a_holder_replaces_stale_files() {
    let data = tempfile::tempdir().unwrap();
    let runs = data.path().join("runs");
    let dir = runs.join("7");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("stale"), "gone").unwrap();
    #[cfg(unix)]
    let exe = std::path::PathBuf::from("true");
    #[cfg(windows)]
    let exe = {
        let exe = data.path().join("holder.cmd");
        std::fs::write(&exe, "@echo off\r\nexit /b 0\r\n").unwrap();
        exe
    };
    let holders = Holders { exe, runs };
    let launch = Launch {
        path: None,
        program: "cat",
        args: &[],
        env: &[],
        cwd: data.path(),
    };
    let opening = open(Some(&holders), "7", &launch).unwrap();
    assert!(!dir.join("stale").exists());
    assert!(dir.exists());
    assert!(matches!(opening, Opening::Held { from: 0, .. }));
}

#[test]
fn discarding_a_finished_holder_removes_it_without_connecting() {
    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let dir = holders.dir("13");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(EXIT), "0").unwrap();
    discard(&holders, "13");
    assert!(!dir.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_busy_holder_without_a_turn_offset_replays_from_the_start() {
    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let dir = holders.dir("14");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(crate::holder::BUSY), "").unwrap();
    let listener = leon_core::ipc::Listener::bind(&dir.join(SOCK)).unwrap();
    let (opening, busy) = find(&holders, "14").unwrap();
    assert!(busy);
    assert!(matches!(opening, Opening::Held { from: 0, .. }));
    drop(listener);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_holder_ignores_unknown_lines_on_its_socket() {
    use tokio::io::AsyncWriteExt;

    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let dir = holders.dir("15");
    let holder = holding(&holders, "15", "cat");
    let (mut input, mut output) = opening(&holders, "15").connect().await.unwrap();
    turn_started(&dir);
    let super::Input::Held(Some(raw)) = &mut input else {
        panic!("missing holder connection");
    };
    raw.write_all(b"unknown\n>through holder\n").await.unwrap();
    assert_eq!(output.next_line().await.as_deref(), Some("through holder"));
    input.stop().await;
    holder.await.unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_holder_rejects_an_empty_command() {
    let data = tempfile::tempdir().unwrap();
    let error = hold(&data.path().join("run"), &[]).await.unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::Other);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_direct_cli_uses_pipes_and_reports_its_exit() {
    let data = tempfile::tempdir().unwrap();
    let launch = Launch {
        path: None,
        program: "cat",
        args: &[],
        env: &[],
        cwd: data.path(),
    };
    let opening = open(None, "7", &launch).unwrap();
    let (mut input, mut output) = opening.connect().await.unwrap();
    assert!(input.send("through the pipe").await);
    assert_eq!(
        output.next_line().await.as_deref(),
        Some("through the pipe")
    );
    input.stop().await;
    let (ok, error) = ended(input, output).await;
    assert!(!ok);
    assert_eq!(error, "");
}

#[tokio::test(flavor = "multi_thread")]
#[cfg(unix)]
async fn an_idle_holder_starts_reading_after_existing_output() {
    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let dir = holders.dir("11");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(OUT), b"already read\n").unwrap();
    let listener = leon_core::ipc::Listener::bind(&dir.join(SOCK)).unwrap();
    for _ in 0..200 {
        if leon_core::ipc::exists(&dir.join(SOCK)) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let (opening, busy) = find(&holders, "11").unwrap();
    assert!(!busy);
    match opening {
        Opening::Held { from, .. } => assert_eq!(from, 13),
        Opening::Direct(_) => panic!("a holder was expected"),
    }
    drop(listener);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_finished_holder_returns_a_final_partial_line_and_its_error_tail() {
    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let dir = holders.dir("12");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(OUT), b"last line without a newline").unwrap();
    std::fs::write(dir.join(EXIT), "17").unwrap();
    let mut errors = String::new();
    for line in 1..=14 {
        use std::fmt::Write as _;
        writeln!(errors, "error {line}").unwrap();
    }
    std::fs::write(dir.join(ERR), errors).unwrap();
    let (mut input, mut output) = opening(&holders, "12").connect().await.unwrap();
    assert!(!input.send("gone").await);
    input.stop().await;
    assert_eq!(
        output.next_line().await.as_deref(),
        Some("last line without a newline")
    );
    assert_eq!(output.next_line().await, None);
    let (ok, error) = ended(input, output).await;
    assert!(!ok);
    assert_eq!(error.lines().count(), 12);
    assert!(error.starts_with("error 3\n"));
    assert!(error.ends_with("error 14"));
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

/// A listener setup error still stops the child and leaves the holder's
/// failure marker, so Leon does not wait forever for a socket that cannot be
/// opened. Unix only: a Windows listener takes any path, so a live one
/// cannot make the setup fail.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_holder_setup_error_stops_the_cli_and_marks_failure() {
    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let dir = holders.dir("7");
    std::fs::create_dir_all(&dir).unwrap();
    let _occupied = leon_core::ipc::Listener::bind(&dir.join(SOCK)).unwrap();
    let error = hold(&dir, &["cat".to_owned()]).await.unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::AddrInUse);
    assert_eq!(std::fs::read_to_string(dir.join(EXIT)).unwrap(), "failed");
    let detail = std::fs::read_to_string(dir.join(ERR)).unwrap();
    assert!(
        detail.starts_with("could not prepare holder"),
        "unexpected setup failure: {detail}"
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

#[cfg(windows)]
const TICK_COUNT: usize = 30;

#[cfg(windows)]
#[test]
#[ignore = "subprocess for stopping_a_cmd_cli_ends_what_it_started"]
fn child_writes_ticks() {
    use std::io::Write as _;

    let path = std::env::var_os("LEON_TEST_TICKS").expect("LEON_TEST_TICKS");
    let mut ticks = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    for i in 0..TICK_COUNT {
        writeln!(ticks, "tick {i}").unwrap();
        ticks.flush().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn stopping_a_cmd_cli_ends_what_it_started() {
    use std::time::Duration;
    let data = tempfile::tempdir().unwrap();
    let holders = holders(data.path());
    let ticks = data.path().join("ticks");
    // The CLI starts another cmd.exe, which runs the tick writer.
    let tick = data.path().join("tick.cmd");
    std::fs::write(
        &tick,
        format!(
            "@echo off\r\nset \"LEON_TEST_TICKS={}\"\r\n\"{}\" --exact conn::tests::child_writes_ticks --ignored --nocapture\r\n",
            ticks.display(),
            std::env::current_exe().unwrap().display(),
        ),
    )
    .unwrap();
    let cli = data.path().join("cli.cmd");
    std::fs::write(
        &cli,
        format!("@echo off\r\ncmd /c \"{}\"\r\n", tick.display()),
    )
    .unwrap();
    let mut holder = Some(holding(&holders, "7", &cli.display().to_string()));
    let (mut input, _output) = match tokio::time::timeout(
        Duration::from_secs(5),
        opening(&holders, "7").connect(),
    )
    .await
    {
        Ok(Ok(pair)) => pair,
        Ok(Err(error)) => {
            cleanup_cmd_holder(&holders, &mut holder).await;
            panic!(
                "could not connect to holder: {error}; {}",
                diagnostics(&holders, &ticks)
            );
        }
        Err(_) => {
            cleanup_cmd_holder(&holders, &mut holder).await;
            panic!("holder did not start; {}", diagnostics(&holders, &ticks));
        }
    };
    let started = tokio::time::timeout(Duration::from_secs(5), async {
        while !std::fs::metadata(&ticks).is_ok_and(|file| file.len() > 0) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    if started.is_err() {
        cleanup_cmd_holder(&holders, &mut holder).await;
        panic!(
            "the CLI did not start its descendant; {}",
            diagnostics(&holders, &ticks)
        );
    }
    input.stop().await;
    if let Err(error) = wait_cmd_holder(&holders, &mut holder).await {
        panic!("{error}; {}", diagnostics(&holders, &ticks));
    }
    assert!(holders.dir("7").join(EXIT).exists());
    let before = std::fs::read_to_string(&ticks).unwrap();
    assert!(
        before.lines().count() < TICK_COUNT,
        "descendant ran to completion"
    );
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let after = std::fs::read_to_string(&ticks).unwrap();
    assert_eq!(after, before, "what the CLI started still runs");
}

#[cfg(windows)]
fn diagnostics(holders: &Holders, ticks: &Path) -> String {
    let dir = holders.dir("7");
    let read = |name: &str| {
        std::fs::read_to_string(dir.join(name))
            .unwrap_or_else(|error| format!("<unreadable: {error}>"))
    };
    let ticks =
        std::fs::read_to_string(ticks).unwrap_or_else(|error| format!("<unreadable: {error}>"));
    format!(
        "exit={:?}, err={:?}, ticks={ticks:?}",
        read("exit"),
        read("err")
    )
}
