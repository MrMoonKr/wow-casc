use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::{DaemonClient, DaemonConfig, IpcError, platform, protocol::ResponseEnvelope, serve};

fn test_config(label: &str, idle: Duration, request: Duration) -> DaemonConfig {
    DaemonConfig::for_current_user(format!(
        "ipc-test-{label}-{}-{}",
        std::process::id(),
        next_test_id()
    ))
    .unwrap()
    .with_idle_timeout(idle)
    .with_request_timeout(request)
}

fn next_test_id() -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[test]
fn actual_ipc_reuses_handler_and_supports_status_stop() {
    let config = test_config("reuse", Duration::from_secs(3), Duration::from_secs(1));
    let client = DaemonClient::new(config.clone());
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let server = thread::spawn(move || {
        serve(config, move |request: Value| -> Result<Value, String> {
            seen.fetch_add(1, Ordering::SeqCst);
            Ok(json!({"echo": request}))
        })
    });
    wait_until_running(&client);

    assert_eq!(
        client.request(json!({"n": 1})).unwrap(),
        json!({"echo": {"n": 1}})
    );
    assert_eq!(
        client.request(json!({"n": 2})).unwrap(),
        json!({"echo": {"n": 2}})
    );
    let status = client.status().unwrap();
    assert!(status.running);
    assert!(status.uptime.is_some());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert!(client.stop().unwrap());
    assert!(server.join().unwrap().is_ok());
    assert!(!client.status().unwrap().running);
}

#[test]
fn actual_ipc_rejects_malformed_and_oversized_frames() {
    let config = test_config("frames", Duration::from_secs(3), Duration::from_millis(150))
        .with_max_frame_bytes(1024)
        .unwrap();
    let endpoint = config.endpoint().unwrap();
    let client = DaemonClient::new(config.clone());
    let server = thread::spawn(move || {
        serve(config, |request: Value| -> Result<Value, String> {
            Ok(request)
        })
    });
    wait_until_running(&client);

    let malformed = platform::raw_exchange(&endpoint, b"{", Duration::from_secs(1), 1024).unwrap();
    assert!(
        matches!(ResponseEnvelope::decode(&malformed).unwrap().into_result(), Err(IpcError::Remote { ref code, .. }) if code == "malformed_json")
    );
    platform::probe_oversized_header(&endpoint, 1025, Duration::from_secs(1)).unwrap();
    assert_eq!(
        client.request(json!({"ok": true})).unwrap(),
        json!({"ok": true})
    );
    client.stop().unwrap();
    server.join().unwrap().unwrap();
}

#[test]
fn actual_ipc_deadline_releases_a_stalled_client() {
    let config = test_config(
        "deadline",
        Duration::from_secs(3),
        Duration::from_millis(100),
    );
    let endpoint = config.endpoint().unwrap();
    let client = DaemonClient::new(config.clone());
    let server = thread::spawn(move || {
        serve(config, |request: Value| -> Result<Value, String> {
            Ok(request)
        })
    });
    wait_until_running(&client);

    let started = Instant::now();
    platform::probe_stalled_connection(&endpoint, Duration::from_millis(250)).unwrap();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(
        client.request(json!({"after": "timeout"})).unwrap(),
        json!({"after": "timeout"})
    );
    client.stop().unwrap();
    server.join().unwrap().unwrap();
}

#[test]
fn default_idle_timeout_is_five_minutes_and_short_idle_exits() {
    let defaults =
        DaemonConfig::for_current_user(format!("ipc-test-default-{}", next_test_id())).unwrap();
    assert_eq!(defaults.idle_timeout, Duration::from_secs(300));

    let config = test_config(
        "idle",
        Duration::from_millis(120),
        Duration::from_millis(100),
    );
    let client = DaemonClient::new(config.clone());
    let server = thread::spawn(move || {
        serve(config, |request: Value| -> Result<Value, String> {
            Ok(request)
        })
    });
    wait_until_running(&client);
    let started = Instant::now();
    assert!(server.join().unwrap().is_ok());
    assert!(started.elapsed() >= Duration::from_millis(80));
    assert!(!client.status().unwrap().running);
}

