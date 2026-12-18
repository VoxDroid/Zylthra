use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::schema::{CellValue, DataRow};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopValue {
    pub value: String,
    pub count: usize,
    pub share_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NumericStats {
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub std_dev: f64,
    pub p05: f64,
    pub p50: f64,
    pub p95: f64,
    pub histogram: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnQuality {
    pub name: String,
    pub null_count: usize,
    pub null_rate_pct: f64,
    pub distinct_count: usize,
    pub uniqueness_pct: f64,
    pub top_values: Vec<TopValue>,
    pub numeric: Option<NumericStats>,
    pub min_len: Option<usize>,
    pub mean_len: Option<f64>,
    pub max_len: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityReport {
    pub total_rows: usize,
    pub column_count: usize,
    pub duplicate_rows: usize,
    pub columns: Vec<ColumnQuality>,
}

pub fn profile_dataset(columns: &[String], rows: &[DataRow]) -> QualityReport {
    let total_rows = rows.len();
    let mut seen_rows: HashSet<String> = HashSet::with_capacity(total_rows);
    let mut duplicate_rows = 0usize;

    for row in rows {
        let mut key = String::new();
        for (_, v) in row {
            let s = v.as_display_string();
            let tag = if v.is_null() { 'N' } else { 'V' };
            key.push(tag);
            key.push_str(&s.len().to_string());
            key.push(':');
            key.push_str(&s);
            key.push(';');
        }
        if !seen_rows.insert(key) {
            duplicate_rows += 1;
        }
    }

    let mut col_reports = Vec::with_capacity(columns.len());
    for (col_idx, col_name) in columns.iter().enumerate() {
        let mut null_count = 0usize;
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut nums: Vec<f64> = Vec::new();
        let mut str_lens: Vec<usize> = Vec::new();

        for row in rows {
            let val = row.get(col_idx).map(|(_, v)| v).unwrap_or(&CellValue::Null);
            if val.is_null() {
                null_count += 1;
                continue;
            }
            let disp = val.as_display_string();
            *counts.entry(disp.clone()).or_insert(0) += 1;

            match val {
                CellValue::Int(i) => nums.push(*i as f64),
                CellValue::Float(f) if f.is_finite() => nums.push(*f),
                CellValue::String(s) => str_lens.push(s.chars().count()),
                _ => {}
            }
        }

        let non_null = total_rows.saturating_sub(null_count);
        let distinct_count = counts.len();
        let null_rate_pct = if total_rows == 0 {
            0.0
        } else {
            ((null_count as f64 / total_rows as f64) * 1000.0).round() / 10.0
        };
        let uniqueness_pct = if non_null == 0 {
            0.0
        } else {
            ((distinct_count as f64 / non_null as f64) * 1000.0).round() / 10.0
        };

        let mut pairs: Vec<(String, usize)> = counts.into_iter().collect();
        pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let top_values: Vec<TopValue> = pairs
            .into_iter()
            .take(5)
            .map(|(value, count)| {
                // pairs is non-empty only when non_null > 0
                let share = ((count as f64 / non_null as f64) * 1000.0).round() / 10.0;
                TopValue {
                    value,
                    count,
                    share_pct: share,
                }
            })
            .collect();

        let numeric = if !nums.is_empty() && nums.len() == non_null {
            Some(compute_numeric_stats(&mut nums))
        } else {
            None
        };

        let (min_len, mean_len, max_len) = if !str_lens.is_empty() {
            let mn = *str_lens.iter().min().unwrap_or(&0);
            let mx = *str_lens.iter().max().unwrap_or(&0);
            let sum: usize = str_lens.iter().sum();
            let avg = ((sum as f64 / str_lens.len() as f64) * 10.0).round() / 10.0;
            (Some(mn), Some(avg), Some(mx))
        } else {
            (None, None, None)
        };

        col_reports.push(ColumnQuality {
            name: col_name.clone(),
            null_count,
            null_rate_pct,
            distinct_count,
            uniqueness_pct,
            top_values,
            numeric,
            min_len,
            mean_len,
            max_len,
        });
    }

    QualityReport {
        total_rows,
        column_count: columns.len(),
        duplicate_rows,
        columns: col_reports,
    }
}

fn compute_numeric_stats(nums: &mut [f64]) -> NumericStats {
    nums.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = nums.len();
    let min = nums[0];
    let max = nums[n - 1];
    let mean = nums.iter().sum::<f64>() / n as f64;
    let var = nums.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64;
    let std_dev = var.sqrt();

    let quantile = |q: f64| -> f64 {
        let idx = ((n - 1) as f64 * q).round() as usize;
        nums[idx.min(n - 1)]
    };

    let bins = 10usize;
    let mut histogram = vec![0usize; bins];
    let span = (max - min).max(1e-9);
    for &v in nums.iter() {
        let b = (((v - min) / span) * (bins as f64)).floor() as usize;
        histogram[b.min(bins - 1)] += 1;
    }

    let r2 = |v: f64| (v * 100.0).round() / 100.0;
    NumericStats {
        min: r2(min),
        max: r2(max),
        mean: r2(mean),
        std_dev: r2(std_dev),
        p05: r2(quantile(0.05)),
        p50: r2(quantile(0.50)),
        p95: r2(quantile(0.95)),
        histogram,
    }
}
