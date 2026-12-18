use std::process::Command;

fn cli_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_zylthra"))
}

#[test]
fn cli_templates_and_validate_examples() {
    let out = cli_bin().arg("templates").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("SaaS Support Tickets"));

    for rel in [
        "../../examples/schemas/saas_support_tickets.yaml",
        "../../examples/schemas/ecommerce_orders.yaml",
    ] {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
        let v = cli_bin().arg("validate").arg(&p).output().unwrap();
        assert!(
            v.status.success(),
            "validate failed for {}: {}",
            rel,
            String::from_utf8_lossy(&v.stderr)
        );
    }
}

#[test]
fn cli_generate_infers_format_and_rejects_bad_flags() {
    let dir = tempfile::tempdir().unwrap();
    let schema = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/schemas/ecommerce_orders.yaml");

    // Format inferred as JSONL from .jsonl extension
    let jsonl_out = dir.path().join("orders.jsonl");
    let gen = cli_bin()
        .args(["generate"])
        .arg(&schema)
        .args(["--output"])
        .arg(&jsonl_out)
        .args(["--rows", "5", "--seed", "42"])
        .output()
        .unwrap();
    assert!(
        gen.status.success(),
        "generate failed: {}",
        String::from_utf8_lossy(&gen.stderr)
    );
    let content = std::fs::read_to_string(&jsonl_out).unwrap();
    assert_eq!(content.lines().count(), 5);
    for line in content.lines() {
        let _: serde_json::Value = serde_json::from_str(line).unwrap();
    }

    // Rejects unknown provider even on offline schema
    let bad_prov = cli_bin()
        .args(["generate"])
        .arg(&schema)
        .args(["--output"])
        .arg(dir.path().join("bad.csv"))
        .args(["--rows", "3", "--provider", "totally_bogus"])
        .output()
        .unwrap();
    assert!(!bad_prov.status.success());

    // Rejects --rows 0
    let zero_rows = cli_bin()
        .args(["generate"])
        .arg(&schema)
        .args(["--output"])
        .arg(dir.path().join("zero.csv"))
        .args(["--rows", "0"])
        .output()
        .unwrap();
    assert!(!zero_rows.status.success());
}

#[test]
fn cli_migrate_v2_converts_legacy_json_and_strips_api_key() {
    let dir = tempfile::tempdir().unwrap();
    let legacy_in = dir.path().join("legacy_hr.json");
    let yaml_out = dir.path().join("migrated_hr.yaml");
    std::fs::write(
        &legacy_in,
        r#"{
            "api_key": "sk-legacy-secret-do-not-keep",
            "data_description": "Employee directory",
            "columns": [
                {"name": "department", "prompt": "Corporate department name", "dtype": "string"},
                {"name": "salary", "prompt": "Annual salary in USD", "dtype": "float"}
            ]
        }"#,
    )
    .unwrap();

    let mig = cli_bin()
        .args(["migrate-v2"])
        .arg(&legacy_in)
        .args(["--output"])
        .arg(&yaml_out)
        .output()
        .unwrap();
    assert!(
        mig.status.success(),
        "migrate-v2 failed: {}",
        String::from_utf8_lossy(&mig.stderr)
    );

    let yaml = std::fs::read_to_string(&yaml_out).unwrap();
    assert!(yaml.contains("department"));
    assert!(!yaml.contains("sk-legacy-secret-do-not-keep"));

    // Verify migrated YAML passes `zylthra validate`
    let val = cli_bin().arg("validate").arg(&yaml_out).output().unwrap();
    assert!(
        val.status.success(),
        "migrated YAML failed validation: {}",
        String::from_utf8_lossy(&val.stderr)
    );
}
