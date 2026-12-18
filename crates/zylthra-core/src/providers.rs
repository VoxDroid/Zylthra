use std::collections::HashMap;
use std::net::IpAddr;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::{Result, ZylthraError};
use crate::schema::{CellValue, ColumnSpec, DatasetSchema, GeneratorSpec};
use crate::secrets::SecretString;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionMode {
    /// Blocks all network traffic (deterministic + statistical + pattern + computed only).
    #[default]
    AirGapped,
    /// Allows loopback-only HTTP endpoints (Ollama, LM Studio, llama.cpp, vLLM).
    LocalOnly,
    /// Allows HTTPS remote providers plus loopback local runtimes.
    CloudEnabled,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    OfflineOnly,
    OpenAiCompat,
    Ollama,
    Anthropic,
    Gemini,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderConfig {
    pub id: String,
    pub label: String,
    pub kind: ProviderKind,
    pub base_url: String,
    pub model: String,
    pub is_local: bool,
    #[serde(default = "default_concurrency")]
    pub max_concurrency: usize,
    #[serde(default)]
    pub input_cost_per_1m: f64,
    #[serde(default)]
    pub output_cost_per_1m: f64,
}

fn default_concurrency() -> usize {
    4
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalRuntimeStatus {
    pub id: String,
    pub label: String,
    pub base_url: String,
    pub online: bool,
    pub latency_ms: Option<u64>,
    pub models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreflightEstimate {
    pub row_count: usize,
    pub local_columns: usize,
    pub llm_columns: usize,
    pub computed_columns: usize,
    pub estimated_input_tokens: u64,
    pub estimated_output_tokens: u64,
    pub estimated_cost_usd: f64,
    pub estimated_seconds: f64,
}

pub fn built_in_providers() -> Vec<ProviderConfig> {
    vec![
        ProviderConfig {
            id: "offline".into(),
            label: "Offline Local Engine".into(),
            kind: ProviderKind::OfflineOnly,
            base_url: String::new(),
            model: "deterministic-v3".into(),
            is_local: true,
            max_concurrency: 1,
            input_cost_per_1m: 0.0,
            output_cost_per_1m: 0.0,
        },
        ProviderConfig {
            id: "ollama".into(),
            label: "Ollama (Local)".into(),
            kind: ProviderKind::Ollama,
            base_url: "http://127.0.0.1:11434".into(),
            model: "qwen2.5:7b".into(),
            is_local: true,
            max_concurrency: 2,
            input_cost_per_1m: 0.0,
            output_cost_per_1m: 0.0,
        },
        ProviderConfig {
            id: "lmstudio".into(),
            label: "LM Studio (Local)".into(),
            kind: ProviderKind::OpenAiCompat,
            base_url: "http://127.0.0.1:1234/v1".into(),
            model: "local-model".into(),
            is_local: true,
            max_concurrency: 2,
            input_cost_per_1m: 0.0,
            output_cost_per_1m: 0.0,
        },
        ProviderConfig {
            id: "openai".into(),
            label: "OpenAI".into(),
            kind: ProviderKind::OpenAiCompat,
            base_url: "https://api.openai.com/v1".into(),
            model: "gpt-4.1-mini".into(),
            is_local: false,
            max_concurrency: 6,
            input_cost_per_1m: 0.40,
            output_cost_per_1m: 1.60,
        },
        ProviderConfig {
            id: "anthropic".into(),
            label: "Anthropic".into(),
            kind: ProviderKind::Anthropic,
            base_url: "https://api.anthropic.com".into(),
            model: "claude-haiku-4-5".into(),
            is_local: false,
            max_concurrency: 4,
            input_cost_per_1m: 0.80,
            output_cost_per_1m: 4.00,
        },
        ProviderConfig {
            id: "gemini".into(),
            label: "Google Gemini".into(),
            kind: ProviderKind::Gemini,
            base_url: "https://generativelanguage.googleapis.com".into(),
            model: "gemini-2.5-flash".into(),
            is_local: false,
            max_concurrency: 6,
            input_cost_per_1m: 0.15,
            output_cost_per_1m: 0.60,
        },
        ProviderConfig {
            id: "openrouter".into(),
            label: "OpenRouter".into(),
            kind: ProviderKind::OpenAiCompat,
            base_url: "https://openrouter.ai/api/v1".into(),
            model: "openai/gpt-4.1-mini".into(),
            is_local: false,
            max_concurrency: 6,
            input_cost_per_1m: 0.40,
            output_cost_per_1m: 1.60,
        },
        ProviderConfig {
            id: "groq".into(),
            label: "Groq".into(),
            kind: ProviderKind::OpenAiCompat,
            base_url: "https://api.groq.com/openai/v1".into(),
            model: "llama-3.3-70b-versatile".into(),
            is_local: false,
            max_concurrency: 6,
            input_cost_per_1m: 0.59,
            output_cost_per_1m: 0.79,
        },
    ]
}

pub fn is_loopback_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let clean = host.trim_start_matches('[').trim_end_matches(']');
    clean
        .parse::<IpAddr>()
        .map(|ip| ip.is_loopback())
        .unwrap_or(false)
}

fn is_blocked_v4(v4: std::net::Ipv4Addr) -> bool {
    let oct = v4.octets();
    let is_cgnat = oct[0] == 100 && (64..=127).contains(&oct[1]);
    let is_zero_net = oct[0] == 0;
    let is_bench = oct[0] == 198 && (oct[1] == 18 || oct[1] == 19);
    let is_reserved = oct[0] >= 240;
    v4.is_private()
        || v4.is_link_local()
        || v4.is_broadcast()
        || v4.is_unspecified()
        || v4.is_multicast()
        || is_cgnat
        || is_zero_net
        || is_bench
        || is_reserved
}

fn is_blocked_ip(ip: IpAddr) -> bool {
    if ip.is_loopback() {
        return false;
    }
    match ip {
        IpAddr::V4(v4) => is_blocked_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return mapped.is_loopback() || is_blocked_v4(mapped);
            }
            let segs = v6.segments();
            // Well-known NAT64 (64:ff9b::/96) and RFC 8215 local-use NAT64 (64:ff9b:1::/48)
            let is_nat64 = (segs[0] == 0x0064
                && segs[1] == 0xff9b
                && segs[2] == 0
                && segs[3] == 0
                && segs[4] == 0
                && segs[5] == 0)
                || (segs[0] == 0x0064 && segs[1] == 0xff9b && segs[2] == 0x0001);
            // Deprecated IPv4-compatible (::a.b.c.d)
            let is_ipv4_compat = segs[0..6] == [0, 0, 0, 0, 0, 0] && (segs[6] != 0 || segs[7] > 1);
            // SIIT IPv4-translated (::ffff:0:0:0/96)
            let is_siit = segs[0..4] == [0, 0, 0, 0] && segs[4] == 0xffff && segs[5] == 0;
            // 6to4 (2002::/16), Teredo (2001::/32), deprecated site-local (fec0::/10)
            let is_6to4 = segs[0] == 0x2002;
            let is_teredo = segs[0] == 0x2001 && segs[1] == 0x0000;
            let is_site_local = (segs[0] & 0xffc0) == 0xfec0;
            v6.is_unique_local()
                || v6.is_unicast_link_local()
                || v6.is_unspecified()
                || v6.is_multicast()
                || is_nat64
                || is_ipv4_compat
                || is_siit
                || is_6to4
                || is_teredo
                || is_site_local
        }
    }
}