#[test]
fn actual_ipc_null_roundtrip_and_handler_error_preserve_daemon() {
    let config = test_config("null", Duration::from_secs(3), Duration::from_secs(1));
    let client = DaemonClient::new(config.clone());
    let server = thread::spawn(move || {
        serve(config, |request: Value| -> Result<Value, String> {
            if request == json!("error") {
                Err("expected handler failure".into())
            } else {
                Ok(request)
            }
        })
    });
    wait_until_running(&client);
    assert_eq!(client.request(Value::Null).unwrap(), Value::Null);
    assert!(
        matches!(client.request(json!("error")), Err(IpcError::Remote { code, .. }) if code == "handler_error")
    );
    assert_eq!(
        client.request(json!([null, true, 4])).unwrap(),
        json!([null, true, 4])
    );
    assert!(client.stop().unwrap());
    server.join().unwrap().unwrap();
}

#[test]
fn actual_ipc_partial_frames_and_abrupt_eof_do_not_kill_daemon() {
    let config = test_config("eof", Duration::from_secs(3), Duration::from_millis(150));
    let endpoint = config.endpoint().unwrap();
    let client = DaemonClient::new(config.clone());
    let server = thread::spawn(move || {
        serve(config, |request: Value| -> Result<Value, String> {
            Ok(request)
        })
    });
    wait_until_running(&client);
    for (length, partial) in [(0, &b""[..]), (10, &b""[..]), (10, &b"{"[..])] {
        platform::write_partial_frame(&endpoint, length, partial).unwrap();
        assert_eq!(
            client.request(json!({"alive": true})).unwrap(),
            json!({"alive": true})
        );
    }
    client.stop().unwrap();
    server.join().unwrap().unwrap();
}

#[test]
fn actual_ipc_stalled_connection_cannot_extend_idle_timeout() {
    let config = test_config(
        "idle-stall",
        Duration::from_millis(180),
        Duration::from_secs(3),
    );
    let endpoint = config.endpoint().unwrap();
    let client = DaemonClient::new(config.clone());
    let server = thread::spawn(move || {
        serve(config, |request: Value| -> Result<Value, String> {
            Ok(request)
        })
    });
    wait_until_running(&client);
    let held = thread::spawn(move || {
        platform::probe_stalled_connection(&endpoint, Duration::from_millis(600))
    });
    let started = Instant::now();
    server.join().unwrap().unwrap();
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "idle exceeded by held connection"
    );
    held.join().unwrap().unwrap();
    assert!(!client.status().unwrap().running);
}

#[test]
fn actual_ipc_startup_budget_includes_initial_exchange_without_replay() {
    let config = test_config(
        "startup-budget",
        Duration::from_secs(3),
        Duration::from_secs(2),
    )
    .with_startup_timeout(Duration::from_millis(60));
    let client = DaemonClient::new(config.clone());
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let server = thread::spawn(move || {
        serve(config, move |request: Value| -> Result<Value, String> {
            seen.fetch_add(1, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(220));
            Ok(request)
        })
    });
    wait_until_running(&client);
    let started = Instant::now();
    let error = client
        .request_or_start(
            "must-not-be-started",
            std::iter::empty::<&str>(),
            Value::Null,
        )
        .unwrap_err();
    assert!(matches!(error, IpcError::StartupTimeout), "{error}");
    assert!(started.elapsed() < Duration::from_millis(180));
    thread::sleep(Duration::from_millis(250));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    client.stop().unwrap();
    server.join().unwrap().unwrap();
}

#[test]
fn actual_ipc_oversized_response_is_bounded_and_daemon_survives() {
    let config = test_config(
        "response-limit",
        Duration::from_secs(3),
        Duration::from_secs(1),
    )
    .with_max_frame_bytes(512)
    .unwrap();
    let client = DaemonClient::new(config.clone());
    let server = thread::spawn(move || {
        serve(config, |request: Value| -> Result<Value, String> {
            if request == json!("large") {
                Ok(json!("x".repeat(2048)))
            } else {
                Ok(request)
            }
        })
    });
    wait_until_running(&client);
    assert!(
        matches!(client.request(json!("large")), Err(IpcError::Remote { code, .. }) if code == "response_too_large")
    );
    assert!(matches!(
        client.request(json!("x".repeat(1024))),
        Err(IpcError::FrameTooLarge { .. })
    ));
    assert!(matches!(
        client.request_raw(json!("large")),
        Err(IpcError::Remote { code, .. }) if code == "response_too_large"
    ));
    assert!(matches!(
        client.request_raw(json!("x".repeat(1024))),
        Err(IpcError::FrameTooLarge { .. })
    ));
    assert_eq!(client.request(Value::Null).unwrap(), Value::Null);
    assert_eq!(client.request_raw(Value::Null).unwrap().get(), "null");
    client.stop().unwrap();
    server.join().unwrap().unwrap();
}

