use chrono::{DateTime, Duration, NaiveDate, Utc};
use rand::Rng;
use rand_chacha::ChaCha8Rng;
use rand_distr::{Distribution, Exp, LogNormal, Normal, Poisson, WeightedIndex};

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
        (val * factor).round() / factor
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
            let v = if (max - min).abs() < f64::EPSILON {
                *min
            } else {
                rng.gen_range(*min..=*max)
            };
            let v = clamp_value(v, constraints);
            Ok(numeric_to_cell(v, dtype, decimals))
        }
        DistributionSpec::Normal { mean, std_dev } => {
            let dist = Normal::new(*mean, *std_dev)
                .map_err(|e| ZylthraError::SchemaValidation(format!("normal dist: {e}")))?;
            let v = clamp_value(dist.sample(rng), constraints);
            Ok(numeric_to_cell(v, dtype, decimals))
        }
        DistributionSpec::Lognormal { mean, sigma } => {
            let dist = LogNormal::new(*mean, *sigma)
                .map_err(|e| ZylthraError::SchemaValidation(format!("lognormal dist: {e}")))?;
            let v = clamp_value(dist.sample(rng), constraints);
            Ok(numeric_to_cell(v, dtype, decimals))
        }
        DistributionSpec::Exponential { lambda } => {
            let dist = Exp::new(*lambda)
                .map_err(|e| ZylthraError::SchemaValidation(format!("exponential dist: {e}")))?;
            let v = clamp_value(dist.sample(rng), constraints);
            Ok(numeric_to_cell(v, dtype, decimals))
        }
        DistributionSpec::Poisson { lambda } => {
            let dist = Poisson::new(*lambda)
                .map_err(|e| ZylthraError::SchemaValidation(format!("poisson dist: {e}")))?;
            let v = clamp_value(dist.sample(rng), constraints);
            Ok(numeric_to_cell(v, dtype, decimals))
        }
        DistributionSpec::WeightedChoice { choices, weights } => {
            if choices.is_empty() {
                return Err(ZylthraError::SchemaValidation(
                    "weighted_choice choices cannot be empty".into(),
                ));
            }
            let idx = if weights.is_empty() {
                rng.gen_range(0..choices.len())
            } else {
                let dist = WeightedIndex::new(weights)
                    .map_err(|e| ZylthraError::SchemaValidation(format!("invalid weights: {e}")))?;
                dist.sample(rng)
            };
            Ok(CellValue::String(choices[idx].clone()))
        }
        DistributionSpec::BooleanRate { true_probability } => Ok(CellValue::Bool(
            rng.gen_bool(true_probability.clamp(0.0, 1.0)),
        )),
        DistributionSpec::DateRange { start, end } => {
            let s = NaiveDate::parse_from_str(start, "%Y-%m-%d").map_err(|e| {
                ZylthraError::SchemaValidation(format!("invalid start date '{start}': {e}"))
            })?;
            let e = NaiveDate::parse_from_str(end, "%Y-%m-%d").map_err(|e| {
                ZylthraError::SchemaValidation(format!("invalid end date '{end}': {e}"))
            })?;
            let days = (e - s).num_days().max(0);
            let offset = if days == 0 {
                0
            } else {
                rng.gen_range(0..=days)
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
            let secs = (e - s).num_seconds().max(0);
            let offset = if secs == 0 {
                0
            } else {
                rng.gen_range(0..=secs)
            };
            let chosen = s + Duration::seconds(offset);
            Ok(CellValue::String(chosen.to_rfc3339()))
        }
    }
}

fn numeric_to_cell(v: f64, dtype: ColumnDtype, decimals: Option<u32>) -> CellValue {
    match dtype {
        ColumnDtype::Integer => CellValue::Int(v.round() as i64),
        _ => CellValue::Float(round_decimals(v, decimals)),
    }
}
