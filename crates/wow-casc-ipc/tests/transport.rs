use std::{
    ffi::OsString,
    sync::{Arc, Barrier},
    thread,
    time::Duration,
};

use serde_json::{Value, json};
use wow_casc_ipc::{DaemonClient, DaemonConfig};

#[test]
fn concurrent_on_demand_startup_returns_requests_from_one_daemon() {
    let namespace = format!("ipc-autostart-{}-{}", std::process::id(), unique_id());
    let config = DaemonConfig::for_current_user(namespace.clone())
        .unwrap()
        .with_startup_timeout(Duration::from_secs(5));
    let executable = env!("CARGO_BIN_EXE_ipc-test-daemon").to_owned();
    let barrier = Arc::new(Barrier::new(6));
    let mut threads = Vec::new();
    for index in 0..6 {
        let client = DaemonClient::new(config.clone());
        let barrier = barrier.clone();
        let executable = executable.clone();
        let args = vec![
            OsString::from("--namespace"),
            OsString::from(namespace.clone()),
            OsString::from("--idle-ms"),
            OsString::from("3000"),
        ];
        threads.push(thread::spawn(move || {
            barrier.wait();
            client
                .request_or_start(
                    executable,
                    args,
                    json!({"__fixture_identity": true, "worker": index}),
                )
                .unwrap()
        }));
    }
    let responses: Vec<_> = threads
        .into_iter()
        .map(|thread| thread.join().unwrap())
        .collect();
    let pid = responses[0]["pid"].as_u64().unwrap();
    assert!(
        responses
            .iter()
            .all(|response| response["pid"].as_u64() == Some(pid))
    );
    let mut calls: Vec<_> = responses
        .iter()
        .map(|response| response["calls"].as_u64().unwrap())
        .collect();
    calls.sort_unstable();
    assert_eq!(calls, vec![1, 2, 3, 4, 5, 6]);
    let client = DaemonClient::new(config);
    assert!(client.status().unwrap().running);
    assert!(client.stop().unwrap());
}

fn unique_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
        .to_string()
}

#[test]
fn startup_budget_covers_exchange_after_new_daemon_launch() {
    use std::time::Instant;
    use wow_casc_ipc::IpcError;
    let namespace = format!("ipc-start-budget-{}-{}", std::process::id(), unique_id());
    let config = DaemonConfig::for_current_user(namespace.clone())
        .unwrap()
        .with_request_timeout(Duration::from_secs(2))
        .with_startup_timeout(Duration::from_millis(150));
    let client = DaemonClient::new(config);
    let started = Instant::now();
    let result = client.request_or_start(
        env!("CARGO_BIN_EXE_ipc-test-daemon"),
        [
            "--namespace",
            &namespace,
            "--idle-ms",
            "3000",
            "--handler-ms",
            "400",
        ],
        json!(null),
    );
    assert!(
        matches!(result, Err(IpcError::StartupTimeout)),
        "{result:?}"
    );
    assert!(started.elapsed() < Duration::from_millis(350));
    // The timed-out handler is allowed to finish. Stop it after that bounded work.
    thread::sleep(Duration::from_millis(500));
    if client.status().unwrap().running {
        client.stop().unwrap();
    }
}

#[test]
fn raw_and_value_requests_share_an_autostarted_fixture_daemon() {
    let namespace = format!("ipc-raw-autostart-{}-{}", std::process::id(), unique_id());
    let config = DaemonConfig::for_current_user(namespace.clone())
        .unwrap()
        .with_request_timeout(Duration::from_secs(2))
        .with_startup_timeout(Duration::from_secs(5));
    let client = DaemonClient::new(config.clone());
    let args = ["--namespace", &namespace, "--idle-ms", "3000"];
    let request = json!({
        "__fixture_identity": true,
        "float": 1.5,
        "null": null,
        "unicode": "中文😀",
    });
    let raw = client
        .request_or_start_raw(env!("CARGO_BIN_EXE_ipc-test-daemon"), args, request.clone())
        .unwrap();
    let raw_value: Value = serde_json::from_str(raw.get()).unwrap();
    assert_eq!(raw.get(), serde_json::to_string(&raw_value).unwrap());
    let pid = raw_value["pid"].as_u64().unwrap();
    assert_eq!(raw_value["calls"], 1);

    let value = client.request(request.clone()).unwrap();
    assert_eq!(value["pid"].as_u64(), Some(pid));
    assert_eq!(value["calls"], 2);

    let raw_again = client.request_raw(request).unwrap();
    let raw_again_value: Value = serde_json::from_str(raw_again.get()).unwrap();
    assert_eq!(
        raw_again.get(),
        serde_json::to_string(&raw_again_value).unwrap()
    );
    assert_eq!(raw_again_value["pid"].as_u64(), Some(pid));
    assert_eq!(raw_again_value["calls"], 3);
    assert!(client.stop().unwrap());
}

#[test]
fn raw_startup_budget_covers_exchange_after_new_daemon_launch() {
    use std::time::Instant;
    use wow_casc_ipc::IpcError;
    let namespace = format!(
        "ipc-raw-start-budget-{}-{}",
        std::process::id(),
        unique_id()
    );
    let config = DaemonConfig::for_current_user(namespace.clone())
        .unwrap()
        .with_request_timeout(Duration::from_secs(2))
        .with_startup_timeout(Duration::from_millis(150));
    let client = DaemonClient::new(config);
    let started = Instant::now();
    let result = client.request_or_start_raw(
        env!("CARGO_BIN_EXE_ipc-test-daemon"),
        [
            "--namespace",
            &namespace,
            "--idle-ms",
            "3000",
            "--handler-ms",
            "400",
        ],
        json!(null),
    );
    assert!(
        matches!(result, Err(IpcError::StartupTimeout)),
        "{result:?}"
    );
    assert!(started.elapsed() < Duration::from_millis(350));
    // The timed-out handler is allowed to finish. Stop it after that bounded work.
    thread::sleep(Duration::from_millis(500));
    if client.status().unwrap().running {
        client.stop().unwrap();
    }
}

#[test]
fn detached_daemon_does_not_inherit_callers_stdout_or_stderr_pipes() {
    use std::{process::Command, sync::mpsc};
    let namespace = format!(
        "ipc-pipes with spaces-\"-\\-{}-{}",
        std::process::id(),
        unique_id()
    );
    let client = DaemonClient::new(DaemonConfig::for_current_user(namespace.clone()).unwrap());
    let (sender, receiver) = mpsc::sync_channel(1);
    let worker = thread::spawn(move || {
        let output = Command::new(env!("CARGO_BIN_EXE_ipc-test-daemon"))
            .args(["--launch-client", "--namespace", &namespace])
            .output();
        let _ = sender.send(output);
    });
    let output = receiver.recv_timeout(Duration::from_millis(1800));
    let running = client.status().unwrap().running;
    if running {
        client.stop().unwrap();
    }
    worker.join().unwrap();
    let output = output
        .expect("CLI stdout/stderr stayed open after CLI exited")
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(!output.stdout.is_empty());
    assert!(output.stderr.is_empty());
    assert!(
        running,
        "daemon should outlive the completed CLI output capture"
    );
}