#[test]
fn actual_ipc_raw_matches_value_and_preserves_exact_compact_payload() {
    let config = test_config("raw-value", Duration::from_secs(3), Duration::from_secs(1));
    let client = DaemonClient::new(config.clone());
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let server = thread::spawn(move || {
        serve(config, move |request: Value| -> Result<Value, String> {
            seen.fetch_add(1, Ordering::SeqCst);
            match request {
                Value::String(ref text) if text == "fixed" => Ok(json!({
                    "a": [null, true, 1.5],
                    "b": -0.0,
                    "f": 2.5,
                    "n": null,
                    "s": "中文😀",
                })),
                Value::String(ref text) if text == "null" => Ok(Value::Null),
                Value::String(ref text) if text == "error" => Err("expected raw failure".into()),
                other => Ok(other),
            }
        })
    });
    wait_until_running(&client);

    let fixed_value = client.request(json!("fixed")).unwrap();
    let fixed_raw = client.request_raw(json!("fixed")).unwrap();
    assert_eq!(
        fixed_raw.get(),
        r#"{"a":[null,true,1.5],"b":-0.0,"f":2.5,"n":null,"s":"中文😀"}"#
    );
    assert_eq!(
        fixed_raw.get(),
        serde_json::to_string(&fixed_value).unwrap()
    );

    let request = json!({
        "f": 0.1,
        "nested": {"null": null, "unicode": "é中文😀", "values": [true, false, 0, "\\\""]},
        "float": 1.25,
    });
    let value_result = client.request(request.clone()).unwrap();
    let raw_result = client.request_raw(request).unwrap();
    assert_eq!(
        raw_result.get(),
        serde_json::to_string(&value_result).unwrap()
    );
    assert_eq!(
        serde_json::from_str::<Value>(raw_result.get()).unwrap(),
        value_result
    );
    assert!(raw_result.get().starts_with("{\"f\":0.1,\"float\":1.25,"));

    // Explicitly present null is a successful owned raw payload on both APIs.
    assert_eq!(client.request(json!("null")).unwrap(), Value::Null);
    assert_eq!(client.request_raw(json!("null")).unwrap().get(), "null");

    let array_request = json!([null, false, 0, -1.5, "中文"]);
    let array_value = client.request(array_request.clone()).unwrap();
    let array_raw = client.request_raw(array_request).unwrap();
    assert_eq!(array_raw.get(), r#"[null,false,0,-1.5,"中文"]"#);
    assert_eq!(
        array_raw.get(),
        serde_json::to_string(&array_value).unwrap()
    );

    // Remote errors keep the same code and message on both APIs.
    for error in [
        client.request(json!("error")).unwrap_err(),
        client.request_raw(json!("error")).unwrap_err(),
    ] {
        assert!(
            matches!(error, IpcError::Remote { ref code, ref message }
                if code == "handler_error" && message == "expected raw failure"),
            "{error}"
        );
    }
    assert_eq!(calls.load(Ordering::SeqCst), 10);
    assert!(client.stop().unwrap());
    server.join().unwrap().unwrap();
}

#[test]
fn actual_ipc_raw_deadline_releases_client_and_recovers() {
    let config = test_config(
        "raw-deadline",
        Duration::from_secs(3),
        Duration::from_millis(100),
    );
    let client = DaemonClient::new(config.clone());
    let server = thread::spawn(move || {
        serve(config, |request: Value| -> Result<Value, String> {
            if request == json!("slow") {
                thread::sleep(Duration::from_millis(300));
            }
            Ok(request)
        })
    });
    wait_until_running(&client);
    let started = Instant::now();
    let error = client.request_raw(json!("slow")).unwrap_err();
    assert!(matches!(error, IpcError::DeadlineExceeded), "{error}");
    assert!(started.elapsed() < Duration::from_millis(250));
    // The timed-out handler is allowed to finish before the recovery request.
    thread::sleep(Duration::from_millis(350));
    assert_eq!(
        client
            .request_raw(json!({"recovered": true}))
            .unwrap()
            .get(),
        r#"{"recovered":true}"#
    );
    client.stop().unwrap();
    server.join().unwrap().unwrap();
}

#[test]
fn actual_ipc_raw_startup_budget_has_no_replay() {
    let config = test_config(
        "raw-startup-budget",
        Duration::from_secs(3),
        Duration::from_secs(2),
    )
    .with_startup_timeout(Duration::from_millis(60));
    let client = DaemonClient::new(config.clone());
    let calls = Arc::new(AtomicUsize::new(0));
    let seen = calls.clone();
    let server = thread::spawn(move || {
        serve(config, move |request: Value| -> Result<Value, String> {
            seen.fetch_add(1, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(220));
            Ok(request)
        })
    });
    wait_until_running(&client);
    let started = Instant::now();
    let error = client
        .request_or_start_raw(
            "must-not-be-started",
            std::iter::empty::<&str>(),
            Value::Null,
        )
        .unwrap_err();
    assert!(matches!(error, IpcError::StartupTimeout), "{error}");
    assert!(started.elapsed() < Duration::from_millis(180));
    thread::sleep(Duration::from_millis(250));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        client
            .request_raw(json!({"after": "raw-timeout"}))
            .unwrap()
            .get(),
        r#"{"after":"raw-timeout"}"#
    );
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    client.stop().unwrap();
    server.join().unwrap().unwrap();
}

