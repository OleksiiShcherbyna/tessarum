//! Tests of the MCP server.
use super::*;

fn fake_window() -> mpsc::UnboundedSender<Request> {
    let (tx, mut rx) = mpsc::unbounded_channel::<Request>();
    tokio::spawn(async move {
        while let Some(r) = rx.recv().await {
            let answer = match r.call {
                Call::List => Ok("1: shell [local]".to_string()),
                Call::Read { id: 1 } => Ok("$ ls".to_string()),
                Call::Read { .. } => Err("no such terminal".to_string()),
                Call::Send { text, .. } => Ok(format!("typed {} bytes", text.len())),
                Call::LastCommand { id } => Ok(format!("last of {id}")),
                Call::Run { command, .. } => Ok(format!("ran {command}")),
            };
            let _ = r.reply.send(answer);
        }
    });
    tx
}

#[tokio::test]
async fn tools_are_listed_and_called() {
    let calls = fake_window();
    let init = handle_line(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
        &calls,
    )
    .await
    .expect("answer");
    assert!(init.contains("2025-03-26") && init.contains("tessarum"));

    let list = handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, &calls)
        .await
        .expect("answer");
    assert!(list.contains("send_to_terminal"));
    assert!(list.contains("last_command") && list.contains("run_command"));
    let ran = handle_line(
        r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"run_command","arguments":{"id":1,"command":"uptime"}}}"#,
        &calls,
    )
    .await
    .expect("answer");
    assert!(ran.contains("ran uptime"), "{ran}");

    let read = handle_line(
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read_terminal","arguments":{"id":1}}}"#,
        &calls,
    )
    .await
    .expect("answer");
    assert!(read.contains("$ ls") && read.contains("\"isError\":false"));

    let missing = handle_line(
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"read_terminal","arguments":{"id":9}}}"#,
        &calls,
    )
    .await
    .expect("answer");
    assert!(missing.contains("no such terminal") && missing.contains("\"isError\":true"));
}

#[tokio::test]
async fn notifications_get_no_answer_and_junk_is_refused() {
    let calls = fake_window();
    assert!(
        handle_line(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            &calls
        )
        .await
        .is_none()
    );
    let bad = handle_line("not json", &calls).await.expect("answer");
    assert!(bad.contains("-32700"));
    let unknown = handle_line(r#"{"jsonrpc":"2.0","id":5,"method":"nope"}"#, &calls)
        .await
        .expect("answer");
    assert!(unknown.contains("-32601"));
}

#[tokio::test]
async fn a_client_without_the_token_gets_nothing() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    tokio::spawn(serve(listener, "secret".into(), fake_window()));

    let mut bad = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect");
    bad.write_all(b"wrong\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n")
        .await
        .expect("write");
    let mut got = Vec::new();
    bad.read_to_end(&mut got).await.expect("read");
    assert!(got.is_empty());

    let mut good = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect");
    good.write_all(b"secret\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n")
        .await
        .expect("write");
    let mut line = String::new();
    BufReader::new(&mut good)
        .read_line(&mut line)
        .await
        .expect("read");
    assert!(line.contains("\"result\""));
}

#[test]
fn the_info_file_round_trips() {
    let i = Info {
        port: 4242,
        token: "tsr-abc".into(),
    };
    assert_eq!(Info::from_json(&i.to_json()), Some(i));
    assert_eq!(Info::from_json("{}"), None);
}
