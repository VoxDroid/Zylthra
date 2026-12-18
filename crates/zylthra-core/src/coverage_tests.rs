use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::error::ZylthraError;
use crate::export::{
    export_dataset, neutralize_csv_cell, safe_export_path, sanitize_filename,
    write_bytes_atomic_private, ExportFormat, ExportOptions,
};
use crate::generators::{computed, deterministic, pattern, statistical};
use crate::pipeline::{generate_hybrid, generate_offline};
use crate::providers::{
    built_in_providers, detect_local_runtimes, detect_local_runtimes_at, estimate_preflight,
    generate_llm_batch, is_loopback_host, render_prompt_template, validate_endpoint_dns,
    validate_endpoint_url, ExecutionMode, ProviderConfig, ProviderKind,
};
use crate::quality::profile_dataset;
use crate::schema::{
    migrate_v2_config_json, starter_templates, CellValue, ColumnConstraints, ColumnDtype,
    ColumnSpec, DatasetSchema, DistributionSpec, GeneratorSpec, SchemaDefaults, SchemaMetadata,
    SemanticField, TableSpec,
};
use crate::secrets::{
    assert_no_secrets_in_text, resolve_api_key, validate_provider_id, SecretString,
};
use crate::storage::{ProjectStore, RunHistoryRecord};

fn col(name: &str, dtype: ColumnDtype, generator: GeneratorSpec) -> ColumnSpec {
    ColumnSpec {
        name: name.into(),
        dtype,
        nullable: false,
        null_rate: 0.0,
        unique: false,
        description: String::new(),
        depends_on: vec![],
        constraints: ColumnConstraints::default(),
        generator,
    }
}

fn schema_with(cols: Vec<ColumnSpec>) -> DatasetSchema {
    DatasetSchema {
        schema_version: "3.0".into(),
        metadata: SchemaMetadata {
            name: "Test".into(),
            description: "Desc".into(),
            locale: "en_US".into(),
            tags: vec![],
        },
        defaults: SchemaDefaults::default(),
        tables: vec![TableSpec {
            name: "t".into(),
            primary_key: vec![],
            columns: cols,
        }],
    }
}

#[test]
fn deterministic_all_fields_and_sequence_modes() {
    let mut rng = ChaCha8Rng::seed_from_u64(1);
    let fields = [
        SemanticField::FirstName,
        SemanticField::LastName,
        SemanticField::FullName,
        SemanticField::Email,
        SemanticField::Phone,
        SemanticField::Company,
        SemanticField::JobTitle,
        SemanticField::Country,
        SemanticField::City,
        SemanticField::StreetAddress,
        SemanticField::Ipv4,
        SemanticField::Url,
        SemanticField::CurrencyCode,
        SemanticField::Iban,
        SemanticField::Sku,
    ];
    for f in fields {
        for _ in 0..8 {
            let v = deterministic::generate_semantic(f, &mut rng);
            assert!(!v.as_display_string().is_empty());
        }
    }
    assert_eq!(
        deterministic::generate_sequence(0, -5, 1, Some("N"), 5),
        CellValue::String("N-0005".into())
    );
    assert_eq!(
        deterministic::generate_sequence(1, 5, 2, Some("P"), 0),
        CellValue::String("P7".into())
    );
    assert_eq!(
        deterministic::generate_sequence(0, 5, 1, None, 4),
        CellValue::String("0005".into())
    );
    assert_eq!(
        deterministic::generate_sequence(0, 5, 1, None, 0),
        CellValue::Int(5)
    );
    let u = deterministic::generate_uuid(&mut rng).as_display_string();
    assert_eq!(u.len(), 36);
}

