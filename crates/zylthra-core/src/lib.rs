pub mod error;
pub mod export;
pub mod generators;
pub mod pipeline;
pub mod providers;
pub mod quality;
pub mod schema;
pub mod secrets;
pub mod storage;

#[cfg(test)]
mod coverage_tests;

#[cfg(test)]
mod tests {
    use crate::{export, generators, pipeline, providers, schema, secrets};
    use std::collections::HashMap;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use crate::export::{
        export_dataset, neutralize_csv_cell, sanitize_filename, ExportFormat, ExportOptions,
    };
    use crate::generators::{computed, pattern};
    use crate::pipeline::{generate_hybrid, generate_offline};
    use crate::providers::{
        built_in_providers, estimate_preflight, validate_endpoint_url, ExecutionMode,
        ProviderConfig, ProviderKind,
    };
    use crate::schema::{
        migrate_v2_config_json, starter_templates, CellValue, ColumnConstraints, ColumnDtype,
        ColumnSpec, DatasetSchema, GeneratorSpec, SchemaDefaults, SchemaMetadata, TableSpec,
    };
    use crate::secrets::{assert_no_secrets_in_text, SecretString};
    use crate::storage::ProjectStore;

    #[test]
    fn starter_templates_validate_and_generate_deterministically() {
        for tmpl in starter_templates() {
            tmpl.validate().expect("starter template must validate");
            let a = generate_offline(&tmpl, 25, 42).expect("offline run A");
            let b = generate_offline(&tmpl, 25, 42).expect("offline run B");
            assert_eq!(a.rows.len(), 25);
            assert_eq!(a.rows, b.rows, "seeded runs must be 100% deterministic");
            assert_eq!(a.quality.total_rows, 25);
        }
    }

    #[test]
    fn rejects_cyclic_dependencies() {
        let schema = DatasetSchema {
            schema_version: "3.0".into(),
            metadata: SchemaMetadata {
                name: "Cycle".into(),
                description: String::new(),
                locale: "en_US".into(),
                tags: vec![],
            },
            defaults: SchemaDefaults::default(),
            tables: vec![TableSpec {
                name: "t".into(),
                primary_key: vec![],
                columns: vec![
                    ColumnSpec {
                        name: "a".into(),
                        dtype: ColumnDtype::Float,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: String::new(),
                        depends_on: vec!["b".into()],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Computed {
                            expression: "b + 1".into(),
                        },
                    },
                    ColumnSpec {
                        name: "b".into(),
                        dtype: ColumnDtype::Float,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: String::new(),
                        depends_on: vec!["a".into()],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Computed {
                            expression: "a + 1".into(),
                        },
                    },
                ],
            }],
        };
        assert!(schema.validate().is_err());
    }

    #[test]
    fn pattern_synthesizer_bounds_and_safety() {
        let mut rng = ChaCha8Rng::seed_from_u64(7);
        let s = pattern::generate_from_pattern("[A-Z]{2}-[0-9]{4}", &mut rng).unwrap();
        assert_eq!(s.len(), 7);
        assert_eq!(&s[2..3], "-");
        // Quantifier above 32 must be rejected
        assert!(pattern::validate_pattern("a{100}").is_err());
        // Lookarounds & backreferences must be rejected
        assert!(pattern::validate_pattern("(?=abc)a").is_err());
        assert!(pattern::validate_pattern("(a)\\1").is_err());
    }

    #[test]
    fn computed_expression_sandbox_blocks_unsafe_calls() {
        let mut row = HashMap::new();
        row.insert("price".into(), CellValue::Float(19.99));
        row.insert("qty".into(), CellValue::Int(3));
        let res = computed::eval_expression("round(price * qty, 2)", &row).unwrap();
        assert_eq!(res, CellValue::Float(59.97));

        assert!(computed::validate_expression("system('rm -rf /')").is_err());
        assert!(computed::validate_expression("obj.attr").is_err());
    }