fn is_blocked_private_ip(host: &str) -> bool {
    let clean = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = clean.parse::<IpAddr>() {
        return is_blocked_ip(ip);
    }
    false
}

pub async fn validate_endpoint_dns(
    parsed: &Url,
    mode: ExecutionMode,
) -> Result<Vec<std::net::SocketAddr>> {
    let host_raw = parsed
        .host_str()
        .ok_or_else(|| ZylthraError::NetworkPolicy("endpoint URL missing host".into()))?;
    let host = host_raw.trim_start_matches('[').trim_end_matches(']');
    let port = parsed.port_or_known_default().unwrap_or(443);
    let addrs = tokio::net::lookup_host((host, port)).await.map_err(|e| {
        ZylthraError::NetworkPolicy(format!("DNS resolution failed for '{host}': {e}"))
    })?;
    let loopback_host = is_loopback_host(host);
    let mut resolved = Vec::new();
    for sa in addrs {
        let ip = sa.ip();
        if (mode == ExecutionMode::LocalOnly || loopback_host) && !ip.is_loopback() {
            return Err(ZylthraError::NetworkPolicy(format!(
                "loopback policy blocks host '{host}' resolving to non-loopback IP"
            )));
        }
        if !loopback_host && (ip.is_loopback() || is_blocked_ip(ip)) {
            return Err(ZylthraError::NetworkPolicy(format!(
                "remote host '{host}' resolves to a blocked private/loopback/metadata IP"
            )));
        }
        resolved.push(sa);
    }
    if resolved.is_empty() {
        return Err(ZylthraError::NetworkPolicy(format!(
            "DNS resolution returned no addresses for '{host}'"
        )));
    }
    Ok(resolved)
}

