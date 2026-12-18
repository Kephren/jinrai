use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use calamine::{Data, Reader, open_workbook_auto};
use chrono::Utc;
use regex::Regex;
use rust_xlsxwriter::{Format, Formula, Workbook as XlsxWorkbook};
use serde::{Deserialize, Serialize};

use crate::workspace::{
    BACKUP_DIR_NAME, DiffSummary, resolve_workspace_path, unified_diff,
};

pub const MAX_TABLE_FILE_BYTES: u64 = 25 * 1024 * 1024; // 25 MiB

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TableFileKind {
    Csv,
    Tsv,
    Xlsx,
    Xls,
    Ods,
}

impl TableFileKind {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "csv" => Some(Self::Csv),
            "tsv" => Some(Self::Tsv),
            "xlsx" => Some(Self::Xlsx),
            "xls" => Some(Self::Xls),
            "ods" => Some(Self::Ods),
            _ => None,
        }
    }

    pub fn is_delimited(self) -> bool {
        matches!(self, Self::Csv | Self::Tsv)
    }

    pub fn is_excel(self) -> bool {
        matches!(self, Self::Xlsx | Self::Xls | Self::Ods)
    }

    pub fn is_writable(self) -> bool {
        matches!(self, Self::Csv | Self::Tsv | Self::Xlsx)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Csv => "CSV",
            Self::Tsv => "TSV",
            Self::Xlsx => "Excel (.xlsx)",
            Self::Xls => "Excel (.xls, read-only)",
            Self::Ods => "ODS (read-only)",
        }
    }
}

pub fn is_table_path(path: &Path) -> bool {
    TableFileKind::from_path(path).is_some()
}