    #[test]
    fn network_policy_enforces_airgap_and_https() {
        assert!(
            validate_endpoint_url("https://api.openai.com/v1", ExecutionMode::AirGapped).is_err()
        );
        assert!(validate_endpoint_url("http://127.0.0.1:11434", ExecutionMode::AirGapped).is_err());
        assert!(validate_endpoint_url("http://127.0.0.1:11434", ExecutionMode::LocalOnly).is_ok());
        assert!(
            validate_endpoint_url("https://api.openai.com/v1", ExecutionMode::LocalOnly).is_err()
        );
        assert!(
            validate_endpoint_url("http://api.openai.com/v1", ExecutionMode::CloudEnabled).is_err()
        );
        assert!(validate_endpoint_url(
            "https://169.254.169.254/latest",
            ExecutionMode::CloudEnabled
        )
        .is_err());
        assert!(
            validate_endpoint_url("https://api.openai.com/v1", ExecutionMode::CloudEnabled).is_ok()
        );
    }

    #[test]
    fn csv_formula_neutralization_and_filename_sanitization() {
        assert_eq!(
            neutralize_csv_cell(&CellValue::String("=SUM(A1:A5)".into())),
            "'=SUM(A1:A5)"
        );
        assert_eq!(
            neutralize_csv_cell(&CellValue::String("-42.50".into())),
            "-42.50"
        );
        assert_eq!(
            neutralize_csv_cell(&CellValue::String("-cmd|'/c calc'!A0".into())),
            "'-cmd|'/c calc'!A0"
        );
        assert_eq!(sanitize_filename("../../evil.csv").unwrap(), "evil.csv");
        assert!(sanitize_filename("CON.csv").is_err());
    }

    #[test]
    fn secret_redaction_and_zero_secret_guard() {
        let s = SecretString::new("sk-proj-supersecret");
        assert_eq!(format!("{s}"), "***REDACTED***");
        assert_eq!(format!("{s:?}"), "SecretString(***REDACTED***)");
        assert!(assert_no_secrets_in_text("api_key: foo").is_err());
        assert!(assert_no_secrets_in_text("zpka_123456").is_err());
        assert!(assert_no_secrets_in_text("schema_version: '3.0'").is_ok());
    }

