use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn json_float_survives_daemon_serialization() {
    let original = serde_json::json!({"value": -230.98899841308594_f64});
    let wire = serde_json::to_string(&original).unwrap();
    let decoded: serde_json::Value = serde_json::from_str(&wire).unwrap();
    assert_eq!(decoded, original);
    assert_eq!(serde_json::to_string(&decoded).unwrap(), wire);
}

#[test]
fn mcp_recovers_from_errors_and_reports_schemas() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_wow-casc"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(stdin, "{{bad").unwrap();
        writeln!(stdin, "[]").unwrap();
        stdin.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"casc_read\",\"arguments\":{\"handleId\":\"missing\",\"filePath\":\"x\"}}}\n").unwrap();
        stdin
            .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
            .unwrap();
        stdin
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n")
            .unwrap();
        stdin
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"unknown\"}\n")
            .unwrap();
        stdin.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/call\",\"params\":{\"name\":\"unknown_tool\",\"arguments\":{}}}\n").unwrap();
        stdin
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":[],\"method\":\"ping\"}\n")
            .unwrap();
        stdin.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":6,\"method\":\"tools/call\",\"params\":{\"name\":\"casc_read\",\"arguments\":{}}}\n").unwrap();
        stdin
            .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\",\"params\":false}\n")
            .unwrap();
    }
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let records: Vec<serde_json::Value> = std::str::from_utf8(&output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(records.len(), 9);
    assert_eq!(records[0]["error"]["code"], -32700);
    assert_eq!(records[1]["error"]["code"], -32600);
    assert_eq!(records[2]["result"]["isError"], true);
    let tools = records[3]["result"]["tools"].as_array().unwrap();
    let read = tools
        .iter()
        .find(|tool| tool["name"] == "casc_read")
        .unwrap();
    assert_eq!(
        read["inputSchema"]["required"],
        serde_json::json!(["handleId", "filePath"])
    );
    for name in ["casc_grep", "casc_db2", "casc_extract"] {
        assert!(tools.iter().any(|tool| tool["name"] == name));
    }
    assert_eq!(records[4]["error"]["code"], -32601);
    assert_eq!(records[5]["error"]["code"], -32602);
    assert_eq!(records[6]["error"]["code"], -32600);
    assert_eq!(records[7]["error"]["code"], -32602);
    assert_eq!(records[8]["error"]["code"], -32602);
}

#[test]
fn unverified_find_needs_no_open_storage() {
    let temp = tempfile::tempdir().unwrap();
    let list = temp.path().join("list.csv");
    std::fs::write(
        &list,
        "1;interface/mainline/a.lua\n2;interface/classic/b.lua\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_wow-casc"))
        .args([
            "find",
            "--storage",
            temp.path().to_str().unwrap(),
            "--no-daemon",
            "--mask",
            "*.lua",
            "--branch",
            "retail",
            "--listfile",
            list.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["returned"], 1);
    assert_eq!(value["files"][0]["fileDataId"], 1);
}

#[test]
fn products_reads_installed_codes_versions_and_locales() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir(temp.path().join("Data")).unwrap();
    std::fs::write(temp.path().join(".build.info"),
        "Product!STRING:0|Version!STRING:0|Tags!STRING:0\nwowf|12.0.1.71619|Windows enUS zhCN\nwow_classic|5.5.0.12345|Windows zhTW\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_wow-casc"))
        .args([
            "products",
            "--storage",
            temp.path().to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["products"][0]["product"], "wowf");
    assert_eq!(value["products"][0]["buildNumber"], 71619);
    assert_eq!(
        value["products"][0]["locales"],
        serde_json::json!(["enUS", "zhCN"])
    );
    assert_eq!(value["products"][1]["product"], "wow_classic");
    assert_eq!(value["products"][1]["locales"], serde_json::json!(["zhTW"]));
}

#[test]
fn offline_find_uses_user_cache_and_reports_missing_cache() {
    let temp = tempfile::tempdir().unwrap();
    let cache_home = temp.path().join("cache");
    std::fs::create_dir_all(cache_home.join("wow-casc")).unwrap();
    let command = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_wow-casc"));
        command
            .current_dir(temp.path())
            .env("LOCALAPPDATA", &cache_home)
            .env("XDG_CACHE_HOME", &cache_home)
            .args([
                "find",
                "--no-daemon",
                "--offline",
                "--storage",
                temp.path().to_str().unwrap(),
                "--mask",
                "*.lua",
                "--json",
            ]);
        command
    };
    let missing = command().output().unwrap();
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("offline"));
    std::fs::write(
        cache_home.join("wow-casc/community-listfile.csv"),
        "1;interface/test.lua\n".repeat(60),
    )
    .unwrap();
    let cached = command().output().unwrap();
    assert!(
        cached.status.success(),
        "{}",
        String::from_utf8_lossy(&cached.stderr)
    );
    let result: serde_json::Value = serde_json::from_slice(&cached.stdout).unwrap();
    assert_eq!(result["returned"], 60);
    assert_eq!(result["listfile"]["source"], "auto-downloaded");
    let explicit = command()
        .args([
            "--listfile",
            temp.path().join("missing.csv").to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!explicit.status.success());
    assert!(String::from_utf8_lossy(&explicit.stderr).contains("listfile not found"));
}

#[test]
fn known_product_branch_conflicts_are_rejected_before_storage_open() {
    let temp = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_wow-casc"))
        .args([
            "find",
            "--no-daemon",
            "--offline",
            "--storage",
            temp.path().to_str().unwrap(),
            "--product",
            "wow",
            "--branch",
            "forever",
            "--mask",
            "*.lua",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("conflicts"));
}
