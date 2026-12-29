use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use calamine::{Data, Reader, open_workbook_auto};
use regex::Regex;
use rust_xlsxwriter::{Format, Formula, Workbook as XlsxWorkbook};
use serde::{Deserialize, Serialize};

use crate::workspace::{DiffSummary, resolve_workspace_path, unified_diff};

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
            Self::Always => "All",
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
    if s.bytes().any(|b| b.is_ascii_whitespace()) {
        return None;
    }
    let split = s.find(|c: char| c.is_ascii_digit())?;
    let col_part = s[..split].trim_end_matches('$');
    if col_part.is_empty() || col_part.len() > 3 {
        return None;
    }
    let row_part = &s[split..];
    let col = parse_excel_col_letter(col_part)?;
    if col >= 16_384 {
        return None;
    }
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

        // Recalculate live Excel formulas so cached display values, column stats, and XLSX exports
        // always reflect evaluated results instead of literal `=EXPR` text or stale `0`.
        self.recalculate_formulas();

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

    /// Evaluates single-sheet Excel formulas (`=B2-C2`, `=D2/B2`, `=SUM(B2:B13)`, `AVERAGE`, `MIN`,
    /// `MAX`, `COUNT`, `COUNTA`, `ROUND`, `ABS`, `IF`, `SUMIF`, `COUNTIF`, `AVERAGEIF`, `IFERROR`)
    /// in topological passes so `CellValue::Formula::cached` holds the live calculated result.
    /// For cross-sheet references (`=Summary!B2`), use [`LoadedWorkbook::recalculate_all_formulas`].
    pub fn recalculate_formulas(&mut self) {
        let has_any_formula = self
            .rows
            .iter()
            .any(|row| row.iter().any(|c| matches!(c, CellValue::Formula { .. })));
        if !has_any_formula {
            return;
        }
        for _pass in 0..6 {
            let mut changed = false;
            let snapshot = vec![SheetEvalSnapshot {
                name: self.name.clone(),
                has_header: self.has_header,
                rows: self.rows.clone(),
            }];
            for r in 0..self.rows.len() {
                for c in 0..self.rows[r].len() {
                    if let CellValue::Formula { ref expr, ref mut cached } = self.rows[r][c]
                        && let Some(val) = eval_workbook_formula(expr, 0, &snapshot)
                    {
                        let formatted = val.format_cached();
                        if *cached != formatted {
                            *cached = formatted;
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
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

    /// Evaluates formulas across ALL sheets in the workbook (supporting cross-sheet references
    /// like `=Summary!B2`, `=SUM('Q1 Budget'!B2:B13)`, `SUMIF`, `COUNTIF`, `AVERAGEIF`, string-aware
    /// `IF`, and `IFERROR`), updating cached formula results and refreshing column statistics.
    pub fn recalculate_all_formulas(&mut self) {
        let has_any = self.sheets.iter().any(|s| {
            s.rows
                .iter()
                .any(|row| row.iter().any(|c| matches!(c, CellValue::Formula { .. })))
        });
        if !has_any {
            return;
        }
        let mut any_sheet_changed = vec![false; self.sheets.len()];
        for _pass in 0..6 {
            let mut changed = false;
            let snapshots: Vec<SheetEvalSnapshot> = self
                .sheets
                .iter()
                .map(|s| SheetEvalSnapshot {
                    name: s.name.clone(),
                    has_header: s.has_header,
                    rows: s.rows.clone(),
                })
                .collect();
            for (si, sheet) in self.sheets.iter_mut().enumerate() {
                for r in 0..sheet.rows.len() {
                    for c in 0..sheet.rows[r].len() {
                        if let CellValue::Formula {
                            ref expr,
                            ref mut cached,
                        } = sheet.rows[r][c]
                            && let Some(val) = eval_workbook_formula(expr, si, &snapshots)
                        {
                            let formatted = val.format_cached();
                            if *cached != formatted {
                                *cached = formatted;
                                changed = true;
                                any_sheet_changed[si] = true;
                            }
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
        for (si, dirty) in any_sheet_changed.into_iter().enumerate() {
            if dirty {
                let sheet = &mut self.sheets[si];
                let headers: Vec<String> = sheet.columns.iter().map(|c| c.header.clone()).collect();
                let min_cols = headers.len();
                let explicit = sheet.has_header.then_some(headers);
                sheet.recompute_profiles(explicit, min_cols);
            }
        }
    }
}

/// Non-destructive sort direction for Document Table Preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableSortDir {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableSortSpec {
    pub col_idx: usize,
    pub dir: TableSortDir,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableFilterOp {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    Contains,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableFilterClause {
    AnyContains(String),
    AnyNotContains(String),
    ColumnCmp {
        col_spec: String,
        op: TableFilterOp,
        rhs: String,
    },
}

/// Parses a compact filter query into clauses (all clauses are ANDed together).
/// Supports:
/// - Plain substring across any column: `coffee`
/// - Negated substring: `-draft`
/// - Column expressions (with or without spaces around the operator):
///   `price > 20`, `region=west`, `qty >= 10`, `status != closed`, `name ~ cafe`
/// - Quoted values with spaces: `region="West Coast"`
pub fn parse_table_filter(raw: &str) -> Vec<TableFilterClause> {
    let tokens = tokenize_filter_query(raw);
    let mut clauses = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let tok = &tokens[i];
        // Handle 3-token form: `<col> <op> <rhs>` (e.g. `price > 20`)
        if i + 2 < tokens.len()
            && let Some(op) = parse_filter_op(&tokens[i + 1])
        {
            clauses.push(TableFilterClause::ColumnCmp {
                col_spec: tok.clone(),
                op,
                rhs: tokens[i + 2].clone(),
            });
            i += 3;
            continue;
        }
        // Handle 1-token form: `<col><op><rhs>` (e.g. `region=west`, `price>=20`)
        if let Some((col_spec, op, rhs)) = split_inline_filter_expr(tok) {
            clauses.push(TableFilterClause::ColumnCmp { col_spec, op, rhs });
            i += 1;
            continue;
        }
        if let Some(neg) = tok.strip_prefix('-')
            && !neg.is_empty()
        {
            clauses.push(TableFilterClause::AnyNotContains(neg.to_ascii_lowercase()));
            i += 1;
            continue;
        }
        clauses.push(TableFilterClause::AnyContains(tok.to_ascii_lowercase()));
        i += 1;
    }
    clauses
}

fn tokenize_filter_query(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote: Option<char> = None;
    for ch in raw.chars() {
        if let Some(q) = in_quote {
            if ch == q {
                in_quote = None;
            } else {
                cur.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            in_quote = Some(ch);
        } else if ch.is_whitespace() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn parse_filter_op(s: &str) -> Option<TableFilterOp> {
    match s {
        "=" | "==" => Some(TableFilterOp::Eq),
        "!=" | "<>" => Some(TableFilterOp::Ne),
        ">=" => Some(TableFilterOp::Ge),
        "<=" => Some(TableFilterOp::Lt).map(|_| TableFilterOp::Le),
        ">" => Some(TableFilterOp::Gt),
        "<" => Some(TableFilterOp::Lt),
        "~" | ":" => Some(TableFilterOp::Contains),
        _ => None,
    }
}

fn split_inline_filter_expr(tok: &str) -> Option<(String, TableFilterOp, String)> {
    const OPS: &[(&str, TableFilterOp)] = &[
        (">=", TableFilterOp::Ge),
        ("<=", TableFilterOp::Le),
        ("!=", TableFilterOp::Ne),
        ("<>", TableFilterOp::Ne),
        ("==", TableFilterOp::Eq),
        ("=", TableFilterOp::Eq),
        (">", TableFilterOp::Gt),
        ("<", TableFilterOp::Lt),
        ("~", TableFilterOp::Contains),
    ];
    for &(sym, op) in OPS {
        if let Some(idx) = tok.find(sym)
            && idx > 0
        {
            let lhs = tok[..idx].trim();
            let rhs = tok[idx + sym.len()..].trim();
            if !lhs.is_empty() && !rhs.is_empty() {
                return Some((lhs.to_string(), op, rhs.to_string()));
            }
        }
    }
    None
}

fn cell_matches_clause(sheet: &TableSheet, row: &[CellValue], clause: &TableFilterClause) -> bool {
    match clause {
        TableFilterClause::AnyContains(needle) => row
            .iter()
            .any(|c| c.display().to_ascii_lowercase().contains(needle.as_str())),
        TableFilterClause::AnyNotContains(needle) => !row
            .iter()
            .any(|c| c.display().to_ascii_lowercase().contains(needle.as_str())),
        TableFilterClause::ColumnCmp { col_spec, op, rhs } => {
            let Some(col_idx) = sheet.resolve_column_index(col_spec) else {
                // Unknown column name -> fall back to substring match so typing partial column names doesn't hide everything unexpectedly unless exact op matched
                let fallback = format!("{col_spec}{rhs}").to_ascii_lowercase();
                return row
                    .iter()
                    .any(|c| c.display().to_ascii_lowercase().contains(&fallback));
            };
            let cell = row.get(col_idx).unwrap_or(&CellValue::Empty);
            let disp = cell.display();
            let rhs_num = parse_formatted_number(rhs).map(|(n, _)| n);
            let lhs_num = cell.as_number();
            match op {
                TableFilterOp::Contains => disp
                    .to_ascii_lowercase()
                    .contains(&rhs.to_ascii_lowercase()),
                TableFilterOp::Eq => {
                    if let (Some(a), Some(b)) = (lhs_num, rhs_num) {
                        (a - b).abs() <= 1e-9
                    } else {
                        disp.trim().eq_ignore_ascii_case(rhs.trim())
                    }
                }
                TableFilterOp::Ne => {
                    if let (Some(a), Some(b)) = (lhs_num, rhs_num) {
                        (a - b).abs() > 1e-9
                    } else {
                        !disp.trim().eq_ignore_ascii_case(rhs.trim())
                    }
                }
                TableFilterOp::Gt => match (lhs_num, rhs_num) {
                    (Some(a), Some(b)) => a > b,
                    _ => disp.to_ascii_lowercase() > rhs.to_ascii_lowercase(),
                },
                TableFilterOp::Ge => match (lhs_num, rhs_num) {
                    (Some(a), Some(b)) => a >= b,
                    _ => disp.to_ascii_lowercase() >= rhs.to_ascii_lowercase(),
                },
                TableFilterOp::Lt => match (lhs_num, rhs_num) {
                    (Some(a), Some(b)) => a < b,
                    _ => disp.to_ascii_lowercase() < rhs.to_ascii_lowercase(),
                },
                TableFilterOp::Le => match (lhs_num, rhs_num) {
                    (Some(a), Some(b)) => a <= b,
                    _ => disp.to_ascii_lowercase() <= rhs.to_ascii_lowercase(),
                },
            }
        }
    }
}

/// Computes the ordered list of 0-based `sheet.rows` indices matching `filter_query` and sorted
/// by `sort` (numeric-aware, empties always sorted last). Non-destructive: `sheet.rows` is never
/// mutated and every returned index preserves its true underlying Excel/CSV row number.
pub fn compute_filtered_sorted_rows(
    sheet: &TableSheet,
    filter_query: &str,
    sort: Option<TableSortSpec>,
) -> Vec<usize> {
    let clauses = parse_table_filter(filter_query);
    let mut indices: Vec<usize> = (0..sheet.rows.len())
        .filter(|&ri| {
            let row = &sheet.rows[ri];
            clauses.iter().all(|c| cell_matches_clause(sheet, row, c))
        })
        .collect();

    if let Some(spec) = sort
        && spec.col_idx < sheet.columns.len()
    {
        indices.sort_by(|&a_idx, &b_idx| {
            let ca = sheet
                .rows
                .get(a_idx)
                .and_then(|r| r.get(spec.col_idx))
                .unwrap_or(&CellValue::Empty);
            let cb = sheet
                .rows
                .get(b_idx)
                .and_then(|r| r.get(spec.col_idx))
                .unwrap_or(&CellValue::Empty);
            let a_empty = ca.is_empty();
            let b_empty = cb.is_empty();
            if a_empty && b_empty {
                return a_idx.cmp(&b_idx);
            }
            if a_empty {
                return std::cmp::Ordering::Greater;
            }
            if b_empty {
                return std::cmp::Ordering::Less;
            }
            let ord = match (ca.as_number(), cb.as_number()) {
                (Some(na), Some(nb)) => na
                    .partial_cmp(&nb)
                    .unwrap_or(std::cmp::Ordering::Equal),
                _ => ca
                    .display()
                    .to_ascii_lowercase()
                    .cmp(&cb.display().to_ascii_lowercase()),
            };
            let directed = match spec.dir {
                TableSortDir::Asc => ord,
                TableSortDir::Desc => ord.reverse(),
            };
            directed.then_with(|| a_idx.cmp(&b_idx))
        });
    }
    indices
}

/// Computes live summary stats (`non_empty`, `sum`, `avg`, `min`, `max`) for one column over an
/// arbitrary subset of rows (e.g. active filtered rows).
pub fn compute_column_stats_for_rows(
    sheet: &TableSheet,
    col_idx: usize,
    row_indices: &[usize],
) -> Option<ColumnProfile> {
    let base = sheet.columns.get(col_idx)?.clone();
    let mut non_empty = 0usize;
    let mut numeric_count = 0usize;
    let mut sum = 0.0f64;
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for &ri in row_indices {
        if let Some(cell) = sheet.rows.get(ri).and_then(|r| r.get(col_idx))
            && !cell.is_empty()
        {
            non_empty += 1;
            if let Some(n) = cell.as_number() {
                numeric_count += 1;
                sum += n;
                if n < min {
                    min = n;
                }
                if n > max {
                    max = n;
                }
            }
        }
    }
    Some(ColumnProfile {
        non_empty,
        sum: (numeric_count > 0).then_some(sum),
        avg: (numeric_count > 0).then_some(sum / numeric_count as f64),
        min: (numeric_count > 0).then_some(min),
        max: (numeric_count > 0).then_some(max),
        ..base
    })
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

    // Excel / ODS via pure-Rust calamine (fallback to direct typed reader if auto-detection misses uppercase/unusual extensions)
    let mut wb = match open_workbook_auto(path) {
        Ok(wb) => wb,
        Err(auto_err) => match kind {
            TableFileKind::Xlsx => calamine::open_workbook::<calamine::Xlsx<_>, _>(path)
                .map(calamine::Sheets::Xlsx)
                .with_context(|| {
                    format!("failed to open Excel .xlsx {} ({auto_err})", path.display())
                })?,
            TableFileKind::Xls => calamine::open_workbook::<calamine::Xls<_>, _>(path)
                .map(calamine::Sheets::Xls)
                .with_context(|| {
                    format!("failed to open Excel .xls {} ({auto_err})", path.display())
                })?,
            TableFileKind::Ods => calamine::open_workbook::<calamine::Ods<_>, _>(path)
                .map(calamine::Sheets::Ods)
                .with_context(|| {
                    format!("failed to open ODS {} ({auto_err})", path.display())
                })?,
            _ => {
                return Err(anyhow!(
                    "failed to open spreadsheet {}: {auto_err}",
                    path.display()
                ));
            }
        },
    };
    let sheet_names = wb.sheet_names().to_vec();
    let mut sheets = Vec::with_capacity(sheet_names.len());
    let mut first_sheet_err: Option<String> = None;

    for sname in sheet_names {
        let range = match wb.worksheet_range(&sname) {
            Ok(r) => r,
            Err(err) => {
                if first_sheet_err.is_none() {
                    first_sheet_err = Some(format!("sheet '{sname}': {err}"));
                }
                continue;
            }
        };
        let formula_range = wb.worksheet_formula(&sname).ok();
        let data_bounds = range.start().zip(range.end());
        let formula_bounds = formula_range
            .as_ref()
            .and_then(|fr| fr.start().zip(fr.end()));
        let combined_bounds = match (data_bounds, formula_bounds) {
            (Some(_), None) => data_bounds,
            (None, Some(_)) => formula_bounds,
            (Some(((sr1, sc1), (er1, ec1))), Some(((sr2, sc2), (er2, ec2)))) => {
                Some(((sr1.min(sr2), sc1.min(sc2)), (er1.max(er2), ec1.max(ec2))))
            }
            (None, None) => None,
        };
        let mut raw_rows: Vec<Vec<CellValue>> = Vec::new();
        if let Some(((start_r, start_c), (end_r, end_c))) = combined_bounds {
            let h = (end_r - start_r) as usize + 1;
            let w = (end_c - start_c) as usize + 1;
            raw_rows.reserve(h);
            for r in 0..h {
                let abs_r = start_r + r as u32;
                let mut row = Vec::with_capacity(w);
                for c in 0..w {
                    let abs_c = start_c + c as u32;
                    let data_cell = range.get_value((abs_r, abs_c)).unwrap_or(&Data::Empty);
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
        }
        let has_header = config_override
            .map(|c| c.has_header)
            .unwrap_or_else(|| infer_has_header(&raw_rows));
        sheets.push(TableSheet::from_raw_rows(sname, raw_rows, has_header));
    }

    if sheets.is_empty() {
        if let Some(err) = first_sheet_err {
            return Err(anyhow!("failed to read worksheet in {rel_path}: {err}"));
        }
        sheets.push(TableSheet::from_raw_rows("Sheet1".to_string(), Vec::new(), true));
    }

    let mut loaded = LoadedWorkbook {
        rel_path: rel_path.to_string(),
        kind,
        delimited: None,
        sheets,
        total_bytes: meta.len(),
        parse_ms: t0.elapsed().as_secs_f32() * 1000.0,
    };
    loaded.recalculate_all_formulas();
    Ok(loaded)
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
                    CellValue::Formula { expr, cached } => {
                        let mut f = Formula::new(expr);
                        if !cached.is_empty() && !cached.trim_start().starts_with('=') {
                            f = f.set_result(cached);
                        }
                        ws.write_formula(excel_r, excel_c, f)?;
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
    write_workbook_file_with_source(
        root,
        rel_path,
        wb,
        backup,
        crate::workspace::BackupSource::TableEdit,
    )
}

pub fn write_workbook_file_with_source(
    root: &Path,
    rel_path: &str,
    wb: &LoadedWorkbook,
    backup: bool,
    source: crate::workspace::BackupSource,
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
        let _ = crate::workspace::create_file_backup_snapshot(root, &target, &norm_rel, source);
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
        Regex::new(r"(?i)(?:([A-Za-z0-9_ -]{1,31})[!/.])?\$?([A-Za-z]{1,3})\$?(\d{1,6})(?::\$?([A-Za-z]{1,3})\$?(\d{1,6}))?").unwrap()
    });
    let row_re = ROW_RANGE_RE.get_or_init(|| {
        Regex::new(r"(?i)\brows?\s+(\d{1,6})\s*(?:\.\.|-|to|through)\s*(\d{1,6})\b").unwrap()
    });
    let single_row_re = SINGLE_ROW_RE.get_or_init(|| {
        Regex::new(r"(?i)\brow\s+(\d{1,6})\b").unwrap()
    });

    let mut out = Vec::new();

    // 0. Canonical Phase 15 DataspaceAddress references (`budget.xlsx::Projections.row[2]`, `Projections.cell[B2]`, `Projections.col[revenue]`, `range[A1:D4]`)
    for addr in crate::dataspace::extract_dataspace_addresses(prompt) {
        let tq = addr.to_table_query();
        if tq.is_empty() {
            continue;
        }
        if let Some(target) = parse_table_snippet_target(wb, 0, &tq) {
            let sname = wb.sheets.get(target.sheet_idx()).map(|s| s.name.clone());
            match target {
                TableSnippetTarget::Row { row_idx, .. } => {
                    let r1 = row_idx + 1;
                    out.push(TableSliceRequest {
                        sheet: sname,
                        row_range: Some((r1.saturating_sub(2).max(1), r1 + 2)),
                        col_range: None,
                        col_keys: Vec::new(),
                    });
                }
                TableSnippetTarget::Column { sheet_idx, col_idx } => {
                    if let Some(ck) = wb
                        .sheets
                        .get(sheet_idx)
                        .and_then(|s| s.columns.get(col_idx))
                        .map(|c| c.key.clone())
                    {
                        out.push(TableSliceRequest {
                            sheet: sname,
                            row_range: None,
                            col_range: None,
                            col_keys: vec![ck],
                        });
                    }
                }
                TableSnippetTarget::Cell {
                    row_idx, col_idx, ..
                } => {
                    let r = row_idx.map(|i| i + 1).unwrap_or(1);
                    out.push(TableSliceRequest {
                        sheet: sname,
                        row_range: Some((r.saturating_sub(2).max(1), r + 2)),
                        col_range: Some((col_idx.saturating_sub(1), col_idx + 1)),
                        col_keys: Vec::new(),
                    });
                }
                TableSnippetTarget::Range {
                    excel_r1,
                    c1,
                    excel_r2,
                    c2,
                    ..
                } => {
                    out.push(TableSliceRequest {
                        sheet: sname,
                        row_range: Some((excel_r1.max(1), excel_r2.max(1))),
                        col_range: Some((c1, c2)),
                        col_keys: Vec::new(),
                    });
                }
            }
        }
    }

    for cap in a1_re.captures_iter(prompt) {
        let sheet = cap
            .get(1)
            .map(|m| m.as_str().trim().to_string())
            .filter(|s| wb.sheet_index_by_name(s).is_some());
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
    let slices = parse_table_slice_requests(prompt, wb);

    // Resolve exact addressed target(s) from canonical `::` addresses (`budget.xlsx::Projections.cell[B11]`,
    // `Projections.col[revenue]`, `Projections.row[2]`) so the LLM receives ONLY the addressed
    // sheet schema + exact live cell value(s) + compact neighborhood slice (never the whole workbook!).
    let mut exact_target_lines: Vec<String> = Vec::new();
    let mut addressed_sheet_idx: Option<usize> = None;
    for addr in crate::dataspace::extract_dataspace_addresses(prompt) {
        let tq = addr.to_table_query();
        if tq.is_empty() {
            continue;
        }
        if let Some(target) = parse_table_snippet_target(wb, active_sheet_idx, &tq) {
            let s_idx = target.sheet_idx();
            if addressed_sheet_idx.is_none() {
                addressed_sheet_idx = Some(s_idx);
            }
            if let Some(sh) = wb.sheets.get(s_idx) {
                match target {
                    TableSnippetTarget::Cell {
                        row_idx: Some(r),
                        col_idx: c,
                        ..
                    } => {
                        let excel_row = if sh.has_header { r + 2 } else { r + 1 };
                        let coord = format!("{}{}", excel_col_letter(c), excel_row);
                        let disp = sh
                            .rows
                            .get(r)
                            .and_then(|row| row.get(c))
                            .map(CellValue::display)
                            .unwrap_or_else(|| "<empty>".to_string());
                        let raw = sh.raw_cell_text(Some(r), c);
                        let col_hdr = sh
                            .columns
                            .get(c)
                            .map(|col| format!("{} / {}", col.header, col.key))
                            .unwrap_or_else(|| excel_col_letter(c));
                        exact_target_lines.push(format!(
                            "- `{}!{coord}` (col `{col_hdr}`, data row {}): displayed=`{disp}`, raw=`{raw}`",
                            sh.name,
                            r + 1
                        ));
                    }
                    TableSnippetTarget::Row { row_idx: r, .. } => {
                        let excel_row = if sh.has_header { r + 2 } else { r + 1 };
                        exact_target_lines.push(format!(
                            "- `{}!row[{}]` (Excel row {excel_row})",
                            sh.name,
                            r + 1
                        ));
                    }
                    TableSnippetTarget::Column { col_idx: c, .. } => {
                        if let Some(col) = sh.columns.get(c) {
                            exact_target_lines.push(format!(
                                "- `{}!column[{}]` (Excel column `{}`, header `{}`)",
                                sh.name, col.key, col.excel_col, col.header
                            ));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if addressed_sheet_idx.is_none()
        && let Some(first_slice) = slices.first()
        && let Some(sname) = first_slice.sheet.as_deref()
    {
        addressed_sheet_idx = wb.sheet_index_by_name(sname);
    }
    let effective_sheet_idx = addressed_sheet_idx.unwrap_or(active_sheet_idx);

    let sheet_summary: Vec<String> = wb
        .sheets
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let marker = if i == effective_sheet_idx {
                " [target]"
            } else {
                ""
            };
            format!(
                "`{}` ({} rows × {} cols){marker}",
                s.name,
                s.rows.len(),
                s.columns.len()
            )
        })
        .collect();
    ctx.push_str(&format!("- Sheets: {}\n", sheet_summary.join(", ")));

    if let Some(sheet) = wb.active_sheet(effective_sheet_idx) {
        ctx.push_str(&format!(
            "\n#### Columns in `{}` ({} data rows, Excel row 1 = header, row 2 = data row 1):\n",
            sheet.name,
            sheet.rows.len()
        ));
        for col in &sheet.columns {
            ctx.push_str(&format!(
                "- `{}` ({}): {}\n",
                col.excel_col,
                col.key,
                col.format_summary()
            ));
        }

        // Only dump the full sheet preview when the user did NOT address a specific slice/cell!
        // When addressed via `::` or A1 range, stay strictly slice-only to keep tokens minimal
        // and prevent local LLMs from rewriting the entire workbook.
        if slices.is_empty() {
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
    }

    if !exact_target_lines.is_empty() {
        ctx.push_str("\n#### Exact Addressed Target(s) (live on disk):\n");
        for l in &exact_target_lines {
            ctx.push_str(l);
            ctx.push('\n');
        }
    }

    // Add prompt-addressed slices (e.g. `Projections.cell[B11]`, `Sheet2!A1:D20`, `rows 10..30`, or column keys)
    for req in slices.into_iter().take(3) {
        let target_sheet = req
            .sheet
            .as_deref()
            .and_then(|n| wb.sheet_index_by_name(n))
            .and_then(|i| wb.sheets.get(i))
            .or_else(|| wb.active_sheet(effective_sheet_idx));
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
                "\n#### Addressed Slice (`{}` data rows {r_start}..{r_end}):\n",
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

    let target_sheet_name = wb
        .active_sheet(effective_sheet_idx)
        .map(|s| s.name.as_str())
        .unwrap_or("Sheet1");

    if write_armed && wb.kind.is_writable() {
        ctx.push_str("\n#### Editing Instructions:\n");
        if wb.kind == TableFileKind::Xlsx {
            ctx.push_str(&format!(
                "CRITICAL: `{}` is a binary Excel (.xlsx) workbook. NEVER emit `jinrai-file`, XML, or raw spreadsheet text—ONLY emit a fenced `jinrai-table` JSON patch block (shown as a diff for user approval):\n\
```jinrai-table path=\"{}\" sheet=\"{target_sheet_name}\"\n\
{{\"ops\": [\n\
  {{\"op\": \"set_cell\", \"cell\": \"B8\", \"value\": 1500}}\n\
]}}\n\
```\n\
Supported ops & exact JSON fields:\n\
- `{{\"op\": \"set_cell\", \"cell\": \"B8\", \"value\": 1500}}` (or `\"row\": 7, \"col\": \"revenue\", \"value\": 1500`; Excel row 1 = header, row 2 = first data row)\n\
- `{{\"op\": \"set_formula\", \"cell\": \"D2\", \"formula\": \"=B2-C2\"}}`\n\
- `{{\"op\": \"rename_column\", \"col\": \"revenue\", \"new_header\": \"New Header\"}}`\n\
- `{{\"op\": \"add_column\", \"header\": \"Tax\", \"default_value\": 0}}` (or `\"values\": [...]`)\n\
- `{{\"op\": \"add_row\", \"values\": [\"Q5\", 24000, 11000, \"=B6-C6\"]}}`\n\
- `{{\"op\": \"update_row\", \"row\": 2, \"fields\": {{\"revenue\": 50000}}}}` (or `\"values\": [...]`, 1-based data row)\n\
- `{{\"op\": \"delete_row\", \"row\": 3}}`\n\
- `{{\"op\": \"add_sheet\", \"name\": \"Summary\", \"headers\": [...], \"rows\": [[...]]}}`\n\
- `{{\"op\": \"replace_sheet\", \"headers\": [...], \"rows\": [[...]]}}`\n\
You may reference columns by normalized lowercase key (`col_1`, `revenue`), Excel letter (`A`, `B`), or header name.\n",
                wb.rel_path, wb.rel_path
            ));
        } else {
            ctx.push_str(&format!(
                "To edit `{}` (shown as a diff for user approval), either emit a surgical `jinrai-table` JSON block (`set_cell`, `set_formula`, `rename_column` with `col`+`new_header`, `add_row`, `update_row`, `delete_row`, `add_column`) OR emit the complete updated file inside a `jinrai-file path=\"{}\"` block.\n",
                wb.rel_path, wb.rel_path
            ));
        }
    } else if wb.kind.is_writable() {
        ctx.push_str(&format!(
            "\nIf the user asks to edit `{}`, NEVER emit `jinrai-file` or XML for `.xlsx`—emit ONLY a fenced `jinrai-table` JSON patch block like:\n```jinrai-table path=\"{}\" sheet=\"{target_sheet_name}\"\n{{\"ops\": [{{\"op\": \"set_cell\", \"cell\": \"B8\", \"value\": 1500}}]}}\n```\n",
            wb.rel_path, wb.rel_path
        ));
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

/// Surgical table edit operations emitted by LLMs inside ```` ```jinrai-table ... ```` blocks.
/// Includes resilient `serde(alias = ...)` op and field synonyms so natural LLM variations
/// (e.g. `set_column_name` with `column`/`value` vs `rename_column` with `col`/`new_header`)
/// execute cleanly on the first attempt without unnecessary repair round-trips.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TableEditOp {
    #[serde(alias = "update_cell", alias = "edit_cell", alias = "change_cell", alias = "set_value")]
    SetCell {
        #[serde(default, alias = "coord", alias = "address", alias = "ref")]
        cell: Option<String>,
        #[serde(default, alias = "row_index")]
        row: Option<usize>,
        #[serde(default, alias = "column", alias = "column_name", alias = "col_key", alias = "header")]
        col: Option<String>,
        #[serde(alias = "val", alias = "new_value")]
        value: serde_json::Value,
    },
    #[serde(alias = "update_formula", alias = "formula")]
    SetFormula {
        #[serde(default, alias = "coord", alias = "address", alias = "ref")]
        cell: Option<String>,
        #[serde(default, alias = "row_index")]
        row: Option<usize>,
        #[serde(default, alias = "column", alias = "column_name", alias = "col_key")]
        col: Option<String>,
        #[serde(alias = "value", alias = "expr", alias = "expression")]
        formula: String,
    },
    #[serde(alias = "insert_row", alias = "append_row", alias = "new_row")]
    AddRow {
        #[serde(alias = "row", alias = "cells", alias = "data")]
        values: Vec<serde_json::Value>,
    },
    #[serde(alias = "edit_row", alias = "set_row", alias = "modify_row")]
    UpdateRow {
        #[serde(alias = "row_index", alias = "index")]
        row: usize,
        #[serde(default, alias = "cells", alias = "data")]
        values: Option<Vec<serde_json::Value>>,
        #[serde(default, alias = "columns", alias = "cols", alias = "map")]
        fields: Option<HashMap<String, serde_json::Value>>,
    },
    #[serde(alias = "remove_row", alias = "drop_row")]
    DeleteRow {
        #[serde(alias = "row_index", alias = "index")]
        row: usize,
    },
    #[serde(alias = "insert_column", alias = "append_column", alias = "new_column", alias = "add_col")]
    AddColumn {
        #[serde(alias = "name", alias = "col", alias = "column", alias = "title", alias = "label")]
        header: String,
        #[serde(default, alias = "default", alias = "value")]
        default_value: Option<serde_json::Value>,
        #[serde(default)]
        values: Option<Vec<serde_json::Value>>,
    },
    #[serde(
        alias = "set_column_name",
        alias = "rename_col",
        alias = "update_column_name",
        alias = "set_header",
        alias = "rename_header",
        alias = "update_header",
        alias = "edit_column_name",
        alias = "change_column_name"
    )]
    RenameColumn {
        #[serde(alias = "column", alias = "column_name", alias = "old_header", alias = "old_name", alias = "from", alias = "target", alias = "header")]
        col: String,
        #[serde(alias = "value", alias = "name", alias = "new_name", alias = "to", alias = "title", alias = "label")]
        new_header: String,
    },
    #[serde(alias = "create_sheet", alias = "new_sheet", alias = "insert_sheet")]
    AddSheet {
        #[serde(alias = "sheet", alias = "sheet_name", alias = "title")]
        name: String,
        #[serde(default)]
        headers: Vec<String>,
        #[serde(default)]
        rows: Vec<Vec<serde_json::Value>>,
    },
    #[serde(alias = "set_sheet", alias = "overwrite_sheet")]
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

#[derive(Debug, Serialize, Deserialize)]
struct TablePatchPayload {
    #[serde(default)]
    sheet: Option<String>,
    ops: Vec<TableEditOp>,
}

/// Extracts all ```` ```jinrai-table path="..." [sheet="..."] ```` blocks from an LLM reply.
/// Also resiliently accepts a ```` ```json ```` block when the target is a writable table file
/// AND the JSON payload strictly deserializes as a non-empty `TablePatchPayload` (`{"ops": [...]}`),
/// so local LLMs that emit ```` ```json ```` instead of ```` ```jinrai-table ```` still patch cleanly.
pub fn extract_table_patches(
    reply: &str,
    default_rel: Option<&str>,
) -> Vec<ProposedTablePatch> {
    static PATH_RE: OnceLock<Regex> = OnceLock::new();
    let path_re = PATH_RE
        .get_or_init(|| Regex::new(r#"(?:path|file)\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s`]+))"#).unwrap());
    static SHEET_RE: OnceLock<Regex> = OnceLock::new();
    let sheet_re = SHEET_RE
        .get_or_init(|| Regex::new(r#"sheet\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s`]+))"#).unwrap());

    let mut out = Vec::new();
    let mut fallback_json_patches = Vec::new();
    for (info, raw_body) in crate::workspace::scan_fenced_blocks(reply) {
        let info_trimmed = info.trim();
        let info_low = info_trimmed.to_ascii_lowercase();
        let is_explicit_table = info_low.starts_with("jinrai-table") || info_low.starts_with("jinrai_table");
        let is_json_fallback = !is_explicit_table
            && (info_low == "json" || info_low.starts_with("json "));
        if !is_explicit_table && !is_json_fallback {
            continue;
        }
        let meta = if is_explicit_table {
            &info_trimmed["jinrai-table".len().min(info_trimmed.len())..]
        } else {
            &info_trimmed["json".len().min(info_trimmed.len())..]
        };
        let body = raw_body.trim();
        let rel_path = path_re
            .captures(meta)
            .and_then(|c| c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)))
            .map(|m| m.as_str().trim().to_string())
            .or_else(|| default_rel.map(str::to_string));
        let Some(rel_path) = rel_path else {
            continue;
        };
        let meta_sheet = sheet_re
            .captures(meta)
            .and_then(|c| c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)))
            .map(|m| m.as_str().trim().to_string());
        if is_explicit_table {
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
        } else if TableFileKind::from_path(Path::new(&rel_path)).is_some_and(|k| k.is_writable())
            && let Ok(payload) = serde_json::from_str::<TablePatchPayload>(body)
            && !payload.ops.is_empty()
        {
            fallback_json_patches.push(ProposedTablePatch {
                rel_path,
                sheet: meta_sheet.or(payload.sheet),
                ops: payload.ops,
            });
        }
    }
    if out.is_empty() {
        out = fallback_json_patches;
    }
    out
}

/// Formats a `ProposedTablePatch` back into clean pretty-printed JSON for 1-shot validator repair prompts.
pub fn format_table_patch_json(patch: &ProposedTablePatch) -> String {
    let payload = TablePatchPayload {
        sheet: patch.sheet.clone(),
        ops: patch.ops.clone(),
    };
    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
}

/// Captures a `jinrai-table` fenced block whose JSON payload failed local parsing/validation,
/// enabling Jinrai's 1-shot validator repair flow (auto on Local/LAN, manual on External).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TablePatchParseError {
    pub rel_path: String,
    pub sheet: Option<String>,
    pub raw_block: String,
    pub error_message: String,
}

/// Scans `jinrai-table` blocks in an assistant reply and returns any blocks that failed JSON/schema parsing.
pub fn extract_table_patch_errors(
    reply: &str,
    default_rel: Option<&str>,
) -> Vec<TablePatchParseError> {
    static PATH_RE: OnceLock<Regex> = OnceLock::new();
    let path_re = PATH_RE
        .get_or_init(|| Regex::new(r#"(?:path|file)\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s`]+))"#).unwrap());
    static SHEET_RE: OnceLock<Regex> = OnceLock::new();
    let sheet_re = SHEET_RE
        .get_or_init(|| Regex::new(r#"sheet\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s`]+))"#).unwrap());

    let mut errors = Vec::new();
    for (info, raw_body) in crate::workspace::scan_fenced_blocks(reply) {
        let Some(meta) = info.trim().strip_prefix("jinrai-table") else {
            continue;
        };
        let body = raw_body.trim();
        let rel_path = path_re
            .captures(meta)
            .and_then(|c| c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)))
            .map(|m| m.as_str().trim().to_string())
            .or_else(|| default_rel.map(str::to_string));
        let Some(rel_path) = rel_path else {
            continue;
        };
        let meta_sheet = sheet_re
            .captures(meta)
            .and_then(|c| c.get(1).or_else(|| c.get(2)).or_else(|| c.get(3)))
            .map(|m| m.as_str().trim().to_string());

        if let Ok(payload) = serde_json::from_str::<TablePatchPayload>(body) {
            if !payload.ops.is_empty() {
                continue;
            }
            errors.push(TablePatchParseError {
                rel_path,
                sheet: meta_sheet.or(payload.sheet),
                raw_block: body.to_string(),
                error_message: "Table patch `ops` array is empty".to_string(),
            });
            continue;
        }
        if let Ok(ops) = serde_json::from_str::<Vec<TableEditOp>>(body)
            && !ops.is_empty()
        {
            continue;
        }
        let err = serde_json::from_str::<TablePatchPayload>(body)
            .err()
            .map(|e| format!("L{}:{} {}", e.line(), e.column(), e))
            .unwrap_or_else(|| "Invalid `jinrai-table` JSON payload".to_string());
        errors.push(TablePatchParseError {
            rel_path,
            sheet: meta_sheet,
            raw_block: body.to_string(),
            error_message: err,
        });
    }
    errors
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
                // If the sheet has a header row and the caller explicitly addressed Excel row 1
                // (e.g. `{"op": "set_cell", "cell": "B1", "value": "Revenew"}`), rename that
                // column header cleanly instead of silently overwriting data row 0 (`B2`)!
                if sheet.has_header
                    && let Some(coord) = cell.as_deref()
                    && let Some((1, c_idx)) = parse_a1_cell(coord)
                {
                    let mut headers: Vec<String> =
                        sheet.columns.iter().map(|c| c.header.clone()).collect();
                    if headers.len() <= c_idx {
                        for i in headers.len()..=c_idx {
                            headers.push(format!("col_{}", i + 1));
                        }
                    }
                    headers[c_idx] = json_to_cell(value).display();
                    let n = headers.len();
                    sheet.recompute_profiles(Some(headers), n);
                } else {
                    let (r_idx, c_idx) =
                        resolve_row_col_target(sheet, cell.as_deref(), *row, col.as_deref())?;
                    ensure_sheet_cell_bounds(sheet, r_idx, c_idx);
                    sheet.rows[r_idx][c_idx] = json_to_cell(value);
                    sheet.recompute_profiles(None, c_idx + 1);
                }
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
                    .or_else(|| parse_excel_col_letter(col))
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

    updated.recalculate_all_formulas();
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

pub fn workbook_diff_representation(wb: &LoadedWorkbook) -> String {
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

/// Addressable snippet target for CSV, TSV, and Excel (`.xlsx`) workbooks.
/// Allows plucking raw values & live formulas (`=B2-C2`) into the Prompt editor and committing back cleanly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableSnippetTarget {
    /// Single cell (`B2`, `Projections!D5`, `row 2 revenue`). `row_idx == None` targets the header cell (`B1`) when `has_header`.
    Cell {
        sheet_idx: usize,
        row_idx: Option<usize>,
        col_idx: usize,
    },
    /// Full data row (`row 2`, `r2`, `Projections!row 3`), formatted as `col_key: raw_value` lines.
    Row {
        sheet_idx: usize,
        row_idx: usize,
    },
    /// Full column (`col B`, `col revenue`, `revenue`), formatted as `B1: Header` / `B2: raw_value` lines.
    Column {
        sheet_idx: usize,
        col_idx: usize,
    },
    /// Rectangular range in Excel 1-based rows (`A1:D4`, `Projections!B2:C5`), formatted as tab-separated raw values/formulas.
    Range {
        sheet_idx: usize,
        excel_r1: usize,
        c1: usize,
        excel_r2: usize,
        c2: usize,
    },
}

impl TableSnippetTarget {
    pub fn sheet_idx(&self) -> usize {
        match *self {
            Self::Cell { sheet_idx, .. }
            | Self::Row { sheet_idx, .. }
            | Self::Column { sheet_idx, .. }
            | Self::Range { sheet_idx, .. } => sheet_idx,
        }
    }

    pub fn focus_data_row(&self, wb: &LoadedWorkbook) -> Option<usize> {
        let sheet = wb.sheets.get(self.sheet_idx())?;
        match *self {
            Self::Cell { row_idx, .. } => row_idx,
            Self::Row { row_idx, .. } => Some(row_idx),
            Self::Column { .. } => None,
            Self::Range { excel_r1, .. } => {
                if sheet.has_header {
                    Some(excel_r1.saturating_sub(2))
                } else {
                    Some(excel_r1.saturating_sub(1))
                }
            }
        }
    }

    pub fn focus_col(&self) -> Option<usize> {
        match *self {
            Self::Cell { col_idx, .. } | Self::Column { col_idx, .. } => Some(col_idx),
            Self::Row { .. } => None,
            Self::Range { c1, .. } => Some(c1),
        }
    }

    pub fn display_label(&self, wb: &LoadedWorkbook) -> String {
        let sheet = wb.active_sheet(self.sheet_idx());
        let prefix = if !wb.kind.is_delimited() || wb.sheets.len() > 1 {
            sheet
                .map(|s| format!("{}/", s.name))
                .unwrap_or_default()
        } else {
            String::new()
        };
        match *self {
            Self::Cell {
                row_idx, col_idx, ..
            } => {
                let col_let = excel_col_letter(col_idx);
                let excel_row = match row_idx {
                    None => 1,
                    Some(r) => {
                        if sheet.is_some_and(|s| s.has_header) {
                            r + 2
                        } else {
                            r + 1
                        }
                    }
                };
                format!("{prefix}{col_let}{excel_row}")
            }
            Self::Row { row_idx, .. } => format!("{prefix}row {}", row_idx + 1),
            Self::Column { col_idx, .. } => {
                let col_let = excel_col_letter(col_idx);
                if let Some(col) = sheet.and_then(|s| s.columns.get(col_idx)) {
                    format!("{prefix}col {col_let} ({})", col.key)
                } else {
                    format!("{prefix}col {col_let}")
                }
            }
            Self::Range {
                excel_r1,
                c1,
                excel_r2,
                c2,
                ..
            } => {
                format!(
                    "{prefix}{}{excel_r1}:{}{excel_r2}",
                    excel_col_letter(c1),
                    excel_col_letter(c2)
                )
            }
        }
    }
}

/// Parses a human-friendly table coordinate into a `TableSnippetTarget`:
/// - Worksheet prefixes: `Sheet!target`, `Sheet/target`, or `Sheet.target` (e.g. `Projections/D2`, `Projections!row 2`, `Projections.revenue`)
/// - `B2`, `Projections/D5`, `$B$2` -> `Cell`
/// - `A1:D4`, `Projections/B2:C5` -> `Range`
/// - `row 2`, `r2`, `row_2`, `L2`, `2` -> `Row` (1-based data row matching the Table Grid `#` column)
/// - `row 2 revenue`, `row 2/revenue`, `row_2.revenue`, `r2 B`, `row 2 col revenue` -> `Cell`
/// - `col B`, `col revenue`, `column monthly_revenue`, `revenue`, `B` -> `Column`
pub fn parse_table_snippet_target(
    wb: &LoadedWorkbook,
    active_sheet: usize,
    query: &str,
) -> Option<TableSnippetTarget> {
    if wb.sheets.is_empty() {
        return None;
    }
    let stripped_file = crate::dataspace::strip_file_anchor(query);
    let canonical_translated = if stripped_file.contains('[') {
        crate::dataspace::DataspaceAddress::parse(stripped_file)
            .filter(|a| !a.segments.is_empty())
            .map(|a| a.to_table_query())
    } else {
        None
    };
    let effective = canonical_translated.as_deref().unwrap_or(stripped_file);
    let trimmed = effective.trim().trim_start_matches('/');
    if trimmed.is_empty() {
        return None;
    }

    let mut sheet_idx = active_sheet.min(wb.sheets.len() - 1);
    let mut rest = trimmed;
    let mut explicit_sheet = false;

    for sep in ['!', '/', '.'] {
        if let Some((left, right)) = trimmed.split_once(sep) {
            let s_name = left.trim().trim_matches('\'').trim_matches('"');
            if let Some(idx) = wb.sheet_index_by_name(s_name) {
                sheet_idx = idx;
                rest = right.trim();
                explicit_sheet = true;
                break;
            }
        }
    }
    if !explicit_sheet && trimmed.contains('!') {
        if wb.kind.is_delimited()
            && wb.sheets.len() == 1
            && let Some((left, right)) = trimmed.split_once('!')
            && left.trim().eq_ignore_ascii_case("sheet1")
        {
            sheet_idx = 0;
            rest = right.trim();
        } else {
            // Explicit `UnknownSheet!B2` must NOT silently fall back to active sheet
            return None;
        }
    }
    if rest.is_empty() {
        return None;
    }
    let sheet = wb.sheets.get(sheet_idx)?;

    // Normalize nested `row 2/revenue` or `row_2.revenue` into space-separated tokens for step 3
    // (skip `col <name>` and range syntax `2..5` so column headers or `..` ranges stay untouched!)
    let normalized_nested = if !rest.contains(':')
        && !rest.contains("..")
        && !rest.to_ascii_lowercase().starts_with("column ")
    {
        if let Some((a, b)) = rest.split_once('/').or_else(|| rest.split_once('.')) {
            format!("{} {}", a.trim(), b.trim())
        } else {
            rest.to_string()
        }
    } else {
        rest.to_string()
    };
    let rest_str = normalized_nested.as_str();

    // 1. Range (`A1:D4` or `$B$2:$C$5`)
    if let Some((a, b)) = rest.split_once(':')
        && let (Some((r1, c1)), Some((r2, c2))) = (parse_a1_cell(a), parse_a1_cell(b))
    {
        return Some(TableSnippetTarget::Range {
            sheet_idx,
            excel_r1: r1.min(r2),
            c1: c1.min(c2),
            excel_r2: r1.max(r2),
            c2: c1.max(c2),
        });
    }

    // 2. Single A1 cell (`B2`, `B1`, `$D$5`) — skip explicit row shortcuts (`row2`, `r2`/`L2` when sheet has no R/L column)
    let low_rest = rest.to_ascii_lowercase();
    let is_explicit_row_shortcut = low_rest.starts_with("row")
        || (low_rest.starts_with('r')
            && low_rest[1..].bytes().all(|b| b.is_ascii_digit())
            && !low_rest[1..].is_empty()
            && sheet.columns.len() < 18)
        || (low_rest.starts_with('l')
            && low_rest[1..].bytes().all(|b| b.is_ascii_digit())
            && !low_rest[1..].is_empty()
            && sheet.columns.len() < 12);
    if !is_explicit_row_shortcut
        && let Some((excel_row, col_idx)) = parse_a1_cell(rest)
    {
        let row_idx = if sheet.has_header {
            if excel_row == 1 {
                None
            } else {
                Some(excel_row - 2)
            }
        } else {
            Some(excel_row - 1)
        };
        return Some(TableSnippetTarget::Cell {
            sheet_idx,
            row_idx,
            col_idx,
        });
    }

    // 3. Explicit row / row-range / row+col (`row 2`, `row 2..5`, `row 2 revenue`, `r2`, `L2`)
    let tokens: Vec<&str> = rest_str.split_whitespace().collect();
    if !tokens.is_empty() {
        let first_low = tokens[0].to_ascii_lowercase();
        // Phase 1.2: Multi-row range (`row 2..5` / `row[2..5]`) -> rectangular `Range` spanning all columns
        if matches!(first_low.as_str(), "row" | "r")
            && tokens.len() == 2
            && tokens[1].contains("..")
            && let Some((r1, r2)) = crate::dataspace::parse_one_based_range(tokens[1])
        {
            let excel_r1 = if sheet.has_header { r1 + 1 } else { r1 };
            let excel_r2 = if sheet.has_header { r2 + 1 } else { r2 };
            let last_col = sheet.columns.len().saturating_sub(1);
            return Some(TableSnippetTarget::Range {
                sheet_idx,
                excel_r1,
                c1: 0,
                excel_r2,
                c2: last_col,
            });
        }
        let row_num_and_tail: Option<(usize, &[&str])> = if matches!(first_low.as_str(), "row" | "r")
            && tokens.len() >= 2
        {
            tokens[1].parse::<usize>().ok().map(|n| (n, &tokens[2..]))
        } else if let Some(num_str) = first_low
            .strip_prefix("row_")
            .or_else(|| first_low.strip_prefix("row"))
            .or_else(|| first_low.strip_prefix('r'))
            .or_else(|| first_low.strip_prefix('l'))
            && !num_str.is_empty()
            && num_str.bytes().all(|b| b.is_ascii_digit())
        {
            num_str.parse::<usize>().ok().map(|n| (n, &tokens[1..]))
        } else if tokens.len() == 1 && first_low.bytes().all(|b| b.is_ascii_digit()) {
            first_low.parse::<usize>().ok().map(|n| (n, &tokens[1..]))
        } else {
            None
        };

        if let Some((r_one_based, tail)) = row_num_and_tail
            && r_one_based >= 1
        {
            let row_idx = r_one_based - 1;
            if tail.is_empty() {
                return Some(TableSnippetTarget::Row { sheet_idx, row_idx });
            }
            let col_tokens = if tail[0].eq_ignore_ascii_case("column")
                && tail.len() >= 2
            {
                &tail[1..]
            } else {
                tail
            };
            let col_spec = col_tokens.join(" ");
            if let Some(col_idx) = sheet
                .resolve_column_index(&col_spec)
                .or_else(|| parse_excel_col_letter(&col_spec))
            {
                return Some(TableSnippetTarget::Cell {
                    sheet_idx,
                    row_idx: Some(row_idx),
                    col_idx,
                });
            }
        }
    }

    // 4. Explicit column or column-range (`column B`, `column revenue`, `column 1..3`, `column B..D`)
    if tokens.len() >= 2 && tokens[0].eq_ignore_ascii_case("column") {
        let col_spec = tokens[1..].join(" ");
        if let Some((left_raw, right_raw)) = col_spec
            .split_once("..=")
            .or_else(|| col_spec.split_once(".."))
        {
            let resolve_col_endpoint = |tok: &str| -> Option<usize> {
                let t = tok.trim();
                if let Ok(n) = t.parse::<usize>()
                    && n >= 1
                {
                    return Some(n - 1);
                }
                sheet
                    .resolve_column_index(t)
                    .or_else(|| parse_excel_col_letter(t))
            };
            if let (Some(c_a), Some(c_b)) = (
                resolve_col_endpoint(left_raw),
                resolve_col_endpoint(right_raw),
            ) {
                let last_excel_row = if sheet.has_header {
                    sheet.rows.len() + 1
                } else {
                    sheet.rows.len().max(1)
                };
                return Some(TableSnippetTarget::Range {
                    sheet_idx,
                    excel_r1: 1,
                    c1: c_a.min(c_b),
                    excel_r2: last_excel_row,
                    c2: c_a.max(c_b),
                });
            }
        }
        if let Some(col_idx) = sheet
            .resolve_column_index(&col_spec)
            .or_else(|| parse_excel_col_letter(&col_spec))
        {
            return Some(TableSnippetTarget::Column { sheet_idx, col_idx });
        }
    }

    // 5. Bare column key, header, or Excel column letter (`revenue`, `col_2`, `B`)
    if let Some(col_idx) = sheet.resolve_column_index(rest) {
        return Some(TableSnippetTarget::Column { sheet_idx, col_idx });
    }

    None
}

/// Extracts a clean, raw-value / live-formula editable text snippet for any `TableSnippetTarget`.
pub fn extract_table_snippet(
    wb: &LoadedWorkbook,
    target: &TableSnippetTarget,
) -> Result<(String, String)> {
    let sheet = wb
        .sheets
        .get(target.sheet_idx())
        .ok_or_else(|| anyhow!("sheet index {} out of bounds", target.sheet_idx()))?;
    let label = target.display_label(wb);

    let text = match *target {
        TableSnippetTarget::Cell {
            row_idx, col_idx, ..
        } => match row_idx {
            None => sheet
                .columns
                .get(col_idx)
                .map(|c| c.header.clone())
                .unwrap_or_default(),
            Some(r) => sheet
                .rows
                .get(r)
                .and_then(|row| row.get(col_idx))
                .map(CellValue::raw_for_delimited)
                .unwrap_or_default(),
        },
        TableSnippetTarget::Row { row_idx, .. } => {
            let num_cols = sheet
                .columns
                .len()
                .max(sheet.rows.get(row_idx).map_or(0, Vec::len));
            let mut lines = Vec::with_capacity(num_cols);
            for c in 0..num_cols {
                let key = sheet
                    .columns
                    .get(c)
                    .map(|col| col.key.clone())
                    .unwrap_or_else(|| format!("col_{}", c + 1));
                let val = sheet
                    .rows
                    .get(row_idx)
                    .and_then(|row| row.get(c))
                    .map(CellValue::raw_for_delimited)
                    .unwrap_or_default();
                if val.is_empty() {
                    lines.push(format!("{key}:"));
                } else {
                    lines.push(format!("{key}: {val}"));
                }
            }
            lines.join("\n")
        }
        TableSnippetTarget::Column { col_idx, .. } => {
            let col_let = excel_col_letter(col_idx);
            let mut lines = Vec::with_capacity(sheet.rows.len() + 1);
            if sheet.has_header {
                let hdr = sheet
                    .columns
                    .get(col_idx)
                    .map(|c| c.header.as_str())
                    .unwrap_or("");
                lines.push(format!("{col_let}1: {hdr}"));
            }
            for (r_idx, row) in sheet.rows.iter().enumerate() {
                let excel_r = if sheet.has_header { r_idx + 2 } else { r_idx + 1 };
                let val = row
                    .get(col_idx)
                    .map(CellValue::raw_for_delimited)
                    .unwrap_or_default();
                if val.is_empty() {
                    lines.push(format!("{col_let}{excel_r}:"));
                } else {
                    lines.push(format!("{col_let}{excel_r}: {val}"));
                }
            }
            lines.join("\n")
        }
        TableSnippetTarget::Range {
            excel_r1,
            c1,
            excel_r2,
            c2,
            ..
        } => {
            let mut lines = Vec::with_capacity(excel_r2.saturating_sub(excel_r1) + 1);
            for excel_r in excel_r1..=excel_r2 {
                let mut cells = Vec::with_capacity(c2.saturating_sub(c1) + 1);
                for c in c1..=c2 {
                    let val = if sheet.has_header && excel_r == 1 {
                        sheet
                            .columns
                            .get(c)
                            .map(|col| col.header.clone())
                            .unwrap_or_default()
                    } else {
                        let data_r = if sheet.has_header {
                            excel_r.saturating_sub(2)
                        } else {
                            excel_r.saturating_sub(1)
                        };
                        sheet
                            .rows
                            .get(data_r)
                            .and_then(|row| row.get(c))
                            .map(CellValue::raw_for_delimited)
                            .unwrap_or_default()
                    };
                    cells.push(val);
                }
                lines.push(cells.join("\t"));
            }
            lines.join("\n")
        }
    };

    Ok((label, text))
}

/// Applies a user-edited table snippet back onto a cloned `LoadedWorkbook`, recomputes column
/// profiles, preserves formulas (`=B2-C2`), and returns `(updated_workbook, DiffSummary)`.
pub fn apply_table_snippet(
    wb: &LoadedWorkbook,
    target: &TableSnippetTarget,
    edited_text: &str,
) -> Result<(LoadedWorkbook, DiffSummary)> {
    if !wb.kind.is_writable() {
        return Err(anyhow!(
            "{} is read-only ({}) — export to .xlsx or .csv first",
            wb.rel_path,
            wb.kind.label()
        ));
    }
    let before = workbook_diff_representation(wb);
    let mut updated = wb.clone();
    let sheet_idx = target.sheet_idx();
    let sheet = updated
        .sheets
        .get_mut(sheet_idx)
        .ok_or_else(|| anyhow!("sheet index {sheet_idx} out of bounds"))?;

    let mut headers: Vec<String> = sheet.columns.iter().map(|c| c.header.clone()).collect();
    let mut headers_changed = false;
    let mut max_col_touched = sheet.columns.len();

    let set_header = |headers: &mut Vec<String>,
                      headers_changed: &mut bool,
                      max_col_touched: &mut usize,
                      c: usize,
                      val: &str| {
        if headers.len() <= c {
            for i in headers.len()..=c {
                headers.push(format!("col_{}", i + 1));
            }
        }
        headers[c] = val.trim().to_string();
        *headers_changed = true;
        *max_col_touched = (*max_col_touched).max(c + 1);
    };

    match *target {
        TableSnippetTarget::Cell {
            row_idx, col_idx, ..
        } => {
            let clean = edited_text.trim_end_matches(['\r', '\n']);
            match row_idx {
                None => {
                    if !sheet.has_header {
                        return Err(anyhow!("sheet has no header row to edit"));
                    }
                    set_header(
                        &mut headers,
                        &mut headers_changed,
                        &mut max_col_touched,
                        col_idx,
                        clean,
                    );
                }
                Some(r) => {
                    ensure_sheet_cell_bounds(sheet, r, col_idx);
                    sheet.rows[r][col_idx] =
                        parse_cell_preserving_formula_cache(sheet.rows[r].get(col_idx), clean);
                    max_col_touched = max_col_touched.max(col_idx + 1);
                }
            }
        }
        TableSnippetTarget::Row { row_idx, .. } => {
            let mut applied_any = false;
            for raw_line in edited_text.lines() {
                let line = raw_line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let Some((k, v)) = line.split_once(':') else {
                    return Err(anyhow!(
                        "Row snippet lines must use `column_key: value` format (got: `{line}`)"
                    ));
                };
                let key = k.trim();
                let col_idx = sheet
                    .resolve_column_index(key)
                    .or_else(|| parse_excel_col_letter(key))
                    .ok_or_else(|| anyhow!("Unknown column `{key}` in sheet `{}`", sheet.name))?;
                ensure_sheet_cell_bounds(sheet, row_idx, col_idx);
                sheet.rows[row_idx][col_idx] =
                    parse_cell_preserving_formula_cache(sheet.rows[row_idx].get(col_idx), v.trim());
                max_col_touched = max_col_touched.max(col_idx + 1);
                applied_any = true;
            }
            if !applied_any {
                return Err(anyhow!("Row snippet is empty — enter `column_key: value` lines"));
            }
        }
        TableSnippetTarget::Column { col_idx, .. } => {
            let mut applied_any = false;
            for raw_line in edited_text.lines() {
                let line = raw_line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let Some((coord_raw, val_raw)) = line.split_once(':') else {
                    return Err(anyhow!(
                        "Column snippet lines must use `B2: value` (or `row 2: value`) format (got: `{line}`)"
                    ));
                };
                let coord = coord_raw.trim();
                let val = val_raw.trim();
                if coord.eq_ignore_ascii_case("header") && sheet.has_header {
                    set_header(
                        &mut headers,
                        &mut headers_changed,
                        &mut max_col_touched,
                        col_idx,
                        val,
                    );
                    applied_any = true;
                    continue;
                }
                if let Some((excel_row, parsed_col)) = parse_a1_cell(coord) {
                    if sheet.has_header && excel_row == 1 {
                        set_header(
                            &mut headers,
                            &mut headers_changed,
                            &mut max_col_touched,
                            parsed_col,
                            val,
                        );
                    } else {
                        let data_r = if sheet.has_header {
                            excel_row - 2
                        } else {
                            excel_row - 1
                        };
                        ensure_sheet_cell_bounds(sheet, data_r, parsed_col);
                        sheet.rows[data_r][parsed_col] = parse_cell_preserving_formula_cache(
                            sheet.rows[data_r].get(parsed_col),
                            val,
                        );
                        max_col_touched = max_col_touched.max(parsed_col + 1);
                    }
                    applied_any = true;
                    continue;
                }
                let low = coord.to_ascii_lowercase();
                let data_row_1based = low
                    .strip_prefix("row ")
                    .or_else(|| low.strip_prefix('r'))
                    .unwrap_or(&low)
                    .trim()
                    .parse::<usize>()
                    .ok();
                if let Some(r1) = data_row_1based
                    && r1 >= 1
                {
                    let data_r = r1 - 1;
                    ensure_sheet_cell_bounds(sheet, data_r, col_idx);
                    sheet.rows[data_r][col_idx] =
                        parse_cell_preserving_formula_cache(sheet.rows[data_r].get(col_idx), val);
                    max_col_touched = max_col_touched.max(col_idx + 1);
                    applied_any = true;
                    continue;
                }
                return Err(anyhow!(
                    "Unrecognized coordinate `{coord}` in column snippet (expected e.g. `{}2: value`)",
                    excel_col_letter(col_idx)
                ));
            }
            if !applied_any {
                return Err(anyhow!("Column snippet is empty"));
            }
        }
        TableSnippetTarget::Range {
            excel_r1,
            c1,
            excel_r2: _,
            c2,
            ..
        } => {
            let raw_lines: Vec<&str> = edited_text
                .trim_end_matches(['\r', '\n'])
                .lines()
                .collect();
            if raw_lines.is_empty() {
                return Err(anyhow!("Range snippet is empty"));
            }
            let use_tabs = raw_lines.iter().any(|l| l.contains('\t')) || c1 == c2;
            for (r_off, line) in raw_lines.iter().enumerate() {
                let excel_r = excel_r1 + r_off;
                let fields: Vec<String> = if use_tabs {
                    line.split('\t').map(|s| s.to_string()).collect()
                } else {
                    let mut rdr = csv::ReaderBuilder::new()
                        .has_headers(false)
                        .flexible(true)
                        .from_reader(line.as_bytes());
                    match rdr.records().next() {
                        Some(Ok(rec)) => rec.iter().map(|s| s.to_string()).collect(),
                        _ => line.split(',').map(|s| s.to_string()).collect(),
                    }
                };
                for (c_off, val) in fields.iter().enumerate() {
                    let col_idx = c1 + c_off;
                    if sheet.has_header && excel_r == 1 {
                        set_header(
                            &mut headers,
                            &mut headers_changed,
                            &mut max_col_touched,
                            col_idx,
                            val,
                        );
                    } else {
                        let data_r = if sheet.has_header {
                            excel_r.saturating_sub(2)
                        } else {
                            excel_r.saturating_sub(1)
                        };
                        ensure_sheet_cell_bounds(sheet, data_r, col_idx);
                        sheet.rows[data_r][col_idx] = parse_cell_preserving_formula_cache(
                            sheet.rows[data_r].get(col_idx),
                            val,
                        );
                        max_col_touched = max_col_touched.max(col_idx + 1);
                    }
                }
            }
        }
    }

    let explicit = headers_changed.then_some(headers);
    sheet.recompute_profiles(explicit, max_col_touched);
    updated.recalculate_all_formulas();
    let after = workbook_diff_representation(&updated);
    let diff = unified_diff(&before, &after, &wb.rel_path);
    Ok((updated, diff))
}

fn parse_cell_preserving_formula_cache(existing: Option<&CellValue>, raw: &str) -> CellValue {
    let parsed = CellValue::parse_raw(raw);
    if let CellValue::Formula { ref expr, .. } = parsed
        && let Some(CellValue::Formula {
            expr: old_expr,
            cached: old_cached,
        }) = existing
        && old_expr.eq_ignore_ascii_case(expr)
        && !old_cached.is_empty()
        && !old_cached.trim_start().starts_with('=')
    {
        return CellValue::Formula {
            expr: expr.clone(),
            cached: old_cached.clone(),
        };
    }
    parsed
}

fn format_formula_result(val: f64) -> String {
    if !val.is_finite() {
        return String::new();
    }
    if (val - val.round()).abs() < 1e-9 && val.abs() < 1e15 {
        format_number_compact(val.round())
    } else {
        // Trim IEEE 754 noise while preserving up to 6 significant decimal digits
        let rounded = (val * 1_000_000.0).round() / 1_000_000.0;
        let s = format!("{rounded:.6}");
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        if trimmed == "-0" {
            "0".to_string()
        } else {
            trimmed.to_string()
        }
    }
}

#[derive(Debug, Clone)]
struct SheetEvalSnapshot {
    name: String,
    has_header: bool,
    rows: Vec<Vec<CellValue>>,
}

#[derive(Debug, Clone)]
enum FormulaVal {
    Num(f64),
    Text(String),
    Bool(bool),
}

impl FormulaVal {
    fn as_num(&self) -> Option<f64> {
        match self {
            Self::Num(n) => Some(*n),
            Self::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Self::Text(s) => parse_formatted_number(s).map(|(n, _)| n),
        }
    }

    fn as_bool(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Num(n) => n.abs() > 1e-12,
            Self::Text(s) => {
                let t = s.trim();
                !t.is_empty() && !t.eq_ignore_ascii_case("false") && t != "0"
            }
        }
    }

    fn as_text(&self) -> String {
        match self {
            Self::Text(s) => s.clone(),
            Self::Num(n) => format_formula_result(*n),
            Self::Bool(b) => if *b { "TRUE".into() } else { "FALSE".into() },
        }
    }

    fn format_cached(&self) -> String {
        match self {
            Self::Num(n) => format_formula_result(*n),
            Self::Text(s) => s.clone(),
            Self::Bool(b) => if *b { "TRUE".into() } else { "FALSE".into() },
        }
    }
}

/// Pure-Rust workbook Excel formula evaluator supporting arithmetic (`+ - * / ^`), string literals
/// & `&` concatenation, comparisons, single- and cross-sheet A1 references (`B2`, `Summary!B2`,
/// `'Q1 Budget'!$B$2`), ranges (`B2:B13`, `Projections!B2:B13`), and common functions
/// (`SUM`, `AVERAGE`/`AVG`, `MIN`, `MAX`, `COUNT`, `COUNTA`, `ROUND`, `ABS`, `IF`, `IFERROR`,
/// `SUMIF`, `COUNTIF`, `AVERAGEIF`, `AND`, `OR`, `NOT`).
fn eval_workbook_formula(
    expr: &str,
    current_sheet: usize,
    sheets: &[SheetEvalSnapshot],
) -> Option<FormulaVal> {
    let body = expr.trim().strip_prefix('=')?.trim();
    if body.is_empty() {
        return None;
    }
    let mut parser = FormulaEval::new(body, current_sheet, sheets);
    let val = parser.parse_comparison()?;
    parser.skip_ws();
    if parser.pos != parser.src.len() {
        return None;
    }
    if let FormulaVal::Num(n) = val
        && !n.is_finite()
    {
        return None;
    }
    Some(val)
}

#[derive(Debug, Clone)]
struct CellRangeSpec {
    sheet_idx: usize,
    lo_r: usize,
    hi_r: usize,
    lo_c: usize,
    hi_c: usize,
}

struct FormulaEval<'a> {
    src: &'a [u8],
    pos: usize,
    current_sheet: usize,
    sheets: &'a [SheetEvalSnapshot],
}

impl<'a> FormulaEval<'a> {
    fn new(s: &'a str, current_sheet: usize, sheets: &'a [SheetEvalSnapshot]) -> Self {
        Self {
            src: s.as_bytes(),
            pos: 0,
            current_sheet,
            sheets,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.src.len() && self.src[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.src.get(self.pos).copied()
    }

    fn resolve_sheet_idx(&self, name: &str) -> Option<usize> {
        let trimmed = name.trim();
        self.sheets
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(trimmed))
    }

    fn cell_at(&self, sheet_idx: usize, excel_row: usize, col_idx: usize) -> Option<&'a CellValue> {
        let sheet = self.sheets.get(sheet_idx)?;
        let data_r = if sheet.has_header {
            excel_row.checked_sub(2)?
        } else {
            excel_row.checked_sub(1)?
        };
        sheet.rows.get(data_r).and_then(|r| r.get(col_idx))
    }

    fn cell_value(&self, sheet_idx: usize, excel_row: usize, col_idx: usize) -> Option<FormulaVal> {
        let sheet = self.sheets.get(sheet_idx)?;
        let data_r = if sheet.has_header {
            excel_row.checked_sub(2)?
        } else {
            excel_row.checked_sub(1)?
        };
        let cell = sheet.rows.get(data_r).and_then(|r| r.get(col_idx));
        match cell {
            None | Some(CellValue::Empty) => Some(FormulaVal::Num(0.0)),
            Some(CellValue::Bool(b)) => Some(FormulaVal::Bool(*b)),
            Some(c) => {
                if let Some(n) = c.as_number() {
                    Some(FormulaVal::Num(n))
                } else {
                    Some(FormulaVal::Text(c.display()))
                }
            }
        }
    }

    fn cell_number(&self, sheet_idx: usize, excel_row: usize, col_idx: usize) -> Option<f64> {
        let sheet = self.sheets.get(sheet_idx)?;
        let data_r = if sheet.has_header {
            excel_row.checked_sub(2)?
        } else {
            excel_row.checked_sub(1)?
        };
        let cell = sheet.rows.get(data_r).and_then(|r| r.get(col_idx));
        match cell {
            None | Some(CellValue::Empty) => Some(0.0),
            Some(c) => c.as_number(),
        }
    }

    /// Tries to parse an optional sheet prefix: `'Sheet Name'!` or `SheetName!`.
    /// Restores `self.pos` if no `!` follows.
    fn try_parse_sheet_prefix(&mut self) -> Option<usize> {
        let saved = self.pos;
        self.skip_ws();
        if self.src.get(self.pos) == Some(&b'\'') {
            self.pos += 1;
            let mut name = String::new();
            while self.pos < self.src.len() {
                if self.src[self.pos] == b'\'' {
                    if self.src.get(self.pos + 1) == Some(&b'\'') {
                        name.push('\'');
                        self.pos += 2;
                        continue;
                    }
                    self.pos += 1;
                    break;
                }
                name.push(self.src[self.pos] as char);
                self.pos += 1;
            }
            if self.src.get(self.pos) == Some(&b'!') {
                self.pos += 1;
                if let Some(idx) = self.resolve_sheet_idx(&name) {
                    return Some(idx);
                }
            }
            self.pos = saved;
            return None;
        }
        let start = self.pos;
        while self.pos < self.src.len() {
            let c = self.src[self.pos];
            if c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c == b'.' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos > start && self.src.get(self.pos) == Some(&b'!') {
            let name = std::str::from_utf8(&self.src[start..self.pos]).ok()?;
            self.pos += 1;
            if let Some(idx) = self.resolve_sheet_idx(name) {
                return Some(idx);
            }
        }
        self.pos = saved;
        None
    }

    fn parse_comparison(&mut self) -> Option<FormulaVal> {
        let lhs = self.parse_concat()?;
        self.skip_ws();
        let op = if self.src[self.pos..].starts_with(b">=") {
            self.pos += 2;
            ">="
        } else if self.src[self.pos..].starts_with(b"<=") {
            self.pos += 2;
            "<="
        } else if self.src[self.pos..].starts_with(b"<>") || self.src[self.pos..].starts_with(b"!=") {
            self.pos += 2;
            "<>"
        } else if self.src[self.pos..].starts_with(b"==") {
            self.pos += 2;
            "="
        } else if self.peek() == Some(b'=') {
            self.pos += 1;
            "="
        } else if self.peek() == Some(b'>') {
            self.pos += 1;
            ">"
        } else if self.peek() == Some(b'<') {
            self.pos += 1;
            "<"
        } else {
            return Some(lhs);
        };
        let rhs = self.parse_concat()?;
        let res = compare_formula_vals(&lhs, op, &rhs)?;
        Some(FormulaVal::Bool(res))
    }

    fn parse_concat(&mut self) -> Option<FormulaVal> {
        let mut lhs = self.parse_add_sub()?;
        while self.peek() == Some(b'&') {
            self.pos += 1;
            let rhs = self.parse_add_sub()?;
            lhs = FormulaVal::Text(format!("{}{}", lhs.as_text(), rhs.as_text()));
        }
        Some(lhs)
    }

    fn parse_add_sub(&mut self) -> Option<FormulaVal> {
        let mut lhs = self.parse_mul_div()?;
        loop {
            match self.peek() {
                Some(b'+') => {
                    self.pos += 1;
                    let rhs = self.parse_mul_div()?;
                    lhs = FormulaVal::Num(lhs.as_num()? + rhs.as_num()?);
                }
                Some(b'-') => {
                    self.pos += 1;
                    let rhs = self.parse_mul_div()?;
                    lhs = FormulaVal::Num(lhs.as_num()? - rhs.as_num()?);
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_mul_div(&mut self) -> Option<FormulaVal> {
        let mut lhs = self.parse_power()?;
        loop {
            match self.peek() {
                Some(b'*') => {
                    self.pos += 1;
                    let rhs = self.parse_power()?;
                    lhs = FormulaVal::Num(lhs.as_num()? * rhs.as_num()?);
                }
                Some(b'/') => {
                    self.pos += 1;
                    let rhs = self.parse_power()?;
                    let denom = rhs.as_num()?;
                    if denom.abs() < 1e-15 {
                        return None;
                    }
                    lhs = FormulaVal::Num(lhs.as_num()? / denom);
                }
                _ => break,
            }
        }
        Some(lhs)
    }

    fn parse_power(&mut self) -> Option<FormulaVal> {
        let base = self.parse_unary()?;
        if self.peek() == Some(b'^') {
            self.pos += 1;
            let exp = self.parse_power()?;
            return Some(FormulaVal::Num(base.as_num()?.powf(exp.as_num()?)));
        }
        Some(base)
    }

    fn parse_unary(&mut self) -> Option<FormulaVal> {
        match self.peek() {
            Some(b'+') => {
                self.pos += 1;
                Some(FormulaVal::Num(self.parse_unary()?.as_num()?))
            }
            Some(b'-') => {
                self.pos += 1;
                Some(FormulaVal::Num(-self.parse_unary()?.as_num()?))
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<FormulaVal> {
        let b = self.peek()?;
        if b == b'(' {
            self.pos += 1;
            let v = self.parse_comparison()?;
            if self.peek() != Some(b')') {
                return None;
            }
            self.pos += 1;
            return Some(v);
        }
        if b == b'"' {
            self.pos += 1;
            let mut s = String::new();
            while self.pos < self.src.len() {
                if self.src[self.pos] == b'"' {
                    if self.src.get(self.pos + 1) == Some(&b'"') {
                        s.push('"');
                        self.pos += 2;
                        continue;
                    }
                    self.pos += 1;
                    return Some(FormulaVal::Text(s));
                }
                s.push(self.src[self.pos] as char);
                self.pos += 1;
            }
            return None;
        }
        if b.is_ascii_digit() || b == b'.' {
            let start = self.pos;
            let mut has_dot = false;
            while self.pos < self.src.len() {
                let c = self.src[self.pos];
                if c.is_ascii_digit() {
                    self.pos += 1;
                } else if c == b'.' && !has_dot {
                    has_dot = true;
                    self.pos += 1;
                } else {
                    break;
                }
            }
            let num_s = std::str::from_utf8(&self.src[start..self.pos]).ok()?;
            let mut val: f64 = num_s.parse().ok()?;
            if self.src.get(self.pos) == Some(&b'%') {
                self.pos += 1;
                val /= 100.0;
            }
            return Some(FormulaVal::Num(val));
        }
        // Check cross-sheet reference first (`Summary!B2` or `'Q1 Budget'!B2`)
        if let Some(target_sheet) = self.try_parse_sheet_prefix() {
            let start = self.pos;
            while self.pos < self.src.len()
                && (self.src[self.pos].is_ascii_alphanumeric() || self.src[self.pos] == b'$')
            {
                self.pos += 1;
            }
            let ident = std::str::from_utf8(&self.src[start..self.pos]).ok()?;
            let (excel_r, col_idx) = parse_a1_cell(ident)?;
            return self.cell_value(target_sheet, excel_r, col_idx);
        }
        if b.is_ascii_alphabetic() || b == b'$' {
            let start = self.pos;
            while self.pos < self.src.len() {
                let c = self.src[self.pos];
                if c.is_ascii_alphanumeric() || c == b'$' || c == b'_' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            let ident = std::str::from_utf8(&self.src[start..self.pos]).ok()?;
            if self.peek() == Some(b'(') {
                return self.parse_function(ident);
            }
            if ident.eq_ignore_ascii_case("TRUE") {
                return Some(FormulaVal::Bool(true));
            }
            if ident.eq_ignore_ascii_case("FALSE") {
                return Some(FormulaVal::Bool(false));
            }
            if let Some((excel_r, col_idx)) = parse_a1_cell(ident) {
                return self.cell_value(self.current_sheet, excel_r, col_idx);
            }
            return None;
        }
        None
    }

    fn skip_balanced_arg(&mut self) -> bool {
        let mut depth = 0usize;
        let mut in_quote = false;
        while self.pos < self.src.len() {
            let c = self.src[self.pos];
            if in_quote {
                if c == b'"' {
                    if self.src.get(self.pos + 1) == Some(&b'"') {
                        self.pos += 2;
                        continue;
                    }
                    in_quote = false;
                }
                self.pos += 1;
                continue;
            }
            match c {
                b'"' => {
                    in_quote = true;
                    self.pos += 1;
                }
                b'(' => {
                    depth += 1;
                    self.pos += 1;
                }
                b')' => {
                    if depth == 0 {
                        return true;
                    }
                    depth -= 1;
                    self.pos += 1;
                }
                b',' if depth == 0 => return true,
                _ => {
                    self.pos += 1;
                }
            }
        }
        false
    }

    fn parse_function(&mut self, name: &str) -> Option<FormulaVal> {
        if self.peek() != Some(b'(') {
            return None;
        }
        self.pos += 1;
        let upper = name.to_ascii_uppercase();

        // IFERROR(expr, fallback) — catches evaluation failure (e.g. div-by-zero) on arg 1
        if upper == "IFERROR" {
            let saved = self.pos;
            let first = self.parse_comparison();
            let first_ok = first.is_some() && self.peek() == Some(b',');
            if first_ok {
                self.pos += 1;
                if !self.skip_balanced_arg() || self.peek() != Some(b')') {
                    return None;
                }
                self.pos += 1;
                return first;
            }
            self.pos = saved;
            if !self.skip_balanced_arg() || self.peek() != Some(b',') {
                return None;
            }
            self.pos += 1;
            let fallback = self.parse_comparison()?;
            if self.peek() != Some(b')') {
                return None;
            }
            self.pos += 1;
            return Some(fallback);
        }

        // Lazy IF(cond, then_expr, else_expr) so inactive branch never errors (e.g. IF(B2=0, 0, A2/B2))
        if upper == "IF" {
            let cond = self.parse_comparison()?;
            if self.peek() != Some(b',') {
                return None;
            }
            self.pos += 1;
            if cond.as_bool() {
                let then_v = self.parse_comparison()?;
                if self.peek() == Some(b',') {
                    self.pos += 1;
                    if !self.skip_balanced_arg() {
                        return None;
                    }
                }
                if self.peek() != Some(b')') {
                    return None;
                }
                self.pos += 1;
                return Some(then_v);
            } else {
                if !self.skip_balanced_arg() {
                    return None;
                }
                if self.peek() == Some(b')') {
                    self.pos += 1;
                    return Some(FormulaVal::Bool(false));
                }
                if self.peek() != Some(b',') {
                    return None;
                }
                self.pos += 1;
                let else_v = self.parse_comparison()?;
                if self.peek() != Some(b')') {
                    return None;
                }
                self.pos += 1;
                return Some(else_v);
            }
        }

        // Conditional aggregations: SUMIF, COUNTIF, AVERAGEIF
        if matches!(upper.as_str(), "SUMIF" | "COUNTIF" | "AVERAGEIF") {
            let crit_range = self.try_parse_range_spec()?;
            if self.peek() != Some(b',') {
                return None;
            }
            self.pos += 1;
            let criteria = self.parse_comparison()?;
            let sum_range = if self.peek() == Some(b',') {
                self.pos += 1;
                Some(self.try_parse_range_spec()?)
            } else {
                None
            };
            if self.peek() != Some(b')') {
                return None;
            }
            self.pos += 1;

            let target_range = sum_range.as_ref().unwrap_or(&crit_range);
            let mut matched_count = 0usize;
            let mut sum = 0.0f64;
            let rows_span = crit_range.hi_r - crit_range.lo_r;
            let cols_span = crit_range.hi_c - crit_range.lo_c;
            for dr in 0..=rows_span {
                for dc in 0..=cols_span {
                    let cell = self.cell_at(
                        crit_range.sheet_idx,
                        crit_range.lo_r + dr,
                        crit_range.lo_c + dc,
                    );
                    if cell_matches_excel_criteria(cell, &criteria) {
                        matched_count += 1;
                        if upper != "COUNTIF"
                            && let Some(v) = self.cell_number(
                                target_range.sheet_idx,
                                target_range.lo_r + dr,
                                target_range.lo_c + dc,
                            )
                        {
                            sum += v;
                        }
                    }
                }
            }
            return match upper.as_str() {
                "COUNTIF" => Some(FormulaVal::Num(matched_count as f64)),
                "SUMIF" => Some(FormulaVal::Num(sum)),
                "AVERAGEIF" => {
                    if matched_count == 0 {
                        Some(FormulaVal::Num(0.0))
                    } else {
                        Some(FormulaVal::Num(sum / matched_count as f64))
                    }
                }
                _ => None,
            };
        }

        // Numeric range aggregations
        if matches!(
            upper.as_str(),
            "SUM" | "AVERAGE" | "AVG" | "MIN" | "MAX" | "COUNT" | "COUNTA"
        ) {
            let mut values: Vec<f64> = Vec::new();
            let mut non_empty_count = 0usize;
            loop {
                self.skip_ws();
                if self.peek() == Some(b')') {
                    self.pos += 1;
                    break;
                }
                if let Some(range) = self.try_parse_range_spec() {
                    for er in range.lo_r..=range.hi_r {
                        for cc in range.lo_c..=range.hi_c {
                            if let Some(cell) = self.cell_at(range.sheet_idx, er, cc)
                                && !cell.is_empty()
                            {
                                non_empty_count += 1;
                                if let Some(n) = cell.as_number() {
                                    values.push(n);
                                }
                            }
                        }
                    }
                } else {
                    let v = self.parse_comparison()?;
                    if !v.as_text().trim().is_empty() {
                        non_empty_count += 1;
                    }
                    if let Some(n) = v.as_num() {
                        values.push(n);
                    }
                }
                match self.peek() {
                    Some(b',') => {
                        self.pos += 1;
                    }
                    Some(b')') => {
                        self.pos += 1;
                        break;
                    }
                    _ => return None,
                }
            }
            return match upper.as_str() {
                "SUM" => Some(FormulaVal::Num(values.iter().sum())),
                "COUNT" => Some(FormulaVal::Num(values.len() as f64)),
                "COUNTA" => Some(FormulaVal::Num(non_empty_count as f64)),
                "AVERAGE" | "AVG" => {
                    if values.is_empty() {
                        Some(FormulaVal::Num(0.0))
                    } else {
                        Some(FormulaVal::Num(
                            values.iter().sum::<f64>() / values.len() as f64,
                        ))
                    }
                }
                "MIN" => values.into_iter().reduce(f64::min).map(FormulaVal::Num),
                "MAX" => values.into_iter().reduce(f64::max).map(FormulaVal::Num),
                _ => None,
            };
        }

        // Scalar functions: ABS, ROUND, AND, OR, NOT
        let mut args: Vec<FormulaVal> = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b')') {
                self.pos += 1;
                break;
            }
            args.push(self.parse_comparison()?);
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b')') => {
                    self.pos += 1;
                    break;
                }
                _ => return None,
            }
        }
        match upper.as_str() {
            "ABS" if args.len() == 1 => Some(FormulaVal::Num(args[0].as_num()?.abs())),
            "ROUND" if !args.is_empty() && args.len() <= 2 => {
                let n = args[0].as_num()?;
                let digits = args
                    .get(1)
                    .and_then(FormulaVal::as_num)
                    .unwrap_or(0.0)
                    .clamp(-10.0, 10.0) as i32;
                let factor = 10f64.powi(digits);
                Some(FormulaVal::Num((n * factor).round() / factor))
            }
            "AND" if !args.is_empty() => {
                Some(FormulaVal::Bool(args.iter().all(FormulaVal::as_bool)))
            }
            "OR" if !args.is_empty() => {
                Some(FormulaVal::Bool(args.iter().any(FormulaVal::as_bool)))
            }
            "NOT" if args.len() == 1 => Some(FormulaVal::Bool(!args[0].as_bool())),
            _ => None,
        }
    }

    fn try_parse_range_spec(&mut self) -> Option<CellRangeSpec> {
        let saved = self.pos;
        self.skip_ws();
        let sheet_idx = self.try_parse_sheet_prefix().unwrap_or(self.current_sheet);
        let s1 = self.pos;
        while self.pos < self.src.len()
            && (self.src[self.pos].is_ascii_alphanumeric() || self.src[self.pos] == b'$')
        {
            self.pos += 1;
        }
        let left = match std::str::from_utf8(&self.src[s1..self.pos]) {
            Ok(s) => s,
            Err(_) => {
                self.pos = saved;
                return None;
            }
        };
        if self.peek() != Some(b':') {
            self.pos = saved;
            return None;
        }
        self.pos += 1;
        self.skip_ws();
        let s2 = self.pos;
        while self.pos < self.src.len()
            && (self.src[self.pos].is_ascii_alphanumeric() || self.src[self.pos] == b'$')
        {
            self.pos += 1;
        }
        let right = match std::str::from_utf8(&self.src[s2..self.pos]) {
            Ok(s) => s,
            Err(_) => {
                self.pos = saved;
                return None;
            }
        };
        let (Some((r1, c1)), Some((r2, c2))) = (parse_a1_cell(left), parse_a1_cell(right)) else {
            self.pos = saved;
            return None;
        };
        Some(CellRangeSpec {
            sheet_idx,
            lo_r: r1.min(r2),
            hi_r: r1.max(r2),
            lo_c: c1.min(c2),
            hi_c: c1.max(c2),
        })
    }
}

fn compare_formula_vals(lhs: &FormulaVal, op: &str, rhs: &FormulaVal) -> Option<bool> {
    if let (Some(a), Some(b)) = (lhs.as_num(), rhs.as_num())
        && !matches!(lhs, FormulaVal::Text(_))
        && !matches!(rhs, FormulaVal::Text(_))
    {
        return Some(match op {
            ">=" => a >= b,
            "<=" => a <= b,
            "<>" => (a - b).abs() > 1e-12,
            "=" => (a - b).abs() <= 1e-12,
            ">" => a > b,
            "<" => a < b,
            _ => return None,
        });
    }
    let sa = lhs.as_text().trim().to_ascii_lowercase();
    let sb = rhs.as_text().trim().to_ascii_lowercase();
    Some(match op {
        ">=" => sa >= sb,
        "<=" => sa <= sb,
        "<>" => sa != sb,
        "=" => sa == sb,
        ">" => sa > sb,
        "<" => sa < sb,
        _ => return None,
    })
}

fn cell_matches_excel_criteria(cell: Option<&CellValue>, criteria: &FormulaVal) -> bool {
    let cell = cell.unwrap_or(&CellValue::Empty);
    match criteria {
        FormulaVal::Num(target) => cell.as_number().is_some_and(|n| (n - target).abs() <= 1e-12),
        FormulaVal::Bool(b) => match cell {
            CellValue::Bool(cb) => cb == b,
            _ => cell.display().eq_ignore_ascii_case(if *b { "true" } else { "false" }),
        },
        FormulaVal::Text(raw) => {
            let trimmed = raw.trim();
            for (sym, op) in [
                (">=", ">="),
                ("<=", "<="),
                ("<>", "<>"),
                ("!=", "<>"),
                ("=", "="),
                (">", ">"),
                ("<", "<"),
            ] {
                if let Some(rest) = trimmed.strip_prefix(sym) {
                    let rhs = rest.trim();
                    if let (Some(a), Some((b, _))) = (cell.as_number(), parse_formatted_number(rhs))
                    {
                        return match op {
                            ">=" => a >= b,
                            "<=" => a <= b,
                            "<>" => (a - b).abs() > 1e-12,
                            "=" => (a - b).abs() <= 1e-12,
                            ">" => a > b,
                            "<" => a < b,
                            _ => false,
                        };
                    }
                    let ca = cell.display().trim().to_ascii_lowercase();
                    let cb = rhs.to_ascii_lowercase();
                    return match op {
                        ">=" => ca >= cb,
                        "<=" => ca <= cb,
                        "<>" => ca != cb,
                        "=" => wildcard_match_ci(&cb, &ca),
                        ">" => ca > cb,
                        "<" => ca < cb,
                        _ => false,
                    };
                }
            }
            if let (Some(a), Some((b, _))) = (cell.as_number(), parse_formatted_number(trimmed)) {
                return (a - b).abs() <= 1e-12;
            }
            wildcard_match_ci(&trimmed.to_ascii_lowercase(), &cell.display().trim().to_ascii_lowercase())
        }
    }
}

fn wildcard_match_ci(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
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

// ---------------------------------------------------------------------------
// Phase 14: Interactive Grid Mutations, Universal Delimited Paste & MD Tables
// ---------------------------------------------------------------------------

impl TableSheet {
    /// Returns the raw editable string for a header (`row_idx == None`) or data cell (`Some(r)`).
    pub fn raw_cell_text(&self, row_idx: Option<usize>, col_idx: usize) -> String {
        match row_idx {
            None => self
                .columns
                .get(col_idx)
                .map(|c| c.header.clone())
                .unwrap_or_default(),
            Some(r) => self
                .rows
                .get(r)
                .and_then(|row| row.get(col_idx))
                .map(CellValue::raw_for_delimited)
                .unwrap_or_default(),
        }
    }

    /// Sets a single header (`row_idx == None` when `has_header`) or data cell (`Some(r)`),
    /// expanding rows/columns safely and re-profiling column statistics.
    pub fn set_cell_raw(&mut self, row_idx: Option<usize>, col_idx: usize, raw: &str) {
        let mut headers: Vec<String> = self.columns.iter().map(|c| c.header.clone()).collect();
        let min_cols = headers.len().max(col_idx + 1);
        while headers.len() < min_cols {
            headers.push(format!("col_{}", headers.len() + 1));
        }
        match row_idx {
            None if self.has_header => {
                let trimmed = raw.trim();
                headers[col_idx] = if trimmed.is_empty() {
                    format!("col_{}", col_idx + 1)
                } else {
                    trimmed.to_string()
                };
                self.recompute_profiles(Some(headers), min_cols);
            }
            None => {
                // Headerless sheet: treat None as row 0
                if self.rows.is_empty() {
                    self.rows.push(vec![CellValue::Empty; min_cols]);
                }
                if self.rows[0].len() < min_cols {
                    self.rows[0].resize(min_cols, CellValue::Empty);
                }
                self.rows[0][col_idx] =
                    parse_cell_preserving_formula_cache(self.rows[0].get(col_idx), raw);
                self.recompute_profiles(None, min_cols);
            }
            Some(r) => {
                while self.rows.len() <= r {
                    self.rows.push(vec![CellValue::Empty; min_cols]);
                }
                if self.rows[r].len() < min_cols {
                    self.rows[r].resize(min_cols, CellValue::Empty);
                }
                self.rows[r][col_idx] =
                    parse_cell_preserving_formula_cache(self.rows[r].get(col_idx), raw);
                self.recompute_profiles(Some(headers), min_cols);
            }
        }
    }

    /// Inserts a blank data row at `at_idx` (clamped to `0..=self.rows.len()`).
    pub fn insert_blank_row(&mut self, at_idx: usize) {
        let cols = self.columns.len().max(1);
        let pos = at_idx.min(self.rows.len());
        self.rows.insert(pos, vec![CellValue::Empty; cols]);
        let headers: Vec<String> = self.columns.iter().map(|c| c.header.clone()).collect();
        self.recompute_profiles(self.has_header.then_some(headers), cols);
    }

    /// Deletes data row `row_idx`, returning `true` if removed.
    pub fn delete_row(&mut self, row_idx: usize) -> bool {
        if row_idx >= self.rows.len() {
            return false;
        }
        self.rows.remove(row_idx);
        let cols = self.columns.len();
        let headers: Vec<String> = self.columns.iter().map(|c| c.header.clone()).collect();
        self.recompute_profiles(self.has_header.then_some(headers), cols);
        true
    }

    /// Appends a new column with optional header name and returns its 0-based column index.
    pub fn add_column(&mut self, header_name: Option<&str>) -> usize {
        let new_idx = self.columns.len();
        let mut headers: Vec<String> = self.columns.iter().map(|c| c.header.clone()).collect();
        let label = header_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("col_{}", new_idx + 1));
        headers.push(label);
        for row in &mut self.rows {
            row.push(CellValue::Empty);
        }
        self.recompute_profiles(self.has_header.then_some(headers), new_idx + 1);
        new_idx
    }

    /// Pastes a 2D rectangular/ragged string grid starting at `(start_row, start_col)`.
    /// Auto-expands rows and columns as needed and re-profiles once.
    /// Returns `(pasted_rows, pasted_cols)`.
    pub fn paste_grid_at(
        &mut self,
        start_row: Option<usize>,
        start_col: usize,
        grid: &[Vec<String>],
    ) -> (usize, usize) {
        if grid.is_empty() {
            return (0, 0);
        }
        let max_paste_cols = grid.iter().map(Vec::len).max().unwrap_or(0);
        if max_paste_cols == 0 {
            return (0, 0);
        }
        let needed_cols = self.columns.len().max(start_col + max_paste_cols);
        let mut headers: Vec<String> = self.columns.iter().map(|c| c.header.clone()).collect();
        while headers.len() < needed_cols {
            headers.push(format!("col_{}", headers.len() + 1));
        }

        let mut data_offset = 0usize;
        let base_row = match start_row {
            None if self.has_header => {
                for (c_off, val) in grid[0].iter().enumerate() {
                    let trimmed = val.trim();
                    headers[start_col + c_off] = if trimmed.is_empty() {
                        format!("col_{}", start_col + c_off + 1)
                    } else {
                        trimmed.to_string()
                    };
                }
                data_offset = 1;
                0
            }
            None => 0,
            Some(r) => r,
        };

        for (i, src_row) in grid.iter().skip(data_offset).enumerate() {
            let r = base_row + i;
            while self.rows.len() <= r {
                self.rows.push(vec![CellValue::Empty; needed_cols]);
            }
            if self.rows[r].len() < needed_cols {
                self.rows[r].resize(needed_cols, CellValue::Empty);
            }
            for (c_off, val) in src_row.iter().enumerate() {
                self.rows[r][start_col + c_off] = CellValue::parse_raw(val);
            }
        }

        self.recompute_profiles(self.has_header.then_some(headers), needed_cols);
        (grid.len(), max_paste_cols)
    }

    /// Formats a single row (or header when `row_idx == None`) using the given delimiter config.
    pub fn format_row_delimited(&self, row_idx: Option<usize>, cfg: DelimitedConfig) -> String {
        let cells: Vec<String> = match row_idx {
            None => self.columns.iter().map(|c| c.header.clone()).collect(),
            Some(r) => self
                .rows
                .get(r)
                .map(|row| row.iter().map(CellValue::raw_for_delimited).collect())
                .unwrap_or_default(),
        };
        format_rows_delimited(&[cells], cfg)
    }
}

/// Formats a 2D slice of string rows into clean delimited text (CSV, TSV, pipe, etc.).
pub fn format_rows_delimited(rows: &[Vec<String>], cfg: DelimitedConfig) -> String {
    let mut wtr = csv::WriterBuilder::new()
        .delimiter(cfg.delimiter)
        .double_quote(cfg.double_quoted)
        .quote_style(cfg.quote_on_write.to_csv_quote_style())
        .from_writer(Vec::new());
    for row in rows {
        let _ = wtr.write_record(row);
    }
    let bytes = wtr.into_inner().unwrap_or_default();
    String::from_utf8(bytes)
        .unwrap_or_default()
        .trim_end_matches(&['\r', '\n'][..])
        .to_string()
}

fn is_markdown_table_separator(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.contains('-') {
        return false;
    }
    let inner = trimmed.trim_matches('|');
    let parts: Vec<&str> = inner.split('|').collect();
    if parts.is_empty() {
        return false;
    }
    parts.iter().all(|cell| {
        let c = cell.trim();
        !c.is_empty()
            && c.chars().all(|ch| matches!(ch, '-' | ':' | ' '))
            && c.contains('-')
    })
}

fn parse_markdown_pipe_row(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let stripped = trimmed
        .strip_prefix('|')
        .unwrap_or(trimmed)
        .strip_suffix('|')
        .unwrap_or(trimmed.strip_prefix('|').unwrap_or(trimmed));
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut chars = stripped.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek() == Some(&'|') {
            chars.next();
            cur.push('|');
        } else if ch == '|' {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    cells.push(cur.trim().to_string());
    cells
}

/// Parses clipboard text in **any** supported delimited format into a 2D cell grid:
/// - Markdown pipe tables (`| A | B |\n| --- | --- |\n| 1 | 2 |`)
/// - Excel / LibreOffice Calc TSV (`\t`)
/// - Quoted CSV (`,`), pipe (`|`), semicolon (`;`), colon (`:`)
/// - Safely preserves single-cell formatted numbers like `$1,250.00` without splitting.
pub fn parse_pasted_delimited_grid(raw: &str) -> Vec<Vec<String>> {
    let trimmed_all = raw.trim_matches(&['\r', '\n'][..]);
    if trimmed_all.is_empty() {
        return Vec::new();
    }

    let lines: Vec<&str> = trimmed_all
        .lines()
        .filter(|l| !l.trim().is_empty())
        .collect();
    if lines.is_empty() {
        return Vec::new();
    }

    // 1. Markdown pipe table detection (has outer `|` or a `| --- |` separator line)
    let looks_like_md_table = lines.len() >= 2
        && lines.iter().any(|l| is_markdown_table_separator(l))
        && lines.iter().all(|l| l.contains('|'));
    if looks_like_md_table {
        let mut out = Vec::new();
        for line in &lines {
            if is_markdown_table_separator(line) {
                continue;
            }
            out.push(parse_markdown_pipe_row(line));
        }
        if !out.is_empty() {
            return out;
        }
    }

    // 2. Single-line safety guard: don't split a single currency/thousands value like `$1,250.00`
    if lines.len() == 1 && !lines[0].contains('\t') && !lines[0].contains('|') && !lines[0].contains(';') {
        let single = lines[0].trim();
        if !single.starts_with('"') && parse_formatted_number(single).is_some() {
            return vec![vec![single.to_string()]];
        }
    }

    // 3. Choose delimiter: prioritize TSV if tabs are present (Excel / Calc / Sheets clipboard)
    let delimiter = if trimmed_all.contains('\t') {
        b'\t'
    } else if lines.len() == 1 {
        let l = lines[0];
        if l.contains('|') {
            b'|'
        } else if l.contains(';') {
            b';'
        } else if l.contains(',') {
            b','
        } else {
            return vec![vec![l.trim().to_string()]];
        }
    } else {
        let detected = detect_delimited_config(trimmed_all, false);
        let has_delim = lines
            .iter()
            .any(|l| l.as_bytes().contains(&detected.delimiter));
        if !has_delim {
            return lines.iter().map(|l| vec![l.trim().to_string()]).collect();
        }
        detected.delimiter
    };

    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .quoting(delimiter != b'\t' || trimmed_all.contains('"'))
        .double_quote(true)
        .from_reader(trimmed_all.as_bytes());

    let mut out = Vec::new();
    for rec in rdr.records().flatten() {
        let row: Vec<String> = rec.iter().map(|s| s.trim().to_string()).collect();
        if row.iter().any(|c| !c.is_empty()) || !out.is_empty() {
            out.push(row);
        }
    }
    if out.is_empty() {
        lines.iter().map(|l| vec![l.trim().to_string()]).collect()
    } else {
        out
    }
}

/// Extracts all Markdown pipe tables outside fenced code blocks and converts each to standard CSV.
pub fn extract_markdown_tables_as_csv(md: &str) -> Vec<String> {
    let mut tables = Vec::new();
    let lines: Vec<&str> = md.lines().collect();
    let mut in_fence = false;
    let mut fence_ch = '`';
    let mut fence_len = 0usize;
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let ch = trimmed.chars().next().unwrap();
            let run = trimmed.chars().take_while(|&c| c == ch).count();
            if !in_fence {
                in_fence = true;
                fence_ch = ch;
                fence_len = run;
            } else if ch == fence_ch && run >= fence_len && trimmed[run..].trim().is_empty() {
                in_fence = false;
            }
            i += 1;
            continue;
        }
        if !in_fence
            && i + 1 < lines.len()
            && line.contains('|')
            && is_markdown_table_separator(lines[i + 1])
        {
            let mut rows = vec![parse_markdown_pipe_row(line)];
            i += 2;
            while i < lines.len() {
                let r = lines[i];
                if r.trim().is_empty() || !r.contains('|') {
                    break;
                }
                rows.push(parse_markdown_pipe_row(r));
                i += 1;
            }
            if rows.len() >= 2 {
                tables.push(format_rows_delimited(&rows, DelimitedConfig::default()));
            }
            continue;
        }
        i += 1;
    }
    tables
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

    #[test]
    fn extracts_and_commits_excel_and_csv_cell_row_column_and_range_snippets() {
        let dir = tempdir().unwrap();
        let csv_src = "Month,Revenue,COGS,Gross Profit\n2026-01,42000,14700,=B2-C2\n2026-02,46500,16275,=B3-C3\n";
        let mut wb = load_delimited_str("budget.xlsx", csv_src, TableFileKind::Xlsx, None).unwrap();
        wb.sheets[0].name = "Projections".to_string();
        wb.delimited = None;

        // 1. Single cell formula pluck & commit (`Projections/D2` and `D2` -> label includes worksheet!)
        let t_cell = parse_table_snippet_target(&wb, 0, "Projections/D2").unwrap();
        let (lbl_cell, raw_cell) = extract_table_snippet(&wb, &t_cell).unwrap();
        assert_eq!(lbl_cell, "Projections/D2");
        assert_eq!(raw_cell, "=B2-C2");
        let (wb, diff) = apply_table_snippet(&wb, &t_cell, "=B2-C2-500").unwrap();
        assert!(diff.added > 0);
        assert!(matches!(
            wb.sheets[0].rows[0][3],
            CellValue::Formula { ref expr, .. } if expr == "=B2-C2-500"
        ));

        // Also verify nested `Sheet/row 2/revenue` & `Sheet.row_2.revenue` cell addressing!
        assert_eq!(
            parse_table_snippet_target(&wb, 0, "Projections/row 2/revenue"),
            Some(TableSnippetTarget::Cell {
                sheet_idx: 0,
                row_idx: Some(1),
                col_idx: 1,
            })
        );
        assert_eq!(
            parse_table_snippet_target(&wb, 0, "Projections.row_2.revenue"),
            Some(TableSnippetTarget::Cell {
                sheet_idx: 0,
                row_idx: Some(1),
                col_idx: 1,
            })
        );

        // 2. Row pluck & commit (`row 2` -> `key: value` format)
        let t_row = parse_table_snippet_target(&wb, 0, "Projections!row 2").unwrap();
        let (_, raw_row) = extract_table_snippet(&wb, &t_row).unwrap();
        assert!(raw_row.contains("month: 2026-02"));
        assert!(raw_row.contains("revenue: 46500"));
        assert!(raw_row.contains("gross_profit: =B3-C3"));
        let edited_row = raw_row.replace("46500", "49000");
        let (wb, _) = apply_table_snippet(&wb, &t_row, &edited_row).unwrap();
        assert_eq!(wb.sheets[0].rows[1][1].as_number(), Some(49000.0));

        // 3. Column pluck & commit (`column revenue` -> `B1: Header` / `B2: val`)
        let t_col = parse_table_snippet_target(&wb, 0, "column revenue").unwrap();
        let (_, raw_col) = extract_table_snippet(&wb, &t_col).unwrap();
        assert!(raw_col.contains("B1: Revenue"));
        assert!(raw_col.contains("B2: 42000"));
        assert!(raw_col.contains("B3: 49000"));
        let edited_col = raw_col.replace("B2: 42000", "B2: 44000");
        let (wb, _) = apply_table_snippet(&wb, &t_col, &edited_col).unwrap();
        assert_eq!(wb.sheets[0].rows[0][1].as_number(), Some(44000.0));

        // 4. Range pluck & commit (`A1:D3` TSV grid)
        let t_range = parse_table_snippet_target(&wb, 0, "A1:D3").unwrap();
        let (_, raw_range) = extract_table_snippet(&wb, &t_range).unwrap();
        assert!(raw_range.contains("Month\tRevenue\tCOGS\tGross Profit"));
        assert!(raw_range.contains("2026-01\t44000\t14700\t=B2-C2-500"));
        let edited_range = raw_range.replace("14700", "15000");
        let (wb, _) = apply_table_snippet(&wb, &t_range, &edited_range).unwrap();
        assert_eq!(wb.sheets[0].rows[0][2].as_number(), Some(15000.0));

        // 5. Persist back to real .xlsx on disk and verify round-trip!
        write_workbook_file_with_backup(dir.path(), "budget.xlsx", &wb, true).unwrap();
        let reloaded = load_workbook_file(&dir.path().join("budget.xlsx"), "budget.xlsx", None).unwrap();
        assert_eq!(reloaded.sheets[0].rows[0][1].as_number(), Some(44000.0));
        assert_eq!(reloaded.sheets[0].rows[0][2].as_number(), Some(15000.0));
        assert!(matches!(
            reloaded.sheets[0].rows[0][3],
            CellValue::Formula { ref expr, .. } if expr == "=B2-C2-500"
        ));
    }

    #[test]
    fn parses_universal_delimited_paste_and_mutates_sheet_grid() {
        // 1. Excel/Calc TSV paste
        let tsv = "2026-03\t51000\t17500\t=B4-C4\n2026-04\t54000\t18200\t=B5-C5";
        let g_tsv = parse_pasted_delimited_grid(tsv);
        assert_eq!(g_tsv.len(), 2);
        assert_eq!(g_tsv[0], vec!["2026-03", "51000", "17500", "=B4-C4"]);

        // 2. Quoted CSV paste
        let csv_txt = "\"Roaster, Pro\",64000,Active\n\"Grinder, Commercial\",4200,Pending";
        let g_csv = parse_pasted_delimited_grid(csv_txt);
        assert_eq!(g_csv.len(), 2);
        assert_eq!(g_csv[0][0], "Roaster, Pro");
        assert_eq!(g_csv[1][2], "Pending");

        // 3. Pipe-delimited & Markdown pipe table paste
        let md_tbl = "| Item | Qty | Price |\n| --- | ---: | ---: |\n| Beans | 12 | $18.50 |\n| Filters | 40 | $4.25 |";
        let g_md = parse_pasted_delimited_grid(md_tbl);
        assert_eq!(g_md.len(), 3);
        assert_eq!(g_md[0], vec!["Item", "Qty", "Price"]);
        assert_eq!(g_md[1], vec!["Beans", "12", "$18.50"]);

        // 4. Semicolon-delimited paste
        let semi = "SKU;Price;Stock\nA-1;19.50;120\nB-2;24.00;45";
        let g_semi = parse_pasted_delimited_grid(semi);
        assert_eq!(g_semi.len(), 3);
        assert_eq!(g_semi[2], vec!["B-2", "24.00", "45"]);

        // 5. Single currency value with thousands comma must NOT split into two cells!
        let single = "$1,250.00";
        assert_eq!(parse_pasted_delimited_grid(single), vec![vec!["$1,250.00"]]);

        // 6. TableSheet live grid mutations: set_cell_raw, insert/delete row, add_column, paste_grid_at
        let mut sheet = TableSheet::from_raw_rows(
            "Budget".to_string(),
            vec![
                vec![CellValue::Text("Month".into()), CellValue::Text("Revenue".into())],
                vec![CellValue::Text("2026-01".into()), CellValue::Number(42000.0)],
            ],
            true,
        );
        sheet.set_cell_raw(Some(0), 1, "45000");
        assert_eq!(sheet.rows[0][1].as_number(), Some(45000.0));
        sheet.insert_blank_row(1);
        assert_eq!(sheet.rows.len(), 2);
        let new_col = sheet.add_column(Some("Notes"));
        assert_eq!(new_col, 2);
        assert_eq!(sheet.columns[2].header, "Notes");
        let (pr, pc) = sheet.paste_grid_at(Some(1), 0, &g_tsv);
        assert_eq!((pr, pc), (2, 4));
        assert_eq!(sheet.rows.len(), 3);
        assert_eq!(sheet.columns.len(), 4);
        assert!(matches!(
            sheet.rows[1][3],
            CellValue::Formula { ref expr, .. } if expr == "=B4-C4"
        ));
        assert!(sheet.delete_row(2));
        assert_eq!(sheet.rows.len(), 2);

        // 7. Extract Markdown tables from LLM response into clean CSV
        let reply = "Here is the comparison:\n\n| Plan | Price |\n| --- | ---: |\n| Starter | $19 |\n| Pro, Plus | $49 |\n\n```md\n| Ignored | Code |\n| --- | --- |\n| 1 | 2 |\n```";
        let csvs = extract_markdown_tables_as_csv(reply);
        assert_eq!(csvs.len(), 1);
        assert!(csvs[0].contains("Plan,Price"));
        assert!(csvs[0].contains("\"Pro, Plus\",$49"));
    }

    #[test]
    fn yank_row_with_excel_formulas_evaluates_and_preserves_cached_results() {
        let dir = std::env::temp_dir().join(format!(
            "jinrai_formula_row_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let sheet = TableSheet::from_raw_rows(
            "Projections".to_string(),
            vec![
                vec![
                    CellValue::Text("Month".into()),
                    CellValue::Text("Revenue".into()),
                    CellValue::Text("COGS".into()),
                    CellValue::Text("Gross Profit".into()),
                    CellValue::Text("Margin".into()),
                    CellValue::Text("Lookup".into()),
                ],
                vec![
                    CellValue::Text("2026-01".into()),
                    CellValue::Number(40000.0),
                    CellValue::Number(16000.0),
                    CellValue::Formula {
                        expr: "=B2-C2".into(),
                        cached: "24000".into(),
                    },
                    CellValue::Formula {
                        expr: "=D2/B2".into(),
                        cached: "0.6".into(),
                    },
                    CellValue::Formula {
                        expr: "=VLOOKUP(A2,Sheet2!A:B,2,0)".into(),
                        cached: "Tier-A".into(),
                    },
                ],
            ],
            true,
        );
        let wb = LoadedWorkbook {
            rel_path: "budget.xlsx".into(),
            kind: TableFileKind::Xlsx,
            delimited: None,
            sheets: vec![sheet],
            total_bytes: 0,
            parse_ms: 0.0,
        };
        write_workbook_file_with_backup(&dir, "budget.xlsx", &wb, false).unwrap();

        // /yank row 1, update revenue from 40000 -> 50000 while keeping formulas intact
        let target = parse_table_snippet_target(&wb, 0, "Projections.row[1]").unwrap();
        let (_, snippet) = extract_table_snippet(&wb, &target).unwrap();
        assert!(snippet.contains("gross_profit: =B2-C2"));
        assert!(snippet.contains("margin: =D2/B2"));
        let edited = snippet.replace("revenue: 40000", "revenue: 50000");

        let (updated, _) = apply_table_snippet(&wb, &target, &edited).unwrap();
        let row0 = &updated.sheets[0].rows[0];
        // Live recalculated values — NEVER literal "=B2-C2" or "=D2/B2"!
        assert_eq!(row0[3].display(), "34000");
        assert_eq!(row0[3].raw_for_delimited(), "=B2-C2");
        assert_eq!(row0[4].display(), "0.68");
        assert_eq!(row0[4].raw_for_delimited(), "=D2/B2");
        // Unsupported cross-sheet formula keeps its existing cached result instead of showing literal "=VLOOKUP(...)"
        assert_eq!(row0[5].display(), "Tier-A");
        assert_eq!(row0[5].raw_for_delimited(), "=VLOOKUP(A2,Sheet2!A:B,2,0)");

        // Save to disk and reload via calamine: cached results persist inside the .xlsx!
        write_workbook_file_with_backup(&dir, "budget.xlsx", &updated, true).unwrap();
        let reloaded = load_workbook_file(&dir.join("budget.xlsx"), "budget.xlsx", None).unwrap();
        let r0 = &reloaded.sheets[0].rows[0];
        assert_eq!(r0[3].display(), "34000");
        assert_eq!(r0[3].raw_for_delimited(), "=B2-C2");
        assert_eq!(r0[4].display(), "0.68");
        assert_eq!(r0[4].raw_for_delimited(), "=D2/B2");
        assert_eq!(r0[5].display(), "Tier-A");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cross_sheet_formulas_sumif_if_iferror_and_non_destructive_sort_filter_work() {
        let sales = TableSheet::from_raw_rows(
            "Q1 Sales".into(),
            vec![
                vec![
                    CellValue::Text("Region".into()),
                    CellValue::Text("Status".into()),
                    CellValue::Text("Revenue".into()),
                    CellValue::Text("Tier".into()),
                ],
                vec![
                    CellValue::Text("West".into()),
                    CellValue::Text("Paid".into()),
                    CellValue::Number(1200.0),
                    CellValue::Formula {
                        expr: "=IF(C2>=1000, \"High\", \"Std\")".into(),
                        cached: String::new(),
                    },
                ],
                vec![
                    CellValue::Text("East".into()),
                    CellValue::Text("Pending".into()),
                    CellValue::Number(450.0),
                    CellValue::Formula {
                        expr: "=IF(C3>=1000, \"High\", \"Std\")".into(),
                        cached: String::new(),
                    },
                ],
                vec![
                    CellValue::Text("West".into()),
                    CellValue::Text("Paid".into()),
                    CellValue::Number(800.0),
                    CellValue::Formula {
                        expr: "=IFERROR(C4/0, 99)".into(),
                        cached: String::new(),
                    },
                ],
            ],
            true,
        );

        let summary = TableSheet::from_raw_rows(
            "Summary".into(),
            vec![
                vec![CellValue::Text("Metric".into()), CellValue::Text("Value".into())],
                vec![
                    CellValue::Text("Paid Revenue".into()),
                    CellValue::Formula {
                        expr: "=SUMIF('Q1 Sales'!B2:B4, \"Paid\", 'Q1 Sales'!C2:C4)".into(),
                        cached: String::new(),
                    },
                ],
                vec![
                    CellValue::Text("West Count".into()),
                    CellValue::Formula {
                        expr: "=COUNTIF('Q1 Sales'!A2:A4, \"West\")".into(),
                        cached: String::new(),
                    },
                ],
                vec![
                    CellValue::Text("Avg Paid".into()),
                    CellValue::Formula {
                        expr: "=AVERAGEIF('Q1 Sales'!B2:B4, \"Paid\", 'Q1 Sales'!C2:C4)".into(),
                        cached: String::new(),
                    },
                ],
                vec![
                    CellValue::Text("Top Deal".into()),
                    CellValue::Formula {
                        expr: "='Q1 Sales'!C2".into(),
                        cached: String::new(),
                    },
                ],
            ],
            true,
        );

        let mut wb = LoadedWorkbook {
            rel_path: "q1.xlsx".into(),
            kind: TableFileKind::Xlsx,
            delimited: None,
            sheets: vec![sales, summary],
            total_bytes: 0,
            parse_ms: 0.0,
        };
        wb.recalculate_all_formulas();

        assert_eq!(wb.sheets[0].rows[0][3].display(), "High");
        assert_eq!(wb.sheets[0].rows[1][3].display(), "Std");
        assert_eq!(wb.sheets[0].rows[2][3].display(), "99");
        assert_eq!(wb.sheets[1].rows[0][1].display(), "2000");
        assert_eq!(wb.sheets[1].rows[1][1].display(), "2");
        assert_eq!(wb.sheets[1].rows[2][1].display(), "1000");
        assert_eq!(wb.sheets[1].rows[3][1].display(), "1200");

        // Non-destructive filter + numeric-aware sort
        let rows = compute_filtered_sorted_rows(
            &wb.sheets[0],
            "region=west revenue > 500",
            Some(TableSortSpec {
                col_idx: 2,
                dir: TableSortDir::Asc,
            }),
        );
        assert_eq!(rows, vec![2, 0]); // row 2 (800) before row 0 (1200)
        let stats = compute_column_stats_for_rows(&wb.sheets[0], 2, &rows).unwrap();
        assert_eq!(stats.sum, Some(2000.0));
        assert_eq!(stats.avg, Some(1000.0));
    }

    #[test]
    fn extract_table_patches_accepts_json_fence_fallback_for_writable_tables_and_ignores_unrelated_json() {
        let json_reply = "Updated B6:\n```json\n{\"sheet\": \"Projections\", \"ops\": [{\"op\": \"set_cell\", \"cell\": \"B6\", \"value\": 69502}]}\n```";
        let patches = extract_table_patches(json_reply, Some("business_plan_budget.xlsx"));
        assert_eq!(patches.len(), 1);
        assert_eq!(patches[0].rel_path, "business_plan_budget.xlsx");
        assert_eq!(patches[0].sheet.as_deref(), Some("Projections"));
        assert_eq!(patches[0].ops.len(), 1);

        // Unrelated JSON object must NEVER be treated as a table patch
        let unrelated = "```json\n{\"name\": \"Jinrai\", \"version\": 1}\n```";
        assert!(extract_table_patches(unrelated, Some("business_plan_budget.xlsx")).is_empty());

        // Non-table target must NEVER treat bare ```json as a table patch
        assert!(extract_table_patches(json_reply, Some("config.json")).is_empty());
    }

    #[test]
    fn table_patch_handles_llm_op_aliases_and_header_cell_b1_rename() {
        let sheet = TableSheet::from_raw_rows(
            "Projections".into(),
            vec![
                vec![CellValue::Text("Month".into()), CellValue::Text("Revenue".into())],
                vec![CellValue::Text("2026-01".into()), CellValue::Number(42000.0)],
            ],
            true,
        );
        let wb = LoadedWorkbook {
            rel_path: "business_plan_budget.xlsx".into(),
            kind: TableFileKind::Xlsx,
            delimited: None,
            sheets: vec![sheet],
            total_bytes: 0,
            parse_ms: 0.0,
        };

        // 1. Real Qwen3.6 synonym op: `set_column_name` with `column` + `value`
        let alias_reply = "```jinrai-table path=\"business_plan_budget.xlsx\" sheet=\"Projections\"\n{\"ops\": [{\"op\": \"set_column_name\", \"column\": \"revenue\", \"value\": \"Revenew\"}]}\n```";
        let patches = extract_table_patches(alias_reply, Some("business_plan_budget.xlsx"));
        assert_eq!(patches.len(), 1);
        let (updated, diff) = apply_table_patch(&wb, &patches[0]).unwrap();
        assert_eq!(updated.sheets[0].columns[1].header, "Revenew");
        assert_eq!(updated.sheets[0].rows[0][1].display(), "42000");
        assert!(diff.unified.contains("Revenew"));

        // 2. Excel row-1 header cell (`set_cell` on `B1`) renames header without clobbering B2!
        let b1_reply = "```jinrai-table path=\"business_plan_budget.xlsx\" sheet=\"Projections\"\n{\"ops\": [{\"op\": \"update_cell\", \"cell\": \"B1\", \"value\": \"Gross Revenue\"}]}\n```";
        let b1_patches = extract_table_patches(b1_reply, Some("business_plan_budget.xlsx"));
        assert_eq!(b1_patches.len(), 1);
        let (updated_b1, _) = apply_table_patch(&wb, &b1_patches[0]).unwrap();
        assert_eq!(updated_b1.sheets[0].columns[1].header, "Gross Revenue");
        assert_eq!(
            updated_b1.sheets[0].rows[0][1].display(),
            "42000",
            "set_cell on B1 must rename header, never overwrite data row B2!"
        );
    }

    #[test]
    fn dataspace_v2_parses_and_splices_row_and_column_ranges() {
        let csv = "Item,Q1,Q2,Total\nAlpha,10,20,=B2+C2\nBeta,30,40,=B3+C3\nGamma,50,60,=B4+C4\n";
        let wb = load_delimited_str("budget.csv", csv, TableFileKind::Csv, None).unwrap();

        // Multi-row range: `row[1..2]` -> Excel rows 2..3 across all 4 columns (A2:D3)
        let r_tgt = parse_table_snippet_target(&wb, 0, "budget.csv::row[1..2]").unwrap();
        assert_eq!(
            r_tgt,
            TableSnippetTarget::Range {
                sheet_idx: 0,
                excel_r1: 2,
                c1: 0,
                excel_r2: 3,
                c2: 3,
            }
        );
        let (_, r_snip) = extract_table_snippet(&wb, &r_tgt).unwrap();
        assert!(r_snip.contains("Alpha\t10\t20\t=B2+C2"));
        assert!(r_snip.contains("Beta\t30\t40\t=B3+C3"));
        assert!(!r_snip.contains("Gamma"));

        // Edit row[1..2] and splice back without disturbing row 3 (Gamma)
        let edited = "Alpha\t15\t25\t=B2+C2\nBeta\t35\t45\t=B3+C3";
        let (wb2, _) = apply_table_snippet(&wb, &r_tgt, edited).unwrap();
        assert_eq!(wb2.sheets[0].rows[0][1].display(), "15");
        assert_eq!(wb2.sheets[0].rows[1][2].display(), "45");
        assert_eq!(wb2.sheets[0].rows[2][0].display(), "Gamma");

        // Multi-column range: `column[2..3]` (1-based Q1..Q2 -> B1:C4)
        let c_tgt = parse_table_snippet_target(&wb, 0, "column[2..3]").unwrap();
        assert_eq!(
            c_tgt,
            TableSnippetTarget::Range {
                sheet_idx: 0,
                excel_r1: 1,
                c1: 1,
                excel_r2: 4,
                c2: 2,
            }
        );
        let (_, c_snip) = extract_table_snippet(&wb, &c_tgt).unwrap();
        assert!(c_snip.starts_with("Q1\tQ2\n10\t20\n30\t40\n50\t60"));
    }
}
