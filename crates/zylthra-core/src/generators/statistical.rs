use chrono::{DateTime, Duration, NaiveDate, Utc};
use rand::RngExt;
use rand_chacha::ChaCha8Rng;
use rand_distr::weighted::WeightedIndex;
use rand_distr::{Distribution, Exp, LogNormal, Normal, Poisson};

use crate::error::{Result, ZylthraError};
use crate::schema::{CellValue, ColumnConstraints, ColumnDtype, DistributionSpec};

fn clamp_value(val: f64, constraints: &ColumnConstraints) -> f64 {
    let mut v = val;
    if let Some(mn) = constraints.min {
        if v < mn {
            v = mn;
        }
    }
    if let Some(mx) = constraints.max {
        if v > mx {
            v = mx;
        }
    }
    v
}

fn round_decimals(val: f64, decimals: Option<u32>) -> f64 {
    if let Some(d) = decimals {
        let factor = 10_f64.powi(d.min(12) as i32);
        let rounded = (val * factor).round() / factor;
        if rounded.is_finite() {
            rounded
        } else {
            val
        }
    } else {
        val
    }
}

pub fn generate_statistical(
    distribution: &DistributionSpec,
    dtype: ColumnDtype,
    constraints: &ColumnConstraints,
    decimals: Option<u32>,
    rng: &mut ChaCha8Rng,
) -> Result<CellValue> {
    match distribution {
        DistributionSpec::Uniform { min, max } => {
            if !min.is_finite() || !max.is_finite() || min > max || !(*max - *min).is_finite() {
                return Err(ZylthraError::SchemaValidation(
                    "uniform bounds must be finite with min <= max".into(),
                ));
            }
            let v = if *min == *max {
                *min
            } else {
                rng.random_range(*min..=*max)
            };
            Ok(numeric_to_cell(v, dtype, constraints, decimals))
        }
        DistributionSpec::Normal { mean, std_dev } => {
            if !mean.is_finite() || !std_dev.is_finite() || *std_dev <= 0.0 {
                return Err(ZylthraError::SchemaValidation(
                    "normal mean must be finite and std_dev > 0".into(),
                ));
            }
            let dist = Normal::new(*mean, *std_dev)
                .map_err(|e| ZylthraError::SchemaValidation(format!("normal dist: {e}")))?;
            let sampled = dist.sample(rng);
            let v = if sampled.is_finite() { sampled } else { *mean };
            Ok(numeric_to_cell(v, dtype, constraints, decimals))
        }
        DistributionSpec::Lognormal { mean, sigma } => {
            if !mean.is_finite() || !sigma.is_finite() || *sigma <= 0.0 {
                return Err(ZylthraError::SchemaValidation(
                    "lognormal mean must be finite and sigma > 0".into(),
                ));
            }
            let dist = LogNormal::new(*mean, *sigma)
                .map_err(|e| ZylthraError::SchemaValidation(format!("lognormal dist: {e}")))?;
            let sampled = dist.sample(rng);
            let v = if sampled.is_finite() {
                sampled
            } else {
                mean.exp().min(f64::MAX / 2.0)
            };
            Ok(numeric_to_cell(v, dtype, constraints, decimals))
        }
        DistributionSpec::Exponential { lambda } => {
            if !lambda.is_finite() || *lambda <= 0.0 {
                return Err(ZylthraError::SchemaValidation(
                    "exponential lambda must be finite and > 0".into(),
                ));
            }
            let dist = Exp::new(*lambda)
                .map_err(|e| ZylthraError::SchemaValidation(format!("exponential dist: {e}")))?;
            let sampled = dist.sample(rng);
            let v = if sampled.is_finite() { sampled } else { 0.0 };
            Ok(numeric_to_cell(v, dtype, constraints, decimals))
        }
        DistributionSpec::Poisson { lambda } => {
            if !lambda.is_finite() || *lambda <= 0.0 {
                return Err(ZylthraError::SchemaValidation(
                    "poisson lambda must be finite and > 0".into(),
                ));
            }
            let dist = Poisson::new(*lambda)
                .map_err(|e| ZylthraError::SchemaValidation(format!("poisson dist: {e}")))?;
            let sampled = dist.sample(rng);
            let v = if sampled.is_finite() {
                sampled
            } else {
                *lambda
            };
            Ok(numeric_to_cell(v, dtype, constraints, decimals))
        }
        DistributionSpec::WeightedChoice { choices, weights } => {
            if choices.is_empty() {
                return Err(ZylthraError::SchemaValidation(
                    "weighted_choice choices cannot be empty".into(),
                ));
            }
            if !weights.is_empty() && weights.len() != choices.len() {
                return Err(ZylthraError::SchemaValidation(
                    "weighted_choice weights length must match choices length".into(),
                ));
            }
            let idx = if weights.is_empty() {
                rng.random_range(0..choices.len())
            } else {
                let dist = WeightedIndex::new(weights)
                    .map_err(|e| ZylthraError::SchemaValidation(format!("invalid weights: {e}")))?;
                dist.sample(rng)
            };
            Ok(CellValue::String(choices[idx].clone()))
        }
        DistributionSpec::BooleanRate { true_probability } => {
            if !true_probability.is_finite() {
                return Err(ZylthraError::SchemaValidation(
                    "boolean_rate true_probability must be finite".into(),
                ));
            }
            Ok(CellValue::Bool(
                rng.random_bool(true_probability.clamp(0.0, 1.0)),
            ))
        }
        DistributionSpec::DateRange { start, end } => {
            let s = NaiveDate::parse_from_str(start, "%Y-%m-%d").map_err(|e| {
                ZylthraError::SchemaValidation(format!("invalid start date '{start}': {e}"))
            })?;
            let e = NaiveDate::parse_from_str(end, "%Y-%m-%d").map_err(|e| {
                ZylthraError::SchemaValidation(format!("invalid end date '{end}': {e}"))
            })?;
            if s > e {
                return Err(ZylthraError::SchemaValidation(format!(
                    "date_range start ({start}) > end ({end})"
                )));
            }
            let days = (e - s).num_days();
            let offset = if days == 0 {
                0
            } else {
                rng.random_range(0..=days)
            };
            let chosen = s + Duration::days(offset);
            Ok(CellValue::String(chosen.format("%Y-%m-%d").to_string()))
        }
        DistributionSpec::DatetimeRange { start, end } => {
            let s = DateTime::parse_from_rfc3339(start)
                .map(|dt| dt.with_timezone(&Utc))
                .map_err(|e| {
                    ZylthraError::SchemaValidation(format!("invalid start datetime '{start}': {e}"))
                })?;
            let e = DateTime::parse_from_rfc3339(end)
                .map(|dt| dt.with_timezone(&Utc))
                .map_err(|e| {
                    ZylthraError::SchemaValidation(format!("invalid end datetime '{end}': {e}"))
                })?;
            if s > e {
                return Err(ZylthraError::SchemaValidation(
                    "datetime_range start > end".into(),
                ));
            }
            let secs = (e - s).num_seconds();
            let offset = if secs == 0 {
                0
            } else {
                rng.random_range(0..=secs)
            };
            let chosen = s + Duration::seconds(offset);
            Ok(CellValue::String(chosen.to_rfc3339()))
        }
    }
}

fn numeric_to_cell(
    v: f64,
    dtype: ColumnDtype,
    constraints: &ColumnConstraints,
    decimals: Option<u32>,
) -> CellValue {
    match dtype {
        ColumnDtype::Integer => {
            let clamped = clamp_value(v.round(), constraints);
            CellValue::Int(clamped.clamp(i64::MIN as f64, i64::MAX as f64) as i64)
        }
        _ => {
            let clamped = clamp_value(v, constraints);
            CellValue::Float(round_decimals(clamped, decimals))
        }
    }
}