/// Enforce NetworkPolicyGuard:
/// - AirGapped: rejects every URL
/// - LocalOnly: permits only loopback hosts (http or https)
/// - CloudEnabled: permits loopback (http/https) and remote HTTPS only (blocks private/metadata IPs)
pub fn validate_endpoint_url(raw_url: &str, mode: ExecutionMode) -> Result<Url> {
    if mode == ExecutionMode::AirGapped {
        return Err(ZylthraError::NetworkPolicy(
            "Air-Gapped Offline Mode blocks all network requests".into(),
        ));
    }
    let parsed = Url::parse(raw_url)
        .map_err(|e| ZylthraError::NetworkPolicy(format!("invalid endpoint URL: {e}")))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(ZylthraError::NetworkPolicy(
            "endpoint URL must not contain embedded credentials".into(),
        ));
    }
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(ZylthraError::NetworkPolicy(format!(
            "unsupported endpoint scheme '{}'",
            parsed.scheme()
        )));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| ZylthraError::NetworkPolicy("endpoint URL missing host".into()))?;
    let loopback = is_loopback_host(host);

    if mode == ExecutionMode::LocalOnly && !loopback {
        return Err(ZylthraError::NetworkPolicy(format!(
            "Local-Only Mode blocks non-loopback host '{host}'"
        )));
    }
    if !loopback && parsed.scheme() != "https" {
        return Err(ZylthraError::NetworkPolicy(format!(
            "remote provider '{host}' must use HTTPS (got '{}')",
            parsed.scheme()
        )));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(ZylthraError::NetworkPolicy(
            "endpoint URL must not contain query parameters or fragments".into(),
        ));
    }
    if !loopback && is_blocked_private_ip(host) {
        return Err(ZylthraError::NetworkPolicy(format!(
            "remote provider host '{host}' targets a blocked private/link-local IP range"
        )));
    }
    Ok(parsed)
}

