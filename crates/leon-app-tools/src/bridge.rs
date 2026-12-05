//! The `leon mcp` side: a stdio MCP server for the CLI that only pipes bytes
//! to and from the app's socket, on a small runtime of its own.

use std::ffi::OsString;
use std::path::PathBuf;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::{CONVERSATION_VAR, Error, REMEMBER_VAR, SOCKET_VAR};

/// Runs the bridge for the conversation in `LEON_SESSION`, through the socket in
/// `LEON_SOCKET`, offered `remember` when `LEON_REMEMBER` is `1`. Returns when
/// the app closes the connection. Writes nothing but the app's messages to
/// stdout.
pub fn bridge() -> Result<(), Error> {
    let (socket, conversation) = target(
        std::env::var_os(SOCKET_VAR),
        std::env::var_os(CONVERSATION_VAR),
    )?;
    let remember = std::env::var_os(REMEMBER_VAR).is_some_and(|v| v == "1");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|source| Error::Pipe {
            conversation,
            source,
        })?;
    let piped = runtime.block_on(async {
        let stream = leon_core::ipc::connect(&socket)
            .await
            .map_err(|source| Error::Connect {
                conversation,
                socket,
                source,
            })?;
        pipe(
            (conversation, remember),
            tokio::io::stdin(),
            tokio::io::stdout(),
            stream,
        )
        .await
    });
    // Stdin may still be waited for on the runtime's thread: not joined.
    runtime.shutdown_background();
    piped
}

/// The socket path and conversation id, from the two variables' values.
fn target(
    socket: Option<OsString>,
    conversation: Option<OsString>,
) -> Result<(PathBuf, i64), Error> {
    let socket = socket
        .filter(|socket| !socket.is_empty())
        .ok_or(Error::MissingVariable(SOCKET_VAR))?;
    let conversation = conversation.ok_or(Error::MissingVariable(CONVERSATION_VAR))?;
    let conversation = conversation.to_string_lossy();
    let id = conversation
        .parse()
        .map_err(|_| Error::BadConversation(conversation.clone().into_owned()))?;
    Ok((PathBuf::from(socket), id))
}

