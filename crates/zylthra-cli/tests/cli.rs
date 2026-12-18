use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_zylthra")
}

#[test]
fn cli_templates_and_validate_examples() {
    let out = Command::new(bin()).arg("templates").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("SaaS Support Tickets"));

    let val = Command::new(bin())
        .args([
            "validate",
            "../../examples/schemas/saas_support_tickets.yaml",
        ])
        .output()
        .unwrap();
    assert!(val.status.success());
    assert!(String::from_utf8_lossy(&val.stdout).contains("VALID:"));

    let bad = Command::new(bin())
        .args(["validate", "does_not_exist.yaml"])
        .output()
        .unwrap();
    assert!(!bad.status.success());
}

#[test]
fn cli_migrate_v2_converts_legacy_json_and_strips_api_key() {
    let dir = tempfile::tempdir().unwrap();
    let in_path = dir.path().join("legacy.json");
    let out_path = dir.path().join("migrated.yaml");
    let out_named = dir.path().join("migrated_named.yaml");
    std::fs::write(
        &in_path,
        r#"{"api_key":"zpka_SECRET","description":"Legacy","rows":10,"columns":[{"name":"dept","prompt":"Dept","dtype":"category","categories":"A,B"}]}"#,
    )
    .unwrap();

    let res = Command::new(bin())
        .args([
            "migrate-v2",
            in_path.to_str().unwrap(),
            "-o",
            out_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(res.status.success());
    let yaml = std::fs::read_to_string(&out_path).unwrap();
    assert!(!yaml.contains("zpka_"));

    let res2 = Command::new(bin())
        .args([
            "migrate-v2",
            in_path.to_str().unwrap(),
            "-o",
            out_named.to_str().unwrap(),
            "--name",
            "Custom Named",
        ])
        .output()
        .unwrap();
    assert!(res2.status.success());
    let yaml2 = std::fs::read_to_string(&out_named).unwrap();
    assert!(yaml2.contains("Custom Named"));
}

#[test]
fn cli_generate_infers_format_and_rejects_bad_flags() {
    let dir = tempfile::tempdir().unwrap();
    let schema = "../../examples/schemas/saas_support_tickets.yaml";

    for ext in ["csv", "jsonl", "json", "sql", "sqlite"] {
        let out_file = dir.path().join(format!("sample.{ext}"));
        let res = Command::new(bin())
            .args([
                "generate",
                schema,
                "-o",
                out_file.to_str().unwrap(),
                "-n",
                "10",
                "-s",
                "7",
                "--quiet",
            ])
            .output()
            .unwrap();
        assert!(res.status.success(), "failed for ext {ext}");
        assert!(out_file.exists());
    }

    // Quality report + checkpoint-dir note on offline + --model override
    let out_csv = dir.path().join("rep.csv");
    let q_json = dir.path().join("quality.json");
    let ckpt = dir.path().join("ckpt");
    let res = Command::new(bin())
        .args([
            "generate",
            schema,
            "-o",
            out_csv.to_str().unwrap(),
            "-n",
            "5",
            "--checkpoint-dir",
            ckpt.to_str().unwrap(),
            "--quality-report",
            q_json.to_str().unwrap(),
            "--model",
            "custom-model",
            "--format",
            "csv",
        ])
        .output()
        .unwrap();
    assert!(res.status.success());
    assert!(q_json.exists());

    // Error cases
    assert!(!Command::new(bin())
        .args([
            "generate",
            schema,
            "-o",
            dir.path().join("x.csv").to_str().unwrap(),
            "-n",
            "0"
        ])
        .output()
        .unwrap()
        .status
        .success());
    assert!(!Command::new(bin())
        .args([
            "generate",
            schema,
            "-o",
            dir.path().join("x.csv").to_str().unwrap(),
            "--provider",
            "bogus"
        ])
        .output()
        .unwrap()
        .status
        .success());
    assert!(!Command::new(bin())
        .args([
            "generate",
            schema,
            "-o",
            dir.path().join("x.parquet").to_str().unwrap()
        ])
        .output()
        .unwrap()
        .status
        .success());
    assert!(!Command::new(bin())
        .args([
            "generate",
            schema,
            "-o",
            dir.path().join("noext").to_str().unwrap()
        ])
        .output()
        .unwrap()
        .status
        .success());
}
