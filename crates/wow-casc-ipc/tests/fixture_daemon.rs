use std::{env, time::Duration};

use serde_json::{Value, json};
use wow_casc_ipc::{DaemonConfig, serve};

fn main() {
    let mut args = env::args().skip(1);
    let mut namespace = None;
    let mut idle_ms = 3_000u64;
    let mut handler_ms = 0u64;
    let mut launch_client = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--namespace" => namespace = args.next(),
            "--launch-client" => launch_client = true,
            "--idle-ms" => idle_ms = args.next().and_then(|x| x.parse().ok()).unwrap_or(idle_ms),
            "--handler-ms" => {
                handler_ms = args
                    .next()
                    .and_then(|x| x.parse().ok())
                    .unwrap_or(handler_ms)
            }
            _ => std::process::exit(2),
        }
    }
    let Some(namespace) = namespace else {
        std::process::exit(2)
    };
    if launch_client {
        let client = wow_casc_ipc::DaemonClient::new(
            DaemonConfig::for_current_user(namespace.clone()).unwrap(),
        );
        let result = client
            .request_or_start(
                env::current_exe().unwrap(),
                ["--namespace", &namespace, "--idle-ms", "3000"],
                Value::Null,
            )
            .unwrap();
        println!("{result}");
        return;
    }
    let config = match DaemonConfig::for_current_user(namespace) {
        Ok(config) => config.with_idle_timeout(Duration::from_millis(idle_ms)),
        Err(_) => std::process::exit(2),
    };
    let mut calls = 0u64;
    let result = serve(config, move |request: Value| -> Result<Value, String> {
        calls += 1;
        std::thread::sleep(Duration::from_millis(handler_ms));
        if request.get("__fixture_identity").and_then(Value::as_bool) == Some(true) {
            Ok(json!({"pid": std::process::id(), "calls": calls}))
        } else {
            Ok(json!({"fixture": true, "echo": request}))
        }
    });
    if result.is_err() {
        std::process::exit(1);
    }
}