#[test]
fn protocol_rejects_missing_payload_but_preserves_explicit_null() {
    use crate::protocol::{Incoming, RequestEnvelope};
    let request = br#"{"magic":"WOWCASC-IPC","version":2,"kind":"request","request":null}"#;
    assert!(matches!(
        serde_json::from_slice::<RequestEnvelope>(request)
            .unwrap()
            .validate()
            .unwrap(),
        Incoming::Request(Value::Null)
    ));
    let missing = br#"{"magic":"WOWCASC-IPC","version":2,"kind":"request"}"#;
    assert!(
        serde_json::from_slice::<RequestEnvelope>(missing)
            .unwrap()
            .validate()
            .is_err()
    );
    let response = ResponseEnvelope::success(Value::Null).encode();
    assert_eq!(
        ResponseEnvelope::decode(&response)
            .unwrap()
            .into_result()
            .unwrap(),
        Value::Null
    );
    let missing = br#"{"magic":"WOWCASC-IPC","version":2,"ok":true}"#;
    assert!(
        ResponseEnvelope::decode(missing)
            .unwrap()
            .into_result()
            .is_err()
    );
}

#[test]
fn raw_protocol_matches_value_validation_and_preserves_exact_json() {
    use crate::protocol::RawResponseEnvelope;

    let explicit_null = br#"{"magic":"WOWCASC-IPC","version":2,"ok":true,"result":null}"#;
    assert_eq!(
        RawResponseEnvelope::decode(explicit_null)
            .unwrap()
            .into_result()
            .unwrap()
            .get(),
        "null"
    );
    assert_eq!(
        ResponseEnvelope::decode(explicit_null)
            .unwrap()
            .into_result()
            .unwrap(),
        Value::Null
    );

    let compact =
        r#"{"magic":"WOWCASC-IPC","version":2,"ok":true,"result":{"a":[null,true,1.5],"f":-0.0,"s":"中文😀"}}"#
            .as_bytes();
    assert_eq!(
        RawResponseEnvelope::decode(compact)
            .unwrap()
            .into_result()
            .unwrap()
            .get(),
        r#"{"a":[null,true,1.5],"f":-0.0,"s":"中文😀"}"#
    );
    let escaped = br#"{"magic":"WOWCASC-IPC","version":2,"ok":true,"result":"\u4e2d\u6587"}"#;
    assert_eq!(
        RawResponseEnvelope::decode(escaped)
            .unwrap()
            .into_result()
            .unwrap()
            .get(),
        r#""\u4e2d\u6587""#
    );
    assert_eq!(
        ResponseEnvelope::decode(escaped)
            .unwrap()
            .into_result()
            .unwrap(),
        json!("中文")
    );

    let success_with_ignored_error =
        br#"{"magic":"WOWCASC-IPC","version":2,"ok":true,"result":false,"error":{"code":"x","message":"y"}}"#;
    assert_eq!(
        RawResponseEnvelope::decode(success_with_ignored_error)
            .unwrap()
            .into_result()
            .unwrap()
            .get(),
        "false"
    );
    assert_eq!(
        ResponseEnvelope::decode(success_with_ignored_error)
            .unwrap()
            .into_result()
            .unwrap(),
        json!(false)
    );

    let invalid_cases: [&[u8]; 12] = [
        b"{",
        b"",
        br#"{"magic":"NOPE","version":2,"ok":true,"result":1}"#,
        br#"{"magic":"WOWCASC-IPC","version":3,"ok":true,"result":1}"#,
        br#"{"magic":"WOWCASC-IPC","version":2,"ok":true}"#,
        br#"{"magic":"WOWCASC-IPC","version":2,"ok":true,"result":null,"result":1}"#,
        br#"{"magic":"WOWCASC-IPC","version":2,"ok":null,"result":1}"#,
        br#"{"magic":"WOWCASC-IPC","version":2,"result":1}"#,
        br#"{"magic":"WOWCASC-IPC","version":2,"ok":false}"#,
        br#"{"magic":"WOWCASC-IPC","version":2,"ok":false,"result":1}"#,
        br#"{"magic":"WOWCASC-IPC","version":2,"ok":true,"result":}"#,
        br#"{"magic":"WOWCASC-IPC","version":2,"ok":true,"result":1} trailing"#,
    ];
    for bytes in invalid_cases {
        let value_error = ResponseEnvelope::decode(bytes)
            .and_then(ResponseEnvelope::into_result)
            .unwrap_err();
        let raw_error = RawResponseEnvelope::decode(bytes)
            .and_then(RawResponseEnvelope::into_result)
            .unwrap_err();
        match (value_error, raw_error) {
            (IpcError::Protocol(left), IpcError::Protocol(right)) => {
                assert_eq!(left, right, "protocol error mismatch for {bytes:?}");
            }
            (left, right) => panic!("error shape mismatch for {bytes:?}: {left} vs {right}"),
        }
    }

    let remote = br#"{"magic":"WOWCASC-IPC","version":2,"ok":false,"error":{"code":"boom","message":"failed"}}"#;
    for error in [
        ResponseEnvelope::decode(remote)
            .unwrap()
            .into_result()
            .unwrap_err(),
        RawResponseEnvelope::decode(remote)
            .unwrap()
            .into_result()
            .unwrap_err(),
    ] {
        assert!(
            matches!(error, IpcError::Remote { ref code, ref message }
                if code == "boom" && message == "failed"),
            "{error}"
        );
    }
}