pub fn estimate_preflight(
    schema: &DatasetSchema,
    row_count: usize,
    provider: &ProviderConfig,
) -> Result<PreflightEstimate> {
    let table = schema.primary_table()?;
    let mut local_cols = 0usize;
    let mut llm_cols = 0usize;
    let mut computed_cols = 0usize;
    let mut output_tok_per_row = 0u64;
    let mut input_tok_per_row = 0u64;

    for col in &table.columns {
        match &col.generator {
            GeneratorSpec::Llm {
                prompt, max_tokens, ..
            } => {
                llm_cols += 1;
                output_tok_per_row += (*max_tokens as u64).min(512);
                input_tok_per_row += (prompt.len() as u64 / 4).max(16) + 28;
            }
            GeneratorSpec::Computed { .. } => computed_cols += 1,
            _ => local_cols += 1,
        }
    }

    let est_in = input_tok_per_row * row_count as u64;
    let est_out = output_tok_per_row * row_count as u64;
    let est_cost = (est_in as f64 / 1_000_000.0) * provider.input_cost_per_1m
        + (est_out as f64 / 1_000_000.0) * provider.output_cost_per_1m;

    let est_secs = if llm_cols == 0 || provider.kind == ProviderKind::OfflineOnly {
        (row_count as f64 / 65_000.0).max(0.05)
    } else {
        let batches = (row_count as f64 / 10.0).ceil();
        let conc = provider.max_concurrency.max(1) as f64;
        (batches / conc) * 1.4
    };

    Ok(PreflightEstimate {
        row_count,
        local_columns: local_cols,
        llm_columns: llm_cols,
        computed_columns: computed_cols,
        estimated_input_tokens: est_in,
        estimated_output_tokens: est_out,
        estimated_cost_usd: (est_cost * 10000.0).round() / 10000.0,
        estimated_seconds: (est_secs * 10.0).round() / 10.0,
    })
}

/// Interpolate `{{column_name}}` placeholders using values generated in Wave 1/2.
pub fn render_prompt_template(template: &str, row: &HashMap<String, CellValue>) -> String {
    let mut out = template.to_string();
    for (k, v) in row {
        let needle = format!("{{{{{k}}}}}");
        if out.contains(&needle) {
            out = out.replace(&needle, &v.as_display_string());
        }
    }
    out
}

/// Detect local Ollama (11434) and LM Studio (1234) servers with a short timeout.
pub async fn detect_local_runtimes(mode: ExecutionMode) -> Vec<LocalRuntimeStatus> {
    detect_local_runtimes_at(mode, "http://127.0.0.1:11434", "http://127.0.0.1:1234/v1").await
}

/// Detect local Ollama and LM Studio runtimes at custom loopback URLs.
pub async fn detect_local_runtimes_at(
    mode: ExecutionMode,
    ollama_url: &str,
    lmstudio_url: &str,
) -> Vec<LocalRuntimeStatus> {
    if mode == ExecutionMode::AirGapped {
        return vec![
            LocalRuntimeStatus {
                id: "ollama".into(),
                label: "Ollama (Local)".into(),
                base_url: "http://127.0.0.1:11434".into(),
                online: false,
                latency_ms: None,
                models: vec![],
            },
            LocalRuntimeStatus {
                id: "lmstudio".into(),
                label: "LM Studio (Local)".into(),
                base_url: "http://127.0.0.1:1234/v1".into(),
                online: false,
                latency_ms: None,
                models: vec![],
            },
        ];
    }

    let client = match reqwest::Client::builder()
        .timeout(Duration::from_millis(450))
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
    {
        Ok(c) => c,
        Err(_) => {
            return vec![
                LocalRuntimeStatus {
                    id: "ollama".into(),
                    label: "Ollama (Local)".into(),
                    base_url: "http://127.0.0.1:11434".into(),
                    online: false,
                    latency_ms: None,
                    models: vec![],
                },
                LocalRuntimeStatus {
                    id: "lmstudio".into(),
                    label: "LM Studio (Local)".into(),
                    base_url: "http://127.0.0.1:1234/v1".into(),
                    online: false,
                    latency_ms: None,
                    models: vec![],
                },
            ];
        }
    };

    let mut statuses = Vec::new();

    // Probe Ollama
    let t0 = std::time::Instant::now();
    match client
        .get(format!("{}/api/tags", ollama_url.trim_end_matches('/')))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let latency = t0.elapsed().as_millis() as u64;
            let models = resp
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|v| v.get("models").and_then(|m| m.as_array()).cloned())
                .map(|arr| {
                    arr.into_iter()
                        .filter_map(|m| m.get("name").and_then(|n| n.as_str()).map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            statuses.push(LocalRuntimeStatus {
                id: "ollama".into(),
                label: "Ollama (Local)".into(),
                base_url: "http://127.0.0.1:11434".into(),
                online: true,
                latency_ms: Some(latency),
                models,
            });
        }
        _ => statuses.push(LocalRuntimeStatus {
            id: "ollama".into(),
            label: "Ollama (Local)".into(),
            base_url: "http://127.0.0.1:11434".into(),
            online: false,
            latency_ms: None,
            models: vec![],
        }),
    }

    // Probe LM Studio
    let t1 = std::time::Instant::now();
    match client
        .get(format!("{}/models", lmstudio_url.trim_end_matches('/')))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            let latency = t1.elapsed().as_millis() as u64;
            let models = resp
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|v| v.get("data").and_then(|m| m.as_array()).cloned())
                .map(|arr| {
                    arr.into_iter()
                        .filter_map(|m| m.get("id").and_then(|n| n.as_str()).map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            statuses.push(LocalRuntimeStatus {
                id: "lmstudio".into(),
                label: "LM Studio (Local)".into(),
                base_url: "http://127.0.0.1:1234/v1".into(),
                online: true,
                latency_ms: Some(latency),
                models,
            });
        }
        _ => statuses.push(LocalRuntimeStatus {
            id: "lmstudio".into(),
            label: "LM Studio (Local)".into(),
            base_url: "http://127.0.0.1:1234/v1".into(),
            online: false,
            latency_ms: None,
            models: vec![],
        }),
    }

    statuses
}

