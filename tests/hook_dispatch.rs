//! The dispatch of `hook <event>`: every handler `hooks.json` registers is routed by the binary,
//! and an unregistered name is the unknown-event error, never a crash.

use oh_my_zcode::hook;
use std::{fs, path::Path};

#[test]
fn every_registered_handler_is_routed() -> Result<(), Box<dyn std::error::Error>> {
    // Given the handlers the plugin registers.
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("plugin/hooks/hooks.json");
    let document: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    let hooks = document
        .get("hooks")
        .and_then(serde_json::Value::as_object)
        .expect("the hooks object");
    let mut names = Vec::new();
    for event in hooks.values() {
        for group in event.as_array().expect("the groups of an event") {
            for hook in group
                .get("hooks")
                .and_then(serde_json::Value::as_array)
                .expect("hooks")
            {
                let args = hook
                    .get("args")
                    .and_then(serde_json::Value::as_array)
                    .and_then(|args| args.last())
                    .and_then(serde_json::Value::as_str)
                    .expect("the handler name");
                names.push(args.to_owned());
            }
        }
    }
    assert!(!names.is_empty());
    // When each is dispatched.
    for name in &names {
        let answer = hook::run(name, b"{}");
        // Then it reaches a handler (which may refuse the empty frame), never the unknown-event error.
        assert!(
            !matches!(&answer, Err(hook::HookError::Event(_))),
            "{name} is registered and not routed: {answer:?}"
        );
    }
    // And an unregistered name is that error.
    assert!(matches!(
        hook::run("not_a_handler", b"{}"),
        Err(hook::HookError::Event(_))
    ));
    Ok(())
}
