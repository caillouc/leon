//! Listeners in temporary folders only.

use std::io::Write as _;
use std::path::Path;

use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};

use super::{Listener, connect, connect_blocking, exists};

/// Echoes each line of every connection, one connection after another.
fn echo(mut listener: Listener) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while let Ok(stream) = listener.accept().await {
            let (read, mut write) = tokio::io::split(stream);
            let mut lines = BufReader::new(read).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                write
                    .write_all(format!("{line}\n").as_bytes())
                    .await
                    .unwrap();
            }
        }
    })
}

async fn round_trip(path: &Path, text: &str) -> String {
    let (read, mut write) = tokio::io::split(connect(path).await.unwrap());
    write
        .write_all(format!("{text}\n").as_bytes())
        .await
        .unwrap();
    let mut lines = BufReader::new(read).lines();
    lines.next_line().await.unwrap().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn lines_go_both_ways_for_each_connection() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("sock");
    assert!(!exists(&path));
    let echoing = echo(Listener::bind(&path).unwrap());
    assert!(exists(&path));
    // Several at once, and one after another.
    let (a, b) = tokio::join!(round_trip(&path, "one"), round_trip(&path, "two"));
    assert_eq!((a.as_str(), b.as_str()), ("one", "two"));
    assert_eq!(round_trip(&path, "three").await, "three");
    echoing.abort();
}

/// A second listener at the same Unix path finds the first one in use;
/// once it has gone, the path can be listened at again (its socket file
/// is left behind). On Windows, `instance.lock` and the holder's emptied
/// folder keep a path to one listener instead.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_path_has_one_listener_at_a_time() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("sock");
    let first = Listener::bind(&path).unwrap();
    let error = Listener::bind(&path).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::AddrInUse, "{error}");
    drop(first);
    let echoing = echo(Listener::bind(&path).unwrap());
    assert_eq!(round_trip(&path, "again").await, "again");
    echoing.abort();
}

/// Two paths, two listeners.
#[tokio::test(flavor = "multi_thread")]
async fn different_paths_do_not_meet() {
    let temp = tempfile::tempdir().unwrap();
    let (one, two) = (temp.path().join("a"), temp.path().join("b"));
    let _one = Listener::bind(&one).unwrap();
    assert!(!exists(&two));
    let _two = Listener::bind(&two).unwrap();
}

/// On Windows each listener has a pipe name never used before, written at
/// its path: what a crash leaves there, or any other text, is replaced.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn each_windows_listener_gets_a_new_pipe_name() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("sock");
    let named = || std::fs::read_to_string(&path).unwrap();
    let mut seen = Vec::new();
    for left in [
        r"\\.\pipe\leon-00000000000000000000000000000000",
        "not a pipe",
    ] {
        std::fs::write(&path, left).unwrap();
        assert!(!exists(&path), "{left}");
        let echoing = echo(Listener::bind(&path).unwrap());
        assert!(named().starts_with(r"\\.\pipe\leon-") && named() != left);
        assert_eq!(round_trip(&path, "hi").await, "hi");
        echoing.abort();
        let _ = echoing.await;
        seen.push(named());
    }
    assert_ne!(seen[0], seen[1]);
    // Nothing staged is left next to it.
    assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
}

/// A Windows path naming a pipe someone else made (another account, once
/// Leon's had gone) gets a listener of its own all the same.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_windows_listener_takes_a_path_whose_pipe_is_another_s() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("sock");
    let foreign = format!(r"\\.\pipe\leon-test-{}", std::process::id());
    let _other = tokio::net::windows::named_pipe::ServerOptions::new()
        .create(&foreign)
        .unwrap();
    std::fs::write(&path, &foreign).unwrap();
    assert!(exists(&path));
    let echoing = echo(Listener::bind(&path).unwrap());
    assert_ne!(std::fs::read_to_string(&path).unwrap(), foreign);
    assert_eq!(round_trip(&path, "mine").await, "mine");
    echoing.abort();
}

/// A blocking writer reaches the listener, as a word sent from a thread.
#[tokio::test(flavor = "multi_thread")]
async fn a_blocking_connection_writes_a_line() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("sock");
    let mut listener = Listener::bind(&path).unwrap();
    let writer = tokio::task::spawn_blocking({
        let path = path.clone();
        move || connect_blocking(&path).and_then(|mut stream| stream.write_all(b"!stop\n"))
    });
    let mut line = String::new();
    BufReader::new(listener.accept().await.unwrap())
        .read_line(&mut line)
        .await
        .unwrap();
    assert_eq!(line, "!stop\n");
    writer.await.unwrap().unwrap();
}

/// A blocking connection made while the listener's waiting connection is
/// taken, before it accepts, waits for the next one (a busy Windows pipe).
#[tokio::test(flavor = "multi_thread")]
async fn a_blocking_connection_waits_while_the_listener_is_busy() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("sock");
    let mut listener = Listener::bind(&path).unwrap();
    let _first = connect_blocking(&path).unwrap();
    let second = tokio::task::spawn_blocking({
        let path = path.clone();
        move || connect_blocking(&path)
    });
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let _taken = listener.accept().await.unwrap();
    second.await.unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_listens_at_a_path_never_bound() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("sock");
    assert!(connect(&path).await.is_err());
    assert!(connect_blocking(&path).is_err());
}

/// A connection dropped on one side reads as ended on the other, not as an
/// error (a Windows pipe reports a broken pipe).
#[tokio::test(flavor = "multi_thread")]
async fn a_dropped_side_reads_as_the_end() {
    use tokio::io::AsyncReadExt as _;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("sock");
    let mut listener = Listener::bind(&path).unwrap();
    let mut client = connect(&path).await.unwrap();
    let mut accepted = listener.accept().await.unwrap();
    client.write_all(b"last\n").await.unwrap();
    drop(client);
    let mut read = String::new();
    accepted.read_to_string(&mut read).await.unwrap();
    assert_eq!(read, "last\n");
    let mut client = connect(&path).await.unwrap();
    drop(listener.accept().await.unwrap());
    assert_eq!(client.read(&mut [0; 8]).await.unwrap(), 0);
}

#[cfg(windows)]
thread_local! {
    static OTHER_ACCOUNT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(windows)]
pub(super) fn current_process_sid()
-> std::io::Result<windows_permissions::LocalBox<windows_permissions::Sid>> {
    if OTHER_ACCOUNT.get() {
        return Ok("S-1-0-0".parse().unwrap());
    }
    windows_permissions::utilities::current_process_sid()
}

/// Simulate another account only on this test's current-thread runtime.
#[cfg(windows)]
#[tokio::test]
async fn a_pipe_owned_by_another_user_receives_nothing() {
    use tokio::io::AsyncReadExt as _;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("sock");
    let mut listener = Listener::bind(&path).unwrap();
    OTHER_ACCOUNT.set(true);
    let error = connect(&path).await.unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
    let mut server = listener.accept().await.unwrap();
    assert_eq!(server.read(&mut [0]).await.unwrap(), 0);

    let error = connect_blocking(&path).unwrap_err();
    OTHER_ACCOUNT.set(false);
    assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
    let mut server = listener.accept().await.unwrap();
    assert_eq!(server.read(&mut [0]).await.unwrap(), 0);
}
