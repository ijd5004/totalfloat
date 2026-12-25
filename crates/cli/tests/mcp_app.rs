//! `open_app` through the real `totalfloat mcp`: stdout carries only MCP
//! messages, and the app ends with the process.

#![allow(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const FIXTURE: &str = "../../fixtures/xer/batches/001/rel-fs-positive.xer";

#[test]
fn the_app_writes_nothing_to_stdout_and_ends_with_the_client() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_totalfloat"))
        .arg("mcp")
        // No browser opens; the answer gives the link instead.
        .env("TOTALFLOAT_NO_BROWSER", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut send = move |message: Value| {
        writeln!(input, "{message}").unwrap();
        input.flush().unwrap();
    };
    // Every line on stdout is a JSON-RPC message.
    let mut next = || {
        let line = output.next().unwrap().unwrap();
        let message: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"));
        assert_eq!(message["jsonrpc"], "2.0", "{line}");
        message
    };
    send(
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "test", "version": "1"},
        }}),
    );
    assert_eq!(next()["id"], 1);
    send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    send(
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
            "name": "open_app",
            "arguments": {"path": FIXTURE},
        }}),
    );
    let answer = next();
    assert_eq!(answer["id"], 2, "{answer}");
    let text = answer["result"]["content"][0]["text"].as_str().unwrap();
    let opened: Value = serde_json::from_str(text).unwrap();
    assert_eq!(opened["browser_opened"], false, "{opened}");
    assert!(
        opened["message"]
            .as_str()
            .unwrap()
            .contains("TOTALFLOAT_NO_BROWSER"),
        "{opened}"
    );
    let link = opened["link"].as_str().unwrap();
    let port: u16 = link
        .strip_prefix("http://127.0.0.1:")
        .and_then(|rest| rest.split_once('/'))
        .unwrap()
        .0
        .parse()
        .unwrap();
    assert!(TcpStream::connect(("127.0.0.1", port)).is_ok());

    // Another tool answers while the app runs.
    send(
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "open",
            "arguments": {"path": FIXTURE},
        }}),
    );
    let answer = next();
    assert_eq!(answer["id"], 3, "{answer}");
    assert_ne!(answer["result"]["isError"], true, "{answer}");

    // The client disconnects: the process ends, and so does the app.
    drop(send);
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "mcp outlived its client");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success(), "{status}");
    // Whatever else it wrote is MCP too.
    for written in output {
        let written = written.unwrap();
        let message: Value =
            serde_json::from_str(&written).unwrap_or_else(|e| panic!("{e}: {written}"));
        assert_eq!(message["jsonrpc"], "2.0", "{written}");
    }
    assert!(
        TcpStream::connect(("127.0.0.1", port)).is_err(),
        "the app outlived mcp"
    );
}
