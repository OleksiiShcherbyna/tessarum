//! Tests of the AI provider gate.
use super::*;
use tokio::io::duplex;
use tokio::net::TcpListener;

/// A fake provider: records the request head it got, answers with a fixed body.
async fn provider() -> (String, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr").to_string();
    let task = tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.expect("accept");
        let mut got = Vec::new();
        let mut buf = [0u8; 1024];
        while !got.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = s.read(&mut buf).await.expect("read");
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
        }
        s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nhi")
            .await
            .expect("write");
        s.shutdown().await.expect("shutdown");
        String::from_utf8_lossy(&got).into_owned()
    });
    (addr, task)
}

async fn ask(gate: Gate, request: &str) -> String {
    let (mut agent, theirs) = duplex(16 * 1024);
    let server = tokio::spawn(async move { gate.serve(theirs).await });
    agent.write_all(request.as_bytes()).await.expect("send");
    let mut answer = Vec::new();
    agent.read_to_end(&mut answer).await.expect("read");
    server.await.expect("join");
    String::from_utf8_lossy(&answer).into_owned()
}

#[tokio::test]
async fn the_token_is_swapped_for_the_key() {
    let (addr, seen) = provider().await;
    let gate = Gate::new(
        "tsr-abc",
        "sk-real-key",
        KeyHeader::XApiKey,
        Upstream::Plain { addr },
    );
    let answer = ask(
        gate,
        "POST /v1/messages HTTP/1.1\r\nHost: 127.0.0.1:1\r\nx-api-key: tsr-abc\r\ncontent-type: application/json\r\nconnection: keep-alive\r\n\r\n",
    )
    .await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.ends_with("hi"));
    let head = seen.await.expect("provider");
    assert!(head.starts_with("POST /v1/messages HTTP/1.1\r\n"));
    assert!(head.contains("x-api-key: sk-real-key\r\n"));
    assert!(!head.contains("tsr-abc"));
    assert!(head.contains("content-type: application/json"));
    assert!(head.contains("connection: close"));
    assert!(!head.contains("keep-alive"));
}

#[tokio::test]
async fn bearer_tokens_work_and_the_body_follows() {
    let (addr, seen) = provider().await;
    let gate = Gate::new("tsr-1", "sk-9", KeyHeader::Bearer, Upstream::Plain { addr });
    let answer = ask(
        gate,
        "POST /v1/responses HTTP/1.1\r\nauthorization: Bearer tsr-1\r\ncontent-length: 4\r\n\r\nbody",
    )
    .await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    let head = seen.await.expect("provider");
    assert!(head.contains("authorization: Bearer sk-9\r\n"));
}

#[tokio::test]
async fn a_wrong_or_missing_token_is_refused_and_nothing_is_forwarded() {
    for request in [
        "GET /v1/models HTTP/1.1\r\nx-api-key: nope\r\n\r\n",
        "GET /v1/models HTTP/1.1\r\n\r\n",
        "GET /v1/models HTTP/1.1\r\nauthorization: Bearer sk-real-key\r\n\r\n",
    ] {
        // Nothing listens at this address: reaching it would be a 502, not a 401.
        let gate = Gate::new(
            "tsr-abc",
            "sk-real-key",
            KeyHeader::XApiKey,
            Upstream::Plain {
                addr: "127.0.0.1:1".into(),
            },
        );
        let answer = ask(gate, request).await;
        assert!(answer.starts_with("HTTP/1.1 401"), "{answer}");
        assert!(!answer.contains("sk-real-key"));
    }
}

#[tokio::test]
async fn odd_requests_are_refused() {
    for request in [
        "CONNECT example.com:443 HTTP/1.1\r\nx-api-key: tsr-abc\r\n\r\n",
        "GET http://example.com/ HTTP/1.1\r\nx-api-key: tsr-abc\r\n\r\n",
        "GET / HTTP/2\r\nx-api-key: tsr-abc\r\n\r\n",
        "nonsense\r\n\r\n",
    ] {
        let gate = Gate::new(
            "tsr-abc",
            "k",
            KeyHeader::XApiKey,
            Upstream::Plain {
                addr: "127.0.0.1:1".into(),
            },
        );
        let answer = ask(gate, request).await;
        assert!(answer.starts_with("HTTP/1.1 400"), "{answer}");
    }
}

#[tokio::test]
async fn an_unreachable_provider_is_a_502() {
    let gate = Gate::new(
        "t",
        "k",
        KeyHeader::XApiKey,
        Upstream::Plain {
            addr: "127.0.0.1:1".into(),
        },
    );
    let answer = ask(gate, "GET / HTTP/1.1\r\nx-api-key: t\r\n\r\n").await;
    assert!(answer.starts_with("HTTP/1.1 502"), "{answer}");
}

#[test]
fn tokens_are_long_and_different() {
    let a = new_token().expect("token");
    let b = new_token().expect("token");
    assert_ne!(a, b);
    assert!(a.len() > 40 && a.starts_with("tsr-"));
    assert!(same("abc", "abc") && !same("abc", "abd") && !same("abc", "ab"));
}