/// Says which conversation this is, and whether it is offered `remember`,
/// then copies `input` to the app and the app's bytes to `output`. On Unix, the end of `input` closes the write
/// side, and the bridge returns once the app closes (pending answers still
/// come). A Windows pipe has no half-close: there the bridge returns when
/// `input` ends, so no `leon mcp` outlives its CLI.
async fn pipe<I, O, S>(
    (conversation, remember): (i64, bool),
    mut input: I,
    mut output: O,
    stream: S,
) -> Result<(), Error>
where
    I: AsyncRead + Unpin,
    O: AsyncWrite + Unpin,
    S: AsyncRead + AsyncWrite,
{
    let fail = |source: std::io::Error| Error::Pipe {
        conversation,
        source,
    };
    let (mut from_app, mut to_app) = tokio::io::split(stream);
    to_app
        .write_all(hello(conversation, remember).as_bytes())
        .await
        .map_err(fail)?;
    let sending = async {
        if let Err(error) = tokio::io::copy(&mut input, &mut to_app).await {
            tracing::debug!(conversation, %error, "MCP bridge: input failed");
        }
        #[cfg(unix)]
        {
            if let Err(error) = to_app.shutdown().await {
                tracing::debug!(conversation, %error, "MCP bridge: close failed");
            }
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        received = copy_flushing(&mut from_app, &mut output) => received.map_err(fail),
        () = sending => Ok(()),
    }
}

/// The line saying which conversation this is, and that it is offered
/// `remember` when it is.
fn hello(conversation: i64, remember: bool) -> String {
    if remember {
        format!("{{\"session\":{conversation},\"remember\":true}}\n")
    } else {
        format!("{{\"session\":{conversation}}}\n")
    }
}

/// Copies until end of input, flushing after every read so each message
/// reaches the CLI at once.
async fn copy_flushing(
    from: &mut (impl AsyncRead + Unpin),
    to: &mut (impl AsyncWrite + Unpin),
) -> std::io::Result<()> {
    let mut buffer = [0; 8192];
    loop {
        let read = from.read(&mut buffer).await?;
        if read == 0 {
            return Ok(());
        }
        to.write_all(&buffer[..read]).await?;
        to.flush().await?;
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::time::Duration;

    use leon_core::ports::AppToolCall;
    use leon_domain::ConversationId;
    use serde_json::{Value, json};
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

    use super::{hello, pipe, target};

    #[test]
    fn the_hello_line_says_whether_remember_is_offered() {
        assert_eq!(hello(5, false), "{\"session\":5}\n");
        assert_eq!(hello(5, true), "{\"session\":5,\"remember\":true}\n");
    }

    /// Socket and conversation variables, then the expected path and id or error.
    type Case = (
        Option<OsString>,
        Option<OsString>,
        Result<(&'static str, i64), &'static str>,
    );

    #[test]
    fn target_reads_socket_and_conversation() {
        let os = |value: &str| Some(OsString::from(value));
        let cases: &[Case] = &[
            (os("/run/leon.sock"), os("12"), Ok(("/run/leon.sock", 12))),
            (None, os("12"), Err("LEON_SOCKET is not set")),
            (os(""), os("12"), Err("LEON_SOCKET is not set")),
            (os("/run/leon.sock"), None, Err("LEON_SESSION is not set")),
            (
                os("/run/leon.sock"),
                os("twelve"),
                Err("LEON_SESSION is not a conversation id: \"twelve\""),
            ),
        ];
        for (socket, conversation, expected) in cases {
            let got = target(socket.clone(), conversation.clone());
            match (got, expected) {
                (Ok((path, id)), Ok((want_path, want_id))) => {
                    assert_eq!((path, id), (PathBuf::from(want_path), *want_id));
                }
                (Err(error), Err(want)) => assert!(error.to_string().starts_with(want), "{error}"),
                (got, want) => panic!("{socket:?} {conversation:?}: {got:?}, expected {want:?}"),
            }
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn pipe_sends_the_conversation_then_copies_both_ways() {
        let (bridge_end, mut app_end) = tokio::io::duplex(1024);
        let app = tokio::spawn(async move {
            let mut received = String::new();
            app_end.read_to_string(&mut received).await.unwrap();
            app_end.write_all(b"{\"id\":1}\n").await.unwrap();
            received
        });
        let mut output = Vec::new();
        pipe((5, false), &b"{\"id\":1}\n"[..], &mut output, bridge_end)
            .await
            .unwrap();
        assert_eq!(app.await.unwrap(), "{\"session\":5}\n{\"id\":1}\n");
        assert_eq!(output, b"{\"id\":1}\n");
    }

    #[tokio::test]
    async fn pipe_reports_a_disconnected_app() {
        let (bridge_end, app_end) = tokio::io::duplex(16);
        drop(app_end);
        let error = pipe((5, false), &b""[..], tokio::io::sink(), bridge_end)
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            crate::Error::Pipe {
                conversation: 5,
                ..
            }
        ));
    }

    /// On Windows the bridge ends with its input, the app still connected:
    /// no `leon mcp` stays once its CLI closed it.
    #[cfg(windows)]
    #[tokio::test]
    async fn pipe_ends_with_its_input() {
        let (bridge_end, mut app_end) = tokio::io::duplex(1024);
        let mut output = Vec::new();
        tokio::time::timeout(
            Duration::from_secs(5),
            pipe((5, false), &b"{\"id\":1}\n"[..], &mut output, bridge_end),
        )
        .await
        .expect("the bridge returns")
        .unwrap();
        let mut received = String::new();
        app_end.read_to_string(&mut received).await.unwrap();
        assert_eq!(received, "{\"session\":5}\n{\"id\":1}\n");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_bridge_talks_to_the_server() {
        let temp = tempfile::tempdir().unwrap();
        let socket = temp.path().join("leon.sock");
        let (core, mut requests) = tokio::sync::mpsc::unbounded_channel();
        crate::serve(&tokio::runtime::Handle::current(), &socket, core).unwrap();
        tokio::spawn(async move {
            while let Some(request) = requests.recv().await {
                let reply = format!("{:?} from {:?}", request.call, request.conversation);
                request.reply.send(Ok(reply)).unwrap();
            }
        });
        let input = [
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "rename_flow", "arguments": { "title": "T" } } }),
        ]
        .map(|message| format!("{message}\n"))
        .concat();
        let stream = leon_core::ipc::connect(&socket).await.unwrap();
        let (output, answers) = tokio::io::duplex(64 * 1024);
        // The CLI's input stays open while it waits for its answers.
        let (mut cli, input_end) = tokio::io::duplex(64 * 1024);
        cli.write_all(input.as_bytes()).await.unwrap();
        tokio::spawn(pipe((5, false), input_end, output, stream));
        let mut lines = BufReader::new(answers).lines();
        let mut answers = Vec::new();
        for _ in 0..2 {
            let line = tokio::time::timeout(Duration::from_secs(5), lines.next_line())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            answers.push(serde_json::from_str::<Value>(&line).unwrap());
        }
        assert_eq!(answers[0]["result"]["protocolVersion"], "2025-06-18");
        let call = AppToolCall::RenameFlow {
            title: "T".to_owned(),
        };
        assert_eq!(
            answers[1]["result"]["content"][0]["text"],
            format!("{call:?} from {:?}", ConversationId(5))
        );
    }
}