#[test]
fn statistical_all_distributions_and_error_paths() {
    let mut rng = ChaCha8Rng::seed_from_u64(2);
    let c = ColumnConstraints {
        min: Some(1.0),
        max: Some(10.0),
    };
    let none_c = ColumnConstraints::default();

    // Valid distributions
    assert!(statistical::generate_statistical(
        &DistributionSpec::Uniform { min: 5.0, max: 5.0 },
        ColumnDtype::Float,
        &c,
        Some(2),
        &mut rng
    )
    .is_ok());
    assert!(statistical::generate_statistical(
        &DistributionSpec::Uniform {
            min: 0.0,
            max: 20.0
        },
        ColumnDtype::Integer,
        &c,
        None,
        &mut rng
    )
    .is_ok());
    assert!(statistical::generate_statistical(
        &DistributionSpec::Normal {
            mean: 5.0,
            std_dev: 2.0
        },
        ColumnDtype::Float,
        &none_c,
        None,
        &mut rng
    )
    .is_ok());
    assert!(statistical::generate_statistical(
        &DistributionSpec::Lognormal {
            mean: 1.0,
            sigma: 0.5
        },
        ColumnDtype::Float,
        &c,
        Some(2),
        &mut rng
    )
    .is_ok());
    assert!(statistical::generate_statistical(
        &DistributionSpec::Exponential { lambda: 1.0 },
        ColumnDtype::Float,
        &c,
        Some(3),
        &mut rng
    )
    .is_ok());
    assert!(statistical::generate_statistical(
        &DistributionSpec::Poisson { lambda: 3.0 },
        ColumnDtype::Integer,
        &c,
        None,
        &mut rng
    )
    .is_ok());
    assert!(statistical::generate_statistical(
        &DistributionSpec::WeightedChoice {
            choices: vec!["a".into(), "b".into()],
            weights: vec![]
        },
        ColumnDtype::Category,
        &none_c,
        None,
        &mut rng
    )
    .is_ok());
    assert!(statistical::generate_statistical(
        &DistributionSpec::WeightedChoice {
            choices: vec!["a".into(), "b".into()],
            weights: vec![1.0, 2.0]
        },
        ColumnDtype::Category,
        &none_c,
        None,
        &mut rng
    )
    .is_ok());
    assert!(statistical::generate_statistical(
        &DistributionSpec::BooleanRate {
            true_probability: 0.5
        },
        ColumnDtype::Boolean,
        &none_c,
        None,
        &mut rng
    )
    .is_ok());
    assert!(statistical::generate_statistical(
        &DistributionSpec::DateRange {
            start: "2026-01-01".into(),
            end: "2026-01-01".into()
        },
        ColumnDtype::Date,
        &none_c,
        None,
        &mut rng
    )
    .is_ok());
    assert!(statistical::generate_statistical(
        &DistributionSpec::DateRange {
            start: "2026-01-01".into(),
            end: "2026-01-10".into()
        },
        ColumnDtype::Date,
        &none_c,
        None,
        &mut rng
    )
    .is_ok());
    assert!(statistical::generate_statistical(
        &DistributionSpec::DatetimeRange {
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T00:00:00Z".into()
        },
        ColumnDtype::Datetime,
        &none_c,
        None,
        &mut rng
    )
    .is_ok());
    assert!(statistical::generate_statistical(
        &DistributionSpec::DatetimeRange {
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-02T00:00:00Z".into()
        },
        ColumnDtype::Datetime,
        &none_c,
        None,
        &mut rng
    )
    .is_ok());

    // Error paths
    assert!(statistical::generate_statistical(
        &DistributionSpec::Uniform {
            min: 10.0,
            max: 1.0
        },
        ColumnDtype::Float,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
    assert!(statistical::generate_statistical(
        &DistributionSpec::Normal {
            mean: 0.0,
            std_dev: -1.0
        },
        ColumnDtype::Float,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
    assert!(statistical::generate_statistical(
        &DistributionSpec::Lognormal {
            mean: 0.0,
            sigma: 0.0
        },
        ColumnDtype::Float,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
    assert!(statistical::generate_statistical(
        &DistributionSpec::Exponential { lambda: 0.0 },
        ColumnDtype::Float,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
    assert!(statistical::generate_statistical(
        &DistributionSpec::Poisson { lambda: -2.0 },
        ColumnDtype::Integer,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
    assert!(statistical::generate_statistical(
        &DistributionSpec::WeightedChoice {
            choices: vec![],
            weights: vec![]
        },
        ColumnDtype::Category,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
    assert!(statistical::generate_statistical(
        &DistributionSpec::WeightedChoice {
            choices: vec!["a".into(), "b".into()],
            weights: vec![1.0]
        },
        ColumnDtype::Category,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
    assert!(statistical::generate_statistical(
        &DistributionSpec::WeightedChoice {
            choices: vec!["a".into()],
            weights: vec![0.0]
        },
        ColumnDtype::Category,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
    assert!(statistical::generate_statistical(
        &DistributionSpec::BooleanRate {
            true_probability: f64::NAN
        },
        ColumnDtype::Boolean,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
    assert!(statistical::generate_statistical(
        &DistributionSpec::DateRange {
            start: "bad".into(),
            end: "2026-01-01".into()
        },
        ColumnDtype::Date,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
    assert!(statistical::generate_statistical(
        &DistributionSpec::DateRange {
            start: "2026-01-01".into(),
            end: "bad".into()
        },
        ColumnDtype::Date,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
    assert!(statistical::generate_statistical(
        &DistributionSpec::DateRange {
            start: "2026-02-01".into(),
            end: "2026-01-01".into()
        },
        ColumnDtype::Date,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
    assert!(statistical::generate_statistical(
        &DistributionSpec::DatetimeRange {
            start: "bad".into(),
            end: "2026-01-01T00:00:00Z".into()
        },
        ColumnDtype::Datetime,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
    assert!(statistical::generate_statistical(
        &DistributionSpec::DatetimeRange {
            start: "2026-01-01T00:00:00Z".into(),
            end: "bad".into()
        },
        ColumnDtype::Datetime,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
    assert!(statistical::generate_statistical(
        &DistributionSpec::DatetimeRange {
            start: "2026-02-01T00:00:00Z".into(),
            end: "2026-01-01T00:00:00Z".into()
        },
        ColumnDtype::Datetime,
        &none_c,
        None,
        &mut rng
    )
    .is_err());
}

#[test]
fn pattern_comprehensive_coverage() {
    let mut rng = ChaCha8Rng::seed_from_u64(3);
    for pat in [
        r"^(?:ab|cd)\d\w\s\-\.$",
        r"[\d\w\s\-a-f]",
        r"a?b*c+d{2}e{1,}f{1,3}",
    ] {
        assert!(pattern::generate_from_pattern(pat, &mut rng).is_ok());
    }
    for bad in [
        "",
        &"a".repeat(600),
        "abc)",
        "((((((((((a))))))))))",
        "(abc",
        "(?abc)",
        "\\",
        "*a",
        "[z-a]",
        "[\x20-\u{0200}]",
        "[abc",
        "[]",
        "a{abc}",
        "a{1,abc}",
        "a{1,2",
        "a{5,2}",
    ] {
        assert!(
            pattern::validate_pattern(bad).is_err(),
            "expected err for {bad}"
        );
    }
}

#[test]
fn computed_comprehensive_coverage() {
    let mut row = HashMap::new();
    row.insert("a".into(), CellValue::Int(10));
    row.insert("b".into(), CellValue::Float(4.0));
    row.insert("s".into(), CellValue::String("Hello".into()));
    row.insert("flag".into(), CellValue::Bool(true));
    row.insert("n".into(), CellValue::Null);

    assert_eq!(
        computed::eval_expression("-a + b * 2 - 1", &row).unwrap(),
        CellValue::Float(-3.0)
    );
    assert_eq!(
        computed::eval_expression("a / 2", &row).unwrap(),
        CellValue::Float(5.0)
    );
    assert_eq!(
        computed::eval_expression("a / 0", &row).unwrap(),
        CellValue::Null
    );
    assert_eq!(
        computed::eval_expression("a % 3", &row).unwrap(),
        CellValue::Float(1.0)
    );
    assert_eq!(
        computed::eval_expression("a % 0", &row).unwrap(),
        CellValue::Null
    );
    assert_eq!(
        computed::eval_expression("s + '!'", &row).unwrap(),
        CellValue::String("Hello!".into())
    );
    assert_eq!(
        computed::eval_expression("a != b && a >= 10 && b <= 4 && b < a", &row).unwrap(),
        CellValue::Bool(true)
    );
    assert_eq!(
        computed::eval_expression("false and a / 0 == 1", &row).unwrap(),
        CellValue::Bool(false)
    );
    assert_eq!(
        computed::eval_expression("true or a / 0 == 1", &row).unwrap(),
        CellValue::Bool(true)
    );
    assert_eq!(
        computed::eval_expression("not false", &row).unwrap(),
        CellValue::Bool(true)
    );
    assert_eq!(
        computed::eval_expression("if(flag, 'yes', 'no')", &row).unwrap(),
        CellValue::String("yes".into())
    );
    assert_eq!(
        computed::eval_expression("if(false, 'yes', 'no')", &row).unwrap(),
        CellValue::String("no".into())
    );
    assert_eq!(
        computed::eval_expression("abs(-7.5)", &row).unwrap(),
        CellValue::Float(7.5)
    );
    assert_eq!(
        computed::eval_expression("abs(n)", &row).unwrap(),
        CellValue::Null
    );
    assert_eq!(
        computed::eval_expression("min(a, b)", &row).unwrap(),
        CellValue::Float(4.0)
    );
    assert_eq!(
        computed::eval_expression("min(n, b)", &row).unwrap(),
        CellValue::Null
    );
    assert_eq!(
        computed::eval_expression("max(a, b)", &row).unwrap(),
        CellValue::Float(10.0)
    );
    assert_eq!(
        computed::eval_expression("max(n, b)", &row).unwrap(),
        CellValue::Null
    );
    assert_eq!(
        computed::eval_expression("clamp(15, 0, 10)", &row).unwrap(),
        CellValue::Float(10.0)
    );
    assert_eq!(
        computed::eval_expression("clamp(n, 0, 10)", &row).unwrap(),
        CellValue::Null
    );
    assert_eq!(
        computed::eval_expression("lower(s)", &row).unwrap(),
        CellValue::String("hello".into())
    );
    assert_eq!(
        computed::eval_expression("upper(s)", &row).unwrap(),
        CellValue::String("HELLO".into())
    );
    assert_eq!(
        computed::eval_expression("concat(s, '-', a)", &row).unwrap(),
        CellValue::String("Hello-10".into())
    );
    assert_eq!(
        computed::eval_expression("coalesce(n, b)", &row).unwrap(),
        CellValue::Float(4.0)
    );
    assert_eq!(
        computed::eval_expression("coalesce(n, n)", &row).unwrap(),
        CellValue::Null
    );
    assert_eq!(
        computed::eval_expression("len(s)", &row).unwrap(),
        CellValue::Int(5)
    );
    assert_eq!(
        computed::eval_expression("n == n", &row).unwrap(),
        CellValue::Bool(true)
    );
    assert_eq!(
        computed::eval_expression("flag == true", &row).unwrap(),
        CellValue::Bool(true)
    );
    assert_eq!(
        computed::eval_expression("s == 'Hello'", &row).unwrap(),
        CellValue::Bool(true)
    );
    assert_eq!(
        computed::eval_expression("a == 10", &row).unwrap(),
        CellValue::Bool(true)
    );
    assert_eq!(
        computed::eval_expression("s == 'x'", &row).unwrap(),
        CellValue::Bool(false)
    );

    for bad in [
        "",
        "   ",
        "1..2",
        "'unterminated",
        "1 @ 2",
        "1 2",
        "(1 + 2",
        "if(1, 2)",
        "round(1, 2",
        "((((((((((((((((((((((((1))))))))))))))))))))))))",
        &vec!["1"; 120].join("+"),
        "1e999",
    ] {
        assert!(
            computed::validate_expression(bad).is_err()
                || computed::eval_expression(bad, &row).is_err()
        );
    }
    assert!(computed::eval_expression("if(1, 2)", &row).is_err());
}

#[test]
fn quality_secrets_storage_and_export_coverage() {
    let empty = profile_dataset(&["x".into()], &[]);
    assert_eq!(empty.total_rows, 0);

    let rows = vec![
        vec![
            ("x".into(), CellValue::Null),
            ("y".into(), CellValue::String("hi".into())),
        ],
        vec![
            ("x".into(), CellValue::Null),
            ("y".into(), CellValue::String("hi".into())),
        ],
    ];
    let rep = profile_dataset(&["x".into(), "y".into()], &rows);
    assert_eq!(rep.duplicate_rows, 1);
    assert_eq!(rep.columns[0].null_rate_pct, 100.0);
    assert_eq!(rep.columns[1].max_len, Some(2));

    let sec = SecretString::new(" ");
    assert!(sec.is_empty());
    assert!(validate_provider_id("openai").is_ok());
    assert!(validate_provider_id("bad/id").is_err());
    assert!(validate_provider_id("").is_err());
    std::env::set_var("ZYLTHRA_TEST_ENV_COV_API_KEY", "tok-123");
    assert!(resolve_api_key("test_env_cov").is_some());
    std::env::remove_var("ZYLTHRA_TEST_ENV_COV_API_KEY");
    assert!(resolve_api_key("bad/id").is_none());
    assert!(assert_no_secrets_in_text("clean text").is_ok());

    let tmp = tempfile::tempdir().unwrap();
    let store = ProjectStore::open_at(tmp.path().join("s.sqlite")).unwrap();
    assert!(store.db_path().exists());
    assert!(store.load_project("nope").is_err());
    store
        .record_run(&RunHistoryRecord {
            id: "r1".into(),
            project_name: "Demo".into(),
            provider_id: "offline".into(),
            row_count: 5,
            elapsed_ms: 2,
            output_path: "out.csv".into(),
            format: "csv".into(),
            created_at: "2026-12-17T00:00:00Z".into(),
        })
        .unwrap();
    assert_eq!(store.list_runs(10).unwrap().len(), 1);

    let dest = safe_export_path(tmp.path(), "ok.csv").unwrap();
    write_bytes_atomic_private(&dest, b"a,b\n").unwrap();
    assert!(sanitize_filename("").is_err());
    assert_eq!(neutralize_csv_cell(&CellValue::Null), "");
    assert_eq!(neutralize_csv_cell(&CellValue::Bool(true)), "true");
    assert_eq!(neutralize_csv_cell(&CellValue::Int(4)), "4");
    assert_eq!(neutralize_csv_cell(&CellValue::Float(1.5)), "1.5");
    assert_eq!(
        neutralize_csv_cell(&CellValue::String("plain".into())),
        "plain"
    );

    // SQL special values & empty ident
    let sql_path = tmp.path().join("special.sql");
    export_dataset(
        &sql_path,
        &["=hdr".into(), "f".into(), "b".into(), "n".into()],
        &[vec![
            ("=hdr".into(), CellValue::String("a\0b'c".into())),
            ("f".into(), CellValue::Float(f64::NAN)),
            ("b".into(), CellValue::Bool(false)),
            ("n".into(), CellValue::Null),
        ]],
        &ExportOptions {
            format: ExportFormat::Sql,
            table_name: "!!!".into(),
            neutralize_csv_formulas: true,
        },
    )
    .unwrap();
    let sql_text = std::fs::read_to_string(&sql_path).unwrap();
    assert!(sql_text.contains("\"records\""));
    assert!(sql_text.contains("NULL"));

    let _ = ZylthraError::Cancelled.to_string();
}

#[test]
fn schema_validation_and_v2_migration_coverage() {
    let mut s = schema_with(vec![col(
        "id",
        ColumnDtype::Integer,
        GeneratorSpec::Sequence {
            start: 1,
            step: 1,
            prefix: None,
            pad_width: 0,
        },
    )]);
    assert!(s.to_json_pretty().is_ok());
    let yaml = s.to_yaml().unwrap();
    assert!(DatasetSchema::from_yaml(&yaml).is_ok());

    // Error cases
    s.metadata.name = "".into();
    assert!(s.validate().is_err());
    s.metadata.name = "Test".into();
    s.defaults.null_rate = 2.0;
    assert!(s.validate().is_err());
    s.defaults.null_rate = 0.0;
    s.tables[0].primary_key = vec!["missing".into()];
    assert!(s.validate().is_err());
    s.tables[0].primary_key = vec![];
    s.tables[0].columns[0].depends_on = vec!["missing".into()];
    assert!(s.validate().is_err());
    s.tables[0].columns[0].depends_on = vec![];
    s.tables[0].columns[0].null_rate = 0.5;
    assert!(s.validate().is_err());
    s.tables[0].columns[0].null_rate = 0.0;
    s.tables[0].columns[0].generator = GeneratorSpec::Sequence {
        start: 1,
        step: 1,
        prefix: None,
        pad_width: 99,
    };
    assert!(s.validate().is_err());

    let mut dup_t = s.clone();
    dup_t.tables[0].columns[0].generator = GeneratorSpec::Uuid {};
    dup_t.tables.push(dup_t.tables[0].clone());
    assert!(dup_t.validate().is_err());

    let llm_bad = schema_with(vec![col(
        "txt",
        ColumnDtype::String,
        GeneratorSpec::Llm {
            prompt: "hi".into(),
            max_tokens: 16,
            temperature: 5.0,
            categories: None,
        },
    )]);
    assert!(llm_bad.validate().is_err());

    // Migration edge cases
    let v2 = r#"{
        "data_description": "Alt desc",
        "custom_rows": "15",
        "include_id": false,
        "columns": [
            {"name": "status", "prompt": "Status", "dtype": "category", "categories": ["open", "closed"]},
            {"name": "amount", "prompt": "Amt", "dtype": "float", "min": 1, "max": 100},
            {"name": "count", "prompt": "Cnt", "dtype": "integer"},
            {"name": "ok", "prompt": "Ok", "dtype": "boolean"},
            {"name": "d", "prompt": "Date", "dtype": "date"},
            {"name": "note", "prompt": "Note", "dtype": "string"}
        ]
    }"#;
    let m = migrate_v2_config_json("Alt", v2).unwrap();
    assert_eq!(m.metadata.description, "Alt desc");
    assert_eq!(m.defaults.row_count, 15);
}

#[tokio::test]
async fn providers_and_pipeline_coverage() {
    assert!(is_loopback_host("localhost"));
    assert!(is_loopback_host("[::1]"));
    assert!(!is_loopback_host("example.com"));
    assert!(
        validate_endpoint_url("https://api.openai.com/v1?a=1", ExecutionMode::CloudEnabled)
            .is_err()
    );
    assert!(validate_endpoint_dns(
        &url::Url::parse("http://127.0.0.1:11434").unwrap(),
        ExecutionMode::LocalOnly
    )
    .await
    .is_ok());

    let air = detect_local_runtimes(ExecutionMode::AirGapped).await;
    assert_eq!(air.len(), 2);
    assert!(!air[0].online);

    let mock_ollama = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "models": [{"name": "qwen2.5:7b"}]
        })))
        .mount(&mock_ollama)
        .await;

    let mock_lm = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "data": [{"id": "local-coder"}]
        })))
        .mount(&mock_lm)
        .await;

    let statuses = detect_local_runtimes_at(
        ExecutionMode::LocalOnly,
        &mock_ollama.uri(),
        &format!("{}/v1", mock_lm.uri()),
    )
    .await;
    assert!(statuses[0].online && statuses[0].models == vec!["qwen2.5:7b"]);
    assert!(statuses[1].online && statuses[1].models == vec!["local-coder"]);

    let mut ctx = HashMap::new();
    ctx.insert("tier".into(), CellValue::String("pro".into()));
    assert_eq!(render_prompt_template("Plan {{tier}}", &ctx), "Plan pro");

    // Offline row_count cap
    assert!(generate_offline(&starter_templates()[0], 1_000_001, 1).is_err());

    // Cancelled hybrid run
    let cancel = Arc::new(AtomicBool::new(true));
    let err = generate_hybrid(
        &starter_templates()[0],
        5,
        1,
        &built_in_providers()[0],
        None,
        ExecutionMode::AirGapped,
        cancel,
        None,
        |_| {},
    )
    .await;
    assert!(matches!(err, Err(ZylthraError::Cancelled)));

    // Built-in host binding blocks redirected openai provider
    let client = reqwest::Client::new();
    let mut bad_openai = built_in_providers()[3].clone();
    bad_openai.base_url = "https://evil.example.com/v1".into();
    let llm_col = col(
        "r",
        ColumnDtype::String,
        GeneratorSpec::Llm {
            prompt: "hi".into(),
            max_tokens: 16,
            temperature: 0.5,
            categories: None,
        },
    );
    assert!(generate_llm_batch(
        &client,
        &bad_openai,
        None,
        ExecutionMode::CloudEnabled,
        "desc",
        &[&llm_col],
        &[ctx.clone()]
    )
    .await
    .is_err());

    // Offline provider rejected in generate_llm_batch
    assert!(generate_llm_batch(
        &client,
        &built_in_providers()[0],
        None,
        ExecutionMode::AirGapped,
        "desc",
        &[&llm_col],
        &[ctx.clone()]
    )
    .await
    .is_err());

    // Preflight estimate on hybrid schema
    let est = estimate_preflight(
        &starter_templates()
            .into_iter()
            .find(|s| s.has_llm_columns())
            .unwrap(),
        10,
        &built_in_providers()[4],
    )
    .unwrap();
    assert_eq!(est.llm_columns, 1);

    // Anthropic & Gemini wiremock coverage
    let anth = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "content": [{"text": "{\"rows\":[{\"r\":\"ok\"}]}"}]
        })))
        .mount(&anth)
        .await;
    let anth_prov = ProviderConfig {
        id: "mock-anth".into(),
        label: "Mock Anth".into(),
        kind: ProviderKind::Anthropic,
        base_url: anth.uri(),
        model: "claude-test".into(),
        is_local: true,
        max_concurrency: 1,
        input_cost_per_1m: 0.0,
        output_cost_per_1m: 0.0,
    };
    let key = SecretString::new("demo");
    let res = generate_llm_batch(
        &client,
        &anth_prov,
        Some(&key),
        ExecutionMode::LocalOnly,
        "desc",
        &[&llm_col],
        &[ctx.clone()],
    )
    .await
    .unwrap();
    assert_eq!(res[0].get("r"), Some(&CellValue::String("ok".into())));

    let gem = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1beta/models/gemini-test:generateContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "candidates": [{"content": {"parts": [{"text": "{\"rows\":[{\"r\":\"gem-ok\"}]}"}]}}]
        })))
        .mount(&gem)
        .await;
    let gem_prov = ProviderConfig {
        id: "mock-gem".into(),
        label: "Mock Gem".into(),
        kind: ProviderKind::Gemini,
        base_url: gem.uri(),
        model: "gemini-test".into(),
        is_local: true,
        max_concurrency: 1,
        input_cost_per_1m: 0.0,
        output_cost_per_1m: 0.0,
    };
    let res_g = generate_llm_batch(
        &client,
        &gem_prov,
        Some(&key),
        ExecutionMode::LocalOnly,
        "desc",
        &[&llm_col],
        &[ctx],
    )
    .await
    .unwrap();
    assert_eq!(res_g[0].get("r"), Some(&CellValue::String("gem-ok".into())));
}
