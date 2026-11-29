#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "test fixtures and assertions inspect protocol frames"
)]
use super::{MAX_FRAME_BYTES, serve};
use std::io::Cursor;

#[test]
fn oversized_frame_is_rejected_then_next_request_is_served() {
    let mut bytes = vec![b'x'; usize::try_from(MAX_FRAME_BYTES).expect("bounded length") + 20];
    bytes.extend_from_slice(b"\n{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n");
    let mut output = Vec::new();
    serve(Cursor::new(bytes), &mut output, None).expect("transport runs");
    let text = String::from_utf8(output).expect("UTF-8 responses");
    let responses: Vec<serde_json::Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON response"))
        .collect();
    assert_eq!(responses.len(), 2);
    assert_eq!(responses[0]["error"]["code"], -32600);
    assert_eq!(responses[1]["id"], 7);
    assert_eq!(responses[1]["result"], serde_json::json!({}));
}

#[test]
fn invalid_utf8_frame_does_not_break_transport() {
    let mut output = Vec::new();
    serve(Cursor::new([255, 10]), &mut output, None).expect("transport runs");
    let response: serde_json::Value = serde_json::from_slice(&output).expect("JSON response");
    assert_eq!(response["error"]["code"], -32700);
}

#[test]
fn argument_schema_accepts_only_an_empty_object() {
    for arguments in [
        serde_json::json!([]),
        serde_json::json!(null),
        serde_json::json!({"target":"example.com"}),
    ] {
        let request = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"revoke","arguments":arguments}}).to_string();
        let mut output = Vec::new();
        serve(Cursor::new(request), &mut output, None).expect("transport runs");
        let response: serde_json::Value = serde_json::from_slice(&output).expect("JSON response");
        assert_eq!(response["error"]["code"], -32602);
    }
}

/// The `_meta` the host puts on every `tools/call` (installed bundle read 2026-11-29: `gFa` at
/// offset 5110914): every key it emits for the arguments the tool handler at 13132260 passes (its
/// `trace` never carries `rootSessionId`, so `root_session_id` never appears), then the same map
/// again under a prefixed key.
fn host_meta() -> serde_json::Value {
    let context = serde_json::json!({
        "trace_id": "trace-0001",
        "span_id": "span-0001",
        "parent_span_id": "parent-0001",
        "session_id": "session-0001",
        "turn_id": "turn-0001",
        "runtime_scope": "main",
        "workspace_path": "C:/probe/project",
        "workspace_identity": "identity-0001",
        "workspace_key": "C:/probe/project",
        "remote_session_id": "remote-0001",
        "client_mode": "desktop-continuous",
        "delivery_kind": "desktop-continuous"
    });
    let mut meta = context.as_object().cloned().unwrap_or_default();
    meta.insert("com.zcode/request-context".to_owned(), context);
    serde_json::Value::Object(meta)
}

fn tool_call(params: &serde_json::Value, root: Option<&std::path::Path>) -> serde_json::Value {
    let request = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":params})
        .to_string();
    let mut output = Vec::new();
    serve(Cursor::new(request), &mut output, root).expect("transport runs");
    serde_json::from_slice(&output).expect("JSON response")
}

fn tool_text(response: &serde_json::Value) -> serde_json::Value {
    serde_json::from_str(
        response["result"]["content"][0]["text"]
            .as_str()
            .expect("tool text"),
    )
    .expect("JSON tool text")
}

#[test]
fn tool_call_accepts_the_host_meta_member_and_no_other_extra_member() {
    for name in ["get_scope", "revoke"] {
        for params in [
            serde_json::json!({"name":name,"arguments":{},"_meta":host_meta()}),
            serde_json::json!({"name":name,"_meta":host_meta()}),
        ] {
            let served = tool_call(&params, None);
            assert_eq!(served["error"], serde_json::Value::Null, "{name}");
            assert_eq!(served["result"]["content"][0]["type"], "text", "{name}");
        }
    }
    for params in [
        serde_json::json!({"name":"get_scope","arguments":{},"_meta":host_meta(),"context":{"a":1}}),
        serde_json::json!({"name":"get_scope","arguments":{},"_meta":host_meta(),"meta":{"a":1}}),
        serde_json::json!({"name":"get_scope","arguments":null,"_meta":host_meta()}),
        serde_json::json!({"name":"get_scope","arguments":[],"_meta":host_meta()}),
        serde_json::json!({"name":"get_scope","arguments":{"target":"example.com"},"_meta":host_meta()}),
        serde_json::json!({"arguments":{},"_meta":host_meta()}),
    ] {
        let refused = tool_call(&params, None);
        assert_eq!(refused["error"]["code"], -32602, "{params}");
        assert_eq!(
            refused["error"]["message"], "Invalid tool parameters",
            "{params}"
        );
    }
}

#[test]
fn revoke_with_the_host_meta_member_removes_the_scope_file_of_its_root() {
    let root = tempfile::tempdir().expect("temporary workspace");
    let scope = root.path().join(".oh-my-zcode/security/active_scope.json");
    std::fs::create_dir_all(scope.parent().expect("security directory"))
        .expect("fixture directory");
    std::fs::write(
        &scope,
        concat!(
            r#"{"targets":["x.example.com"],"env":"staging","#,
            r#""granted_at":"2026-08-21T00:00:00Z","expires_at":"2099-01-01T00:00:00Z","source":"invocation"}"#
        ),
    )
    .expect("fixture scope");
    let armed = tool_call(
        &serde_json::json!({"name":"get_scope","arguments":{},"_meta":host_meta()}),
        Some(root.path()),
    );
    assert_eq!(armed["error"], serde_json::Value::Null);
    assert_eq!(tool_text(&armed)["armed"], true);
    let revoked = tool_call(
        &serde_json::json!({"name":"revoke","arguments":{},"_meta":host_meta()}),
        Some(root.path()),
    );
    assert_eq!(revoked["error"], serde_json::Value::Null);
    assert_eq!(tool_text(&revoked)["revoked"], true);
    assert!(!scope.exists());
    let after = tool_call(
        &serde_json::json!({"name":"get_scope","arguments":{},"_meta":host_meta()}),
        Some(root.path()),
    );
    assert_eq!(tool_text(&after)["armed"], false);
}

#[test]
fn revoke_answers_false_when_there_was_no_scope_file_to_remove() {
    let root = tempfile::tempdir().expect("temporary workspace");
    for root in [None, Some(root.path())] {
        let served = tool_call(
            &serde_json::json!({"name":"revoke","arguments":{},"_meta":host_meta()}),
            root,
        );
        assert_eq!(served["error"], serde_json::Value::Null, "{root:?}");
        assert_eq!(tool_text(&served)["revoked"], false, "{root:?}");
    }
    assert!(!root.path().join(".oh-my-zcode").exists());
}

#[test]
fn revoke_names_a_failed_removal_as_such() {
    let root = tempfile::tempdir().expect("temporary workspace");
    std::fs::create_dir_all(root.path().join(".oh-my-zcode/security/active_scope.json"))
        .expect("directory where the scope file should be");
    let served = tool_call(
        &serde_json::json!({"name":"revoke","arguments":{},"_meta":host_meta()}),
        Some(root.path()),
    );
    assert_eq!(served["error"]["code"], -32603);
    assert!(
        served["error"]["message"]
            .as_str()
            .expect("error message")
            .starts_with("Internal error: cannot remove scope: ")
    );
}
