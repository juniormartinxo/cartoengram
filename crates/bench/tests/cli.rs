use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cartoengram-bench"))
}

#[test]
fn help_lists_flags() {
    let out = bin().arg("--help").output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("--repos") && s.contains("--json") && s.contains("--out"));
}

#[test]
fn missing_gitnexus_bin_is_actionable_error() {
    // aponta bins inexistentes e restringe a 1 repo qualquer via --repos d3
    let out = bin()
        .args([
            "--only",
            "gitnexus",
            "--gitnexus-bin",
            "/nao/existe/gitnexus",
            "--repos",
            "d3",
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.to_lowercase().contains("gitnexus") || err.contains("/nao/existe"));
}