pub fn is_excel_path(path: &Path) -> bool {
    TableFileKind::from_path(path).is_some_and(TableFileKind::is_excel)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuoteWritePolicy {
    Minimal,
    Always,
    Never,
}

impl QuoteWritePolicy {
    pub fn next(self) -> Self {
        match self {
            Self::Minimal => Self::Always,
            Self::Always => Self::Never,
            Self::Never => Self::Minimal,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Minimal => "Minimal",
            Self::Always => "Always",
            Self::Never => "Never",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "minimal" | "necessary" | "auto" => Some(Self::Minimal),
            "always" | "all" => Some(Self::Always),
            "never" | "none" | "off" => Some(Self::Never),
            _ => None,
        }
    }

    fn to_csv_quote_style(self) -> csv::QuoteStyle {
        match self {
            Self::Minimal => csv::QuoteStyle::Necessary,
            Self::Always => csv::QuoteStyle::Always,
            Self::Never => csv::QuoteStyle::Never,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelimitedConfig {
    pub delimiter: u8,
    pub double_quoted: bool,
    pub quote_on_write: QuoteWritePolicy,
    pub has_header: bool,
}

impl Default for DelimitedConfig {
    fn default() -> Self {
        Self {
            delimiter: b',',
            double_quoted: true,
            quote_on_write: QuoteWritePolicy::Minimal,
            has_header: true,
        }
    }
}

impl DelimitedConfig {
    pub fn delimiter_label(&self) -> String {
        match self.delimiter {
            b',' => "Comma (,)".to_string(),
            b'\t' => "Tab (\\t)".to_string(),
            b'|' => "Pipe (|)".to_string(),
            b';' => "Semi (;)".to_string(),
            b => format!("Custom ({})", b as char),
        }
    }

    pub fn delimiter_short(&self) -> String {
        match self.delimiter {
            b',' => ",".to_string(),
            b'\t' => "Tab".to_string(),
            b'|' => "|".to_string(),
            b';' => ";".to_string(),
            b => (b as char).to_string(),
        }
    }

    pub fn parse_delimiter(spec: &str) -> Option<u8> {
        let trimmed = spec.trim();
        match trimmed.to_ascii_lowercase().as_str() {
            "comma" | "," => Some(b','),
            "tab" | "\\t" | "tsv" => Some(b'\t'),
            "pipe" | "|" => Some(b'|'),
            "semi" | "semicolon" | ";" => Some(b';'),
            "space" => Some(b' '),
            _ => {
                let mut chars = trimmed.chars();
                let ch = chars.next()?;
                if chars.next().is_none() && ch.is_ascii() && ch != '\n' && ch != '\r' {
                    Some(ch as u8)
                } else {
                    None
                }
            }
        }
    }
}

/// Converts any column title into a strict lowercase underscore key (`monthly_revenue`, `col_1`).
/// Automatic keys (when headerless or blank) ALWAYS follow `col_1`, `col_2`, ...
pub fn normalize_column_key(raw: &str, col_index: usize) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_underscore = true;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore {
            out.push('_');
            prev_underscore = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        format!("col_{}", col_index + 1)
    } else {
        out
    }
}

/// Converts 0-based column index to Excel column letters (0 -> "A", 25 -> "Z", 26 -> "AA").
pub fn excel_col_letter(mut col_idx: usize) -> String {
    let mut chars = Vec::new();
    loop {
        chars.push((b'A' + (col_idx % 26) as u8) as char);
        if col_idx < 26 {
            break;
        }
        col_idx = col_idx / 26 - 1;
    }
    chars.into_iter().rev().collect()
}

/// Parses an Excel column letter ("A" -> 0, "AA" -> 26).
pub fn parse_excel_col_letter(s: &str) -> Option<usize> {
    let trimmed = s.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let mut acc: usize = 0;
    for b in trimmed.bytes() {
        let v = (b.to_ascii_uppercase() - b'A') as usize + 1;
        acc = acc.checked_mul(26)?.checked_add(v)?;
    }
    acc.checked_sub(1)
}

/// Parses an Excel A1 cell coordinate like "B4" -> (row_1based = 4, col_0based = 1).
pub fn parse_a1_cell(coord: &str) -> Option<(usize, usize)> {
    let s = coord.trim().trim_start_matches('$');
    let split = s.find(|c: char| c.is_ascii_digit())?;
    let col_part = s[..split].trim_end_matches('$');
    let row_part = &s[split..];
    let col = parse_excel_col_letter(col_part)?;
    let row: usize = row_part.parse().ok()?;
    if row == 0 {
        return None;
    }
    Some((row, col))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CellValue {
    Empty,
    Number(f64),
    Bool(bool),
    Formula { expr: String, cached: String },
    Text(String),
}

impl CellValue {
    pub fn parse_raw(raw: &str) -> Self {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Self::Empty;
        }
        if trimmed.starts_with('=') && trimmed.len() > 1 {
            return Self::Formula {
                expr: trimmed.to_string(),
                cached: trimmed.to_string(),
            };
        }
        if trimmed.eq_ignore_ascii_case("true") {
            return Self::Bool(true);
        }
        if trimmed.eq_ignore_ascii_case("false") {
            return Self::Bool(false);
        }
        // Only treat plain finite numbers (no leading zeros like ZIP codes "01234") as native Number
        let plain_num = !trimmed.starts_with('0')
            || trimmed == "0"
            || trimmed.starts_with("0.")
            || trimmed.starts_with("-0.");
        if plain_num
            && let Ok(v) = trimmed.parse::<f64>()
            && v.is_finite()
        {
            return Self::Number(v);
        }
        Self::Text(raw.to_string())
    }

    pub fn display(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Number(v) => format_number_compact(*v),
            Self::Bool(b) => {
                if *b {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            Self::Formula { expr, cached } => {
                if !cached.is_empty() {
                    cached.clone()
                } else {
                    expr.clone()
                }
            }
            Self::Text(s) => s.clone(),
        }
    }

    pub fn raw_for_delimited(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Number(v) => format_number_compact(*v),
            Self::Bool(b) => b.to_string(),
            Self::Formula { expr, .. } => expr.clone(),
            Self::Text(s) => s.clone(),
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Self::Empty => true,
            Self::Text(s) => s.trim().is_empty(),
            _ => false,
        }
    }

    /// Parses numeric value even from currency (`$1,250.50`), accounting (`(450)`), or percentages (`12.5%`).
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(v) => Some(*v),
            Self::Formula { cached, .. } => parse_formatted_number(cached).map(|(v, _)| v),
            Self::Text(s) => parse_formatted_number(s).map(|(v, _)| v),
            _ => None,
        }
    }

    pub fn is_numeric_like(&self) -> bool {
        self.as_number().is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColumnType {
    Number,
    Currency,
    Percent,
    Bool,
    Date,
    Text,
    Empty,
}

impl ColumnType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Number => "Number",
            Self::Currency => "Currency",
            Self::Percent => "Percent",
            Self::Bool => "Bool",
            Self::Date => "Date",
            Self::Text => "Text",
            Self::Empty => "Empty",
        }
    }

    pub fn is_numeric(self) -> bool {
        matches!(self, Self::Number | Self::Currency | Self::Percent)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnProfile {
    pub index: usize,
    pub excel_col: String,
    pub header: String,
    pub key: String,
    pub col_type: ColumnType,
    pub non_empty: usize,
    pub empty_count: usize,
    pub unique_count: usize,
    pub numeric_count: usize,
    pub sum: Option<f64>,
    pub avg: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl ColumnProfile {
    pub fn format_summary(&self) -> String {
        if self.col_type.is_numeric() && self.numeric_count > 0 {
            let sum = self.sum.map(format_number_commas).unwrap_or_default();
            let avg = self.avg.map(format_number_commas).unwrap_or_default();
            let min = self.min.map(format_number_commas).unwrap_or_default();
            let max = self.max.map(format_number_commas).unwrap_or_default();
            let suffix = if self.col_type == ColumnType::Percent {
                "%"
            } else {
                ""
            };
            let prefix = if self.col_type == ColumnType::Currency {
                "$"
            } else {
                ""
            };
            format!(
                "{} [{} • {}] • count: {} • sum: {prefix}{sum}{suffix} • avg: {prefix}{avg}{suffix} • min: {prefix}{min}{suffix} • max: {prefix}{max}{suffix}",
                self.header,
                self.key,
                self.col_type.label(),
                self.numeric_count
            )
        } else {
            format!(
                "{} [{} • {}] • count: {} • unique: {} • empty: {}",
                self.header,
                self.key,
                self.col_type.label(),
                self.non_empty,
                self.unique_count,
                self.empty_count
            )
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableSheet {
    pub name: String,
    pub has_header: bool,
    pub columns: Vec<ColumnProfile>,
    pub rows: Vec<Vec<CellValue>>,
}

impl TableSheet {
    pub fn from_raw_rows(name: String, mut raw_rows: Vec<Vec<CellValue>>, has_header: bool) -> Self {
        let max_cols = raw_rows.iter().map(Vec::len).max().unwrap_or(0);
        let raw_headers = if has_header && !raw_rows.is_empty() {
            let hdr = raw_rows.remove(0);
            Some(hdr.into_iter().map(|c| c.display()).collect::<Vec<_>>())
        } else {
            None
        };
        for row in &mut raw_rows {
            if row.len() < max_cols {
                row.resize(max_cols, CellValue::Empty);
            }
        }
        let mut sheet = Self {
            name,
            has_header,
            columns: Vec::new(),
            rows: raw_rows,
        };
        sheet.recompute_profiles(raw_headers, max_cols);
        sheet
    }

    pub fn recompute_profiles(&mut self, explicit_headers: Option<Vec<String>>, min_cols: usize) {
        let num_cols = self
            .rows
            .iter()
            .map(Vec::len)
            .max()
            .unwrap_or(0)
            .max(min_cols)
            .max(explicit_headers.as_ref().map_or(0, Vec::len));

        for row in &mut self.rows {
            if row.len() < num_cols {
                row.resize(num_cols, CellValue::Empty);
            }
        }

        let prev_headers: Vec<String> = self.columns.iter().map(|c| c.header.clone()).collect();
        let mut used_keys: HashSet<String> = HashSet::new();
        let mut profiles = Vec::with_capacity(num_cols);

        for c in 0..num_cols {
            let auto_key = format!("col_{}", c + 1);
            let raw_header = if !self.has_header {
                auto_key.clone()
            } else {
                explicit_headers
                    .as_ref()
                    .and_then(|h| h.get(c))
                    .or_else(|| prev_headers.get(c))
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| auto_key.clone())
            };

            let base_key = if self.has_header {
                normalize_column_key(&raw_header, c)
            } else {
                auto_key.clone()
            };
            let mut key = base_key.clone();
            let mut dup = 2usize;
            while !used_keys.insert(key.clone()) {
                key = format!("{base_key}_{dup}");
                dup += 1;
            }

            let mut non_empty = 0usize;
            let mut empty_count = 0usize;
            let mut numeric_count = 0usize;
            let mut currency_hits = 0usize;
            let mut percent_hits = 0usize;
            let mut bool_hits = 0usize;
            let mut date_hits = 0usize;
            let mut sum = 0.0f64;
            let mut min = f64::INFINITY;
            let mut max = f64::NEG_INFINITY;
            let mut uniques: HashSet<String> = HashSet::new();
            let track_uniques = self.rows.len() <= 50_000;

            for row in &self.rows {
                let cell = row.get(c).unwrap_or(&CellValue::Empty);
                if cell.is_empty() {
                    empty_count += 1;
                    continue;
                }
                non_empty += 1;
                if track_uniques && uniques.len() <= 2_000 {
                    uniques.insert(cell.display());
                }
                match cell {
                    CellValue::Bool(_) => bool_hits += 1,
                    CellValue::Number(v) => {
                        numeric_count += 1;
                        sum += *v;
                        if *v < min {
                            min = *v;
                        }
                        if *v > max {
                            max = *v;
                        }
                    }
                    CellValue::Text(s) | CellValue::Formula { cached: s, .. } => {
                        if let Some((v, fmt)) = parse_formatted_number(s) {
                            numeric_count += 1;
                            sum += v;
                            if v < min {
                                min = v;
                            }
                            if v > max {
                                max = v;
                            }
                            match fmt {
                                NumFmt::Currency => currency_hits += 1,
                                NumFmt::Percent => percent_hits += 1,
                                NumFmt::Plain => {}
                            }
                        } else if looks_like_date(s) {
                            date_hits += 1;
                        }
                    }
                    CellValue::Empty => {}
                }
            }

            let col_type = if non_empty == 0 {
                ColumnType::Empty
            } else if numeric_count * 10 >= non_empty * 8 {
                if currency_hits * 2 >= numeric_count {
                    ColumnType::Currency
                } else if percent_hits * 2 >= numeric_count {
                    ColumnType::Percent
                } else {
                    ColumnType::Number
                }
            } else if bool_hits * 10 >= non_empty * 8 {
                ColumnType::Bool
            } else if date_hits * 10 >= non_empty * 8 {
                ColumnType::Date
            } else {
                ColumnType::Text
            };

            profiles.push(ColumnProfile {
                index: c,
                excel_col: excel_col_letter(c),
                header: raw_header,
                key,
                col_type,
                non_empty,
                empty_count,
                unique_count: uniques.len(),
                numeric_count,
                sum: (numeric_count > 0).then_some(sum),
                avg: (numeric_count > 0).then_some(sum / numeric_count as f64),
                min: (numeric_count > 0).then_some(min),
                max: (numeric_count > 0).then_some(max),
            });
        }

        self.columns = profiles;
    }

    pub fn resolve_column_index(&self, spec: &str) -> Option<usize> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return None;
        }
        let low = trimmed.to_ascii_lowercase();
        let norm = normalize_column_key(trimmed, 0);
        // 1. Exact normalized key match (e.g. "col_2", "monthly_revenue")
        if let Some(c) = self.columns.iter().find(|col| col.key == low || col.key == norm) {
            return Some(c.index);
        }
        // 2. Exact case-insensitive header display match
        if let Some(c) = self
            .columns
            .iter()
            .find(|col| col.header.eq_ignore_ascii_case(trimmed))
        {
            return Some(c.index);
        }
        // 3. Excel column letter ("A", "B", "AA")
        if let Some(idx) = parse_excel_col_letter(trimmed)
            && idx < self.columns.len()
        {
            return Some(idx);
        }
        // 4. 1-based numeric column index
        if let Ok(one_based) = trimmed.parse::<usize>()
            && one_based >= 1
            && one_based <= self.columns.len()
        {
            return Some(one_based - 1);
        }
        None
    }

    pub fn to_canonical_tsv(&self) -> String {
        let mut out = String::new();
        if self.has_header && !self.columns.is_empty() {
            let hdr: Vec<&str> = self.columns.iter().map(|c| c.header.as_str()).collect();
            out.push_str(&hdr.join("\t"));
            out.push('\n');
        }
        for row in &self.rows {
            let vals: Vec<String> = row.iter().map(|c| c.raw_for_delimited()).collect();
            out.push_str(&vals.join("\t"));
            out.push('\n');
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct LoadedWorkbook {
    pub rel_path: String,
    pub kind: TableFileKind,
    pub delimited: Option<DelimitedConfig>,
    pub sheets: Vec<TableSheet>,
    pub total_bytes: u64,
    pub parse_ms: f32,
}

impl LoadedWorkbook {
    pub fn active_sheet(&self, idx: usize) -> Option<&TableSheet> {
        self.sheets.get(idx).or_else(|| self.sheets.first())
    }

    pub fn sheet_index_by_name(&self, name: &str) -> Option<usize> {
        self.sheets
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(name.trim()))
    }
}

/// Auto-detects delimiter, double-quote usage, and whether row 1 is a header from raw text.
pub fn detect_delimited_config(raw: &str, default_tsv: bool) -> DelimitedConfig {
    let sample_lines: Vec<&str> = raw
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .take(25)
        .collect();

    if sample_lines.is_empty() {
        return DelimitedConfig {
            delimiter: if default_tsv { b'\t' } else { b',' },
            double_quoted: true,
            quote_on_write: QuoteWritePolicy::Minimal,
            has_header: true,
        };
    }

    // Score candidate delimiters by consistency of column count across sample lines
    let candidates: &[u8] = if default_tsv {
        &[b'\t', b',', b'|', b';']
    } else {
        &[b',', b'\t', b'|', b';']
    };

    let mut best_delim = if default_tsv { b'\t' } else { b',' };
    let mut best_score = i64::MIN;

    for &delim in candidates {
        let counts: Vec<usize> = sample_lines
            .iter()
            .map(|line| count_fields_outside_quotes(line, delim))
            .collect();
        let max_c = counts.iter().copied().max().unwrap_or(1);
        if max_c <= 1 {
            continue;
        }
        // Modal column count
        let mut freq: HashMap<usize, usize> = HashMap::new();
        for &c in &counts {
            *freq.entry(c).or_insert(0) += 1;
        }
        let (&mode_cols, &mode_hits) = freq
            .iter()
            .max_by_key(|&(&cols, &hits)| (hits, cols))
            .unwrap();
        if mode_cols <= 1 {
            continue;
        }
        let consistency = (mode_hits as i64 * 1000) / counts.len().max(1) as i64;
        let width_bonus = (mode_cols.min(30) as i64) * 40;
        let default_bonus = if (default_tsv && delim == b'\t') || (!default_tsv && delim == b',') {
            5
        } else {
            0
        };
        let score = consistency + width_bonus + default_bonus;
        if score > best_score {
            best_score = score;
            best_delim = delim;
        }
    }

    // Check whether double quotes are balanced across sample lines (if unbalanced, turn quoting off)
    let unbalanced_quotes = sample_lines
        .iter()
        .filter(|l| l.bytes().filter(|&b| b == b'"').count() % 2 == 1)
        .count();
    let double_quoted = unbalanced_quotes * 2 < sample_lines.len().max(1);

    // Heuristic header detection using csv::Reader on the sample
    let sample_text = sample_lines.join("\n");
    let parsed_sample = parse_delimited_raw_rows(&sample_text, best_delim, double_quoted, 12);
    let has_header = infer_has_header(&parsed_sample);

    DelimitedConfig {
        delimiter: best_delim,
        double_quoted,
        quote_on_write: QuoteWritePolicy::Minimal,
        has_header,
    }
}

fn count_fields_outside_quotes(line: &str, delim: u8) -> usize {
    let mut in_quotes = false;
    let mut fields = 1usize;
    for b in line.bytes() {
        if b == b'"' {
            in_quotes = !in_quotes;
        } else if b == delim && !in_quotes {
            fields += 1;
        }
    }
    fields
}

fn infer_has_header(rows: &[Vec<CellValue>]) -> bool {
    let Some(first) = rows.first() else {
        return true;
    };
    if first.is_empty() {
        return true;
    }
    let first_non_empty: Vec<&CellValue> = first.iter().filter(|c| !c.is_empty()).collect();
    if first_non_empty.is_empty() {
        return false;
    }
    let first_numeric = first_non_empty.iter().filter(|c| c.is_numeric_like()).count();
    let first_dates = first_non_empty
        .iter()
        .filter(|c| matches!(c, CellValue::Text(s) if looks_like_date(s)))
        .count();
    // If row 1 contains numeric or date values, it's almost certainly data (no header!)
    if first_numeric > 0 || first_dates > 0 {
        return false;
    }
    // Check uniqueness of row 1 labels
    let unique_first: HashSet<String> = first_non_empty
        .iter()
        .map(|c| c.display().to_ascii_lowercase())
        .collect();
    if unique_first.len() < first_non_empty.len() {
        return false;
    }
    if rows.len() == 1 {
        return true;
    }
    // If subsequent rows contain numbers/dates/booleans, row 1 is definitely a header
    let body_has_typed = rows[1..].iter().any(|r| {
        r.iter().any(|c| {
            c.is_numeric_like()
                || matches!(c, CellValue::Bool(_))
                || matches!(c, CellValue::Text(s) if looks_like_date(s))
        })
    });
    if body_has_typed {
        return true;
    }
    // All-text table: treat row 1 as header when labels are short (<= 32 chars avg)
    let avg_len: usize = first_non_empty
        .iter()
        .map(|c| c.display().chars().count())
        .sum::<usize>()
        / first_non_empty.len().max(1);
    avg_len <= 32
}

fn parse_delimited_raw_rows(
    raw: &str,
    delimiter: u8,
    double_quoted: bool,
    max_rows: usize,
) -> Vec<Vec<CellValue>> {
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .quoting(double_quoted)
        .has_headers(false)
        .flexible(true)
        .from_reader(Cursor::new(raw.as_bytes()));

    let mut rows = Vec::new();
    for rec in rdr.records() {
        let Ok(record) = rec else {
            continue;
        };
        let row: Vec<CellValue> = record.iter().map(CellValue::parse_raw).collect();
        if row.iter().all(CellValue::is_empty) {
            continue;
        }
        rows.push(row);
        if max_rows > 0 && rows.len() >= max_rows {
            break;
        }
    }
    rows
}

/// Parses CSV/TSV text into a typed `LoadedWorkbook` with auto-detected or explicit `DelimitedConfig`.
pub fn load_delimited_str(
    rel_path: &str,
    raw: &str,
    kind: TableFileKind,
    config_override: Option<DelimitedConfig>,
) -> Result<LoadedWorkbook> {
    let t0 = Instant::now();
    let cfg = config_override
        .unwrap_or_else(|| detect_delimited_config(raw, kind == TableFileKind::Tsv));
    let raw_rows = parse_delimited_raw_rows(raw, cfg.delimiter, cfg.double_quoted, 0);
    let sheet_name = Path::new(rel_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Sheet1")
        .to_string();
    let sheet = TableSheet::from_raw_rows(sheet_name, raw_rows, cfg.has_header);

    Ok(LoadedWorkbook {
        rel_path: rel_path.to_string(),
        kind,
        delimited: Some(cfg),
        sheets: vec![sheet],
        total_bytes: raw.len() as u64,
        parse_ms: t0.elapsed().as_secs_f32() * 1000.0,
    })
}

/// Loads any supported table file (`.csv`, `.tsv`, `.xlsx`, `.xls`, `.ods`) off disk.
/// Designed to run inside `tokio::task::spawn_blocking` so large files never touch the UI thread.
pub fn load_workbook_file(
    path: &Path,
    rel_path: &str,
    config_override: Option<DelimitedConfig>,
) -> Result<LoadedWorkbook> {
    let t0 = Instant::now();
    let kind = TableFileKind::from_path(path)
        .ok_or_else(|| anyhow!("unsupported table file format: {}", path.display()))?;
    let meta = std::fs::metadata(path)
        .with_context(|| format!("failed to stat table file {}", path.display()))?;
    if meta.len() > MAX_TABLE_FILE_BYTES {
        return Err(anyhow!(
            "table file exceeds 25 MiB limit ({:.1} MiB): {rel_path}",
            meta.len() as f64 / (1024.0 * 1024.0)
        ));
    }

    if kind.is_delimited() {
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read delimited file {}", path.display()))?;
        return load_delimited_str(rel_path, &raw, kind, config_override);
    }

    // Excel / ODS via pure-Rust calamine
    let mut wb = open_workbook_auto(path)
        .with_context(|| format!("failed to open spreadsheet {}", path.display()))?;
    let sheet_names = wb.sheet_names().to_vec();
    let mut sheets = Vec::with_capacity(sheet_names.len());

    for sname in sheet_names {
        let Ok(range) = wb.worksheet_range(&sname) else {
            continue;
        };
        let formula_range = wb.worksheet_formula(&sname).ok();
        let (start_r, start_c) = range.start().unwrap_or((0, 0));
        let (h, w) = range.get_size();
        let mut raw_rows: Vec<Vec<CellValue>> = Vec::with_capacity(h);
        for r in 0..h {
            let abs_r = start_r + r as u32;
            let mut row = Vec::with_capacity(w);
            for c in 0..w {
                let abs_c = start_c + c as u32;
                let data_cell = range.get((r, c)).unwrap_or(&Data::Empty);
                let formula_expr = formula_range
                    .as_ref()
                    .and_then(|fr| fr.get_value((abs_r, abs_c)))
                    .map(String::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let val = if let Some(expr) = formula_expr {
                    let normalized = if expr.starts_with('=') {
                        expr.to_string()
                    } else {
                        format!("={expr}")
                    };
                    CellValue::Formula {
                        expr: normalized,
                        cached: calamine_data_to_cell(data_cell).display(),
                    }
                } else {
                    calamine_data_to_cell(data_cell)
                };
                row.push(val);
            }
            if !row.iter().all(CellValue::is_empty) {
                raw_rows.push(row);
            }
        }
        let has_header = config_override
            .map(|c| c.has_header)
            .unwrap_or_else(|| infer_has_header(&raw_rows));
        sheets.push(TableSheet::from_raw_rows(sname, raw_rows, has_header));
    }

    if sheets.is_empty() {
        sheets.push(TableSheet::from_raw_rows("Sheet1".to_string(), Vec::new(), true));
    }

    Ok(LoadedWorkbook {
        rel_path: rel_path.to_string(),
        kind,
        delimited: None,
        sheets,
        total_bytes: meta.len(),
        parse_ms: t0.elapsed().as_secs_f32() * 1000.0,
    })
}

fn calamine_data_to_cell(d: &Data) -> CellValue {
    match d {
        Data::Empty => CellValue::Empty,
        Data::Int(i) => CellValue::Number(*i as f64),
        Data::Float(f) => CellValue::Number(*f),
        Data::Bool(b) => CellValue::Bool(*b),
        Data::String(s) => CellValue::parse_raw(s),
        Data::DateTime(dt) => CellValue::Text(dt.to_string()),
        Data::DateTimeIso(s) | Data::DurationIso(s) => CellValue::Text(s.clone()),
        Data::Error(e) => CellValue::Text(format!("#{e:?}")),
    }
}

/// Serializes a single `TableSheet` using the given `DelimitedConfig` (delimiter, quote policy, header toggle).
pub fn serialize_sheet_delimited(sheet: &TableSheet, cfg: &DelimitedConfig) -> Result<String> {
    let mut wtr = csv::WriterBuilder::new()
        .delimiter(cfg.delimiter)
        .quote_style(cfg.quote_on_write.to_csv_quote_style())
        .from_writer(Vec::new());

    if cfg.has_header && !sheet.columns.is_empty() {
        let headers: Vec<&str> = sheet.columns.iter().map(|c| c.header.as_str()).collect();
        wtr.write_record(headers)?;
    }
    for row in &sheet.rows {
        let fields: Vec<String> = row.iter().map(CellValue::raw_for_delimited).collect();
        wtr.write_record(&fields)?;
    }
    wtr.flush()?;
    let bytes = wtr.into_inner().map_err(|e| anyhow!("{e}"))?;
    Ok(String::from_utf8(bytes)?)
}

/// Serializes an entire multi-sheet `LoadedWorkbook` to `.xlsx` bytes via pure-Rust `rust_xlsxwriter`.
pub fn write_workbook_xlsx_bytes(wb: &LoadedWorkbook) -> Result<Vec<u8>> {
    let mut out = XlsxWorkbook::new();
    let header_fmt = Format::new().set_bold();

    for (idx, sheet) in wb.sheets.iter().enumerate() {
        let ws = out.add_worksheet();
        let safe_name = sanitize_excel_sheet_name(&sheet.name, idx + 1);
        ws.set_name(&safe_name)?;

        let mut row_offset: u32 = 0;
        if sheet.has_header && !sheet.columns.is_empty() {
            for (c, col) in sheet.columns.iter().enumerate() {
                ws.write_string_with_format(0, c as u16, &col.header, &header_fmt)?;
            }
            row_offset = 1;
        }

        for (r, row) in sheet.rows.iter().enumerate() {
            let excel_r = row_offset + r as u32;
            for (c, cell) in row.iter().enumerate() {
                let excel_c = c as u16;
                match cell {
                    CellValue::Empty => {}
                    CellValue::Number(v) => {
                        ws.write_number(excel_r, excel_c, *v)?;
                    }
                    CellValue::Bool(b) => {
                        ws.write_boolean(excel_r, excel_c, *b)?;
                    }
                    CellValue::Formula { expr, .. } => {
                        ws.write_formula(excel_r, excel_c, Formula::new(expr))?;
                    }
                    CellValue::Text(s) => {
                        ws.write_string(excel_r, excel_c, s)?;
                    }
                }
            }
        }
        ws.autofit();
    }

    Ok(out.save_to_buffer()?)
}

fn sanitize_excel_sheet_name(raw: &str, fallback_idx: usize) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !matches!(c, '\\' | '/' | '?' | '*' | '[' | ']' | ':'))
        .take(31)
        .collect();
    let trimmed = cleaned.trim().trim_matches('\'');
    if trimmed.is_empty() {
        format!("Sheet{fallback_idx}")
    } else {
        trimmed.to_string()
    }
}

/// Writes a `LoadedWorkbook` (`.csv`, `.tsv`, or `.xlsx`) safely inside the workspace jail with rolling backups.
pub fn write_workbook_file_with_backup(
    root: &Path,
    rel_path: &str,
    wb: &LoadedWorkbook,
    backup: bool,
) -> Result<(String, usize)> {
    let (target, norm_rel) = resolve_workspace_path(root, rel_path, false)?;
    let kind = TableFileKind::from_path(&target)
        .ok_or_else(|| anyhow!("target is not a supported table format: {norm_rel}"))?;
    if !kind.is_writable() {
        return Err(anyhow!(
            "{} is read-only — export to .xlsx or .csv instead",
            kind.label()
        ));
    }

    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if backup && target.is_file() {
        let backup_dir = root.canonicalize()?.join(BACKUP_DIR_NAME);
        std::fs::create_dir_all(&backup_dir)?;
        let ts = Utc::now().format("%Y%m%d_%H%M%S_%3f");
        let safe_name = norm_rel.replace('/', "__");
        let backup_path = backup_dir.join(format!("{ts}__{safe_name}"));
        let _ = std::fs::copy(&target, &backup_path);
    }

    let bytes = if kind == TableFileKind::Xlsx {
        write_workbook_xlsx_bytes(wb)?
    } else {
        let sheet = wb
            .sheets
            .first()
            .ok_or_else(|| anyhow!("workbook has no sheets"))?;
        let cfg = wb.delimited.unwrap_or(DelimitedConfig {
            delimiter: if kind == TableFileKind::Tsv { b'\t' } else { b',' },
            ..DelimitedConfig::default()
        });
        serialize_sheet_delimited(sheet, &cfg)?.into_bytes()
    };

    let len = bytes.len();
    std::fs::write(&target, &bytes)
        .with_context(|| format!("failed to write table file {}", target.display()))?;
    Ok((norm_rel, len))
}

/// Export a single sheet or full workbook to another path inside the workspace (`.xlsx`, `.csv`, `.tsv`).
pub fn export_workbook_to_path(
    root: &Path,
    out_rel: &str,
    wb: &LoadedWorkbook,
    active_sheet_idx: usize,
) -> Result<(String, usize)> {
    let target_kind = TableFileKind::from_path(Path::new(out_rel))
        .ok_or_else(|| anyhow!("export target must end in .xlsx, .csv, or .tsv: {out_rel}"))?;
    let (target_path, norm_rel) = resolve_workspace_path(root, out_rel, false)?;
    if target_path.exists() {
        return Err(anyhow!("export target already exists: {norm_rel}"));
    }
    if target_kind == TableFileKind::Xlsx {
        let mut cloned = wb.clone();
        cloned.kind = TableFileKind::Xlsx;
        write_workbook_file_with_backup(root, out_rel, &cloned, true)
    } else {
        let sheet = wb
            .active_sheet(active_sheet_idx)
            .cloned()
            .ok_or_else(|| anyhow!("no active sheet to export"))?;
        let cfg = DelimitedConfig {
            delimiter: if target_kind == TableFileKind::Tsv {
                b'\t'
            } else {
                b','
            },
            double_quoted: true,
            quote_on_write: QuoteWritePolicy::Minimal,
            has_header: sheet.has_header,
        };
        let export_wb = LoadedWorkbook {
            rel_path: out_rel.to_string(),
            kind: target_kind,
            delimited: Some(cfg),
            sheets: vec![sheet],
            total_bytes: 0,
            parse_ms: 0.0,
        };
        write_workbook_file_with_backup(root, out_rel, &export_wb, true)
    }
}

/// Addressable slice request parsed from a user prompt (`Sheet2!A1:D20`, `rows 10..30`, `col_2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableSliceRequest {
    pub sheet: Option<String>,
    pub row_range: Option<(usize, usize)>, // 1-based inclusive data rows
    pub col_range: Option<(usize, usize)>, // 0-based inclusive columns
    pub col_keys: Vec<String>,
}

pub fn parse_table_slice_requests(prompt: &str, wb: &LoadedWorkbook) -> Vec<TableSliceRequest> {
    static A1_RANGE_RE: OnceLock<Regex> = OnceLock::new();
    static ROW_RANGE_RE: OnceLock<Regex> = OnceLock::new();
    static SINGLE_ROW_RE: OnceLock<Regex> = OnceLock::new();

    let a1_re = A1_RANGE_RE.get_or_init(|| {
        Regex::new(r"(?i)(?:([A-Za-z0-9_ -]{1,31})!)?\$?([A-Za-z]{1,3})\$?(\d{1,6})(?::\$?([A-Za-z]{1,3})\$?(\d{1,6}))?").unwrap()
    });
    let row_re = ROW_RANGE_RE.get_or_init(|| {
        Regex::new(r"(?i)\brows?\s+(\d{1,6})\s*(?:\.\.|-|to|through)\s*(\d{1,6})\b").unwrap()
    });
    let single_row_re = SINGLE_ROW_RE.get_or_init(|| {
        Regex::new(r"(?i)\brow\s+(\d{1,6})\b").unwrap()
    });

    let mut out = Vec::new();

    for cap in a1_re.captures_iter(prompt) {
        let sheet = cap.get(1).map(|m| m.as_str().trim().to_string());
        let c1_str = &cap[2];
        let r1: usize = cap[3].parse().unwrap_or(0);
        // Require either a sheet!, a `:range`, or a short plausible Excel col (avoid matching random words like "Q1" unless it's a range or explicit sheet!)
        let is_range = cap.get(4).is_some();
        if sheet.is_none() && !is_range {
            continue;
        }
        let Some(c1) = parse_excel_col_letter(c1_str) else {
            continue;
        };
        let (c2, r2) = if let (Some(c2m), Some(r2m)) = (cap.get(4), cap.get(5)) {
            let Some(c2) = parse_excel_col_letter(c2m.as_str()) else {
                continue;
            };
            let r2: usize = r2m.as_str().parse().unwrap_or(r1);
            (c2, r2)
        } else {
            (c1, r1)
        };
        if r1 == 0 || r2 == 0 {
            continue;
        }
        out.push(TableSliceRequest {
            sheet,
            row_range: Some((r1.min(r2), r1.max(r2))),
            col_range: Some((c1.min(c2), c1.max(c2))),
            col_keys: Vec::new(),
        });
    }

    for cap in row_re.captures_iter(prompt) {
        let r1: usize = cap[1].parse().unwrap_or(0);
        let r2: usize = cap[2].parse().unwrap_or(0);
        if r1 >= 1 && r2 >= 1 {
            out.push(TableSliceRequest {
                sheet: None,
                row_range: Some((r1.min(r2), r1.max(r2))),
                col_range: None,
                col_keys: Vec::new(),
            });
        }
    }

    if out.is_empty() {
        for cap in single_row_re.captures_iter(prompt) {
            let r: usize = cap[1].parse().unwrap_or(0);
            if r >= 1 {
                out.push(TableSliceRequest {
                    sheet: None,
                    row_range: Some((r.saturating_sub(2).max(1), r + 2)),
                    col_range: None,
                    col_keys: Vec::new(),
                });
            }
        }
    }

    // Check if the prompt explicitly mentions column keys (e.g., `col_2`, `monthly_revenue`)
    let prompt_low = prompt.to_ascii_lowercase();
    if let Some(sheet) = wb.sheets.first() {
        let mentioned_cols: Vec<String> = sheet
            .columns
            .iter()
            .filter(|c| c.key.len() >= 3 && prompt_low.contains(&c.key))
            .map(|c| c.key.clone())
            .collect();
        if !mentioned_cols.is_empty() && out.is_empty() {
            out.push(TableSliceRequest {
                sheet: None,
                row_range: None,
                col_range: None,
                col_keys: mentioned_cols,
            });
        }
    }

    out
}

/// Builds a tight, budgeted, KV-cache-friendly LLM table context summary with schema, aggregates,
/// compact full table (<= `max_inline_rows`) OR head+tail+prompt-addressed slices, and edit instructions.
pub fn build_table_context_for_llm(
    wb: &LoadedWorkbook,
    active_sheet_idx: usize,
    prompt: &str,
    max_inline_rows: usize,
    write_armed: bool,
) -> String {
    let mut ctx = String::new();
    ctx.push_str(&format!(
        "### Active Table File: `{}` ({})\n",
        wb.rel_path,
        wb.kind.label()
    ));
    if let Some(cfg) = wb.delimited {
        ctx.push_str(&format!(
            "- Delimiter: {} • Double-quoted: {} • Quote on write: {} • First row is header: {}\n",
            cfg.delimiter_label(),
            if cfg.double_quoted { "ON" } else { "OFF" },
            cfg.quote_on_write.label(),
            if cfg.has_header { "ON" } else { "OFF (auto keys: col_1, col_2, ...)" }
        ));
    }
    let sheet_summary: Vec<String> = wb
        .sheets
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let marker = if i == active_sheet_idx { " [active]" } else { "" };
            format!("`{}` ({} rows × {} cols){marker}", s.name, s.rows.len(), s.columns.len())
        })
        .collect();
    ctx.push_str(&format!("- Sheets: {}\n", sheet_summary.join(", ")));

    if let Some(sheet) = wb.active_sheet(active_sheet_idx) {
        ctx.push_str(&format!(
            "\n#### Columns in `{}` ({} data rows):\n",
            sheet.name,
            sheet.rows.len()
        ));
        for col in &sheet.columns {
            ctx.push_str(&format!("- `{}` ({}): {}\n", col.excel_col, col.key, col.format_summary()));
        }

        if sheet.rows.len() <= max_inline_rows {
            ctx.push_str(&format!("\n#### Full Data (`{}`):\n", sheet.name));
            ctx.push_str(&render_slice_markdown(sheet, 1, sheet.rows.len(), None));
        } else {
            let head_n = 15.min(max_inline_rows.max(1)).min(sheet.rows.len());
            ctx.push_str(&format!(
                "\n#### Sample Preview (first {head_n} & tail of {} rows):\n",
                sheet.rows.len()
            ));
            ctx.push_str(&render_slice_markdown(sheet, 1, head_n, None));
            if sheet.rows.len() > head_n {
                let tail_start = sheet.rows.len().saturating_sub(4).max(head_n + 1);
                if tail_start > head_n + 1 {
                    ctx.push_str("\n…\n");
                }
                ctx.push_str(&render_slice_markdown(sheet, tail_start, sheet.rows.len(), None));
            }
        }
    }

    // Add any prompt-addressed slices (e.g. `Sheet2!A1:D20`, `rows 10..30`, or specific column keys)
    let slices = parse_table_slice_requests(prompt, wb);
    for req in slices.into_iter().take(3) {
        let target_sheet = req
            .sheet
            .as_deref()
            .and_then(|n| wb.sheet_index_by_name(n))
            .and_then(|i| wb.sheets.get(i))
            .or_else(|| wb.active_sheet(active_sheet_idx));
        let Some(sheet) = target_sheet else {
            continue;
        };
        if sheet.rows.is_empty() {
            continue;
        }
        let (r_start, r_end) = req
            .row_range
            .map(|(a, b)| (a.max(1), b.min(sheet.rows.len()).min(a + 49)))
            .unwrap_or((1, sheet.rows.len().min(30)));
        let col_indices: Option<Vec<usize>> = if let Some((c1, c2)) = req.col_range {
            Some((c1..=c2.min(sheet.columns.len().saturating_sub(1))).collect())
        } else if !req.col_keys.is_empty() {
            let idxs: Vec<usize> = req
                .col_keys
                .iter()
                .filter_map(|k| sheet.resolve_column_index(k))
                .collect();
            (!idxs.is_empty()).then_some(idxs)
        } else {
            None
        };
        if r_start <= r_end {
            ctx.push_str(&format!(
                "\n#### Addressed Slice (`{}` rows {r_start}..{r_end}):\n",
                sheet.name
            ));
            ctx.push_str(&render_slice_markdown(
                sheet,
                r_start,
                r_end,
                col_indices.as_deref(),
            ));
        }
    }

    if write_armed && wb.kind.is_writable() {
        ctx.push_str("\n#### Editing Instructions:\n");
        if wb.kind == TableFileKind::Xlsx {
            ctx.push_str(&format!(
                "To propose surgical edits to `{}` (shown as a diff for user approval), emit a fenced `jinrai-table` JSON block:\n\
```jinrai-table path=\"{}\" sheet=\"{}\"\n\
{{\"ops\": [\n\
  {{\"op\": \"set_cell\", \"row\": 2, \"col\": \"col_2\", \"value\": 1500}},\n\
  {{\"op\": \"set_formula\", \"cell\": \"D2\", \"formula\": \"=B2-C2\"}},\n\
  {{\"op\": \"add_row\", \"values\": [\"Q5\", 24000, 11000, \"=B6-C6\"]}}\n\
]}}\n\
```\n\
Supported ops: `set_cell`, `set_formula`, `add_row`, `update_row`, `delete_row`, `add_column`, `rename_column`, `add_sheet`, `replace_sheet`. Row numbers are 1-based data rows (row 1 = first data row under header). You may reference columns by normalized lowercase key (`col_1`, `monthly_revenue`), Excel letter (`A`, `B`), or header name.\n",
                wb.rel_path,
                wb.rel_path,
                wb.active_sheet(active_sheet_idx)
                    .map(|s| s.name.as_str())
                    .unwrap_or("Sheet1")
            ));
        } else {
            ctx.push_str(&format!(
                "To edit `{}` (shown as a diff for user approval), either emit a surgical `jinrai-table` JSON block (`set_cell`, `add_row`, `update_row`, `delete_row`, `add_column`, `rename_column`) OR emit the complete updated file inside a `jinrai-file path=\"{}\"` block.\n",
                wb.rel_path, wb.rel_path
            ));
        }
    }
    ctx
}

fn render_slice_markdown(
    sheet: &TableSheet,
    row_start_1based: usize,
    row_end_1based: usize,
    cols: Option<&[usize]>,
) -> String {
    if sheet.columns.is_empty() {
        return "_(empty sheet)_\n".to_string();
    }
    let col_indices: Vec<usize> = cols
        .map(|s| s.to_vec())
        .unwrap_or_else(|| (0..sheet.columns.len().min(20)).collect());

    let mut out = String::new();
    out.push_str("| # |");
    for &ci in &col_indices {
        if let Some(col) = sheet.columns.get(ci) {
            out.push_str(&format!(" {} ({}) |", col.header, col.key));
        }
    }
    out.push_str("\n| ---: |");
    for _ in &col_indices {
        out.push_str(" --- |");
    }
    out.push('\n');

    let start = row_start_1based.saturating_sub(1).min(sheet.rows.len());
    let end = row_end_1based.min(sheet.rows.len()).max(start);
    for (offset, row) in sheet.rows[start..end].iter().enumerate() {
        let rnum = start + offset + 1;
        out.push_str(&format!("| {rnum} |"));
        for &ci in &col_indices {
            let v = row
                .get(ci)
                .map(CellValue::display)
                .unwrap_or_default()
                .replace('|', "\\|")
                .replace('\n', " ");
            out.push_str(&format!(" {v} |"));
        }
        out.push('\n');
    }
    out
}

/// Surgical table edit operations emitted by Ollama inside ```` ```jinrai-table ... ```` blocks.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TableEditOp {
    SetCell {
        #[serde(default)]
        cell: Option<String>,
        #[serde(default)]
        row: Option<usize>,
        #[serde(default)]
        col: Option<String>,
        value: serde_json::Value,
    },
    SetFormula {
        #[serde(default)]
        cell: Option<String>,
        #[serde(default)]
        row: Option<usize>,
        #[serde(default)]
        col: Option<String>,
        formula: String,
    },
    AddRow {
        values: Vec<serde_json::Value>,
    },
    UpdateRow {
        row: usize,
        #[serde(default)]
        values: Option<Vec<serde_json::Value>>,
        #[serde(default)]
        fields: Option<HashMap<String, serde_json::Value>>,
    },
    DeleteRow {
        row: usize,
    },
    AddColumn {
        header: String,
        #[serde(default)]
        default_value: Option<serde_json::Value>,
        #[serde(default)]
        values: Option<Vec<serde_json::Value>>,
    },
    RenameColumn {
        col: String,
        new_header: String,
    },
    AddSheet {
        name: String,
        #[serde(default)]
        headers: Vec<String>,
        #[serde(default)]
        rows: Vec<Vec<serde_json::Value>>,
    },
    ReplaceSheet {
        #[serde(default)]
        headers: Option<Vec<String>>,
        rows: Vec<Vec<serde_json::Value>>,
    },
}

#[derive(Debug, Clone)]
pub struct ProposedTablePatch {
    pub rel_path: String,
    pub sheet: Option<String>,
    pub ops: Vec<TableEditOp>,
}

#[derive(Debug, Deserialize)]
struct TablePatchPayload {
    #[serde(default)]
    sheet: Option<String>,
    ops: Vec<TableEditOp>,
}

/// Extracts all ```` ```jinrai-table path="..." [sheet="..."] ```` blocks from an LLM reply.
pub fn extract_table_patches(
    reply: &str,
    default_rel: Option<&str>,
) -> Vec<ProposedTablePatch> {
    static BLOCK_RE: OnceLock<Regex> = OnceLock::new();
    let re = BLOCK_RE.get_or_init(|| {
        Regex::new(r#"(?s)```jinrai-table([^\n]*)\n(.*?)```"#).unwrap()
    });
    static PATH_RE: OnceLock<Regex> = OnceLock::new();
    let path_re = PATH_RE.get_or_init(|| Regex::new(r#"path\s*=\s*["']([^"']+)["']"#).unwrap());
    static SHEET_RE: OnceLock<Regex> = OnceLock::new();
    let sheet_re = SHEET_RE.get_or_init(|| Regex::new(r#"sheet\s*=\s*["']([^"']+)["']"#).unwrap());

    let mut out = Vec::new();
    for cap in re.captures_iter(reply) {
        let meta = &cap[1];
        let body = cap[2].trim();
        let rel_path = path_re
            .captures(meta)
            .map(|c| c[1].trim().to_string())
            .or_else(|| default_rel.map(str::to_string));
        let Some(rel_path) = rel_path else {
            continue;
        };
        let meta_sheet = sheet_re.captures(meta).map(|c| c[1].trim().to_string());
        if let Ok(payload) = serde_json::from_str::<TablePatchPayload>(body) {
            if !payload.ops.is_empty() {
                out.push(ProposedTablePatch {
                    rel_path,
                    sheet: meta_sheet.or(payload.sheet),
                    ops: payload.ops,
                });
            }
        } else if let Ok(ops) = serde_json::from_str::<Vec<TableEditOp>>(body)
            && !ops.is_empty()
        {
            out.push(ProposedTablePatch {
                rel_path,
                sheet: meta_sheet,
                ops,
            });
        }
    }
    out
}

fn json_to_cell(v: &serde_json::Value) -> CellValue {
    match v {
        serde_json::Value::Null => CellValue::Empty,
        serde_json::Value::Bool(b) => CellValue::Bool(*b),
        serde_json::Value::Number(n) => n
            .as_f64()
            .map(CellValue::Number)
            .unwrap_or_else(|| CellValue::Text(n.to_string())),
        serde_json::Value::String(s) => CellValue::parse_raw(s),
        other => CellValue::Text(other.to_string()),
    }
}

/// Applies a `ProposedTablePatch` to a cloned `LoadedWorkbook` and computes a clean unified diff
/// (for CSV/TSV: real delimited diff; for XLSX: canonical sheet diff across modified sheets).
pub fn apply_table_patch(
    wb: &LoadedWorkbook,
    patch: &ProposedTablePatch,
) -> Result<(LoadedWorkbook, DiffSummary)> {
    let mut updated = wb.clone();
    let target_idx = patch
        .sheet
        .as_deref()
        .and_then(|name| updated.sheet_index_by_name(name))
        .unwrap_or(0);
    if updated.sheets.is_empty() {
        updated
            .sheets
            .push(TableSheet::from_raw_rows("Sheet1".to_string(), Vec::new(), true));
    }

    let before_repr = workbook_diff_representation(wb);
    let mut active_idx = target_idx.min(updated.sheets.len() - 1);

    for op in &patch.ops {
        match op {
            TableEditOp::AddSheet { name, headers, rows } => {
                let has_header = !headers.is_empty();
                let mut raw_rows: Vec<Vec<CellValue>> = Vec::new();
                if has_header {
                    raw_rows.push(headers.iter().map(|h| CellValue::Text(h.clone())).collect());
                }
                for r in rows {
                    raw_rows.push(r.iter().map(json_to_cell).collect());
                }
                let new_sheet = TableSheet::from_raw_rows(name.clone(), raw_rows, has_header);
                if let Some(existing) = updated.sheet_index_by_name(name) {
                    updated.sheets[existing] = new_sheet;
                    active_idx = existing;
                } else {
                    updated.sheets.push(new_sheet);
                    active_idx = updated.sheets.len() - 1;
                }
            }
            TableEditOp::ReplaceSheet { headers, rows } => {
                let sheet = &mut updated.sheets[active_idx];
                let sname = sheet.name.clone();
                let hdrs = headers
                    .clone()
                    .unwrap_or_else(|| sheet.columns.iter().map(|c| c.header.clone()).collect());
                let has_header = headers.as_ref().map_or(sheet.has_header, |h| !h.is_empty());
                let mut raw_rows: Vec<Vec<CellValue>> = Vec::new();
                if has_header && !hdrs.is_empty() {
                    raw_rows.push(hdrs.into_iter().map(CellValue::Text).collect());
                }
                for r in rows {
                    raw_rows.push(r.iter().map(json_to_cell).collect());
                }
                *sheet = TableSheet::from_raw_rows(sname, raw_rows, has_header);
            }
            TableEditOp::SetCell {
                cell,
                row,
                col,
                value,
            } => {
                let sheet = &mut updated.sheets[active_idx];
                let (r_idx, c_idx) = resolve_row_col_target(sheet, cell.as_deref(), *row, col.as_deref())?;
                ensure_sheet_cell_bounds(sheet, r_idx, c_idx);
                sheet.rows[r_idx][c_idx] = json_to_cell(value);
                sheet.recompute_profiles(None, c_idx + 1);
            }
            TableEditOp::SetFormula {
                cell,
                row,
                col,
                formula,
            } => {
                let sheet = &mut updated.sheets[active_idx];
                let (r_idx, c_idx) = resolve_row_col_target(sheet, cell.as_deref(), *row, col.as_deref())?;
                ensure_sheet_cell_bounds(sheet, r_idx, c_idx);
                let expr = if formula.trim().starts_with('=') {
                    formula.trim().to_string()
                } else {
                    format!("={}", formula.trim())
                };
                sheet.rows[r_idx][c_idx] = CellValue::Formula {
                    expr: expr.clone(),
                    cached: expr,
                };
                sheet.recompute_profiles(None, c_idx + 1);
            }
            TableEditOp::AddRow { values } => {
                let sheet = &mut updated.sheets[active_idx];
                let mut row: Vec<CellValue> = values.iter().map(json_to_cell).collect();
                let min_cols = sheet.columns.len().max(row.len());
                if row.len() < min_cols {
                    row.resize(min_cols, CellValue::Empty);
                }
                sheet.rows.push(row);
                sheet.recompute_profiles(None, min_cols);
            }
            TableEditOp::UpdateRow {
                row,
                values,
                fields,
            } => {
                let sheet = &mut updated.sheets[active_idx];
                if *row == 0 || *row > sheet.rows.len() {
                    return Err(anyhow!("row {} out of bounds (1..={})", row, sheet.rows.len()));
                }
                let r_idx = row - 1;
                if let Some(vals) = values {
                    let mut next: Vec<CellValue> = vals.iter().map(json_to_cell).collect();
                    let min_cols = sheet.columns.len().max(next.len());
                    next.resize(min_cols, CellValue::Empty);
                    sheet.rows[r_idx] = next;
                }
                if let Some(map) = fields {
                    for (k, v) in map {
                        let c_idx = sheet
                            .resolve_column_index(k)
                            .ok_or_else(|| anyhow!("unknown column '{k}'"))?;
                        ensure_sheet_cell_bounds(sheet, r_idx, c_idx);
                        sheet.rows[r_idx][c_idx] = json_to_cell(v);
                    }
                }
                sheet.recompute_profiles(None, 0);
            }
            TableEditOp::DeleteRow { row } => {
                let sheet = &mut updated.sheets[active_idx];
                if *row == 0 || *row > sheet.rows.len() {
                    return Err(anyhow!("row {} out of bounds (1..={})", row, sheet.rows.len()));
                }
                sheet.rows.remove(row - 1);
                sheet.recompute_profiles(None, 0);
            }
            TableEditOp::AddColumn {
                header,
                default_value,
                values,
            } => {
                let sheet = &mut updated.sheets[active_idx];
                let mut headers: Vec<String> =
                    sheet.columns.iter().map(|c| c.header.clone()).collect();
                headers.push(header.clone());
                let def_cell = default_value
                    .as_ref()
                    .map(json_to_cell)
                    .unwrap_or(CellValue::Empty);
                for (r_idx, row) in sheet.rows.iter_mut().enumerate() {
                    let val = values
                        .as_ref()
                        .and_then(|vs| vs.get(r_idx))
                        .map(json_to_cell)
                        .unwrap_or_else(|| def_cell.clone());
                    row.push(val);
                }
                let next_cols = headers.len();
                sheet.recompute_profiles(Some(headers), next_cols);
            }
            TableEditOp::RenameColumn { col, new_header } => {
                let sheet = &mut updated.sheets[active_idx];
                let c_idx = sheet
                    .resolve_column_index(col)
                    .ok_or_else(|| anyhow!("unknown column '{col}'"))?;
                let mut headers: Vec<String> =
                    sheet.columns.iter().map(|c| c.header.clone()).collect();
                if c_idx < headers.len() {
                    headers[c_idx] = new_header.clone();
                }
                sheet.has_header = true;
                let n = headers.len();
                sheet.recompute_profiles(Some(headers), n);
            }
        }
    }

    let after_repr = workbook_diff_representation(&updated);
    let diff = unified_diff(&before_repr, &after_repr, &wb.rel_path);
    Ok((updated, diff))
}

fn resolve_row_col_target(
    sheet: &TableSheet,
    cell: Option<&str>,
    row: Option<usize>,
    col: Option<&str>,
) -> Result<(usize, usize)> {
    if let Some(coord) = cell
        && let Some((excel_row, col_idx)) = parse_a1_cell(coord)
    {
        // When sheet has a header row, Excel row 2 = data row index 0 (row 1 = header)
        let data_idx = if sheet.has_header {
            excel_row.saturating_sub(2)
        } else {
            excel_row.saturating_sub(1)
        };
        return Ok((data_idx, col_idx));
    }
    let r = row.ok_or_else(|| anyhow!("table edit op requires `row` or `cell`"))?;
    if r == 0 {
        return Err(anyhow!("row numbers are 1-based"));
    }
    let col_spec = col.ok_or_else(|| anyhow!("table edit op requires `col` or `cell`"))?;
    let c_idx = sheet
        .resolve_column_index(col_spec)
        .or_else(|| parse_excel_col_letter(col_spec))
        .ok_or_else(|| anyhow!("unknown column '{col_spec}'"))?;
    Ok((r - 1, c_idx))
}

fn ensure_sheet_cell_bounds(sheet: &mut TableSheet, r_idx: usize, c_idx: usize) {
    let target_cols = sheet.columns.len().max(c_idx + 1);
    while sheet.rows.len() <= r_idx {
        sheet.rows.push(vec![CellValue::Empty; target_cols]);
    }
    for row in &mut sheet.rows {
        if row.len() < target_cols {
            row.resize(target_cols, CellValue::Empty);
        }
    }
}

fn workbook_diff_representation(wb: &LoadedWorkbook) -> String {
    if wb.kind.is_delimited()
        && let (Some(sheet), Some(cfg)) = (wb.sheets.first(), wb.delimited)
        && let Ok(s) = serialize_sheet_delimited(sheet, &cfg)
    {
        return s;
    }
    let mut out = String::new();
    for sheet in &wb.sheets {
        out.push_str(&format!("# Sheet: {}\n", sheet.name));
        out.push_str(&sheet.to_canonical_tsv());
        out.push('\n');
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NumFmt {
    Plain,
    Currency,
    Percent,
}

fn parse_formatted_number(raw: &str) -> Option<(f64, NumFmt)> {
    let mut s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let mut neg = false;
    if s.starts_with('(') && s.ends_with(')') && s.len() > 2 {
        neg = true;
        s = s[1..s.len() - 1].trim();
    }
    let mut fmt = NumFmt::Plain;
    if let Some(rest) = s.strip_prefix('$')
        .or_else(|| s.strip_prefix('€'))
        .or_else(|| s.strip_prefix('£'))
        .or_else(|| s.strip_prefix('¥'))
    {
        fmt = NumFmt::Currency;
        s = rest.trim();
    } else if let Some(rest) = s.strip_prefix("-$").or_else(|| s.strip_prefix("-€")) {
        neg = !neg;
        fmt = NumFmt::Currency;
        s = rest.trim();
    }
    if let Some(rest) = s.strip_suffix('%') {
        fmt = NumFmt::Percent;
        s = rest.trim();
    }
    if s.is_empty() {
        return None;
    }
    // Reject leading-zero IDs like "01234" when plain
    if fmt == NumFmt::Plain
        && s.starts_with('0')
        && s.len() > 1
        && !s.starts_with("0.")
    {
        return None;
    }
    let cleaned: String = s.chars().filter(|&c| c != ',' && c != '_').collect();
    let mut v: f64 = cleaned.parse().ok()?;
    if !v.is_finite() {
        return None;
    }
    if neg {
        v = -v.abs();
    }
    Some((v, fmt))
}

fn looks_like_date(raw: &str) -> bool {
    let s = raw.trim();
    if s.len() < 8 || s.len() > 24 {
        return false;
    }
    static DATE_RE: OnceLock<Regex> = OnceLock::new();
    let re = DATE_RE.get_or_init(|| {
        Regex::new(r"^(?:\d{4}[-/]\d{1,2}[-/]\d{1,2}|\d{1,2}[-/]\d{1,2}[-/]\d{2,4})(?:[ T]\d{1,2}:\d{2}(?::\d{2})?)?$").unwrap()
    });
    re.is_match(s)
}

pub fn format_number_compact(v: f64) -> String {
    if !v.is_finite() {
        return v.to_string();
    }
    if (v.fract()).abs() < 1e-9 && v.abs() < 1e15 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.4}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

pub fn format_number_commas(v: f64) -> String {
    if !v.is_finite() {
        return v.to_string();
    }
    let neg = v < 0.0;
    let abs = v.abs();
    let (int_part, frac_part) = if abs.fract() < 1e-6 && abs < 1e15 {
        (format!("{}", abs.round() as u64), String::new())
    } else {
        let s = format!("{abs:.2}");
        let mut parts = s.split('.');
        let i = parts.next().unwrap_or("0").to_string();
        let f = parts.next().unwrap_or("").trim_end_matches('0').to_string();
        (i, f)
    };
    let mut with_commas = String::with_capacity(int_part.len() + int_part.len() / 3);
    for (idx, ch) in int_part.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            with_commas.push(',');
        }
        with_commas.push(ch);
    }
    let int_fmt: String = with_commas.chars().rev().collect();
    let sign = if neg { "-" } else { "" };
    if frac_part.is_empty() {
        format!("{sign}{int_fmt}")
    } else {
        format!("{sign}{int_fmt}.{frac_part}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn detects_delimiters_quoting_headers_and_generates_lowercase_col_keys() {
        // 1. Pipe-delimited WITHOUT header -> auto keys MUST be col_1, col_2, col_3
        let pipe_no_header = "101|Acme Corp|$12,500\n102|Beta LLC|$8,400\n";
        let wb = load_delimited_str("deals.csv", pipe_no_header, TableFileKind::Csv, None).unwrap();
        let cfg = wb.delimited.unwrap();
        assert_eq!(cfg.delimiter, b'|');
        assert!(!cfg.has_header);
        let sheet = &wb.sheets[0];
        assert_eq!(sheet.rows.len(), 2);
        assert_eq!(sheet.columns[0].key, "col_1");
        assert_eq!(sheet.columns[1].key, "col_2");
        assert_eq!(sheet.columns[2].key, "col_3");
        assert_eq!(sheet.columns[2].col_type, ColumnType::Currency);
        assert!((sheet.columns[2].sum.unwrap() - 20_900.0).abs() < 0.01);

        // 2. Semicolon-delimited WITH header -> normalized lowercase underscore keys
        let semi_header = "Monthly Revenue;Active Users;Churn Rate\n15000;120;2.5%\n18500;148;1.9%\n";
        let wb2 = load_delimited_str("metrics.csv", semi_header, TableFileKind::Csv, None).unwrap();
        assert_eq!(wb2.delimited.unwrap().delimiter, b';');
        assert!(wb2.delimited.unwrap().has_header);
        let s2 = &wb2.sheets[0];
        assert_eq!(s2.columns[0].key, "monthly_revenue");
        assert_eq!(s2.columns[1].key, "active_users");
        assert_eq!(s2.columns[2].key, "churn_rate");
        assert_eq!(s2.columns[2].col_type, ColumnType::Percent);

        // 3. Serialization respects quote_on_write Always vs Never and custom delimiter
        let custom_cfg = DelimitedConfig {
            delimiter: b'|',
            double_quoted: true,
            quote_on_write: QuoteWritePolicy::Always,
            has_header: true,
        };
        let out = serialize_sheet_delimited(s2, &custom_cfg).unwrap();
        assert!(out.starts_with("\"Monthly Revenue\"|\"Active Users\"|\"Churn Rate\""));
    }

    #[test]
    fn roundtrips_multi_sheet_xlsx_and_applies_surgical_table_patch() {
        let dir = tempdir().unwrap();
        let csv_src = "Quarter,Revenue,Costs\nQ1,12000,8000\nQ2,18000,9500\n";
        let mut wb = load_delimited_str("budget.xlsx", csv_src, TableFileKind::Xlsx, None).unwrap();
        wb.sheets[0].name = "Projections".to_string();
        wb.delimited = None;

        // Apply surgical jinrai-table patch: add Profit column, add Q3 row, add Notes sheet
        let reply = r#"Here are your updates:
```jinrai-table path="budget.xlsx" sheet="Projections"
{"ops": [
  {"op": "add_column", "header": "Net Profit", "values": ["=B2-C2", "=B3-C3"]},
  {"op": "add_row", "values": ["Q3", 25000, 11000, "=B4-C4"]},
  {"op": "set_cell", "row": 1, "col": "revenue", "value": 13500},
  {"op": "add_sheet", "name": "Assumptions", "headers": ["Metric", "Value"], "rows": [["ARPU", 49]]}
]}
```"#;
        let patches = extract_table_patches(reply, Some("budget.xlsx"));
        assert_eq!(patches.len(), 1);
        let (patched, diff) = apply_table_patch(&wb, &patches[0]).unwrap();
        assert!(diff.added > 0);
        assert_eq!(patched.sheets.len(), 2);
        assert_eq!(patched.sheets[0].columns[3].key, "net_profit");
        assert_eq!(patched.sheets[0].rows.len(), 3);
        assert_eq!(patched.sheets[0].rows[0][1].as_number(), Some(13500.0));

        // Write real .xlsx to disk and read it back via calamine!
        let (rel, bytes) =
            write_workbook_file_with_backup(dir.path(), "budget.xlsx", &patched, true).unwrap();
        assert_eq!(rel, "budget.xlsx");
        assert!(bytes > 1000);

        let reloaded = load_workbook_file(&dir.path().join("budget.xlsx"), "budget.xlsx", None).unwrap();
        assert_eq!(reloaded.sheets.len(), 2);
        assert_eq!(reloaded.sheets[0].name, "Projections");
        assert_eq!(reloaded.sheets[1].name, "Assumptions");
        assert_eq!(reloaded.sheets[0].rows.len(), 3);
        assert_eq!(reloaded.sheets[0].rows[0][1].as_number(), Some(13500.0));
        assert!(matches!(
            reloaded.sheets[0].rows[2][3],
            CellValue::Formula { ref expr, .. } if expr == "=B4-C4"
        ));

        // Addressable slicing & budgeted LLM context
        let ctx = build_table_context_for_llm(
            &reloaded,
            0,
            "Check Projections!A1:D3 and rows 1..2 for revenue",
            2,
            true,
        );
        assert!(ctx.contains("Addressed Slice"));
        assert!(ctx.contains("jinrai-table"));
        assert!(ctx.contains("net_profit"));
    }
}
