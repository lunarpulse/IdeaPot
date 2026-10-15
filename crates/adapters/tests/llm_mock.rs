// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_adapters::llm::OpenAiModel;
use ideapot_application::{ModelPort, ModelRequest};
use ideapot_kernel::Uuid;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[test]
fn empty_api_keys_are_rejected() {
    assert!(
        OpenAiModel::with_endpoint(" \t".to_owned(), "http://127.0.0.1/responses".to_owned(),)
            .is_err()
    );
}

#[tokio::test]
async fn responses_api_uses_no_storage_or_hosted_tools_and_parses_structured_output() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock provider");
    let address = listener.local_addr().expect("mock provider address");
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept provider request");
        let mut request = Vec::new();
        let mut buffer = [0u8; 2048];
        loop {
            let count = socket.read(&mut buffer).await.expect("read request");
            request.extend_from_slice(&buffer[..count]);
            let header_end = request.windows(4).position(|window| window == b"\r\n\r\n");
            if let Some(header_end) = header_end {
                let header = String::from_utf8_lossy(&request[..header_end]);
                let content_length = header
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                if request.len() >= header_end + 4 + content_length {
                    break;
                }
            }
        }
        let body = request
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .map(|index| &request[index + 4..])
            .unwrap_or_default();
        let body_text = String::from_utf8_lossy(body);
        assert!(body_text.contains("\"store\":false"));
        assert!(body_text.contains("\"tools\":[]"));
        assert!(body_text.contains("gpt-6-luna"));
        assert!(body_text.contains("private question"));
        let response_body = r#"{"output":[{"type":"reasoning","id":"rs_123","summary":[]},{"type":"message","content":[{"type":"output_text","text":"{\"evidence\":[\"source\"],\"hypotheses\":[\"hypothesis\"],\"unknowns\":[\"unknown\"],\"follow_up\":null}"}]}]}"#;
        let response = format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}", response_body.len(), response_body);
        socket
            .write_all(response.as_bytes())
            .await
            .expect("write mock response");
    });
    let model = OpenAiModel::with_endpoint(
        "test-key".to_owned(),
        format!("http://{address}/v1/responses"),
    )
    .expect("build mock model");
    let answer = model
        .answer(ModelRequest {
            model_id: "gpt-6-luna".to_owned(),
            prompt: "private question".to_owned(),
            purpose: "private-question".to_owned(),
            topic_id: Uuid::now_v7(),
        })
        .await
        .expect("parse model answer");
    assert_eq!(answer.evidence, vec!["source"]);
    assert_eq!(answer.hypotheses, vec!["hypothesis"]);
    assert_eq!(answer.unknowns, vec!["unknown"]);
    assert!(answer.follow_up.is_none());
    server.await.expect("mock server");
}
