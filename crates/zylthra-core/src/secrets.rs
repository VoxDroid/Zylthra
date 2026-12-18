use std::fmt;

use crate::error::{Result, ZylthraError};

const KEYRING_SERVICE: &str = "com.voxdroid.zylthra";

/// Wrapper that redacts secret values in Debug/Display logs and errors.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.trim().is_empty()
    }
}

impl Drop for SecretString {
    fn drop(&mut self) {
        // SAFETY: overwriting UTF-8 buffer with ASCII NUL bytes preserves valid UTF-8.
        unsafe {
            for b in self.0.as_bytes_mut() {
                std::ptr::write_volatile(b, 0);
            }
        }
        std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretString(***REDACTED***)")
    }
}

impl fmt::Display for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***REDACTED***")
    }
}

/// Resolve an API key strictly from environment variable first, then OS keyring.
/// Never reads keys from SQLite or project files.
pub fn validate_provider_id(provider_id: &str) -> Result<()> {
    if provider_id.is_empty()
        || provider_id.len() > 64
        || !provider_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return Err(ZylthraError::Provider {
            provider: provider_id.to_string(),
            message: "invalid provider identifier".into(),
        });
    }
    Ok(())
}

pub fn resolve_api_key(provider_id: &str) -> Option<SecretString> {
    if validate_provider_id(provider_id).is_err() {
        return None;
    }
    let env_name = format!(
        "ZYLTHRA_{}_API_KEY",
        provider_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            })
            .collect::<String>()
    );
    if let Ok(val) = std::env::var(&env_name) {
        let raw = SecretString::new(val);
        let trimmed = raw.expose().trim().to_string();
        drop(raw);
        if !trimmed.is_empty() {
            return Some(SecretString::new(trimmed));
        }
    }

    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, provider_id) {
        if let Ok(secret) = entry.get_password() {
            let raw = SecretString::new(secret);
            let trimmed = raw.expose().trim().to_string();
            drop(raw);
            if !trimmed.is_empty() {
                return Some(SecretString::new(trimmed));
            }
        }
    }
    None
}

pub fn store_api_key(provider_id: &str, api_key: &str) -> Result<()> {
    validate_provider_id(provider_id)?;
    let entry = keyring::Entry::new(KEYRING_SERVICE, provider_id)
        .map_err(|e| ZylthraError::Storage(format!("keyring init failed: {e}")))?;
    if api_key.trim().is_empty() {
        let _ = entry.delete_credential();
        return Ok(());
    }
    entry
        .set_password(api_key.trim())
        .map_err(|e| ZylthraError::Storage(format!("keyring store failed: {e}")))
}

pub fn delete_api_key(provider_id: &str) -> Result<()> {
    validate_provider_id(provider_id)?;
    let entry = keyring::Entry::new(KEYRING_SERVICE, provider_id)
        .map_err(|e| ZylthraError::Storage(format!("keyring init failed: {e}")))?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(ZylthraError::Storage(format!("keyring delete failed: {e}"))),
    }
}

pub fn has_api_key(provider_id: &str) -> bool {
    resolve_api_key(provider_id).is_some()
}

/// Guard against accidentally serializing plaintext API keys into project files or SQLite.
pub fn assert_no_secrets_in_text(text: &str) -> Result<()> {
    let lower = text.to_ascii_lowercase();
    let suspicious_prefixes = [
        "sk-or-v1-",
        "sk-proj-",
        "sk-ant-",
        "sk-",
        "hf_",
        "zpka_",
        "gsk_",
        "xai-",
        "aiza",
        "bearer ",
    ];
    for prefix in suspicious_prefixes {
        if lower.contains(prefix) {
            return Err(ZylthraError::SecretLeak(format!(
                "refusing to persist text containing credential prefix '{prefix}'"
            )));
        }
    }
    if lower.contains("\"api_key\"")
        || lower.contains("api_key:")
        || lower.contains("\"apikey\"")
        || lower.contains("apikey:")
        || lower.contains("api-key:")
        || lower.contains("x-api-key")
        || lower.contains("x-goog-api-key")
        || lower.contains("\"authorization\"")
        || lower.contains("authorization:")
    {
        return Err(ZylthraError::SecretLeak(
            "refusing to persist 'api_key' field in portable schema or database".into(),
        ));
    }
    Ok(())
}