#[test]
fn zero_startup_budget_does_not_launch_and_invalid_limits_fail() {
    let config = test_config("zero", Duration::from_secs(3), Duration::from_secs(1))
        .with_startup_timeout(Duration::ZERO);
    assert!(matches!(
        DaemonClient::new(config.clone()).request_or_start(
            "must-not-launch",
            std::iter::empty::<&str>(),
            Value::Null
        ),
        Err(IpcError::StartupTimeout)
    ));
    assert!(config.clone().with_max_frame_bytes(0).is_err());
    assert!(config.with_max_frame_bytes(256 * 1024 * 1024 + 1).is_err());
}

#[cfg(windows)]
#[test]
fn windows_endpoint_has_local_named_pipe_prefix() {
    let endpoint = DaemonConfig::for_current_user("prefix")
        .unwrap()
        .endpoint()
        .unwrap();
    let name = String::from_utf16(&endpoint.pipe[..endpoint.pipe.len() - 1]).unwrap();
    assert!(name.starts_with(r"\\.\pipe\wow-casc-ipc-v2-"), "{name}");
}

fn wait_until_running(client: &DaemonClient) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if client.status().is_ok_and(|status| status.running) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "local IPC test server did not start"
        );
        thread::sleep(Duration::from_millis(5));
    }
}