/// Execute a structured-output LLM batch request for one or more LLM columns across `rows_ctx`.
pub async fn generate_llm_batch(
    client: &reqwest::Client,
    provider: &ProviderConfig,
    api_key: Option<&SecretString>,
    mode: ExecutionMode,
    dataset_description: &str,
    llm_cols: &[&ColumnSpec],
    rows_ctx: &[HashMap<String, CellValue>],
) -> Result<Vec<HashMap<String, CellValue>>> {
    if provider.kind == ProviderKind::OfflineOnly {
        return Err(ZylthraError::Provider {
            provider: provider.id.clone(),
            message: "Offline Local Engine selected; switch to Ollama or a cloud provider to generate LLM columns".into(),
        });
    }

    let base = validate_endpoint_url(&provider.base_url, mode)?;
    if let Some(canonical) = built_in_providers()
        .into_iter()
        .find(|bp| bp.id == provider.id)
    {
        if !canonical.is_local {
            let canon_url = Url::parse(&canonical.base_url).ok();
            if canon_url.as_ref().and_then(Url::host_str) != base.host_str() {
                return Err(ZylthraError::NetworkPolicy(format!(
                    "built-in provider '{}' cannot be redirected to a different host",
                    provider.id
                )));
            }
        }
    }
    let resolved_addrs = validate_endpoint_dns(&base, mode).await?;
    let host = base
        .host_str()
        .ok_or_else(|| ZylthraError::NetworkPolicy("endpoint URL missing host".into()))?;
    let allow_slash = matches!(provider.kind, ProviderKind::OpenAiCompat);
    let model = provider.model.trim();
    let valid_model = !model.is_empty()
        && !model.contains("..")
        && !model.starts_with('/')
        && !model.ends_with('/')
        && !model.contains("//")
        && model.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '-' | '_' | '.' | ':')
                || (allow_slash && c == '/')
        });
    if !valid_model {
        return Err(ZylthraError::Provider {
            provider: provider.id.clone(),
            message: "invalid characters in model identifier".into(),
        });
    }
    // Pin validated DNS addresses on the HTTP client to eliminate DNS rebinding (TOCTOU SSRF).
    let _ = client;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .resolve_to_addrs(host, &resolved_addrs)
        .build()
        .map_err(|e| ZylthraError::Provider {
            provider: provider.id.clone(),
            message: format!("pinned HTTP client init failed: {e}"),
        })?;
    let base_trimmed = base.as_str().trim_end_matches('/');

    // Build lowest-common-denominator JSON schema for rows
    let mut col_props = serde_json::Map::new();
    let mut col_names = Vec::new();
    let mut max_tokens: u32 = 256;
    let mut temperature: f32 = 0.7;

    for col in llm_cols {
        col_names.push(serde_json::Value::String(col.name.clone()));
        col_props.insert(col.name.clone(), serde_json::json!({ "type": "string" }));
        if let GeneratorSpec::Llm {
            max_tokens: mt,
            temperature: t,
            ..
        } = &col.generator
        {
            max_tokens = max_tokens.max(*mt * rows_ctx.len() as u32);
            temperature = *t;
        }
    }

    let row_instructions: Vec<String> = rows_ctx
        .iter()
        .enumerate()
        .map(|(i, ctx)| {
            let parts: Vec<String> = llm_cols
                .iter()
                .map(|c| {
                    if let GeneratorSpec::Llm { prompt, .. } = &c.generator {
                        format!("{}: {}", c.name, render_prompt_template(prompt, ctx))
                    } else {
                        c.name.clone()
                    }
                })
                .collect();
            format!("Row {}: {}", i + 1, parts.join(" | "))
        })
        .collect();

    let system_prompt = format!(
        "You are a synthetic tabular data generator. Dataset context: {dataset_description}. \
         Return ONLY valid JSON matching {{\"rows\": [ ... ]}} with exactly {} objects.",
        rows_ctx.len()
    );
    let user_prompt = row_instructions.join("\n");

    let json_schema = serde_json::json!({
        "type": "object",
        "properties": {
            "rows": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": col_props,
                    "required": col_names,
                    "additionalProperties": false
                }
            }
        },
        "required": ["rows"],
        "additionalProperties": false
    });

    let mut attempt = 0u32;
    let max_attempts = 3u32;

    loop {
        attempt += 1;
        let resp_res = match provider.kind {
            ProviderKind::OpenAiCompat | ProviderKind::Ollama => {
                let endpoint =
                    if provider.kind == ProviderKind::Ollama && !base_trimmed.ends_with("/v1") {
                        format!("{base_trimmed}/v1/chat/completions")
                    } else {
                        format!("{base_trimmed}/chat/completions")
                    };
                let mut req = client.post(&endpoint).json(&serde_json::json!({
                    "model": model,
                    "temperature": temperature,
                    "max_tokens": max_tokens.min(4096),
                    "messages": [
                        { "role": "system", "content": system_prompt },
                        { "role": "user", "content": user_prompt }
                    ],
                    "response_format": {
                        "type": "json_schema",
                        "json_schema": {
                            "name": "zylthra_rows",
                            "strict": true,
                            "schema": json_schema
                        }
                    }
                }));
                if let Some(key) = api_key {
                    req = req.bearer_auth(key.expose());
                }
                req.send().await
            }
            ProviderKind::Anthropic => {
                let endpoint = format!("{base_trimmed}/v1/messages");
                let mut req = client
                    .post(&endpoint)
                    .header("anthropic-version", "2023-06-01")
                    .json(&serde_json::json!({
                        "model": model,
                        "max_tokens": max_tokens.min(4096),
                        "temperature": temperature,
                        "system": system_prompt,
                        "messages": [
                            { "role": "user", "content": user_prompt }
                        ]
                    }));
                if let Some(key) = api_key {
                    req = req.header("x-api-key", key.expose());
                }
                req.send().await
            }
            ProviderKind::Gemini => {
                let key_str = api_key.map(SecretString::expose).unwrap_or("");
                let endpoint = format!("{base_trimmed}/v1beta/models/{model}:generateContent");
                client
                    .post(&endpoint)
                    .header("x-goog-api-key", key_str)
                    .json(&serde_json::json!({
                        "contents": [{ "parts": [{ "text": format!("{system_prompt}\n\n{user_prompt}") }] }],
                        "generationConfig": {
                            "temperature": temperature,
                            "maxOutputTokens": max_tokens.min(4096),
                            "responseMimeType": "application/json",
                            "responseJsonSchema": json_schema
                        }
                    }))
                    .send()
                    .await
            }
            ProviderKind::OfflineOnly => unreachable!(),
        };

        match resp_res {
            Ok(resp) => {
                let status = resp.status();
                if (status.as_u16() == 429 || status.is_server_error()) && attempt < max_attempts {
                    let backoff_ms = 250u64 * (1u64 << attempt);
                    tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
                    continue;
                }
                if !status.is_success() {
                    let body = resp.text().await.unwrap_or_default();
                    return Err(ZylthraError::Provider {
                        provider: provider.id.clone(),
                        message: format!(
                            "HTTP {}: {}",
                            status.as_u16(),
                            body.chars().take(240).collect::<String>()
                        ),
                    });
                }
                let json: serde_json::Value =
                    resp.json().await.map_err(|e| ZylthraError::Provider {
                        provider: provider.id.clone(),
                        message: format!("invalid JSON response: {e}"),
                    })?;

                let content_str =
                    extract_content_string(provider.kind, &json).ok_or_else(|| {
                        ZylthraError::Provider {
                            provider: provider.id.clone(),
                            message: "provider returned empty content payload".into(),
                        }
                    })?;

                let parsed: serde_json::Value =
                    serde_json::from_str(&content_str).map_err(|e| ZylthraError::Provider {
                        provider: provider.id.clone(),
                        message: format!("structured output JSON parse failed: {e}"),
                    })?;

                let arr = parsed
                    .get("rows")
                    .and_then(|r| r.as_array())
                    .ok_or_else(|| ZylthraError::Provider {
                        provider: provider.id.clone(),
                        message: "structured output missing 'rows' array".into(),
                    })?;

                let mut out = Vec::with_capacity(rows_ctx.len());
                for idx in 0..rows_ctx.len() {
                    let mut map = HashMap::new();
                    if let Some(obj) = arr.get(idx).and_then(|v| v.as_object()) {
                        for col in llm_cols {
                            let val = obj
                                .get(&col.name)
                                .map(json_value_to_cell)
                                .unwrap_or(CellValue::Null);
                            map.insert(col.name.clone(), val);
                        }
                    }
                    out.push(map);
                }
                return Ok(out);
            }
            Err(e) if attempt < max_attempts => {
                let backoff_ms = 250u64 * (1u64 << attempt);
                tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
                let _ = e;
            }
            Err(e) => {
                return Err(ZylthraError::Provider {
                    provider: provider.id.clone(),
                    message: format!("network request failed: {e}"),
                });
            }
        }
    }
}

fn extract_content_string(kind: ProviderKind, json: &serde_json::Value) -> Option<String> {
    match kind {
        ProviderKind::OpenAiCompat | ProviderKind::Ollama => json
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .map(String::from),
        ProviderKind::Anthropic => json
            .pointer("/content/0/text")
            .and_then(|v| v.as_str())
            .map(String::from),
        ProviderKind::Gemini => json
            .pointer("/candidates/0/content/parts/0/text")
            .and_then(|v| v.as_str())
            .map(String::from),
        ProviderKind::OfflineOnly => None,
    }
}

fn json_value_to_cell(v: &serde_json::Value) -> CellValue {
    match v {
        serde_json::Value::Null => CellValue::Null,
        serde_json::Value::Bool(b) => CellValue::Bool(*b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                CellValue::Int(i)
            } else {
                CellValue::Float(n.as_f64().unwrap_or(0.0))
            }
        }
        serde_json::Value::String(s) => CellValue::String(s.clone()),
        other => CellValue::String(other.to_string()),
    }
}
