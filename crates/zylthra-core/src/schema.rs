use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Result, ZylthraError};

pub const CURRENT_SCHEMA_VERSION: &str = "3.0";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DatasetSchema {
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    pub metadata: SchemaMetadata,
    #[serde(default)]
    pub defaults: SchemaDefaults,
    pub tables: Vec<TableSpec>,
}

fn default_schema_version() -> String {
    CURRENT_SCHEMA_VERSION.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SchemaMetadata {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_locale")]
    pub locale: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

fn default_locale() -> String {
    "en_US".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SchemaDefaults {
    #[serde(default = "default_seed")]
    pub seed: u64,
    #[serde(default)]
    pub null_rate: f64,
    #[serde(default = "default_row_count")]
    pub row_count: usize,
}

fn default_seed() -> u64 {
    42
}

fn default_row_count() -> usize {
    100
}

impl Default for SchemaDefaults {
    fn default() -> Self {
        Self {
            seed: default_seed(),
            null_rate: 0.0,
            row_count: default_row_count(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TableSpec {
    pub name: String,
    #[serde(default)]
    pub primary_key: Vec<String>,
    pub columns: Vec<ColumnSpec>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ColumnDtype {
    String,
    Integer,
    Float,
    Boolean,
    Category,
    Date,
    Datetime,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ColumnConstraints {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ColumnSpec {
    pub name: String,
    pub dtype: ColumnDtype,
    #[serde(default)]
    pub nullable: bool,
    #[serde(default)]
    pub null_rate: f64,
    #[serde(default)]
    pub unique: bool,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub depends_on: Vec<String>,
    #[serde(default)]
    pub constraints: ColumnConstraints,
    pub generator: GeneratorSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GeneratorSpec {
    Sequence {
        #[serde(default = "default_seq_start")]
        start: i64,
        #[serde(default = "default_seq_step")]
        step: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prefix: Option<String>,
        #[serde(default)]
        pad_width: usize,
    },
    Uuid {},
    Semantic {
        field: SemanticField,
    },
    Statistical {
        distribution: DistributionSpec,
        #[serde(default)]
        decimals: Option<u32>,
    },
    Pattern {
        regex: String,
    },
    Computed {
        expression: String,
    },
    Llm {
        prompt: String,
        #[serde(default = "default_max_tokens")]
        max_tokens: u32,
        #[serde(default = "default_temperature")]
        temperature: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        categories: Option<Vec<String>>,
    },
}

fn default_seq_start() -> i64 {
    1
}
fn default_seq_step() -> i64 {
    1
}
fn default_max_tokens() -> u32 {
    128
}
fn default_temperature() -> f32 {
    0.7
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SemanticField {
    FirstName,
    LastName,
    FullName,
    Email,
    Phone,
    Company,
    JobTitle,
    Country,
    City,
    StreetAddress,
    Ipv4,
    Url,
    CurrencyCode,
    Iban,
    Sku,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DistributionSpec {
    Uniform {
        min: f64,
        max: f64,
    },
    Normal {
        mean: f64,
        std_dev: f64,
    },
    Lognormal {
        mean: f64,
        sigma: f64,
    },
    Exponential {
        lambda: f64,
    },
    Poisson {
        lambda: f64,
    },
    WeightedChoice {
        choices: Vec<String>,
        #[serde(default)]
        weights: Vec<f64>,
    },
    BooleanRate {
        true_probability: f64,
    },
    DateRange {
        start: String,
        end: String,
    },
    DatetimeRange {
        start: String,
        end: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum CellValue {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
}

impl CellValue {
    pub fn as_display_string(&self) -> String {
        match self {
            CellValue::Null => String::new(),
            CellValue::Bool(b) => b.to_string(),
            CellValue::Int(i) => i.to_string(),
            CellValue::Float(f) => {
                if f.fract() == 0.0 && f.abs() < 1e12 {
                    format!("{f:.1}")
                } else {
                    format!("{f}")
                }
            }
            CellValue::String(s) => s.clone(),
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            CellValue::Int(i) => Some(*i as f64),
            CellValue::Float(f) => Some(*f),
            CellValue::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            CellValue::String(s) => s.parse::<f64>().ok(),
            CellValue::Null => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, CellValue::Null)
    }
}

pub type DataRow = Vec<(String, CellValue)>;

impl DatasetSchema {
    pub fn primary_table(&self) -> Result<&TableSpec> {
        self.tables.first().ok_or_else(|| {
            ZylthraError::SchemaValidation("schema must contain at least one table".into())
        })
    }

    pub fn validate(&self) -> Result<()> {
        if self.metadata.name.trim().is_empty() {
            return Err(ZylthraError::SchemaValidation(
                "dataset name cannot be empty".into(),
            ));
        }
        if self.tables.is_empty() {
            return Err(ZylthraError::SchemaValidation(
                "at least one table is required".into(),
            ));
        }
        if !self.defaults.null_rate.is_finite() || !(0.0..=1.0).contains(&self.defaults.null_rate) {
            return Err(ZylthraError::SchemaValidation(
                "default null_rate must be between 0.0 and 1.0".into(),
            ));
        }

        let mut seen_tables = HashSet::new();
        for table in &self.tables {
            if !seen_tables.insert(table.name.clone()) {
                return Err(ZylthraError::SchemaValidation(format!(
                    "duplicate table name '{}'",
                    table.name
                )));
            }
            if table.name.trim().is_empty() {
                return Err(ZylthraError::SchemaValidation(
                    "table name cannot be empty".into(),
                ));
            }
            if table.columns.is_empty() {
                return Err(ZylthraError::SchemaValidation(format!(
                    "table '{}' must contain at least one column",
                    table.name
                )));
            }
            let mut seen = HashSet::new();
            for col in &table.columns {
                if col.name.trim().is_empty() {
                    return Err(ZylthraError::SchemaValidation(
                        "column name cannot be empty".into(),
                    ));
                }
                if !col
                    .name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    return Err(ZylthraError::SchemaValidation(format!(
                        "column '{}' must use alphanumeric characters or underscores only",
                        col.name
                    )));
                }
                if !seen.insert(col.name.clone()) {
                    return Err(ZylthraError::SchemaValidation(format!(
                        "duplicate column name '{}'",
                        col.name
                    )));
                }
                if !col.null_rate.is_finite() || !(0.0..=1.0).contains(&col.null_rate) {
                    return Err(ZylthraError::SchemaValidation(format!(
                        "column '{}' null_rate must be between 0.0 and 1.0",
                        col.name
                    )));
                }
                if !col.nullable && col.null_rate > 0.0 {
                    return Err(ZylthraError::SchemaValidation(format!(
                        "column '{}' has null_rate > 0.0 while nullable is false",
                        col.name
                    )));
                }
                if let Some(mn) = col.constraints.min {
                    if !mn.is_finite() {
                        return Err(ZylthraError::SchemaValidation(format!(
                            "column '{}' constraint min must be finite",
                            col.name
                        )));
                    }
                }
                if let Some(mx) = col.constraints.max {
                    if !mx.is_finite() {
                        return Err(ZylthraError::SchemaValidation(format!(
                            "column '{}' constraint max must be finite",
                            col.name
                        )));
                    }
                }
                if let (Some(mn), Some(mx)) = (col.constraints.min, col.constraints.max) {
                    if mn > mx {
                        return Err(ZylthraError::SchemaValidation(format!(
                            "column '{}' constraint min ({mn}) exceeds max ({mx})",
                            col.name
                        )));
                    }
                }
                match &col.generator {
                    GeneratorSpec::Pattern { regex } => {
                        crate::generators::pattern::validate_pattern(regex)?;
                    }
                    GeneratorSpec::Computed { expression } => {
                        crate::generators::computed::validate_expression(expression)?;
                    }
                    GeneratorSpec::Statistical {
                        distribution,
                        decimals,
                    } => {
                        if let Some(d) = decimals {
                            if *d > 12 {
                                return Err(ZylthraError::SchemaValidation(format!(
                                    "column '{}' decimals ({d}) must be <= 12",
                                    col.name
                                )));
                            }
                        }
                        match distribution {
                            DistributionSpec::Uniform { min, max } => {
                                if !min.is_finite()
                                    || !max.is_finite()
                                    || min > max
                                    || !(*max - *min).is_finite()
                                {
                                    return Err(ZylthraError::SchemaValidation(format!(
                                        "column '{}' uniform bounds ({min}, {max}) must be finite with min <= max",
                                        col.name
                                    )));
                                }
                            }
                            DistributionSpec::Normal { mean, std_dev } => {
                                if !mean.is_finite() || !std_dev.is_finite() || *std_dev <= 0.0 {
                                    return Err(ZylthraError::SchemaValidation(format!(
                                        "column '{}' normal mean must be finite and std_dev > 0",
                                        col.name
                                    )));
                                }
                            }
                            DistributionSpec::Lognormal { mean, sigma } => {
                                if !mean.is_finite() || !sigma.is_finite() || *sigma <= 0.0 {
                                    return Err(ZylthraError::SchemaValidation(format!(
                                        "column '{}' lognormal mean must be finite and sigma > 0",
                                        col.name
                                    )));
                                }
                            }
                            DistributionSpec::Exponential { lambda }
                            | DistributionSpec::Poisson { lambda } => {
                                if !lambda.is_finite() || *lambda <= 0.0 {
                                    return Err(ZylthraError::SchemaValidation(format!(
                                        "column '{}' lambda must be finite and > 0",
                                        col.name
                                    )));
                                }
                            }
                            DistributionSpec::WeightedChoice { choices, weights } => {
                                if choices.is_empty() {
                                    return Err(ZylthraError::SchemaValidation(format!(
                                        "column '{}' weighted_choice requires at least one choice",
                                        col.name
                                    )));
                                }
                                if !weights.is_empty() && weights.len() != choices.len() {
                                    return Err(ZylthraError::SchemaValidation(format!(
                                        "column '{}' weights length must match choices length",
                                        col.name
                                    )));
                                }
                                if weights.iter().any(|w| !w.is_finite() || *w < 0.0) {
                                    return Err(ZylthraError::SchemaValidation(format!(
                                        "column '{}' weights must be finite and non-negative",
                                        col.name
                                    )));
                                }
                                let wsum: f64 = weights.iter().sum();
                                if !weights.is_empty() && (!wsum.is_finite() || wsum <= 0.0) {
                                    return Err(ZylthraError::SchemaValidation(format!(
                                        "column '{}' weights sum must be > 0",
                                        col.name
                                    )));
                                }
                            }
                            DistributionSpec::BooleanRate { true_probability } => {
                                if !true_probability.is_finite()
                                    || !(0.0..=1.0).contains(true_probability)
                                {
                                    return Err(ZylthraError::SchemaValidation(format!(
                                        "column '{}' true_probability must be finite in [0.0, 1.0]",
                                        col.name
                                    )));
                                }
                            }
                            DistributionSpec::DateRange { start, end } => {
                                let s = chrono::NaiveDate::parse_from_str(start, "%Y-%m-%d")
                                    .map_err(|_| {
                                        ZylthraError::SchemaValidation(format!(
                                            "column '{}' invalid date_range start '{start}'",
                                            col.name
                                        ))
                                    })?;
                                let e = chrono::NaiveDate::parse_from_str(end, "%Y-%m-%d")
                                    .map_err(|_| {
                                        ZylthraError::SchemaValidation(format!(
                                            "column '{}' invalid date_range end '{end}'",
                                            col.name
                                        ))
                                    })?;
                                if s > e {
                                    return Err(ZylthraError::SchemaValidation(format!(
                                        "column '{}' date_range start ({start}) > end ({end})",
                                        col.name
                                    )));
                                }
                            }
                            DistributionSpec::DatetimeRange { start, end } => {
                                let s =
                                    chrono::DateTime::parse_from_rfc3339(start).map_err(|_| {
                                        ZylthraError::SchemaValidation(format!(
                                            "column '{}' invalid datetime_range start '{start}'",
                                            col.name
                                        ))
                                    })?;
                                let e =
                                    chrono::DateTime::parse_from_rfc3339(end).map_err(|_| {
                                        ZylthraError::SchemaValidation(format!(
                                            "column '{}' invalid datetime_range end '{end}'",
                                            col.name
                                        ))
                                    })?;
                                if s > e {
                                    return Err(ZylthraError::SchemaValidation(format!(
                                        "column '{}' datetime_range start > end",
                                        col.name
                                    )));
                                }
                            }
                        }
                    }
                    GeneratorSpec::Llm {
                        prompt,
                        max_tokens,
                        temperature,
                        ..
                    } => {
                        if prompt.trim().is_empty() {
                            return Err(ZylthraError::SchemaValidation(format!(
                                "LLM column '{}' prompt cannot be empty",
                                col.name
                            )));
                        }
                        if *max_tokens == 0 || *max_tokens > 4096 {
                            return Err(ZylthraError::SchemaValidation(format!(
                                "LLM column '{}' max_tokens must be between 1 and 4096",
                                col.name
                            )));
                        }
                        if !temperature.is_finite() || !(0.0..=2.0).contains(temperature) {
                            return Err(ZylthraError::SchemaValidation(format!(
                                "LLM column '{}' temperature must be between 0.0 and 2.0",
                                col.name
                            )));
                        }
                    }
                    GeneratorSpec::Sequence { pad_width, .. }
                        if *pad_width > crate::generators::deterministic::MAX_PAD_WIDTH =>
                    {
                        return Err(ZylthraError::SchemaValidation(format!(
                            "column '{}' pad_width ({pad_width}) exceeds max {}",
                            col.name,
                            crate::generators::deterministic::MAX_PAD_WIDTH
                        )));
                    }
                    _ => {}
                }
            }
            for col in &table.columns {
                for dep in &col.depends_on {
                    if !seen.contains(dep) {
                        return Err(ZylthraError::SchemaValidation(format!(
                            "column '{}' depends on unknown column '{}'",
                            col.name, dep
                        )));
                    }
                }
            }
            for pk in &table.primary_key {
                if !seen.contains(pk) {
                    return Err(ZylthraError::SchemaValidation(format!(
                        "primary_key references unknown column '{pk}'"
                    )));
                }
            }
            // Also verify acyclic DAG
            crate::pipeline::plan_waves(table)?;
        }
        Ok(())
    }

    pub fn schema_hash(&self) -> Result<String> {
        let json = serde_json::to_string(self)?;
        let mut hasher = Sha256::new();
        hasher.update(json.as_bytes());
        Ok(hex::encode(hasher.finalize()))
    }

    pub fn to_yaml(&self) -> Result<String> {
        let yaml = serde_yaml::to_string(self)?;
        crate::secrets::assert_no_secrets_in_text(&yaml)?;
        Ok(yaml)
    }

    pub fn from_yaml(yaml: &str) -> Result<Self> {
        let schema: DatasetSchema = serde_yaml::from_str(yaml)?;
        schema.validate()?;
        Ok(schema)
    }

    pub fn to_json_pretty(&self) -> Result<String> {
        let json = serde_json::to_string_pretty(self)?;
        crate::secrets::assert_no_secrets_in_text(&json)?;
        Ok(json)
    }

    pub fn from_json(json: &str) -> Result<Self> {
        let schema: DatasetSchema = serde_json::from_str(json)?;
        schema.validate()?;
        Ok(schema)
    }

    pub fn has_llm_columns(&self) -> bool {
        self.tables
            .iter()
            .flat_map(|t| t.columns.iter())
            .any(|c| matches!(c.generator, GeneratorSpec::Llm { .. }))
    }
}

/// Migrate a legacy Zylthra v2 SQLite JSON config blob to a clean v3 DatasetSchema,
/// strictly stripping any plaintext `api_key` and local filesystem paths.
pub fn migrate_v2_config_json(name: &str, raw_json: &str) -> Result<DatasetSchema> {
    let val: serde_json::Value = serde_json::from_str(raw_json)?;
    let description = val
        .get("description")
        .or_else(|| val.get("data_description"))
        .and_then(|v| v.as_str())
        .unwrap_or("Migrated from Zylthra v2")
        .to_string();
    let row_count = val
        .get("rows")
        .and_then(|v| v.as_u64())
        .or_else(|| {
            val.get("custom_rows")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<u64>().ok())
        })
        .filter(|&n| n > 0)
        .unwrap_or(100) as usize;
    let temperature = val
        .get("temperature")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.5) as f32;
    let include_id = val
        .get("include_id")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    let mut columns = Vec::new();
    if include_id {
        columns.push(ColumnSpec {
            name: "id".into(),
            dtype: ColumnDtype::Integer,
            nullable: false,
            null_rate: 0.0,
            unique: true,
            description: "Auto-increment row ID".into(),
            depends_on: vec![],
            constraints: ColumnConstraints::default(),
            generator: GeneratorSpec::Sequence {
                start: 1,
                step: 1,
                prefix: None,
                pad_width: 0,
            },
        });
    }

    if let Some(arr) = val.get("columns").and_then(|v| v.as_array()) {
        for col in arr {
            let col_name = col
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("column")
                .trim()
                .replace(' ', "_");
            let prompt = col
                .get("prompt")
                .and_then(|v| v.as_str())
                .unwrap_or("Generate a realistic value")
                .to_string();
            let dtype = match col
                .get("dtype")
                .and_then(|v| v.as_str())
                .unwrap_or("string")
            {
                "integer" => ColumnDtype::Integer,
                "float" => ColumnDtype::Float,
                "boolean" => ColumnDtype::Boolean,
                "category" => ColumnDtype::Category,
                "date" => ColumnDtype::Date,
                "datetime" => ColumnDtype::Datetime,
                _ => ColumnDtype::String,
            };
            let regex = col
                .get("regex")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let categories: Option<Vec<String>> = col
                .get("categories")
                .and_then(|v| v.as_str())
                .map(|s| {
                    s.split(',')
                        .map(|x| x.trim().to_string())
                        .filter(|x| !x.is_empty())
                        .collect::<Vec<_>>()
                })
                .filter(|v| !v.is_empty());

            let generator = if let Some(rx) = regex {
                GeneratorSpec::Pattern {
                    regex: rx.to_string(),
                }
            } else if dtype == ColumnDtype::Category {
                if let Some(cats) = categories {
                    GeneratorSpec::Statistical {
                        distribution: DistributionSpec::WeightedChoice {
                            choices: cats,
                            weights: vec![],
                        },
                        decimals: None,
                    }
                } else {
                    GeneratorSpec::Llm {
                        prompt,
                        max_tokens: 64,
                        temperature,
                        categories: None,
                    }
                }
            } else {
                GeneratorSpec::Llm {
                    prompt,
                    max_tokens: col
                        .get("max_tokens")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(64)
                        .clamp(1, 512) as u32,
                    temperature,
                    categories,
                }
            };

            columns.push(ColumnSpec {
                name: col_name,
                dtype,
                nullable: false,
                null_rate: 0.0,
                unique: false,
                description: String::new(),
                depends_on: vec![],
                constraints: ColumnConstraints::default(),
                generator,
            });
        }
    }

    let schema = DatasetSchema {
        schema_version: CURRENT_SCHEMA_VERSION.into(),
        metadata: SchemaMetadata {
            name: name.to_string(),
            description,
            locale: "en_US".into(),
            tags: vec!["migrated-v2".into()],
        },
        defaults: SchemaDefaults {
            seed: 42,
            null_rate: 0.0,
            row_count,
        },
        tables: vec![TableSpec {
            name: "records".into(),
            primary_key: if include_id {
                vec!["id".into()]
            } else {
                vec![]
            },
            columns,
        }],
    };
    schema.validate()?;
    let serialized = serde_json::to_string(&schema)?;
    crate::secrets::assert_no_secrets_in_text(&serialized)?;
    Ok(schema)
}

pub fn starter_templates() -> Vec<DatasetSchema> {
    vec![
        DatasetSchema {
            schema_version: CURRENT_SCHEMA_VERSION.into(),
            metadata: SchemaMetadata {
                name: "SaaS Support Tickets".into(),
                description: "B2B support tickets with SLA metrics, weighted tiers, and computed breach flags".into(),
                locale: "en_US".into(),
                tags: vec!["saas".into(), "support".into(), "offline-ready".into()],
            },
            defaults: SchemaDefaults {
                seed: 42,
                null_rate: 0.0,
                row_count: 500,
            },
            tables: vec![TableSpec {
                name: "support_tickets".into(),
                primary_key: vec!["ticket_id".into()],
                columns: vec![
                    ColumnSpec {
                        name: "ticket_id".into(),
                        dtype: ColumnDtype::String,
                        nullable: false,
                        null_rate: 0.0,
                        unique: true,
                        description: "Formatted ticket identifier".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Sequence {
                            start: 1001,
                            step: 1,
                            prefix: Some("TCK-".into()),
                            pad_width: 6,
                        },
                    },
                    ColumnSpec {
                        name: "customer_name".into(),
                        dtype: ColumnDtype::String,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Customer full name".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Semantic {
                            field: SemanticField::FullName,
                        },
                    },
                    ColumnSpec {
                        name: "customer_email".into(),
                        dtype: ColumnDtype::String,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Customer contact email".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Semantic {
                            field: SemanticField::Email,
                        },
                    },
                    ColumnSpec {
                        name: "plan_tier".into(),
                        dtype: ColumnDtype::Category,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Subscription plan tier".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Statistical {
                            distribution: DistributionSpec::WeightedChoice {
                                choices: vec!["free".into(), "pro".into(), "enterprise".into()],
                                weights: vec![0.50, 0.35, 0.15],
                            },
                            decimals: None,
                        },
                    },
                    ColumnSpec {
                        name: "response_minutes".into(),
                        dtype: ColumnDtype::Float,
                        nullable: true,
                        null_rate: 0.02,
                        unique: false,
                        description: "First-response latency in minutes".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints {
                            min: Some(1.0),
                            max: Some(1440.0),
                        },
                        generator: GeneratorSpec::Statistical {
                            distribution: DistributionSpec::Lognormal {
                                mean: 3.1,
                                sigma: 0.85,
                            },
                            decimals: Some(1),
                        },
                    },
                    ColumnSpec {
                        name: "sla_breached".into(),
                        dtype: ColumnDtype::Boolean,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "True when response exceeds plan SLA".into(),
                        depends_on: vec!["plan_tier".into(), "response_minutes".into()],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Computed {
                            expression: "if(plan_tier == 'enterprise', response_minutes > 30, response_minutes > 120)".into(),
                        },
                    },
                    ColumnSpec {
                        name: "created_at".into(),
                        dtype: ColumnDtype::Datetime,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Ticket creation timestamp".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Statistical {
                            distribution: DistributionSpec::DatetimeRange {
                                start: "2026-01-01T00:00:00Z".into(),
                                end: "2026-12-18T00:00:00Z".into(),
                            },
                            decimals: None,
                        },
                    },
                ],
            }],
        },
        DatasetSchema {
            schema_version: CURRENT_SCHEMA_VERSION.into(),
            metadata: SchemaMetadata {
                name: "E-Commerce Orders".into(),
                description: "Order ledger with SKUs, quantities, pricing, discounts, and derived net totals".into(),
                locale: "en_US".into(),
                tags: vec!["retail".into(), "ecommerce".into(), "finance".into()],
            },
            defaults: SchemaDefaults {
                seed: 108,
                null_rate: 0.0,
                row_count: 1000,
            },
            tables: vec![TableSpec {
                name: "orders".into(),
                primary_key: vec!["order_id".into()],
                columns: vec![
                    ColumnSpec {
                        name: "order_id".into(),
                        dtype: ColumnDtype::String,
                        nullable: false,
                        null_rate: 0.0,
                        unique: true,
                        description: "Unique order reference".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Sequence {
                            start: 50000,
                            step: 1,
                            prefix: Some("ORD-".into()),
                            pad_width: 7,
                        },
                    },
                    ColumnSpec {
                        name: "sku".into(),
                        dtype: ColumnDtype::String,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Regex-constrained product SKU".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Pattern {
                            regex: "[A-Z]{2}-[0-9]{4}-[A-Z]{2}".into(),
                        },
                    },
                    ColumnSpec {
                        name: "category".into(),
                        dtype: ColumnDtype::Category,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Merchandise category".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Statistical {
                            distribution: DistributionSpec::WeightedChoice {
                                choices: vec![
                                    "Electronics".into(),
                                    "Apparel".into(),
                                    "Home".into(),
                                    "Books".into(),
                                    "Outdoors".into(),
                                ],
                                weights: vec![0.34, 0.24, 0.18, 0.14, 0.10],
                            },
                            decimals: None,
                        },
                    },
                    ColumnSpec {
                        name: "unit_price".into(),
                        dtype: ColumnDtype::Float,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Item price in USD".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints {
                            min: Some(4.99),
                            max: Some(1299.99),
                        },
                        generator: GeneratorSpec::Statistical {
                            distribution: DistributionSpec::Lognormal {
                                mean: 3.6,
                                sigma: 0.7,
                            },
                            decimals: Some(2),
                        },
                    },
                    ColumnSpec {
                        name: "quantity".into(),
                        dtype: ColumnDtype::Integer,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Units ordered".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints {
                            min: Some(1.0),
                            max: Some(12.0),
                        },
                        generator: GeneratorSpec::Statistical {
                            distribution: DistributionSpec::Poisson { lambda: 2.2 },
                            decimals: None,
                        },
                    },
                    ColumnSpec {
                        name: "order_total".into(),
                        dtype: ColumnDtype::Float,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Computed line total".into(),
                        depends_on: vec!["unit_price".into(), "quantity".into()],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Computed {
                            expression: "round(unit_price * quantity, 2)".into(),
                        },
                    },
                    ColumnSpec {
                        name: "order_date".into(),
                        dtype: ColumnDtype::Date,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Order calendar date".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Statistical {
                            distribution: DistributionSpec::DateRange {
                                start: "2026-01-01".into(),
                                end: "2026-12-18".into(),
                            },
                            decimals: None,
                        },
                    },
                ],
            }],
        },
        DatasetSchema {
            schema_version: CURRENT_SCHEMA_VERSION.into(),
            metadata: SchemaMetadata {
                name: "FinTech Ledger Transactions".into(),
                description: "Synthetic banking transactions with IBANs, currencies, amounts, and risk flags".into(),
                locale: "en_US".into(),
                tags: vec!["fintech".into(), "fraud".into(), "tabular".into()],
            },
            defaults: SchemaDefaults {
                seed: 2026,
                null_rate: 0.0,
                row_count: 1000,
            },
            tables: vec![TableSpec {
                name: "transactions".into(),
                primary_key: vec!["tx_uuid".into()],
                columns: vec![
                    ColumnSpec {
                        name: "tx_uuid".into(),
                        dtype: ColumnDtype::String,
                        nullable: false,
                        null_rate: 0.0,
                        unique: true,
                        description: "Deterministic UUIDv4".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Uuid {},
                    },
                    ColumnSpec {
                        name: "account_iban".into(),
                        dtype: ColumnDtype::String,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Synthetic IBAN".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Semantic {
                            field: SemanticField::Iban,
                        },
                    },
                    ColumnSpec {
                        name: "merchant".into(),
                        dtype: ColumnDtype::String,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Merchant company name".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Semantic {
                            field: SemanticField::Company,
                        },
                    },
                    ColumnSpec {
                        name: "currency".into(),
                        dtype: ColumnDtype::Category,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "ISO currency code".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Semantic {
                            field: SemanticField::CurrencyCode,
                        },
                    },
                    ColumnSpec {
                        name: "amount".into(),
                        dtype: ColumnDtype::Float,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Transaction value".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints {
                            min: Some(0.50),
                            max: Some(25000.0),
                        },
                        generator: GeneratorSpec::Statistical {
                            distribution: DistributionSpec::Lognormal {
                                mean: 4.1,
                                sigma: 1.2,
                            },
                            decimals: Some(2),
                        },
                    },
                    ColumnSpec {
                        name: "high_value_review".into(),
                        dtype: ColumnDtype::Boolean,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Flagged when amount >= 5000".into(),
                        depends_on: vec!["amount".into()],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Computed {
                            expression: "amount >= 5000".into(),
                        },
                    },
                ],
            }],
        },
        DatasetSchema {
            schema_version: CURRENT_SCHEMA_VERSION.into(),
            metadata: SchemaMetadata {
                name: "Hybrid AI Product Reviews".into(),
                description: "Deterministic metadata paired with an LLM-generated review conditioned on rating and category".into(),
                locale: "en_US".into(),
                tags: vec!["hybrid-llm".into(), "nlp".into(), "reviews".into()],
            },
            defaults: SchemaDefaults {
                seed: 77,
                null_rate: 0.0,
                row_count: 50,
            },
            tables: vec![TableSpec {
                name: "product_reviews".into(),
                primary_key: vec!["review_id".into()],
                columns: vec![
                    ColumnSpec {
                        name: "review_id".into(),
                        dtype: ColumnDtype::Integer,
                        nullable: false,
                        null_rate: 0.0,
                        unique: true,
                        description: "Sequential review ID".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Sequence {
                            start: 1,
                            step: 1,
                            prefix: None,
                            pad_width: 0,
                        },
                    },
                    ColumnSpec {
                        name: "reviewer".into(),
                        dtype: ColumnDtype::String,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Reviewer full name".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Semantic {
                            field: SemanticField::FullName,
                        },
                    },
                    ColumnSpec {
                        name: "rating".into(),
                        dtype: ColumnDtype::Category,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "1-5 star rating".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Statistical {
                            distribution: DistributionSpec::WeightedChoice {
                                choices: vec!["5".into(), "4".into(), "3".into(), "2".into(), "1".into()],
                                weights: vec![0.42, 0.28, 0.14, 0.09, 0.07],
                            },
                            decimals: None,
                        },
                    },
                    ColumnSpec {
                        name: "product_category".into(),
                        dtype: ColumnDtype::Category,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "Hardware category".into(),
                        depends_on: vec![],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Statistical {
                            distribution: DistributionSpec::WeightedChoice {
                                choices: vec!["Mechanical Keyboard".into(), "USB-C Dock".into(), "Studio Monitor".into()],
                                weights: vec![0.4, 0.35, 0.25],
                            },
                            decimals: None,
                        },
                    },
                    ColumnSpec {
                        name: "review_text".into(),
                        dtype: ColumnDtype::String,
                        nullable: false,
                        null_rate: 0.0,
                        unique: false,
                        description: "LLM-authored review conditioned on rating and product".into(),
                        depends_on: vec!["rating".into(), "product_category".into()],
                        constraints: ColumnConstraints::default(),
                        generator: GeneratorSpec::Llm {
                            prompt: "Write a concise, authentic 1-2 sentence customer review for a {{product_category}} that earned {{rating}}/5 stars.".into(),
                            max_tokens: 96,
                            temperature: 0.75,
                            categories: None,
                        },
                    },
                ],
            }],
        },
    ]
}