    #[test]
    fn v2_config_migration_strips_api_key_and_preserves_part_columns() {
        let legacy = r#"{
            "api_key": "zpka_SECRET_SHOULD_VANISH",
            "description": "Legacy HR records",
            "rows": 20,
            "include_id": true,
            "columns": [
                {"name": "department", "prompt": "Department name", "dtype": "category", "categories": "Eng, Ops, Sales"},
                {"name": "sku", "prompt": "SKU", "dtype": "string", "regex": "[A-Z]{2}-[0-9]{3}"}
            ]
        }"#;
        let migrated = migrate_v2_config_json("HR Export", legacy).unwrap();
        let yaml = migrated.to_yaml().unwrap();
        assert!(!yaml.contains("zpka_"));
        let out = generate_offline(&migrated, 10, 99).unwrap();
        assert!(out.columns.contains(&"department".to_string()));
    }

    #[test]
    fn multi_format_atomic_exports_and_sqlite_store() {
        let tmpl = &starter_templates()[0];
        let out = generate_offline(tmpl, 15, 42).unwrap();
        let tmp = tempfile::tempdir().unwrap();

        for (ext, fmt) in [
            ("out.csv", ExportFormat::Csv),
            ("out.jsonl", ExportFormat::Jsonl),
            ("out.json", ExportFormat::Json),
            ("out.sql", ExportFormat::Sql),
            ("out.sqlite", ExportFormat::Sqlite),
        ] {
            let p = tmp.path().join(ext);
            let bytes = export_dataset(
                &p,
                &out.columns,
                &out.rows,
                &ExportOptions {
                    format: fmt,
                    table_name: "support_tickets".into(),
                    neutralize_csv_formulas: true,
                },
            )
            .unwrap();
            assert!(bytes > 0);
            assert!(p.exists());
        }

        let store = ProjectStore::open_at(tmp.path().join("store.sqlite")).unwrap();
        store.save_project("p1", tmpl).unwrap();
        assert_eq!(store.list_projects().unwrap().len(), 1);
        let loaded = store.load_project("p1").unwrap();
        assert_eq!(loaded.metadata.name, tmpl.metadata.name);
        store.delete_project("p1").unwrap();
        assert!(store.list_projects().unwrap().is_empty());
    }

    #[tokio::test]
    async fn hybrid_llm_generation_with_wiremock_and_checkpoint_resume() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "choices": [{
                    "message": {
                        "content": "{\"rows\":[{\"review_text\":\"Solid tactile switches and zero flex.\"},{\"review_text\":\"Compact USB-C dock ran cool all week.\"},{\"review_text\":\"Crisp color accuracy out of the box.\"}]}"
                    }
                }]
            })))
            .mount(&server)
            .await;

        let hybrid_schema = starter_templates()
            .into_iter()
            .find(|s| s.has_llm_columns())
            .unwrap();

        let provider = ProviderConfig {
            id: "mock-local".into(),
            label: "Mock Local".into(),
            kind: ProviderKind::OpenAiCompat,
            base_url: format!("{}/v1", server.uri()),
            model: "test-model".into(),
            is_local: true,
            max_concurrency: 1,
            input_cost_per_1m: 0.0,
            output_cost_per_1m: 0.0,
        };

        let est = estimate_preflight(&hybrid_schema, 3, &built_in_providers()[3]).unwrap();
        assert_eq!(est.llm_columns, 1);

        let ckpt = tempfile::tempdir().unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let out = generate_hybrid(
            &hybrid_schema,
            3,
            77,
            &provider,
            None,
            ExecutionMode::LocalOnly,
            cancel.clone(),
            Some(ckpt.path()),
            |_| {},
        )
        .await
        .unwrap();

        assert_eq!(out.rows.len(), 3);
        assert!(ckpt.path().join("manifest.json").exists());
        assert!(ckpt.path().join("chunk_000000.jsonl").exists());

        // Resume from checkpoint without needing another HTTP call
        let resumed = generate_hybrid(
            &hybrid_schema,
            3,
            77,
            &provider,
            None,
            ExecutionMode::LocalOnly,
            cancel,
            Some(ckpt.path()),
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(resumed.rows.len(), 3);
        assert_eq!(
            out.rows, resumed.rows,
            "resumed rows must preserve exact schema column order and values"
        );
    }

    #[test]
    fn export_contents_parsed_across_all_formats() {
        let dir = tempfile::tempdir().unwrap();
        let schema = starter_templates()[0].clone();
        let out = pipeline::generate_offline(&schema, 8, 42).unwrap();

        // CSV parse check
        let csv_path = dir.path().join("out.csv");
        export::export_dataset(
            &csv_path,
            &out.columns,
            &out.rows,
            &export::ExportOptions {
                format: export::ExportFormat::Csv,
                table_name: "tickets".into(),
                neutralize_csv_formulas: true,
            },
        )
        .unwrap();
        let mut rdr = csv::Reader::from_path(&csv_path).unwrap();
        assert_eq!(rdr.headers().unwrap().len(), out.columns.len());
        assert_eq!(rdr.records().count(), 8);

        // JSONL parse check
        let jsonl_path = dir.path().join("out.jsonl");
        export::export_dataset(
            &jsonl_path,
            &out.columns,
            &out.rows,
            &export::ExportOptions {
                format: export::ExportFormat::Jsonl,
                table_name: "tickets".into(),
                neutralize_csv_formulas: true,
            },
        )
        .unwrap();
        let lines: Vec<serde_json::Value> = std::fs::read_to_string(&jsonl_path)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 8);

        // SQLite native type check
        let sqlite_path = dir.path().join("out.sqlite");
        export::export_dataset(
            &sqlite_path,
            &out.columns,
            &out.rows,
            &export::ExportOptions {
                format: export::ExportFormat::Sqlite,
                table_name: "tickets".into(),
                neutralize_csv_formulas: true,
            },
        )
        .unwrap();
        let conn = rusqlite::Connection::open(&sqlite_path).unwrap();
        let cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM \"tickets\"", [], |r| r.get(0))
            .unwrap();
        assert_eq!(cnt, 8);
    }

    #[test]
    fn hardened_ssrf_pattern_and_computed_edge_cases() {
        use std::collections::HashMap;
        // IPv6-mapped IPv4 metadata SSRF & CGNAT & userinfo & scheme
        assert!(providers::validate_endpoint_url(
            "https://[::ffff:169.254.169.254]/latest",
            providers::ExecutionMode::CloudEnabled
        )
        .is_err());
        assert!(providers::validate_endpoint_url(
            "https://100.100.100.200/latest",
            providers::ExecutionMode::CloudEnabled
        )
        .is_err());
        assert!(providers::validate_endpoint_url(
            "https://user:pass@api.openai.com/v1",
            providers::ExecutionMode::CloudEnabled
        )
        .is_err());
        assert!(providers::validate_endpoint_url(
            "file://localhost/etc/passwd",
            providers::ExecutionMode::LocalOnly
        )
        .is_err());
        assert_eq!(
            providers::ExecutionMode::default(),
            providers::ExecutionMode::AirGapped
        );

        // Pattern exponential DoS & negated class rejection
        assert!(generators::pattern::validate_pattern("((((a{32}){32}){32}){32})").is_err());
        assert!(generators::pattern::validate_pattern("[^0-9]").is_err());
        assert!(generators::pattern::validate_pattern(r"[\d]{4}").is_ok());

        // Computed null propagation, equality vs relational precedence, safe clamp, leading underscore
        let mut row = HashMap::new();
        row.insert("_x".to_string(), schema::CellValue::Null);
        assert_eq!(
            generators::computed::eval_expression("round(_x, 2)", &row).unwrap(),
            schema::CellValue::Null
        );
        assert_eq!(
            generators::computed::eval_expression("_x == ''", &row).unwrap(),
            schema::CellValue::Bool(false)
        );
        assert_eq!(
            generators::computed::eval_expression("false == 1 > 2", &row).unwrap(),
            schema::CellValue::Bool(true)
        );
        assert!(generators::computed::eval_expression("clamp(5, 10, 2)", &row).is_err());
        assert!(generators::computed::eval_expression("clamp(5, 10)", &row).is_err());

        // Expanded secret guard
        assert!(secrets::assert_no_secrets_in_text("sk-or-v1-abc1234567890").is_err());
        assert!(secrets::assert_no_secrets_in_text("Bearer eyJhbGciOi...").is_err());
        assert!(secrets::assert_no_secrets_in_text("x-api-key: secret").is_err());

        // CSV leading newline neutralization
        assert!(
            export::neutralize_csv_cell(&schema::CellValue::String("\n=CMD()".to_string()))
                .starts_with('\'')
        );

        // Leading-dot filename sanitization & reserved OS names
        assert_eq!(export::sanitize_filename(".bashrc").unwrap(), "bashrc");
        assert!(export::sanitize_filename("...").is_err());
        assert!(export::sanitize_filename(".CON").is_err());

        // IPv6 NAT64 / 6to4 / Teredo / SIIT / site-local SSRF blocks
        for blocked in [
            "https://[64:ff9b:1::1]/v1",
            "https://[::ffff:0:127.0.0.1]/v1",
            "https://[2002:7f00:1::1]/v1",
            "https://[2001:0::1]/v1",
            "https://[fec0::1]/v1",
        ] {
            assert!(
                providers::validate_endpoint_url(blocked, ExecutionMode::CloudEnabled).is_err(),
                "expected {blocked} to be blocked"
            );
        }

        // SQLite affinity skips leading CellValue::Null
        let tmp = tempfile::tempdir().unwrap();
        let db_out = tmp.path().join("null_first.sqlite");
        let cols = vec!["id".to_string(), "score".to_string()];
        let rows = vec![
            vec![
                ("id".to_string(), schema::CellValue::Null),
                ("score".to_string(), schema::CellValue::Null),
            ],
            vec![
                ("id".to_string(), schema::CellValue::Int(42)),
                ("score".to_string(), schema::CellValue::Float(9.5)),
            ],
        ];
        export::export_dataset(
            &db_out,
            &cols,
            &rows,
            &export::ExportOptions {
                format: export::ExportFormat::Sqlite,
                table_name: "metrics".into(),
                neutralize_csv_formulas: true,
            },
        )
        .unwrap();
        let conn = rusqlite::Connection::open(&db_out).unwrap();
        let mut stmt = conn.prepare("PRAGMA table_info(metrics)").unwrap();
        let types: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(2))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(types, vec!["INTEGER", "REAL"]);
    }
}
