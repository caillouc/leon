//! Leon's two helper entry points, without a coding CLI or a running app.

use std::process::Command;

#[test]
fn the_holder_records_a_bridge_failure_in_the_right_conversation() {
    let dir = tempfile::tempdir().unwrap();
    let run = dir.path().join("run with spaces");
    let exe = env!("CARGO_BIN_EXE_leon");
    // The bridge is a short-lived child with a predictable failure. No
    // listener exists in this temporary directory.
    let output = Command::new(exe)
        .current_dir(dir.path())
        .arg("hold")
        .arg(&run)
        .args(["--", exe, "mcp"])
        .env("LEON_SESSION", "42")
        .env("LEON_SOCKET", dir.path().join("missing.sock"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"");
    assert_eq!(std::fs::read_to_string(run.join("exit")).unwrap(), "1");
    assert_eq!(std::fs::read(run.join("out")).unwrap(), b"");
    let error = std::fs::read_to_string(run.join("err")).unwrap();
    assert!(error.contains("conversation 42"), "{error}");
    assert!(error.contains("missing.sock"), "{error}");
    assert!(!run.join("sock").exists());
}
