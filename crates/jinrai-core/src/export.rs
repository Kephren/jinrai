use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use chrono::Local;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use lopdf::{Dictionary, Document, Object, Stream, dictionary};

use crate::diagrams::{
    DiagramPalette, rasterize_svg_to_png_bytes, render_chart_fence_to_svg, render_mermaid_to_svg,
};
use crate::manuscript::analyze_manuscript;
use crate::reader::{
    is_deck_path, is_html_path, is_word_doc_path, load_deck_file, load_html_file,
    load_word_doc_file,
};
use crate::structured::{StructuredFormat, analyze_structured_doc};
use crate::tables::{LoadedWorkbook, is_table_path, load_workbook_file};
use crate::workspace::{
    BACKUP_DIR_NAME, list_workspace_files, read_workspace_file, resolve_workspace_path,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Html,
    Pdf,
    Docx,
}

impl ExportFormat {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Pdf => "pdf",
            Self::Docx => "docx",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Html => "HTML",
            Self::Pdf => "PDF",
            Self::Docx => "Word (.docx)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportPreset {
    Clean,
    Business,
    Manuscript,
}

impl ExportPreset {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "clean" | "default" | "doc" | "article" | "report" => Some(Self::Clean),
            "business" | "biz" | "plan" | "exec" | "executive" => Some(Self::Business),
            "manuscript" | "story" | "novel" | "book" | "submission" => Some(Self::Manuscript),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Clean => "Clean",
            Self::Business => "Business Plan",
            Self::Manuscript => "Manuscript",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExportRequest {
    pub preset: Option<ExportPreset>,
    pub compile_all: bool,
    pub source_rel: Option<String>,
    pub output_rel: Option<String>,
}

/// Parses arguments to `/export-html` and `/export-pdf`:
/// Examples:
/// - `""` -> export active doc (auto-preset, `<stem>.pdf`/`.html`)
/// - `"business"` -> Business preset on active doc (or whole business plan if no doc open)
/// - `"manuscript out/novel.pdf"` -> Manuscript preset written to `out/novel.pdf`
/// - `"all"` or `"all business report.pdf"` -> Compile entire manuscript or business plan workspace
/// - `"01-executive-summary.md summary.pdf"` -> Explicit source + output paths
pub fn parse_export_args(raw: &str, format: ExportFormat) -> ExportRequest {
    let mut preset: Option<ExportPreset> = None;
    let mut compile_all = false;
    let mut paths: Vec<String> = Vec::new();
    let mut expect_preset = false;

    for tok in raw.split_whitespace() {
        let low = tok.to_ascii_lowercase();
        if expect_preset {
            if let Some(p) = ExportPreset::parse(tok) {
                preset = Some(p);
            }
            expect_preset = false;
            continue;
        }
        if low == "--preset" || low == "-p" {
            expect_preset = true;
            continue;
        }
        if let Some(rest) = low.strip_prefix("--preset=") {
            if let Some(p) = ExportPreset::parse(rest) {
                preset = Some(p);
                continue;
            }
        }
        if low == "all" || low == "--all" || low == "project" {
            compile_all = true;
            continue;
        }
        if preset.is_none()
            && !tok.contains('/')
            && !tok.contains('.')
            && let Some(p) = ExportPreset::parse(tok)
        {
            preset = Some(p);
            continue;
        }
        paths.push(tok.to_string());
    }

    let target_ext = format.ext();
    let (source_rel, output_rel) = match paths.len() {
        0 => (None, None),
        1 => {
            let p = &paths[0];
            let is_target_out = Path::new(p)
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| {
                    e.eq_ignore_ascii_case(target_ext)
                        || (format == ExportFormat::Html && e.eq_ignore_ascii_case("htm"))
                });
            if is_target_out {
                (None, Some(p.clone()))
            } else {
                (Some(p.clone()), None)
            }
        }
        _ => (Some(paths[0].clone()), Some(paths[1].clone())),
    };

    ExportRequest {
        preset,
        compile_all,
        source_rel,
        output_rel,
    }
}

#[derive(Debug, Clone)]
pub struct ExportDocument {
    pub title: String,
    pub subtitle: String,
    pub date_label: String,
    pub preset: ExportPreset,
    pub word_count: usize,
    pub source_label: String,
    pub markdown: String,
}

#[derive(Debug, Clone)]
pub struct ExportOutcome {
    pub output_rel: String,
    pub bytes: usize,
    pub pages: usize,
    pub word_count: usize,
    pub preset: ExportPreset,
    pub format: ExportFormat,
    pub title: String,
    pub elapsed_ms: f32,
}

/// Resolves the active document (or whole workspace compilation) into a normalized `ExportDocument`
/// and computes the destination relative path inside the workspace.
pub fn prepare_workspace_export(
    workspace_dir: &Path,
    active_doc_rel: Option<&str>,
    req: &ExportRequest,
    format: ExportFormat,
) -> Result<(ExportDocument, String)> {
    let ws_name = workspace_dir
        .file_name()
        .and_then(|s| s.to_str())
        .map(humanize_stem)
        .unwrap_or_else(|| "Workspace Document".to_string());
    let today = Local::now().format("%B %e, %Y").to_string().replace("  ", " ");

    // Determine whether we are compiling the whole workspace (manuscript or business plan)
    let explicit_source = req.source_rel.as_deref();
    let effective_source = explicit_source.or(active_doc_rel);
    let ms_stats = analyze_manuscript(workspace_dir);
    let has_chapters = !ms_stats.chapters.is_empty();
    let is_biz_ws = workspace_dir.join("01-executive-summary.md").is_file()
        || workspace_dir.join("assumptions.yaml").is_file();

    let should_compile_all = req.compile_all
        || (effective_source.is_none() && (has_chapters || is_biz_ws));

    if should_compile_all {
        if has_chapters && req.preset != Some(ExportPreset::Business) {
            let preset = req.preset.unwrap_or(ExportPreset::Manuscript);
            let mut md = String::new();
            let mut total_words = 0usize;
            for (idx, ch) in ms_stats.chapters.iter().enumerate() {
                let body = std::fs::read_to_string(workspace_dir.join(&ch.rel_path))
                    .with_context(|| format!("failed to read {}", ch.rel_path))?;
                total_words += body.split_whitespace().count();
                if idx > 0 {
                    md.push_str("\n\n<!-- pagebreak -->\n\n");
                }
                md.push_str(body.trim());
            }
            let title = extract_first_h1(&md).unwrap_or_else(|| ws_name.clone());
            let out_rel = normalize_output_rel(
                req.output_rel.as_deref(),
                "manuscript-export",
                format,
            );
            return Ok((
                ExportDocument {
                    title,
                    subtitle: format!("{} Chapters • {} Words", ms_stats.chapters.len(), format_int(total_words)),
                    date_label: today,
                    preset,
                    word_count: total_words,
                    source_label: format!("{} chapters", ms_stats.chapters.len()),
                    markdown: md,
                },
                out_rel,
            ));
        }

        // Compile Business Plan or general multi-file workspace (numbered docs + tables)
        let files = list_workspace_files(workspace_dir, 200)?;
        let mut numbered_docs: Vec<String> = files
            .iter()
            .filter(|f| {
                let low = f.rel.to_ascii_lowercase();
                (low.ends_with(".md") || low.ends_with(".csv") || low.ends_with(".xlsx"))
                    && !low.starts_with("exports/")
                    && !low.ends_with("-export.md")
            })
            .map(|f| f.rel.clone())
            .collect();
        numbered_docs.sort();
        if numbered_docs.is_empty() {
            return Err(anyhow!(
                "No exportable Markdown, CSV, or Excel files found in this workspace"
            ));
        }
        let preset = req.preset.unwrap_or(if is_biz_ws {
            ExportPreset::Business
        } else {
            ExportPreset::Clean
        });
        let mut md = String::new();
        let mut count = 0usize;
        for rel in &numbered_docs {
            let chunk = load_single_file_as_export_markdown(workspace_dir, rel)?;
            if chunk.trim().is_empty() {
                continue;
            }
            if count > 0 {
                md.push_str("\n\n<!-- pagebreak -->\n\n");
            }
            md.push_str(chunk.trim());
            count += 1;
        }
        let total_words = md.split_whitespace().count();
        let title = extract_first_h1(&md).unwrap_or_else(|| {
            if is_biz_ws {
                format!("{ws_name} — Business Plan")
            } else {
                ws_name.clone()
            }
        });
        let default_stem = if is_biz_ws {
            "business-plan-export"
        } else {
            "workspace-export"
        };
        let out_rel = normalize_output_rel(req.output_rel.as_deref(), default_stem, format);
        return Ok((
            ExportDocument {
                title,
                subtitle: format!("{count} Documents • {} Words", format_int(total_words)),
                date_label: today,
                preset,
                word_count: total_words,
                source_label: format!("{count} workspace files"),
                markdown: md,
            },
            out_rel,
        ));
    }

    let src_rel = effective_source.ok_or_else(|| {
        anyhow!("Open a Workspace document first (Ctrl+P), or run `/export-{} all`", format.ext())
    })?;
    let md = load_single_file_as_export_markdown(workspace_dir, src_rel)?;
    let word_count = md.split_whitespace().count();
    let stem = Path::new(src_rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("export");
    let title = extract_first_h1(&md).unwrap_or_else(|| humanize_stem(stem));

    let preset = req.preset.unwrap_or_else(|| {
        if src_rel.starts_with("chapters/")
            || src_rel.to_ascii_lowercase().contains("story")
            || src_rel.to_ascii_lowercase().contains("manuscript")
            || src_rel.to_ascii_lowercase().contains("chapter")
        {
            ExportPreset::Manuscript
        } else if is_biz_ws
            || src_rel.to_ascii_lowercase().contains("business")
            || src_rel.to_ascii_lowercase().contains("executive")
            || src_rel.to_ascii_lowercase().contains("budget")
            || src_rel.to_ascii_lowercase().contains("revenue")
            || is_deck_path(Path::new(src_rel))
        {
            ExportPreset::Business
        } else {
            ExportPreset::Clean
        }
    });

    let default_stem = Path::new(src_rel)
        .with_extension("")
        .to_string_lossy()
        .to_string();
    let out_rel = normalize_output_rel(req.output_rel.as_deref(), &default_stem, format);
    let subtitle = format!("Source: {src_rel} • {} Words", format_int(word_count));

    Ok((
        ExportDocument {
            title,
            subtitle,
            date_label: today,
            preset,
            word_count,
            source_label: src_rel.to_string(),
            markdown: md,
        },
        out_rel,
    ))
}

/// Converts any supported Workspace document (`.md`, `.txt`, `.csv`, `.tsv`, `.xlsx`,
/// `.json`, `.yaml`, `.toml`, `.xml`, `.html`, `.pptx`, `.odp`, `.docx`, `.odt`) into clean exportable Markdown.
pub fn load_single_file_as_export_markdown(workspace_dir: &Path, rel: &str) -> Result<String> {
    let path = Path::new(rel);
    if is_table_path(path) {
        let (canon, norm_rel) = resolve_workspace_path(workspace_dir, rel, true)?;
        let wb = load_workbook_file(&canon, &norm_rel, None)?;
        return Ok(workbook_to_export_markdown(&wb));
    }
    if is_html_path(path) {
        let (canon, norm_rel) = resolve_workspace_path(workspace_dir, rel, true)?;
        let html = load_html_file(&canon, &norm_rel)?;
        return Ok(html.full_markdown);
    }
    if is_deck_path(path) {
        let (canon, norm_rel) = resolve_workspace_path(workspace_dir, rel, true)?;
        let deck = load_deck_file(&canon, &norm_rel)?;
        return Ok(deck.full_markdown(true));
    }
    if is_word_doc_path(path) {
        let (canon, norm_rel) = resolve_workspace_path(workspace_dir, rel, true)?;
        let doc = load_word_doc_file(&canon, &norm_rel)?;
        return Ok(doc.full_markdown);
    }
    let (norm_rel, raw) = read_workspace_file(workspace_dir, rel)?;
    if let Some(fmt) = StructuredFormat::from_path(Path::new(&norm_rel)) {
        let analyzed = analyze_structured_doc(&norm_rel, &raw, fmt);
        let stem = Path::new(&norm_rel)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&norm_rel);
        let mut out = format!("# {}\n\n", humanize_stem(stem));
        out.push_str(&format!(
            "> **Format:** {} • **Status:** {} • **Lines:** {}\n\n",
            fmt.label(),
            analyzed.validation.badge(fmt),
            analyzed.line_index.line_count()
        ));
        let top_nodes: Vec<&crate::structured::StructuralNode> = analyzed
            .nodes
            .iter()
            .filter(|n| n.depth <= 1)
            .take(24)
            .collect();
        if !top_nodes.is_empty() {
            out.push_str("## Structure Outline\n\n| Path | Kind | Lines | Preview |\n| --- | --- | --- | --- |\n");
            for n in top_nodes {
                out.push_str(&format!(
                    "| `{}` | `{}` | {} | {} |\n",
                    escape_md_cell(&n.path),
                    n.kind.badge(),
                    n.line_span_label(),
                    escape_md_cell(&n.preview)
                ));
            }
            out.push('\n');
        }
        out.push_str(&format!("## Source\n\n```{}\n{}\n```\n", fmt.fence_lang(), raw.trim_end()));
        return Ok(out);
    }
    Ok(raw)
}

fn workbook_to_export_markdown(wb: &LoadedWorkbook) -> String {
    let stem = Path::new(&wb.rel_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&wb.rel_path);
    let mut out = format!("# {}\n\n", humanize_stem(stem));
    for (s_idx, sheet) in wb.sheets.iter().enumerate() {
        if wb.sheets.len() > 1 {
            if s_idx > 0 {
                out.push_str("\n<!-- pagebreak -->\n\n");
            }
            out.push_str(&format!("## Worksheet: {}\n\n", sheet.name));
        }
        out.push_str(&format!(
            "> **Rows:** {} • **Columns:** {}\n\n",
            sheet.rows.len(),
            sheet.columns.len()
        ));
        if !sheet.columns.is_empty() {
            // Header row
            out.push('|');
            for col in &sheet.columns {
                out.push(' ');
                out.push_str(&escape_md_cell(&col.header));
                out.push_str(" |");
            }
            out.push('\n');
            // Alignment row (right-align numeric/currency/percent columns!)
            out.push('|');
            for col in &sheet.columns {
                if col.col_type.is_numeric() {
                    out.push_str(" ---: |");
                } else {
                    out.push_str(" --- |");
                }
            }
            out.push('\n');
            // Data rows (cap at 500 rows for crisp export speed)
            let max_rows = 500usize;
            for row in sheet.rows.iter().take(max_rows) {
                out.push('|');
                for ci in 0..sheet.columns.len() {
                    let val = row.get(ci).map(|c| c.display()).unwrap_or_default();
                    out.push(' ');
                    out.push_str(&escape_md_cell(&val));
                    out.push_str(" |");
                }
                out.push('\n');
            }
            if sheet.rows.len() > max_rows {
                out.push_str(&format!(
                    "\n*Showing first {max_rows} of {} rows.*\n",
                    sheet.rows.len()
                ));
            }
            out.push('\n');

            // Numeric summary table if any numeric columns exist
            let num_cols: Vec<_> = sheet.columns.iter().filter(|c| c.numeric_count > 0).collect();
            if !num_cols.is_empty() {
                out.push_str("### Column Summary\n\n| Column | Count | Sum | Average | Min | Max |\n| --- | ---: | ---: | ---: | ---: | ---: |\n");
                for c in num_cols {
                    out.push_str(&format!(
                        "| {} | {} | {} | {} | {} | {} |\n",
                        escape_md_cell(&c.header),
                        c.numeric_count,
                        c.sum.map(crate::tables::format_number_commas).unwrap_or_default(),
                        c.avg.map(crate::tables::format_number_commas).unwrap_or_default(),
                        c.min.map(crate::tables::format_number_commas).unwrap_or_default(),
                        c.max.map(crate::tables::format_number_commas).unwrap_or_default(),
                    ));
                }
                out.push('\n');
            }
        }
    }
    out
}

/// High-level entry point: compiles & writes a standalone HTML or print-ready PDF inside `workspace_dir`
/// (with rolling `.jinrai-backups/` if overwriting an existing export).
pub fn export_workspace_document(
    workspace_dir: &Path,
    active_doc_rel: Option<&str>,
    req: &ExportRequest,
    format: ExportFormat,
) -> Result<ExportOutcome> {
    let start = std::time::Instant::now();
    let (doc, out_rel) = prepare_workspace_export(workspace_dir, active_doc_rel, req, format)?;
    let (target, norm_rel) = resolve_workspace_path(workspace_dir, &out_rel, false)?;

    let (bytes_vec, pages) = match format {
        ExportFormat::Html => {
            let html = render_export_html(&doc, Some(workspace_dir));
            (html.into_bytes(), 1)
        }
        ExportFormat::Pdf => render_export_pdf(&doc, Some(workspace_dir))?,
        ExportFormat::Docx => {
            let bytes = render_export_docx(&doc)?;
            let est_pages = (doc.word_count.div_ceil(320)).max(1);
            (bytes, est_pages)
        }
    };

    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if target.exists() {
        backup_existing_export(workspace_dir, &target, &norm_rel)?;
    }
    std::fs::write(&target, &bytes_vec)
        .with_context(|| format!("failed to write exported file {}", target.display()))?;

    Ok(ExportOutcome {
        output_rel: norm_rel,
        bytes: bytes_vec.len(),
        pages,
        word_count: doc.word_count,
        preset: doc.preset,
        format,
        title: doc.title,
        elapsed_ms: start.elapsed().as_secs_f32() * 1000.0,
    })
}

fn backup_existing_export(workspace_dir: &Path, target: &Path, rel: &str) -> Result<()> {
    let backup_dir = workspace_dir.join(BACKUP_DIR_NAME);
    std::fs::create_dir_all(&backup_dir)?;
    let stamp = Local::now().format("%Y%m%d-%H%M%S");
    let safe = rel.replace(['/', '\\'], "__");
    let backup_path = backup_dir.join(format!("{safe}.{stamp}.bak"));
    let _ = std::fs::copy(target, backup_path);
    Ok(())
}

// ---------------------------------------------------------------------------
// Shared Markdown Block & Inline AST (Zero-Dependency Pure Rust)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TableAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum InlineSpan {
    Text(String),
    Bold(String),
    Italic(String),
    BoldItalic(String),
    Code(String),
    Link { label: String, url: String },
}

#[derive(Debug, Clone)]
enum ExportBlock {
    Heading {
        level: u8,
        text: String,
        slug: String,
    },
    Paragraph(Vec<InlineSpan>),
    BulletList(Vec<Vec<InlineSpan>>),
    OrderedList {
        start: usize,
        items: Vec<Vec<InlineSpan>>,
    },
    Blockquote(Vec<Vec<InlineSpan>>),
    CodeBlock {
        lang: String,
        code: String,
    },
    Table {
        headers: Vec<String>,
        alignments: Vec<TableAlign>,
        rows: Vec<Vec<String>>,
    },
    Image {
        alt: String,
        src: String,
    },
    Rule,
    PageBreak,
}

fn parse_markdown_blocks(md: &str) -> Vec<ExportBlock> {
    let lines: Vec<&str> = md.lines().collect();
    let mut blocks = Vec::new();
    let mut slug_counts: HashMap<String, usize> = HashMap::new();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Explicit pagebreak marker
        if trimmed.eq_ignore_ascii_case("<!-- pagebreak -->")
            || trimmed.eq_ignore_ascii_case("\\pagebreak")
        {
            blocks.push(ExportBlock::PageBreak);
            i += 1;
            continue;
        }

        // Fenced code block
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let fence_char = trimmed.chars().next().unwrap();
            let fence_len = trimmed.chars().take_while(|&c| c == fence_char).count();
            let lang = trimmed[fence_len..].trim().to_string();
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim();
                let run = t.chars().take_while(|&c| c == fence_char).count();
                if run >= fence_len && t[run..].trim().is_empty() {
                    i += 1;
                    break;
                }
                code_lines.push(lines[i]);
                i += 1;
            }
            blocks.push(ExportBlock::CodeBlock {
                lang,
                code: code_lines.join("\n"),
            });
            continue;
        }

        // ATX Heading
        if let Some((level, text)) = parse_heading_line(trimmed) {
            let base = slugify(&text);
            let cnt = slug_counts.entry(base.clone()).or_insert(0);
            *cnt += 1;
            let slug = if *cnt == 1 {
                base
            } else {
                format!("{base}-{cnt}")
            };
            blocks.push(ExportBlock::Heading { level, text, slug });
            i += 1;
            continue;
        }

        // Horizontal rule / scene break (`---`, `***`, `___`)
        if is_horizontal_rule(trimmed) {
            blocks.push(ExportBlock::Rule);
            i += 1;
            continue;
        }

        // Standalone image paragraph `![alt](src)`
        if let Some((alt, src)) = parse_standalone_image(trimmed) {
            blocks.push(ExportBlock::Image { alt, src });
            i += 1;
            continue;
        }

        // GFM Table (header line with `|` + separator line `| --- | ---: |`)
        if i + 1 < lines.len()
            && line.contains('|')
            && is_table_separator(lines[i + 1].trim())
        {
            let headers = split_md_table_row(trimmed);
            let alignments = parse_table_alignments(lines[i + 1].trim(), headers.len());
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() {
                let r_trim = lines[i].trim();
                if r_trim.is_empty() || !r_trim.contains('|') {
                    break;
                }
                let mut cells = split_md_table_row(r_trim);
                cells.resize(headers.len(), String::new());
                rows.push(cells);
                i += 1;
            }
            blocks.push(ExportBlock::Table {
                headers,
                alignments,
                rows,
            });
            continue;
        }

        // Blockquote
        if trimmed.starts_with('>') {
            let mut quote_paras: Vec<Vec<InlineSpan>> = Vec::new();
            let mut cur_para = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                let inner = lines[i]
                    .trim_start()
                    .strip_prefix('>')
                    .unwrap_or("")
                    .trim();
                if inner.is_empty() {
                    if !cur_para.is_empty() {
                        quote_paras.push(parse_inlines(&cur_para.join(" ")));
                        cur_para.clear();
                    }
                } else {
                    cur_para.push(inner.to_string());
                }
                i += 1;
            }
            if !cur_para.is_empty() {
                quote_paras.push(parse_inlines(&cur_para.join(" ")));
            }
            if !quote_paras.is_empty() {
                blocks.push(ExportBlock::Blockquote(quote_paras));
            }
            continue;
        }

        // Bullet list
        if is_bullet_line(trimmed) {
            let mut items = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim();
                if let Some(rest) = strip_bullet_prefix(t) {
                    items.push(parse_inlines(rest));
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(ExportBlock::BulletList(items));
            continue;
        }

        // Ordered list
        if let Some((start_num, first_rest)) = parse_ordered_prefix(trimmed) {
            let mut items = vec![parse_inlines(first_rest)];
            i += 1;
            while i < lines.len() {
                let t = lines[i].trim();
                if let Some((_, rest)) = parse_ordered_prefix(t) {
                    items.push(parse_inlines(rest));
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(ExportBlock::OrderedList {
                start: start_num,
                items,
            });
            continue;
        }

        // Paragraph (accumulate contiguous plain lines)
        let mut para_lines = vec![trimmed.to_string()];
        i += 1;
        while i < lines.len() {
            let next_t = lines[i].trim();
            if next_t.is_empty()
                || next_t.starts_with("```")
                || next_t.starts_with("~~~")
                || next_t.starts_with('>')
                || next_t.eq_ignore_ascii_case("<!-- pagebreak -->")
                || parse_heading_line(next_t).is_some()
                || is_horizontal_rule(next_t)
                || parse_standalone_image(next_t).is_some()
                || is_bullet_line(next_t)
                || parse_ordered_prefix(next_t).is_some()
                || (i + 1 < lines.len()
                    && lines[i].contains('|')
                    && is_table_separator(lines[i + 1].trim()))
            {
                break;
            }
            para_lines.push(next_t.to_string());
            i += 1;
        }
        blocks.push(ExportBlock::Paragraph(parse_inlines(&para_lines.join(" "))));
    }

    blocks
}

fn parse_inlines(text: &str) -> Vec<InlineSpan> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut i = 0usize;

    let flush = |buf: &mut String, out: &mut Vec<InlineSpan>| {
        if !buf.is_empty() {
            out.push(InlineSpan::Text(std::mem::take(buf)));
        }
    };

    while i < len {
        // Backslash escape
        if chars[i] == '\\' && i + 1 < len {
            buf.push(chars[i + 1]);
            i += 2;
            continue;
        }
        // Inline code `...`
        if chars[i] == '`'
            && let Some(end) = find_char_from(&chars, '`', i + 1)
        {
            flush(&mut buf, &mut out);
            let inner: String = chars[i + 1..end].iter().collect();
            out.push(InlineSpan::Code(inner));
            i = end + 1;
            continue;
        }
        // Markdown link `[label](url)`
        if chars[i] == '['
            && let Some(close_br) = find_char_from(&chars, ']', i + 1)
            && close_br + 1 < len
            && chars[close_br + 1] == '('
            && let Some(close_par) = find_char_from(&chars, ')', close_br + 2)
        {
            flush(&mut buf, &mut out);
            let label: String = chars[i + 1..close_br].iter().collect();
            let url: String = chars[close_br + 2..close_par].iter().collect();
            out.push(InlineSpan::Link { label, url });
            i = close_par + 1;
            continue;
        }
        // BoldItalic `***...***`
        if i + 2 < len
            && chars[i] == '*'
            && chars[i + 1] == '*'
            && chars[i + 2] == '*'
            && let Some(end) = find_seq_from(&chars, &['*', '*', '*'], i + 3)
        {
            flush(&mut buf, &mut out);
            let inner: String = chars[i + 3..end].iter().collect();
            out.push(InlineSpan::BoldItalic(inner));
            i = end + 3;
            continue;
        }
        // Bold `**...**` or `__...__`
        if i + 1 < len
            && ((chars[i] == '*' && chars[i + 1] == '*')
                || (chars[i] == '_' && chars[i + 1] == '_'))
        {
            let m = chars[i];
            if let Some(end) = find_seq_from(&chars, &[m, m], i + 2) {
                flush(&mut buf, &mut out);
                let inner: String = chars[i + 2..end].iter().collect();
                out.push(InlineSpan::Bold(inner));
                i = end + 2;
                continue;
            }
        }
        // Italic `*...*` or `_..._`
        if (chars[i] == '*' || chars[i] == '_')
            && i + 1 < len
            && !chars[i + 1].is_whitespace()
        {
            let m = chars[i];
            let prev_ok = i == 0 || !chars[i - 1].is_alphanumeric() || m == '*';
            if prev_ok
                && let Some(end) = find_char_from(&chars, m, i + 1)
                && end > i + 1
                && !chars[end - 1].is_whitespace()
            {
                flush(&mut buf, &mut out);
                let inner: String = chars[i + 1..end].iter().collect();
                out.push(InlineSpan::Italic(inner));
                i = end + 1;
                continue;
            }
        }

        buf.push(chars[i]);
        i += 1;
    }

    flush(&mut buf, &mut out);
    out
}

fn find_char_from(chars: &[char], target: char, start: usize) -> Option<usize> {
    (start..chars.len()).find(|&idx| chars[idx] == target)
}

fn find_seq_from(chars: &[char], seq: &[char], start: usize) -> Option<usize> {
    if seq.is_empty() || start + seq.len() > chars.len() {
        return None;
    }
    (start..=chars.len() - seq.len()).find(|&idx| &chars[idx..idx + seq.len()] == seq)
}

fn parse_heading_line(trimmed: &str) -> Option<(u8, String)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let title = rest.trim().trim_end_matches('#').trim();
    if title.is_empty() {
        return None;
    }
    Some((hashes as u8, title.to_string()))
}

fn is_horizontal_rule(trimmed: &str) -> bool {
    let cleaned: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.len() < 3 {
        return false;
    }
    cleaned.chars().all(|c| c == '-')
        || cleaned.chars().all(|c| c == '*')
        || cleaned.chars().all(|c| c == '_')
}

fn parse_standalone_image(trimmed: &str) -> Option<(String, String)> {
    let rest = trimmed.strip_prefix("![")?;
    let (alt, after) = rest.split_once("](")?;
    let src = after.strip_suffix(')')?.trim();
    if src.is_empty() {
        return None;
    }
    Some((alt.trim().to_string(), src.to_string()))
}

fn is_table_separator(trimmed: &str) -> bool {
    if !trimmed.contains('-') {
        return false;
    }
    let cells = split_md_table_row(trimmed);
    !cells.is_empty()
        && cells.iter().all(|c| {
            let t = c.trim();
            t.len() >= 2
                && t.chars().all(|ch| ch == '-' || ch == ':' || ch == ' ')
                && t.contains('-')
        })
}

fn split_md_table_row(line: &str) -> Vec<String> {
    let trimmed = line.trim().trim_start_matches('|').trim_end_matches('|');
    trimmed.split('|').map(|s| s.trim().to_string()).collect()
}

fn parse_table_alignments(sep_line: &str, count: usize) -> Vec<TableAlign> {
    let mut aligns: Vec<TableAlign> = split_md_table_row(sep_line)
        .into_iter()
        .map(|c| {
            let t = c.trim();
            let left = t.starts_with(':');
            let right = t.ends_with(':');
            match (left, right) {
                (true, true) => TableAlign::Center,
                (false, true) => TableAlign::Right,
                _ => TableAlign::Left,
            }
        })
        .collect();
    aligns.resize(count, TableAlign::Left);
    aligns
}

fn is_bullet_line(trimmed: &str) -> bool {
    strip_bullet_prefix(trimmed).is_some()
}

fn strip_bullet_prefix(trimmed: &str) -> Option<&str> {
    trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .or_else(|| trimmed.strip_prefix("• "))
}

fn parse_ordered_prefix(trimmed: &str) -> Option<(usize, &str)> {
    let dot = trimmed.find(". ")?;
    if dot == 0 || dot > 5 {
        return None;
    }
    let num: usize = trimmed[..dot].parse().ok()?;
    Some((num, trimmed[dot + 2..].trim()))
}

// ---------------------------------------------------------------------------
// 1. Standalone HTML Export (Zero-Dependency Pure Rust + Inline Data URIs)
// ---------------------------------------------------------------------------

pub fn render_export_html(doc: &ExportDocument, workspace_dir: Option<&Path>) -> String {
    let blocks = parse_markdown_blocks(&doc.markdown);
    let css = build_export_css(doc.preset);
    let mut html = String::with_capacity(doc.markdown.len() * 2 + 4096);

    html.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    html.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    html.push_str(&format!("<title>{}</title>\n", escape_html(&doc.title)));
    html.push_str("<meta name=\"generator\" content=\"Jinr.ai Export Engine\">\n");
    html.push_str("<style>\n");
    html.push_str(css);
    html.push_str("\n</style>\n</head>\n<body>\n<main class=\"doc\">\n");

    // Preset Header / Cover Block
    match doc.preset {
        ExportPreset::Business => {
            html.push_str("<header class=\"cover\">\n");
            html.push_str("<div class=\"cover-bar\"></div>\n");
            html.push_str("<div class=\"cover-kicker\">EXECUTIVE DOCUMENT</div>\n");
            html.push_str(&format!("<h1>{}</h1>\n", escape_html(&doc.title)));
            html.push_str(&format!(
                "<p class=\"cover-sub\">{}</p>\n",
                escape_html(&doc.subtitle)
            ));
            html.push_str(&format!(
                "<div class=\"cover-meta\"><span>{}</span><span>{} words</span></div>\n",
                escape_html(&doc.date_label),
                format_int(doc.word_count)
            ));
            // Auto Table of Contents for Business Plan
            let toc: Vec<(u8, &str, &str)> = blocks
                .iter()
                .filter_map(|b| match b {
                    ExportBlock::Heading { level, text, slug } if *level <= 2 => {
                        Some((*level, text.as_str(), slug.as_str()))
                    }
                    _ => None,
                })
                .collect();
            if toc.len() >= 2 {
                html.push_str("<nav class=\"toc\"><h3>Contents</h3><ul>\n");
                for (lvl, text, slug) in toc {
                    let cls = if lvl == 1 { "toc-h1" } else { "toc-h2" };
                    html.push_str(&format!(
                        "<li class=\"{cls}\"><a href=\"#{}\">{}</a></li>\n",
                        escape_html(slug),
                        escape_html(text)
                    ));
                }
                html.push_str("</ul></nav>\n");
            }
            html.push_str("</header>\n");
        }
        ExportPreset::Manuscript => {
            html.push_str("<header class=\"ms-header\">\n");
            html.push_str(&format!(
                "<div class=\"ms-meta\"><span>{}</span><span>About {} words</span></div>\n",
                escape_html(&doc.date_label),
                format_int(((doc.word_count + 50) / 100) * 100)
            ));
            html.push_str(&format!(
                "<h1 class=\"ms-title\">{}</h1>\n",
                escape_html(&doc.title)
            ));
            html.push_str("</header>\n");
        }
        ExportPreset::Clean => {
            html.push_str("<header class=\"clean-header\">\n");
            html.push_str(&format!(
                "<div class=\"clean-meta\">{} • {}</div>\n",
                escape_html(&doc.date_label),
                escape_html(&doc.subtitle)
            ));
            html.push_str("</header>\n");
        }
    }

    let mut after_heading_or_break = true;
    for block in &blocks {
        match block {
            ExportBlock::Heading { level, text, slug } => {
                let tag = format!("h{}", (*level).clamp(1, 6));
                html.push_str(&format!(
                    "<{tag} id=\"{}\">{}</{tag}>\n",
                    escape_html(slug),
                    render_inlines_html(&parse_inlines(text))
                ));
                after_heading_or_break = true;
            }
            ExportBlock::Paragraph(spans) => {
                let cls = if doc.preset == ExportPreset::Manuscript && !after_heading_or_break {
                    " class=\"indent\""
                } else {
                    ""
                };
                html.push_str(&format!("<p{cls}>{}</p>\n", render_inlines_html(spans)));
                after_heading_or_break = false;
            }
            ExportBlock::BulletList(items) => {
                html.push_str("<ul>\n");
                for item in items {
                    html.push_str(&format!("<li>{}</li>\n", render_inlines_html(item)));
                }
                html.push_str("</ul>\n");
                after_heading_or_break = false;
            }
            ExportBlock::OrderedList { start, items } => {
                if *start == 1 {
                    html.push_str("<ol>\n");
                } else {
                    html.push_str(&format!("<ol start=\"{start}\">\n"));
                }
                for item in items {
                    html.push_str(&format!("<li>{}</li>\n", render_inlines_html(item)));
                }
                html.push_str("</ol>\n");
                after_heading_or_break = false;
            }
            ExportBlock::Blockquote(paras) => {
                html.push_str("<blockquote>\n");
                for p in paras {
                    html.push_str(&format!("<p>{}</p>\n", render_inlines_html(p)));
                }
                html.push_str("</blockquote>\n");
                after_heading_or_break = false;
            }
            ExportBlock::CodeBlock { lang, code } => {
                let low_lang = lang.trim().to_ascii_lowercase();
                let rendered_svg = if low_lang == "mermaid" {
                    render_mermaid_to_svg(code, &DiagramPalette::light_print())
                } else if low_lang == "chart" {
                    render_chart_fence_to_svg(code, &DiagramPalette::light_print())
                } else {
                    None
                };
                if let Some(rsvg) = rendered_svg {
                    html.push_str(&format!(
                        "<figure class=\"jinrai-diagram\" style=\"margin:1.25em 0;text-align:center;\">{}</figure>\n",
                        rsvg.svg
                    ));
                } else {
                    let cls = if lang.is_empty() {
                        String::new()
                    } else {
                        format!(" class=\"language-{}\"", escape_html(lang))
                    };
                    html.push_str(&format!(
                        "<pre><code{cls}>{}</code></pre>\n",
                        escape_html(code)
                    ));
                }
                after_heading_or_break = false;
            }
            ExportBlock::Table {
                headers,
                alignments,
                rows,
            } => {
                html.push_str("<div class=\"table-wrap\"><table>\n<thead><tr>");
                for (ci, h) in headers.iter().enumerate() {
                    let align_cls = align_css_class(alignments.get(ci).copied().unwrap_or(TableAlign::Left));
                    html.push_str(&format!(
                        "<th{align_cls}>{}</th>",
                        render_inlines_html(&parse_inlines(h))
                    ));
                }
                html.push_str("</tr></thead>\n<tbody>\n");
                for row in rows {
                    html.push_str("<tr>");
                    for (ci, cell) in row.iter().enumerate() {
                        let align_cls = align_css_class(alignments.get(ci).copied().unwrap_or(TableAlign::Left));
                        html.push_str(&format!(
                            "<td{align_cls}>{}</td>",
                            render_inlines_html(&parse_inlines(cell))
                        ));
                    }
                    html.push_str("</tr>\n");
                }
                html.push_str("</tbody></table></div>\n");
                after_heading_or_break = false;
            }
            ExportBlock::Image { alt, src } => {
                let resolved_src = resolve_image_data_uri(src, workspace_dir)
                    .unwrap_or_else(|| src.clone());
                html.push_str("<figure>");
                html.push_str(&format!(
                    "<img src=\"{}\" alt=\"{}\">",
                    escape_html(&resolved_src),
                    escape_html(alt)
                ));
                if !alt.is_empty() {
                    html.push_str(&format!("<figcaption>{}</figcaption>", escape_html(alt)));
                }
                html.push_str("</figure>\n");
                after_heading_or_break = false;
            }
            ExportBlock::Rule => {
                if doc.preset == ExportPreset::Manuscript {
                    html.push_str("<div class=\"scene-break\">* * *</div>\n");
                } else {
                    html.push_str("<hr>\n");
                }
                after_heading_or_break = true;
            }
            ExportBlock::PageBreak => {
                html.push_str("<div class=\"page-break\"></div>\n");
                after_heading_or_break = true;
            }
        }
    }

    html.push_str(&format!(
        "<footer class=\"doc-footer\"><span>{}</span><span>Exported {} • Jinr.ai</span></footer>\n",
        escape_html(&doc.title),
        escape_html(&doc.date_label)
    ));
    html.push_str("</main>\n</body>\n</html>\n");
    html
}

fn align_css_class(a: TableAlign) -> &'static str {
    match a {
        TableAlign::Left => "",
        TableAlign::Center => " class=\"num-center\"",
        TableAlign::Right => " class=\"num\"",
    }
}

fn render_inlines_html(spans: &[InlineSpan]) -> String {
    let mut out = String::new();
    for sp in spans {
        match sp {
            InlineSpan::Text(s) => out.push_str(&escape_html(s)),
            InlineSpan::Bold(s) => out.push_str(&format!("<strong>{}</strong>", escape_html(s))),
            InlineSpan::Italic(s) => out.push_str(&format!("<em>{}</em>", escape_html(s))),
            InlineSpan::BoldItalic(s) => {
                out.push_str(&format!("<strong><em>{}</em></strong>", escape_html(s)))
            }
            InlineSpan::Code(s) => out.push_str(&format!("<code>{}</code>", escape_html(s))),
            InlineSpan::Link { label, url } => out.push_str(&format!(
                "<a href=\"{}\">{}</a>",
                escape_html(url),
                escape_html(label)
            )),
        }
    }
    out
}

fn resolve_image_data_uri(src: &str, workspace_dir: Option<&Path>) -> Option<String> {
    let trimmed = src.trim();
    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
    {
        return None;
    }
    let path = resolve_local_image_path(trimmed, workspace_dir)?;
    let bytes = std::fs::read(&path).ok()?;
    if bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    let mime = match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        _ => return None,
    };
    Some(format!("data:{mime};base64,{}", base64_encode(&bytes)))
}

fn resolve_local_image_path(src: &str, workspace_dir: Option<&Path>) -> Option<PathBuf> {
    let raw = src.trim().strip_prefix("file://").unwrap_or(src.trim());
    let cleaned = crate::thumbs::percent_decode_file_path(raw);
    let candidate = Path::new(&cleaned);
    if candidate.is_absolute() {
        return candidate.is_file().then(|| candidate.to_path_buf());
    }
    let root = workspace_dir?;
    let joined = root.join(candidate);
    let canon_root = std::fs::canonicalize(root).ok()?;
    let canon_file = std::fs::canonicalize(&joined).ok()?;
    if canon_file.starts_with(&canon_root) && canon_file.is_file() {
        Some(canon_file)
    } else {
        None
    }
}

fn build_export_css(preset: ExportPreset) -> &'static str {
    match preset {
        ExportPreset::Business => r#"
@page { size: letter; margin: 0.85in; }
* { box-sizing: border-box; }
body { margin: 0; padding: 2.2rem 1.2rem; background: #f4f6f9; color: #16202a; font-family: -apple-system, BlinkMacSystemFont, 'Inter', 'Segoe UI', Roboto, sans-serif; font-size: 15px; line-height: 1.65; }
.doc { max-width: 860px; margin: 0 auto; background: #ffffff; padding: 3rem 3.5rem; border-radius: 8px; box-shadow: 0 6px 28px rgba(15, 23, 42, 0.08); }
.cover { padding-bottom: 2rem; margin-bottom: 2.2rem; border-bottom: 2px solid #0f2942; page-break-after: always; }
.cover-bar { width: 72px; height: 6px; background: #00a8c6; border-radius: 3px; margin-bottom: 1.2rem; }
.cover-kicker { font-size: 11px; letter-spacing: 0.16em; font-weight: 700; color: #007d96; margin-bottom: 0.6rem; }
.cover h1 { margin: 0 0 0.6rem 0; font-size: 2.3rem; line-height: 1.15; color: #0f2942; }
.cover-sub { margin: 0 0 1.1rem 0; font-size: 1rem; color: #475569; }
.cover-meta { display: flex; gap: 1.5rem; font-size: 0.88rem; color: #64748b; font-weight: 600; }
.toc { margin-top: 1.8rem; padding: 1.1rem 1.4rem; background: #f8fafc; border-left: 4px solid #00a8c6; border-radius: 4px; }
.toc h3 { margin: 0 0 0.6rem 0; font-size: 0.85rem; text-transform: uppercase; letter-spacing: 0.08em; color: #0f2942; }
.toc ul { margin: 0; padding: 0; list-style: none; }
.toc li { margin: 0.25rem 0; }
.toc li.toc-h2 { padding-left: 1.1rem; font-size: 0.92rem; }
.toc a { color: #1e3a5f; text-decoration: none; }
.toc a:hover { text-decoration: underline; }
h1, h2, h3, h4 { color: #0f2942; line-height: 1.25; break-after: avoid; }
h1 { font-size: 1.75rem; margin: 2rem 0 0.7rem; padding-bottom: 0.35rem; border-bottom: 2px solid #e2e8f0; }
h2 { font-size: 1.32rem; margin: 1.7rem 0 0.55rem; color: #163a5f; }
h3 { font-size: 1.08rem; margin: 1.3rem 0 0.45rem; }
p { margin: 0 0 0.9rem; }
ul, ol { margin: 0 0 1rem; padding-left: 1.5rem; }
li { margin: 0.25rem 0; }
blockquote { margin: 1.1rem 0; padding: 0.85rem 1.15rem; background: #f0f9ff; border-left: 4px solid #00a8c6; color: #1e3a5f; border-radius: 0 4px 4px 0; break-inside: avoid; }
blockquote p:last-child { margin-bottom: 0; }
pre { background: #0f172a; color: #e2e8f0; padding: 1rem 1.15rem; border-radius: 6px; overflow-x: auto; font-size: 0.86rem; line-height: 1.5; break-inside: avoid; }
code { font-family: 'JetBrains Mono', 'Fira Code', ui-monospace, monospace; font-size: 0.88em; background: #f1f5f9; padding: 0.12em 0.32em; border-radius: 3px; color: #0f2942; }
pre code { background: none; color: inherit; padding: 0; }
.table-wrap { overflow-x: auto; margin: 1.1rem 0; break-inside: avoid; }
table { width: 100%; border-collapse: collapse; font-size: 0.9rem; }
th { background: #0f2942; color: #ffffff; text-align: left; padding: 0.58rem 0.75rem; font-weight: 600; }
td { padding: 0.5rem 0.75rem; border-bottom: 1px solid #e2e8f0; }
tbody tr:nth-child(even) { background: #f8fafc; }
.num { text-align: right; font-variant-numeric: tabular-nums; }
.num-center { text-align: center; }
figure { margin: 1.3rem 0; text-align: center; break-inside: avoid; }
figure img { max-width: 100%; height: auto; border-radius: 4px; border: 1px solid #e2e8f0; }
figcaption { font-size: 0.85rem; color: #64748b; margin-top: 0.45rem; font-style: italic; }
hr { border: none; border-top: 1px solid #cbd5e1; margin: 1.8rem 0; }
.page-break { page-break-before: always; break-before: page; height: 1px; }
.doc-footer { margin-top: 2.5rem; padding-top: 0.8rem; border-top: 1px solid #e2e8f0; display: flex; justify-content: space-between; font-size: 0.82rem; color: #64748b; }
@media print { body { background: #fff; padding: 0; } .doc { box-shadow: none; padding: 0; max-width: none; } }
"#,
        ExportPreset::Manuscript => r#"
@page { size: letter; margin: 1in; }
* { box-sizing: border-box; }
body { margin: 0; padding: 2.5rem 1.2rem; background: #f5f2eb; color: #1c1917; font-family: Georgia, 'Liberation Serif', 'Times New Roman', serif; font-size: 16px; line-height: 1.95; }
.doc { max-width: 720px; margin: 0 auto; background: #fffdf9; padding: 3.5rem 4rem; border-radius: 4px; box-shadow: 0 4px 20px rgba(28, 25, 23, 0.08); }
.ms-header { margin-bottom: 2.8rem; text-align: center; }
.ms-meta { display: flex; justify-content: space-between; font-size: 0.85rem; color: #57534e; margin-bottom: 2.5rem; font-family: -apple-system, sans-serif; }
.ms-title { font-size: 1.9rem; font-weight: 700; letter-spacing: 0.03em; margin: 0; text-transform: uppercase; }
h1, h2 { text-align: center; font-weight: 700; margin: 2.4rem 0 1.2rem; break-after: avoid; }
h1 { font-size: 1.45rem; }
h2 { font-size: 1.2rem; }
h3 { font-size: 1.05rem; margin: 1.5rem 0 0.7rem; font-style: italic; break-after: avoid; }
p { margin: 0 0 0.35rem; text-align: left; }
p.indent { text-indent: 2.2em; }
blockquote { margin: 1.2rem 2rem; font-style: italic; color: #44403c; }
pre { background: #f5f5f4; padding: 0.9rem 1rem; border-radius: 4px; font-size: 0.85rem; line-height: 1.45; overflow-x: auto; }
code { font-family: 'Courier New', ui-monospace, monospace; font-size: 0.9em; }
.scene-break { text-align: center; letter-spacing: 0.6em; margin: 1.8rem 0; color: #57534e; }
.table-wrap { overflow-x: auto; margin: 1.2rem 0; break-inside: avoid; }
table { width: 100%; border-collapse: collapse; font-size: 0.9rem; line-height: 1.45; }
th, td { border-bottom: 1px solid #d6d3d1; padding: 0.45rem 0.6rem; text-align: left; }
th { font-weight: 700; background: #f5f5f4; }
.num { text-align: right; }
.num-center { text-align: center; }
figure { margin: 1.5rem 0; text-align: center; break-inside: avoid; }
figure img { max-width: 100%; height: auto; }
figcaption { font-size: 0.85rem; color: #57534e; font-style: italic; }
.page-break { page-break-before: always; break-before: page; height: 1px; }
.doc-footer { margin-top: 3rem; padding-top: 0.8rem; border-top: 1px solid #e7e5e4; display: flex; justify-content: space-between; font-size: 0.8rem; color: #78716c; font-family: -apple-system, sans-serif; }
@media print { body { background: #fff; padding: 0; } .doc { box-shadow: none; padding: 0; max-width: none; background: #fff; } }
"#,
        ExportPreset::Clean => r#"
@page { size: letter; margin: 0.85in; }
* { box-sizing: border-box; }
body { margin: 0; padding: 2rem 1.2rem; background: #f8fafc; color: #1e293b; font-family: -apple-system, BlinkMacSystemFont, 'Inter', 'Segoe UI', Roboto, sans-serif; font-size: 15px; line-height: 1.65; }
.doc { max-width: 820px; margin: 0 auto; background: #ffffff; padding: 2.6rem 3.2rem; border-radius: 8px; box-shadow: 0 2px 16px rgba(15, 23, 42, 0.06); }
.clean-header { margin-bottom: 1.2rem; padding-bottom: 0.6rem; border-bottom: 1px solid #e2e8f0; }
.clean-meta { font-size: 0.84rem; color: #64748b; }
h1, h2, h3, h4 { color: #0f172a; line-height: 1.25; break-after: avoid; }
h1 { font-size: 1.9rem; margin: 0.6rem 0 0.8rem; }
h2 { font-size: 1.35rem; margin: 1.6rem 0 0.55rem; padding-bottom: 0.25rem; border-bottom: 1px solid #e2e8f0; }
h3 { font-size: 1.1rem; margin: 1.25rem 0 0.45rem; }
p { margin: 0 0 0.9rem; }
ul, ol { margin: 0 0 1rem; padding-left: 1.5rem; }
li { margin: 0.22rem 0; }
blockquote { margin: 1rem 0; padding: 0.7rem 1rem; background: #f8fafc; border-left: 3px solid #0ea5e9; color: #334155; break-inside: avoid; }
blockquote p:last-child { margin-bottom: 0; }
pre { background: #0f172a; color: #e2e8f0; padding: 0.95rem 1.1rem; border-radius: 6px; overflow-x: auto; font-size: 0.86rem; line-height: 1.5; break-inside: avoid; }
code { font-family: 'JetBrains Mono', 'Fira Code', ui-monospace, monospace; font-size: 0.88em; background: #f1f5f9; padding: 0.12em 0.32em; border-radius: 3px; }
pre code { background: none; color: inherit; padding: 0; }
.table-wrap { overflow-x: auto; margin: 1rem 0; break-inside: avoid; }
table { width: 100%; border-collapse: collapse; font-size: 0.9rem; }
th { background: #f1f5f9; color: #0f172a; text-align: left; padding: 0.52rem 0.7rem; border-bottom: 2px solid #cbd5e1; font-weight: 600; }
td { padding: 0.48rem 0.7rem; border-bottom: 1px solid #e2e8f0; }
tbody tr:nth-child(even) { background: #fafbfd; }
.num { text-align: right; font-variant-numeric: tabular-nums; }
.num-center { text-align: center; }
figure { margin: 1.2rem 0; text-align: center; break-inside: avoid; }
figure img { max-width: 100%; height: auto; border-radius: 4px; }
figcaption { font-size: 0.84rem; color: #64748b; margin-top: 0.4rem; font-style: italic; }
hr { border: none; border-top: 1px solid #e2e8f0; margin: 1.6rem 0; }
.page-break { page-break-before: always; break-before: page; height: 1px; }
.doc-footer { margin-top: 2.2rem; padding-top: 0.75rem; border-top: 1px solid #e2e8f0; display: flex; justify-content: space-between; font-size: 0.8rem; color: #64748b; }
@media print { body { background: #fff; padding: 0; } .doc { box-shadow: none; padding: 0; max-width: none; } }
"#,
    }
}

// ---------------------------------------------------------------------------
// 2. Pure-Rust Print-Ready PDF 1.4 Generator (`lopdf` + `flate2` + `image`)
// ---------------------------------------------------------------------------

const PAGE_W: f32 = 612.0; // US Letter 8.5 in
const PAGE_H: f32 = 792.0; // US Letter 11 in

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PdfFont {
    Regular,    // /F1
    Bold,       // /F2
    Italic,     // /F3
    BoldItalic, // /F4
    Mono,       // /F5
}

impl PdfFont {
    fn res_name(self) -> &'static str {
        match self {
            Self::Regular => "/F1",
            Self::Bold => "/F2",
            Self::Italic => "/F3",
            Self::BoldItalic => "/F4",
            Self::Mono => "/F5",
        }
    }
}

struct PdfImageAsset {
    res_name: String,
    width_px: u32,
    height_px: u32,
    rgb_zlib: Vec<u8>,
}

struct PdfBuilder {
    preset: ExportPreset,
    title: String,
    margin_x: f32,
    margin_top: f32,
    margin_bottom: f32,
    pages: Vec<String>,
    page_is_cover: Vec<bool>,
    cur_stream: String,
    cur_is_cover: bool,
    y: f32,
    images: Vec<PdfImageAsset>,
}

impl PdfBuilder {
    fn new(preset: ExportPreset, title: String) -> Self {
        let (margin_x, margin_top, margin_bottom) = match preset {
            ExportPreset::Manuscript => (72.0, 72.0, 72.0),
            ExportPreset::Business => (60.0, 68.0, 62.0),
            ExportPreset::Clean => (60.0, 64.0, 60.0),
        };
        Self {
            preset,
            title,
            margin_x,
            margin_top,
            margin_bottom,
            pages: Vec::new(),
            page_is_cover: Vec::new(),
            cur_stream: String::with_capacity(4096),
            cur_is_cover: false,
            y: PAGE_H - margin_top,
            images: Vec::new(),
        }
    }

    fn content_w(&self) -> f32 {
        PAGE_W - 2.0 * self.margin_x
    }

    fn new_page(&mut self, is_cover: bool) {
        if !self.cur_stream.is_empty() || !self.pages.is_empty() {
            let finished = std::mem::take(&mut self.cur_stream);
            self.pages.push(finished);
            self.page_is_cover.push(self.cur_is_cover);
        }
        self.cur_is_cover = is_cover;
        self.y = PAGE_H - self.margin_top;
    }

    fn ensure_space(&mut self, needed: f32) {
        if self.y - needed < self.margin_bottom {
            self.new_page(false);
        }
    }

    fn draw_rect(&mut self, x: f32, y_bottom: f32, w: f32, h: f32, r: f32, g: f32, b: f32) {
        self.cur_stream.push_str(&format!(
            "q {r:.3} {g:.3} {b:.3} rg {x:.2} {y_bottom:.2} {w:.2} {h:.2} re f Q\n"
        ));
    }

    fn draw_stroke_rect(
        &mut self,
        x: f32,
        y_bottom: f32,
        w: f32,
        h: f32,
        lw: f32,
        r: f32,
        g: f32,
        b: f32,
    ) {
        self.cur_stream.push_str(&format!(
            "q {lw:.2} w {r:.3} {g:.3} {b:.3} RG {x:.2} {y_bottom:.2} {w:.2} {h:.2} re S Q\n"
        ));
    }

    fn draw_line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, lw: f32, r: f32, g: f32, b: f32) {
        self.cur_stream.push_str(&format!(
            "q {lw:.2} w {r:.3} {g:.3} {b:.3} RG {x1:.2} {y1:.2} m {x2:.2} {y2:.2} l S Q\n"
        ));
    }

    fn draw_text(
        &mut self,
        font: PdfFont,
        size: f32,
        x: f32,
        y: f32,
        text: &str,
        rgb: (f32, f32, f32),
    ) {
        let lit = pdf_winansi_literal(text);
        self.cur_stream.push_str(&format!(
            "BT {} {:.2} Tf {:.3} {:.3} {:.3} rg 1 0 0 1 {:.2} {:.2} Tm ({}) Tj ET\n",
            font.res_name(),
            size,
            rgb.0,
            rgb.1,
            rgb.2,
            x,
            y,
            lit
        ));
    }

    fn draw_styled_line(&mut self, runs: &[(PdfFont, String)], size: f32, x: f32, y: f32, rgb: (f32, f32, f32)) {
        let mut cx = x;
        for (font, seg) in runs {
            if seg.is_empty() {
                continue;
            }
            self.draw_text(*font, size, cx, y, seg, rgb);
            cx += measure_text_pt(seg, *font, size, self.preset);
        }
    }

    fn emit_wrapped_inlines(
        &mut self,
        spans: &[InlineSpan],
        size: f32,
        leading: f32,
        indent_x: f32,
        first_line_indent: f32,
        max_w: f32,
        rgb: (f32, f32, f32),
    ) {
        let lines = wrap_inline_spans(spans, size, max_w, first_line_indent, self.preset);
        for (idx, runs) in lines.iter().enumerate() {
            self.ensure_space(leading);
            let x = self.margin_x + indent_x + if idx == 0 { first_line_indent } else { 0.0 };
            let baseline = self.y - size;
            self.draw_styled_line(runs, size, x, baseline, rgb);
            self.y -= leading;
        }
    }

    fn emit_cover_page(&mut self, doc: &ExportDocument, blocks: &[ExportBlock]) {
        self.cur_is_cover = true;
        // Top navy banner stripe & cyan accent bar
        self.draw_rect(0.0, PAGE_H - 18.0, PAGE_W, 18.0, 0.059, 0.161, 0.259);
        self.draw_rect(self.margin_x, PAGE_H - 128.0, 68.0, 6.0, 0.0, 0.659, 0.776);

        self.draw_text(
            PdfFont::Bold,
            10.0,
            self.margin_x,
            PAGE_H - 150.0,
            "EXECUTIVE DOCUMENT",
            (0.0, 0.49, 0.59),
        );

        let title_lines = wrap_plain_text(&doc.title, PdfFont::Bold, 26.0, self.content_w(), self.preset);
        let mut cy = PAGE_H - 186.0;
        for tl in &title_lines {
            self.draw_text(PdfFont::Bold, 26.0, self.margin_x, cy, tl, (0.059, 0.161, 0.259));
            cy -= 32.0;
        }

        cy -= 6.0;
        for sl in wrap_plain_text(&doc.subtitle, PdfFont::Regular, 12.0, self.content_w(), self.preset) {
            self.draw_text(PdfFont::Regular, 12.0, self.margin_x, cy, &sl, (0.30, 0.36, 0.43));
            cy -= 17.0;
        }

        cy -= 10.0;
        self.draw_line(self.margin_x, cy, PAGE_W - self.margin_x, cy, 1.0, 0.82, 0.86, 0.90);
        cy -= 22.0;
        let meta = format!("Prepared {}   •   {} words", doc.date_label, format_int(doc.word_count));
        self.draw_text(PdfFont::Bold, 10.0, self.margin_x, cy, &meta, (0.38, 0.45, 0.52));

        // Cover Table of Contents (up to 16 H1/H2 headings)
        let toc: Vec<(u8, &str)> = blocks
            .iter()
            .filter_map(|b| match b {
                ExportBlock::Heading { level, text, .. } if *level <= 2 => Some((*level, text.as_str())),
                _ => None,
            })
            .take(16)
            .collect();
        if toc.len() >= 2 {
            cy -= 40.0;
            let box_h = (toc.len() as f32) * 18.0 + 36.0;
            if cy - box_h > 90.0 {
                self.draw_rect(self.margin_x, cy - box_h, self.content_w(), box_h, 0.965, 0.976, 0.988);
                self.draw_rect(self.margin_x, cy - box_h, 4.0, box_h, 0.0, 0.659, 0.776);
                let mut ty = cy - 22.0;
                self.draw_text(
                    PdfFont::Bold,
                    10.5,
                    self.margin_x + 16.0,
                    ty,
                    "CONTENTS",
                    (0.059, 0.161, 0.259),
                );
                ty -= 20.0;
                for (lvl, htxt) in toc {
                    let indent = if lvl == 1 { 16.0 } else { 30.0 };
                    let font = if lvl == 1 { PdfFont::Bold } else { PdfFont::Regular };
                    let clipped = clip_text_pt(htxt, font, 10.0, self.content_w() - indent - 16.0, self.preset);
                    self.draw_text(font, 10.0, self.margin_x + indent, ty, &clipped, (0.12, 0.22, 0.34));
                    ty -= 18.0;
                }
            }
        }

        self.draw_text(
            PdfFont::Regular,
            9.0,
            self.margin_x,
            42.0,
            "Generated offline by Jinr.ai",
            (0.50, 0.56, 0.63),
        );
        self.new_page(false);
    }

    fn emit_table(&mut self, headers: &[String], alignments: &[TableAlign], rows: &[Vec<String>]) {
        if headers.is_empty() {
            return;
        }
        let ncols = headers.len();
        let total_w = self.content_w();
        let font_sz = if ncols >= 7 { 8.0 } else if ncols >= 5 { 9.0 } else { 9.5 };
        let line_h = font_sz + 3.5;
        let pad_x = 5.0;
        let pad_y = 4.5;

        // Compute proportional column widths from headers + first 30 rows
        let mut weights: Vec<f32> = headers
            .iter()
            .map(|h| (h.chars().count().clamp(4, 28) as f32).powf(0.85))
            .collect();
        for row in rows.iter().take(30) {
            for (ci, cell) in row.iter().enumerate().take(ncols) {
                let w = (cell.chars().count().clamp(3, 30) as f32).powf(0.85);
                if w > weights[ci] {
                    weights[ci] = w;
                }
            }
        }
        let sum_w: f32 = weights.iter().sum::<f32>().max(1.0);
        let col_w: Vec<f32> = weights.iter().map(|w| (w / sum_w) * total_w).collect();

        let draw_header = |this: &mut Self| {
            let wrapped_hdrs: Vec<Vec<String>> = headers
                .iter()
                .enumerate()
                .map(|(ci, h)| {
                    wrap_plain_text(h, PdfFont::Bold, font_sz, (col_w[ci] - 2.0 * pad_x).max(16.0), this.preset)
                })
                .collect();
            let max_lines = wrapped_hdrs.iter().map(Vec::len).max().unwrap_or(1);
            let row_h = max_lines as f32 * line_h + 2.0 * pad_y;
            this.ensure_space(row_h + 16.0);
            let y_top = this.y;
            let y_bot = y_top - row_h;
            match this.preset {
                ExportPreset::Business => {
                    this.draw_rect(this.margin_x, y_bot, total_w, row_h, 0.059, 0.161, 0.259);
                }
                _ => {
                    this.draw_rect(this.margin_x, y_bot, total_w, row_h, 0.93, 0.95, 0.97);
                }
            }
            let hdr_rgb = if this.preset == ExportPreset::Business {
                (1.0, 1.0, 1.0)
            } else {
                (0.08, 0.12, 0.18)
            };
            let mut x = this.margin_x;
            for (ci, lines) in wrapped_hdrs.iter().enumerate() {
                let align = alignments.get(ci).copied().unwrap_or(TableAlign::Left);
                for (li, l) in lines.iter().enumerate() {
                    let tw = measure_text_pt(l, PdfFont::Bold, font_sz, this.preset);
                    let tx = match align {
                        TableAlign::Right => (x + col_w[ci] - pad_x - tw).max(x + pad_x),
                        TableAlign::Center => x + ((col_w[ci] - tw) * 0.5).max(pad_x),
                        TableAlign::Left => x + pad_x,
                    };
                    let ty = y_top - pad_y - font_sz - (li as f32 * line_h);
                    this.draw_text(PdfFont::Bold, font_sz, tx, ty, l, hdr_rgb);
                }
                x += col_w[ci];
            }
            this.draw_line(this.margin_x, y_bot, this.margin_x + total_w, y_bot, 0.8, 0.72, 0.78, 0.84);
            this.y = y_bot;
        };

        self.y -= 4.0;
        draw_header(self);

        for (r_idx, row) in rows.iter().enumerate() {
            let wrapped_cells: Vec<Vec<String>> = (0..ncols)
                .map(|ci| {
                    let txt = row.get(ci).map(String::as_str).unwrap_or("");
                    wrap_plain_text(txt, PdfFont::Regular, font_sz, (col_w[ci] - 2.0 * pad_x).max(16.0), self.preset)
                })
                .collect();
            let max_lines = wrapped_cells.iter().map(Vec::len).max().unwrap_or(1);
            let row_h = max_lines as f32 * line_h + 2.0 * pad_y;
            if self.y - row_h < self.margin_bottom {
                self.new_page(false);
                draw_header(self);
            }
            let y_top = self.y;
            let y_bot = y_top - row_h;
            if r_idx % 2 == 1 {
                self.draw_rect(self.margin_x, y_bot, total_w, row_h, 0.972, 0.980, 0.988);
            }
            let mut x = self.margin_x;
            for (ci, lines) in wrapped_cells.iter().enumerate() {
                let align = alignments.get(ci).copied().unwrap_or(TableAlign::Left);
                for (li, l) in lines.iter().enumerate() {
                    let tw = measure_text_pt(l, PdfFont::Regular, font_sz, self.preset);
                    let tx = match align {
                        TableAlign::Right => (x + col_w[ci] - pad_x - tw).max(x + pad_x),
                        TableAlign::Center => x + ((col_w[ci] - tw) * 0.5).max(pad_x),
                        TableAlign::Left => x + pad_x,
                    };
                    let ty = y_top - pad_y - font_sz - (li as f32 * line_h);
                    self.draw_text(PdfFont::Regular, font_sz, tx, ty, l, (0.12, 0.16, 0.22));
                }
                x += col_w[ci];
            }
            self.draw_line(self.margin_x, y_bot, self.margin_x + total_w, y_bot, 0.4, 0.87, 0.90, 0.93);
            self.y = y_bot;
        }
        self.y -= 10.0;
    }

    fn emit_image(&mut self, alt: &str, src: &str, workspace_dir: Option<&Path>) {
        let Some(path) = resolve_local_image_path(src, workspace_dir) else {
            // Render clean fallback placeholder caption
            if !alt.is_empty() {
                self.emit_wrapped_inlines(
                    &[InlineSpan::Italic(format!("[Image: {alt}]"))],
                    10.0,
                    14.0,
                    0.0,
                    0.0,
                    self.content_w(),
                    (0.42, 0.47, 0.54),
                );
                self.y -= 6.0;
            }
            return;
        };
        let Ok(dyn_img) = image::open(&path) else {
            return;
        };
        self.emit_dynamic_image(alt, dyn_img);
    }

    fn emit_dynamic_image(&mut self, alt: &str, dyn_img: image::DynamicImage) {
        // Downscale huge images to <= 1200px wide so exported PDFs stay fast and compact
        let resized = if dyn_img.width() > 1200 {
            dyn_img.resize(1200, 1200, image::imageops::FilterType::Triangle)
        } else {
            dyn_img
        };
        let rgb = resized.to_rgb8();
        let (w_px, h_px) = rgb.dimensions();
        if w_px == 0 || h_px == 0 {
            return;
        }
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        if encoder.write_all(rgb.as_raw()).is_err() {
            return;
        }
        let Ok(rgb_zlib) = encoder.finish() else {
            return;
        };

        let max_w = self.content_w();
        let max_h = (PAGE_H - self.margin_top - self.margin_bottom) * 0.55;
        let aspect = h_px as f32 / w_px as f32;
        let mut draw_w = max_w.min(w_px as f32 * 0.75);
        let mut draw_h = draw_w * aspect;
        if draw_h > max_h {
            draw_h = max_h;
            draw_w = draw_h / aspect;
        }
        let cap_h = if alt.is_empty() { 0.0 } else { 18.0 };
        self.ensure_space(draw_h + cap_h + 14.0);

        let img_idx = self.images.len() + 1;
        let res_name = format!("Im{img_idx}");
        self.images.push(PdfImageAsset {
            res_name: res_name.clone(),
            width_px: w_px,
            height_px: h_px,
            rgb_zlib,
        });

        let x = self.margin_x + (self.content_w() - draw_w) * 0.5;
        let y_bot = self.y - draw_h;
        self.cur_stream.push_str(&format!(
            "q {draw_w:.2} 0 0 {draw_h:.2} {x:.2} {y_bot:.2} cm /{res_name} Do Q\n"
        ));
        self.y = y_bot - 6.0;

        if !alt.is_empty() {
            let cap = clip_text_pt(alt, PdfFont::Italic, 9.0, self.content_w(), self.preset);
            let cw = measure_text_pt(&cap, PdfFont::Italic, 9.0, self.preset);
            let cx = self.margin_x + (self.content_w() - cw).max(0.0) * 0.5;
            self.draw_text(PdfFont::Italic, 9.0, cx, self.y - 9.0, &cap, (0.40, 0.46, 0.53));
            self.y -= 16.0;
        }
        self.y -= 6.0;
    }

    fn finish_and_build(mut self) -> Result<(Vec<u8>, usize)> {
        if !self.cur_stream.is_empty() || self.pages.is_empty() {
            let last = std::mem::take(&mut self.cur_stream);
            self.pages.push(last);
            self.page_is_cover.push(self.cur_is_cover);
        }
        let total_pages = self.pages.len();
        let content_w = self.content_w();

        // Stamp crisp running headers / page numbers on all non-cover pages
        for (idx, stream) in self.pages.iter_mut().enumerate() {
            if self.page_is_cover[idx] {
                continue;
            }
            let page_num = idx + 1;
            match self.preset {
                ExportPreset::Manuscript => {
                    let hdr = format!("{}  /  {}", self.title.to_ascii_uppercase(), page_num);
                    let w = measure_text_pt(&hdr, PdfFont::Regular, 10.0, self.preset);
                    let x = PAGE_W - self.margin_x - w;
                    let lit = pdf_winansi_literal(&hdr);
                    stream.push_str(&format!(
                        "BT /F1 10.00 Tf 0.350 0.330 0.310 rg 1 0 0 1 {x:.2} {:.2} Tm ({lit}) Tj ET\n",
                        PAGE_H - 42.0
                    ));
                }
                ExportPreset::Business | ExportPreset::Clean => {
                    let foot_y = 32.0;
                    stream.push_str(&format!(
                        "q 0.50 w 0.850 0.880 0.910 RG {:.2} {:.2} m {:.2} {:.2} l S Q\n",
                        self.margin_x,
                        foot_y + 12.0,
                        PAGE_W - self.margin_x,
                        foot_y + 12.0
                    ));
                    let left_lbl = clip_text_pt(&self.title, PdfFont::Regular, 8.5, content_w - 90.0, self.preset);
                    let right_lbl = format!("Page {page_num} of {total_pages}");
                    let rw = measure_text_pt(&right_lbl, PdfFont::Regular, 8.5, self.preset);
                    let rx = PAGE_W - self.margin_x - rw;
                    stream.push_str(&format!(
                        "BT /F1 8.50 Tf 0.450 0.500 0.560 rg 1 0 0 1 {:.2} {foot_y:.2} Tm ({}) Tj ET\n",
                        self.margin_x,
                        pdf_winansi_literal(&left_lbl)
                    ));
                    stream.push_str(&format!(
                        "BT /F1 8.50 Tf 0.450 0.500 0.560 rg 1 0 0 1 {rx:.2} {foot_y:.2} Tm ({}) Tj ET\n",
                        pdf_winansi_literal(&right_lbl)
                    ));
                }
            }
        }

        // Assemble valid PDF 1.4 via `lopdf`
        let mut pdf = Document::with_version("1.4");
        let pages_id = pdf.new_object_id();

        let (f_reg, f_bold, f_ital, f_bi) = match self.preset {
            ExportPreset::Manuscript => ("Times-Roman", "Times-Bold", "Times-Italic", "Times-BoldItalic"),
            ExportPreset::Business | ExportPreset::Clean => {
                ("Helvetica", "Helvetica-Bold", "Helvetica-Oblique", "Helvetica-BoldOblique")
            }
        };

        let make_font = |pdf: &mut Document, base: &str| {
            pdf.add_object(dictionary! {
                "Type" => "Font",
                "Subtype" => "Type1",
                "BaseFont" => base,
                "Encoding" => "WinAnsiEncoding",
            })
        };
        let f1 = make_font(&mut pdf, f_reg);
        let f2 = make_font(&mut pdf, f_bold);
        let f3 = make_font(&mut pdf, f_ital);
        let f4 = make_font(&mut pdf, f_bi);
        let f5 = make_font(&mut pdf, "Courier");

        let mut xobject_dict = Dictionary::new();
        for img_asset in &self.images {
            let img_stream = Stream::new(
                dictionary! {
                    "Type" => "XObject",
                    "Subtype" => "Image",
                    "Width" => img_asset.width_px as i64,
                    "Height" => img_asset.height_px as i64,
                    "ColorSpace" => "DeviceRGB",
                    "BitsPerComponent" => 8,
                    "Filter" => "FlateDecode",
                },
                img_asset.rgb_zlib.clone(),
            );
            let img_id = pdf.add_object(img_stream);
            xobject_dict.set(img_asset.res_name.as_str(), Object::Reference(img_id));
        }

        let mut res_dict = dictionary! {
            "Font" => dictionary! {
                "F1" => f1,
                "F2" => f2,
                "F3" => f3,
                "F4" => f4,
                "F5" => f5,
            }
        };
        if !xobject_dict.is_empty() {
            res_dict.set("XObject", Object::Dictionary(xobject_dict));
        }
        let resources_id = pdf.add_object(res_dict);

        let mut kid_refs = Vec::with_capacity(total_pages);
        for raw_stream in &self.pages {
            let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
            enc.write_all(raw_stream.as_bytes())?;
            let compressed = enc.finish()?;
            let content_id = pdf.add_object(Stream::new(
                dictionary! { "Filter" => "FlateDecode" },
                compressed,
            ));
            let page_id = pdf.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), (PAGE_W as i64).into(), (PAGE_H as i64).into()],
                "Resources" => resources_id,
                "Contents" => content_id,
            });
            kid_refs.push(Object::Reference(page_id));
        }

        pdf.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kid_refs,
                "Count" => total_pages as i64,
            }),
        );

        let catalog_id = pdf.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        let info_id = pdf.add_object(dictionary! {
            "Title" => Object::string_literal(self.title.as_bytes().to_vec()),
            "Creator" => Object::string_literal("Jinr.ai"),
            "Producer" => Object::string_literal("Jinr.ai Pure-Rust PDF Engine"),
        });

        pdf.trailer.set("Root", catalog_id);
        pdf.trailer.set("Info", info_id);

        let mut out_bytes = Vec::new();
        pdf.save_to(&mut out_bytes)?;
        Ok((out_bytes, total_pages))
    }
}

pub fn render_export_pdf(
    doc: &ExportDocument,
    workspace_dir: Option<&Path>,
) -> Result<(Vec<u8>, usize)> {
    let blocks = parse_markdown_blocks(&doc.markdown);
    let mut b = PdfBuilder::new(doc.preset, doc.title.clone());

    match doc.preset {
        ExportPreset::Business => {
            b.emit_cover_page(doc, &blocks);
        }
        ExportPreset::Manuscript => {
            // Standard manuscript first-page header & title block
            let wc = format!("About {} words", format_int(((doc.word_count + 50) / 100) * 100));
            let wc_w = measure_text_pt(&wc, PdfFont::Regular, 11.0, doc.preset);
            b.draw_text(PdfFont::Regular, 11.0, b.margin_x, b.y - 11.0, &doc.date_label, (0.28, 0.26, 0.24));
            b.draw_text(PdfFont::Regular, 11.0, PAGE_W - b.margin_x - wc_w, b.y - 11.0, &wc, (0.28, 0.26, 0.24));
            b.y -= 56.0;
            let up_title = doc.title.to_ascii_uppercase();
            for tl in wrap_plain_text(&up_title, PdfFont::Bold, 16.0, b.content_w(), doc.preset) {
                let tw = measure_text_pt(&tl, PdfFont::Bold, 16.0, doc.preset);
                let tx = b.margin_x + (b.content_w() - tw).max(0.0) * 0.5;
                b.draw_text(PdfFont::Bold, 16.0, tx, b.y - 16.0, &tl, (0.08, 0.08, 0.08));
                b.y -= 24.0;
            }
            b.y -= 24.0;
        }
        ExportPreset::Clean => {
            let meta = format!("{}  •  {}", doc.date_label, doc.subtitle);
            b.draw_text(PdfFont::Regular, 9.0, b.margin_x, b.y - 9.0, &meta, (0.42, 0.48, 0.55));
            b.y -= 16.0;
            b.draw_line(b.margin_x, b.y, PAGE_W - b.margin_x, b.y, 0.6, 0.85, 0.88, 0.91);
            b.y -= 14.0;
        }
    }

    let (body_sz, body_lead, body_rgb) = match doc.preset {
        ExportPreset::Manuscript => (12.0, 22.0, (0.10, 0.09, 0.08)),
        ExportPreset::Business | ExportPreset::Clean => (10.5, 15.5, (0.11, 0.15, 0.20)),
    };
    let heading_rgb = match doc.preset {
        ExportPreset::Business => (0.059, 0.161, 0.259),
        ExportPreset::Manuscript => (0.08, 0.08, 0.08),
        ExportPreset::Clean => (0.06, 0.09, 0.16),
    };

    let mut after_heading_or_break = true;

    for block in &blocks {
        match block {
            ExportBlock::Heading { level, text, .. } => {
                let (h_sz, lead, space_before, space_after) = match (*level, doc.preset) {
                    (1, ExportPreset::Manuscript) => (14.5, 22.0, 20.0, 12.0),
                    (2, ExportPreset::Manuscript) => (13.0, 20.0, 16.0, 10.0),
                    (1, _) => (18.0, 23.0, 16.0, 8.0),
                    (2, _) => (14.0, 19.0, 14.0, 6.0),
                    (3, _) => (11.8, 16.0, 10.0, 4.0),
                    _ => (10.8, 15.0, 8.0, 3.0),
                };
                if b.y < PAGE_H - b.margin_top - 4.0 {
                    b.y -= space_before;
                }
                let lines = wrap_plain_text(text, PdfFont::Bold, h_sz, b.content_w(), doc.preset);
                b.ensure_space(lines.len() as f32 * lead + 24.0);
                for l in &lines {
                    let x = if doc.preset == ExportPreset::Manuscript && *level <= 2 {
                        let tw = measure_text_pt(l, PdfFont::Bold, h_sz, doc.preset);
                        b.margin_x + (b.content_w() - tw).max(0.0) * 0.5
                    } else {
                        b.margin_x
                    };
                    b.draw_text(PdfFont::Bold, h_sz, x, b.y - h_sz, l, heading_rgb);
                    b.y -= lead;
                }
                if *level == 1 && doc.preset != ExportPreset::Manuscript {
                    b.draw_line(
                        b.margin_x,
                        b.y + 3.0,
                        PAGE_W - b.margin_x,
                        b.y + 3.0,
                        0.8,
                        0.82,
                        0.86,
                        0.90,
                    );
                }
                b.y -= space_after;
                after_heading_or_break = true;
            }
            ExportBlock::Paragraph(spans) => {
                let first_indent = if doc.preset == ExportPreset::Manuscript && !after_heading_or_break {
                    28.0
                } else {
                    0.0
                };
                b.emit_wrapped_inlines(
                    spans,
                    body_sz,
                    body_lead,
                    0.0,
                    first_indent,
                    b.content_w(),
                    body_rgb,
                );
                b.y -= if doc.preset == ExportPreset::Manuscript { 4.0 } else { 7.5 };
                after_heading_or_break = false;
            }
            ExportBlock::BulletList(items) => {
                for item in items {
                    b.ensure_space(body_lead);
                    b.draw_text(
                        PdfFont::Bold,
                        body_sz,
                        b.margin_x + 8.0,
                        b.y - body_sz,
                        "•",
                        heading_rgb,
                    );
                    b.emit_wrapped_inlines(
                        item,
                        body_sz,
                        body_lead,
                        20.0,
                        0.0,
                        b.content_w() - 20.0,
                        body_rgb,
                    );
                    b.y -= 2.5;
                }
                b.y -= 5.0;
                after_heading_or_break = false;
            }
            ExportBlock::OrderedList { start, items } => {
                for (idx, item) in items.iter().enumerate() {
                    b.ensure_space(body_lead);
                    let num = format!("{}.", start + idx);
                    b.draw_text(
                        PdfFont::Bold,
                        body_sz,
                        b.margin_x + 4.0,
                        b.y - body_sz,
                        &num,
                        heading_rgb,
                    );
                    b.emit_wrapped_inlines(
                        item,
                        body_sz,
                        body_lead,
                        24.0,
                        0.0,
                        b.content_w() - 24.0,
                        body_rgb,
                    );
                    b.y -= 2.5;
                }
                b.y -= 5.0;
                after_heading_or_break = false;
            }
            ExportBlock::Blockquote(paras) => {
                let q_sz = body_sz - 0.5;
                let q_lead = if doc.preset == ExportPreset::Manuscript { 18.0 } else { 14.5 };
                let mut all_lines: Vec<Vec<(PdfFont, String)>> = Vec::new();
                for (pi, p) in paras.iter().enumerate() {
                    if pi > 0 {
                        all_lines.push(Vec::new());
                    }
                    let italic_spans: Vec<InlineSpan> = p
                        .iter()
                        .map(|sp| match sp {
                            InlineSpan::Text(s) => InlineSpan::Italic(s.clone()),
                            other => other.clone(),
                        })
                        .collect();
                    all_lines.extend(wrap_inline_spans(
                        &italic_spans,
                        q_sz,
                        b.content_w() - 24.0,
                        0.0,
                        doc.preset,
                    ));
                }
                let box_h = all_lines.len() as f32 * q_lead + 12.0;
                b.ensure_space(box_h + 6.0);
                let y_top = b.y;
                let y_bot = y_top - box_h;
                b.draw_rect(b.margin_x, y_bot, b.content_w(), box_h, 0.955, 0.976, 0.992);
                b.draw_rect(b.margin_x, y_bot, 3.5, box_h, 0.0, 0.659, 0.776);
                let mut qy = y_top - 6.0;
                for runs in &all_lines {
                    if !runs.is_empty() {
                        b.draw_styled_line(runs, q_sz, b.margin_x + 14.0, qy - q_sz, (0.14, 0.24, 0.36));
                    }
                    qy -= q_lead;
                }
                b.y = y_bot - 9.0;
                after_heading_or_break = false;
            }
            ExportBlock::CodeBlock { lang, code } => {
                let low_lang = lang.trim().to_ascii_lowercase();
                let rendered_svg = if low_lang == "mermaid" {
                    render_mermaid_to_svg(code, &DiagramPalette::light_print())
                } else if low_lang == "chart" {
                    render_chart_fence_to_svg(code, &DiagramPalette::light_print())
                } else {
                    None
                };
                if let Some(rsvg) = rendered_svg
                    && let Ok((png_bytes, _, _)) = rasterize_svg_to_png_bytes(&rsvg.svg, 2.0)
                    && let Ok(dyn_img) = image::load_from_memory(&png_bytes)
                {
                    b.emit_dynamic_image(&rsvg.title, dyn_img);
                    after_heading_or_break = false;
                    continue;
                }
                let code_sz = 8.5;
                let code_lead = 12.0;
                let max_chars = ((b.content_w() - 18.0) / (code_sz * 0.60)).floor().max(24.0) as usize;
                let mut wrapped_lines: Vec<String> = Vec::new();
                for raw_l in code.lines() {
                    let expanded = raw_l.replace('\t', "    ");
                    if expanded.chars().count() <= max_chars {
                        wrapped_lines.push(expanded);
                    } else {
                        let chars: Vec<char> = expanded.chars().collect();
                        for chunk in chars.chunks(max_chars) {
                            wrapped_lines.push(chunk.iter().collect());
                        }
                    }
                }
                if wrapped_lines.is_empty() {
                    wrapped_lines.push(String::new());
                }
                // Paginate long code blocks smoothly
                let mut idx = 0usize;
                while idx < wrapped_lines.len() {
                    let avail = (b.y - b.margin_bottom - 16.0).max(0.0);
                    let fit = (avail / code_lead).floor() as usize;
                    if fit < 2 {
                        b.new_page(false);
                        continue;
                    }
                    let take = fit.min(wrapped_lines.len() - idx);
                    let slice = &wrapped_lines[idx..idx + take];
                    let box_h = slice.len() as f32 * code_lead + 12.0;
                    let y_top = b.y;
                    let y_bot = y_top - box_h;
                    b.draw_rect(b.margin_x, y_bot, b.content_w(), box_h, 0.955, 0.962, 0.972);
                    b.draw_stroke_rect(b.margin_x, y_bot, b.content_w(), box_h, 0.5, 0.84, 0.87, 0.91);
                    let mut cy = y_top - 6.0;
                    for cl in slice {
                        b.draw_text(PdfFont::Mono, code_sz, b.margin_x + 9.0, cy - code_sz, cl, (0.10, 0.14, 0.22));
                        cy -= code_lead;
                    }
                    b.y = y_bot - 8.0;
                    idx += take;
                    if idx < wrapped_lines.len() {
                        b.new_page(false);
                    }
                }
                after_heading_or_break = false;
            }
            ExportBlock::Table {
                headers,
                alignments,
                rows,
            } => {
                b.emit_table(headers, alignments, rows);
                after_heading_or_break = false;
            }
            ExportBlock::Image { alt, src } => {
                b.emit_image(alt, src, workspace_dir);
                after_heading_or_break = false;
            }
            ExportBlock::Rule => {
                b.ensure_space(22.0);
                if doc.preset == ExportPreset::Manuscript {
                    let sb = "*   *   *";
                    let sw = measure_text_pt(sb, PdfFont::Regular, 12.0, doc.preset);
                    let sx = b.margin_x + (b.content_w() - sw) * 0.5;
                    b.draw_text(PdfFont::Regular, 12.0, sx, b.y - 14.0, sb, (0.30, 0.28, 0.26));
                    b.y -= 26.0;
                } else {
                    b.y -= 6.0;
                    b.draw_line(b.margin_x, b.y, PAGE_W - b.margin_x, b.y, 0.7, 0.80, 0.84, 0.88);
                    b.y -= 12.0;
                }
                after_heading_or_break = true;
            }
            ExportBlock::PageBreak => {
                b.new_page(false);
                after_heading_or_break = true;
            }
        }
    }

    b.finish_and_build()
}

// ---------------------------------------------------------------------------
// PDF Typography Metrics, Word Wrapping & WinAnsi Encoding Helpers
// ---------------------------------------------------------------------------

fn char_width_ratio(ch: char, font: PdfFont, preset: ExportPreset) -> f32 {
    if font == PdfFont::Mono {
        return 0.60;
    }
    let bold_scale = if matches!(font, PdfFont::Bold | PdfFont::BoldItalic) {
        1.05
    } else {
        1.0
    };
    let serif_scale = if preset == ExportPreset::Manuscript {
        0.95
    } else {
        1.0
    };
    let base = match ch {
        ' ' => 0.28,
        'i' | 'l' | '!' | '|' | '.' | ',' | ':' | ';' | '\'' | '`' => 0.27,
        'I' | 'j' | 't' | 'f' | 'r' | '(' | ')' | '[' | ']' => 0.34,
        '-' | '/' | '\\' => 0.35,
        'm' | 'w' | 'M' | 'W' | '@' | '%' | '&' | '—' => 0.84,
        'A'..='Z' => 0.68,
        '0'..='9' => 0.56,
        _ => 0.54,
    };
    base * bold_scale * serif_scale
}

fn measure_text_pt(text: &str, font: PdfFont, size: f32, preset: ExportPreset) -> f32 {
    text.chars()
        .map(|c| char_width_ratio(c, font, preset) * size)
        .sum()
}

fn clip_text_pt(text: &str, font: PdfFont, size: f32, max_w: f32, preset: ExportPreset) -> String {
    if measure_text_pt(text, font, size, preset) <= max_w {
        return text.to_string();
    }
    let ell_w = measure_text_pt("…", font, size, preset);
    let mut out = String::new();
    let mut acc = 0.0f32;
    for ch in text.chars() {
        let cw = char_width_ratio(ch, font, preset) * size;
        if acc + cw + ell_w > max_w {
            break;
        }
        out.push(ch);
        acc += cw;
    }
    out.push('…');
    out
}

fn wrap_plain_text(
    text: &str,
    font: PdfFont,
    size: f32,
    max_w: f32,
    preset: ExportPreset,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut cur_w = 0.0f32;
    let space_w = measure_text_pt(" ", font, size, preset);

    for word in text.split_whitespace() {
        let ww = measure_text_pt(word, font, size, preset);
        if cur.is_empty() {
            if ww <= max_w {
                cur.push_str(word);
                cur_w = ww;
            } else {
                // Hard-break an extra-long token (e.g. URL)
                for chunk in hard_wrap_word(word, font, size, max_w, preset) {
                    if !cur.is_empty() {
                        lines.push(std::mem::take(&mut cur));
                    }
                    cur_w = measure_text_pt(&chunk, font, size, preset);
                    cur = chunk;
                }
            }
        } else if cur_w + space_w + ww <= max_w {
            cur.push(' ');
            cur.push_str(word);
            cur_w += space_w + ww;
        } else {
            lines.push(std::mem::take(&mut cur));
            cur.push_str(word);
            cur_w = ww;
        }
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

fn hard_wrap_word(
    word: &str,
    font: PdfFont,
    size: f32,
    max_w: f32,
    preset: ExportPreset,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut acc = 0.0f32;
    for ch in word.chars() {
        let cw = char_width_ratio(ch, font, preset) * size;
        if !cur.is_empty() && acc + cw > max_w {
            out.push(std::mem::take(&mut cur));
            acc = 0.0;
        }
        cur.push(ch);
        acc += cw;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn wrap_inline_spans(
    spans: &[InlineSpan],
    size: f32,
    max_w: f32,
    first_line_indent: f32,
    preset: ExportPreset,
) -> Vec<Vec<(PdfFont, String)>> {
    // Tokenize into (font, word, had_leading_space)
    let mut tokens: Vec<(PdfFont, String, bool)> = Vec::new();
    let mut need_space = false;

    for sp in spans {
        let (font, raw) = match sp {
            InlineSpan::Text(s) => (PdfFont::Regular, s.as_str()),
            InlineSpan::Bold(s) => (PdfFont::Bold, s.as_str()),
            InlineSpan::Italic(s) => (PdfFont::Italic, s.as_str()),
            InlineSpan::BoldItalic(s) => (PdfFont::BoldItalic, s.as_str()),
            InlineSpan::Code(s) => (PdfFont::Mono, s.as_str()),
            InlineSpan::Link { label, .. } => (PdfFont::Italic, label.as_str()),
        };
        let starts_ws = raw.starts_with(char::is_whitespace);
        let ends_ws = raw.ends_with(char::is_whitespace);
        for (wi, w) in raw.split_whitespace().enumerate() {
            let lead_sp = if wi == 0 {
                need_space || (starts_ws && !tokens.is_empty())
            } else {
                true
            };
            tokens.push((font, w.to_string(), lead_sp));
            need_space = false;
        }
        if ends_ws && !tokens.is_empty() {
            need_space = true;
        }
    }

    let mut lines: Vec<Vec<(PdfFont, String)>> = Vec::new();
    let mut cur_runs: Vec<(PdfFont, String)> = Vec::new();
    let mut cur_w = 0.0f32;

    let append_run = |runs: &mut Vec<(PdfFont, String)>, font: PdfFont, piece: &str| {
        if let Some((last_f, last_s)) = runs.last_mut()
            && *last_f == font
        {
            last_s.push_str(piece);
            return;
        }
        runs.push((font, piece.to_string()));
    };

    for (font, word, lead_sp) in tokens {
        let line_max = if lines.is_empty() {
            (max_w - first_line_indent).max(40.0)
        } else {
            max_w
        };
        let sp_str = if lead_sp && !cur_runs.is_empty() { " " } else { "" };
        let piece = format!("{sp_str}{word}");
        let pw = measure_text_pt(&piece, font, size, preset);

        if !cur_runs.is_empty() && cur_w + pw > line_max {
            lines.push(std::mem::take(&mut cur_runs));
            cur_w = 0.0;
            let ww = measure_text_pt(&word, font, size, preset);
            append_run(&mut cur_runs, font, &word);
            cur_w += ww;
        } else {
            append_run(&mut cur_runs, font, &piece);
            cur_w += pw;
        }
    }

    if !cur_runs.is_empty() || lines.is_empty() {
        lines.push(cur_runs);
    }
    lines
}

/// Encodes text into a PDF WinAnsi string literal (supporting smart quotes, em-dashes, bullets, ellipses, Latin-1).
fn pdf_winansi_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        let byte: u8 = match ch {
            '\u{20AC}' => 0x80, // €
            '\u{2026}' => 0x85, // …
            '\u{2018}' => 0x91, // ‘
            '\u{2019}' => 0x92, // ’
            '\u{201C}' => 0x93, // “
            '\u{201D}' => 0x94, // ”
            '\u{2022}' => 0x95, // •
            '\u{2013}' => 0x96, // –
            '\u{2014}' => 0x97, // —
            '\u{2122}' => 0x99, // ™
            '\u{2192}' => {
                out.push_str("->");
                continue;
            }
            '\u{2713}' | '\u{2714}' => b'*',
            c if (c as u32) >= 0x20 && (c as u32) <= 0x7E => c as u8,
            c if (c as u32) >= 0xA0 && (c as u32) <= 0xFF => c as u8,
            _ => b'?',
        };
        match byte {
            b'(' => out.push_str("\\("),
            b')' => out.push_str("\\)"),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7E => out.push(byte as char),
            b => out.push_str(&format!("\\{b:03o}")),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------
// Pure-Rust OOXML (.docx) Exporter (Zero Heavy Dependencies)
// ---------------------------------------------------------------------------

/// Renders an [`ExportDocument`] into a clean, standards-compliant Microsoft Word (`.docx`) archive
/// supporting headings, bold/italic/bold-italic/inline-code/hyperlinks, bullet and numbered lists,
/// blockquotes, shaded monospace code blocks, styled GFM tables, horizontal rules, page breaks,
/// and Clean / Business / Manuscript typography presets.
pub fn render_export_docx(doc: &ExportDocument) -> Result<Vec<u8>> {
    use std::io::Cursor;
    use zip::CompressionMethod;
    use zip::write::SimpleFileOptions;

    let blocks = parse_markdown_blocks(&doc.markdown);
    let mut hyperlinks: Vec<(String, String)> = Vec::new();
    let mut next_link_id = 3usize; // rId1 = styles.xml, rId2 = numbering.xml

    let mut register_link = |url: &str| -> String {
        if let Some((rid, _)) = hyperlinks.iter().find(|(_, u)| u == url) {
            return rid.clone();
        }
        let rid = format!("rId{next_link_id}");
        next_link_id += 1;
        hyperlinks.push((rid.clone(), url.to_string()));
        rid
    };

    let mut body = String::with_capacity(doc.markdown.len() * 3 + 2048);

    // Business preset opens with a crisp title header block; Manuscript/Clean rely on document headings
    // (or prepend Title if the markdown has no leading H1).
    let starts_with_h1 = matches!(blocks.first(), Some(ExportBlock::Heading { level: 1, .. }));
    if doc.preset == ExportPreset::Business {
        body.push_str(&docx_styled_para(
            "Title",
            &[InlineSpan::Text(doc.title.clone())],
            &mut register_link,
        ));
        if !doc.subtitle.trim().is_empty() {
            body.push_str(&docx_styled_para(
                "Subtitle",
                &[InlineSpan::Text(format!("{} • {}", doc.subtitle, doc.date_label))],
                &mut register_link,
            ));
        }
        body.push_str(DOCX_HR_XML);
    } else if !starts_with_h1 && !doc.title.trim().is_empty() {
        body.push_str(&docx_styled_para(
            "Title",
            &[InlineSpan::Text(doc.title.clone())],
            &mut register_link,
        ));
    }

    for block in &blocks {
        match block {
            ExportBlock::Heading { level, text, .. } => {
                let lvl = (*level).clamp(1, 6);
                let style = format!("Heading{lvl}");
                body.push_str(&docx_styled_para(
                    &style,
                    &parse_inlines(text),
                    &mut register_link,
                ));
            }
            ExportBlock::Paragraph(spans) => {
                let style = if doc.preset == ExportPreset::Manuscript {
                    "ManuscriptBody"
                } else {
                    "Normal"
                };
                body.push_str(&docx_styled_para(style, spans, &mut register_link));
            }
            ExportBlock::BulletList(items) => {
                for item in items {
                    body.push_str(&docx_list_para(1, item, &mut register_link));
                }
            }
            ExportBlock::OrderedList { items, .. } => {
                for item in items {
                    body.push_str(&docx_list_para(2, item, &mut register_link));
                }
            }
            ExportBlock::Blockquote(paras) => {
                for spans in paras {
                    body.push_str(&docx_styled_para("Quote", spans, &mut register_link));
                }
            }
            ExportBlock::CodeBlock { lang, code } => {
                if !lang.trim().is_empty() {
                    body.push_str(&format!(
                        "<w:p><w:pPr><w:pStyle w:val=\"CodeBlock\"/><w:spacing w:before=\"120\" w:after=\"0\"/></w:pPr>\
                         <w:r><w:rPr><w:b/><w:color w:val=\"5A6475\"/><w:sz w:val=\"16\"/></w:rPr>\
                         <w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                        escape_xml(lang.trim())
                    ));
                }
                let lines: Vec<&str> = code.lines().collect();
                body.push_str("<w:p><w:pPr><w:pStyle w:val=\"CodeBlock\"/></w:pPr>");
                for (idx, line) in lines.iter().enumerate() {
                    if idx > 0 {
                        body.push_str("<w:r><w:br/></w:r>");
                    }
                    body.push_str(&format!(
                        "<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                        escape_xml(line)
                    ));
                }
                body.push_str("</w:p>");
            }
            ExportBlock::Table {
                headers,
                alignments,
                rows,
            } => {
                body.push_str(&docx_table_xml(headers, alignments, rows, &mut register_link));
            }
            ExportBlock::Image { alt, src } => {
                let caption = if alt.trim().is_empty() {
                    format!("[Figure: {src}]")
                } else {
                    format!("[Figure: {alt} ({src})]")
                };
                body.push_str(&docx_styled_para(
                    "Subtitle",
                    &[InlineSpan::Italic(caption)],
                    &mut register_link,
                ));
            }
            ExportBlock::Rule => {
                body.push_str(DOCX_HR_XML);
            }
            ExportBlock::PageBreak => {
                body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>");
            }
        }
    }

    let document_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
                     xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
         <w:body>{body}\
         <w:sectPr>\
           <w:pgSz w:w=\"12240\" w:h=\"15840\"/>\
           <w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/>\
         </w:sectPr>\
         </w:body></w:document>"
    );

    let mut rels_xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/>",
    );
    for (rid, url) in &hyperlinks {
        rels_xml.push_str(&format!(
            "<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>",
            escape_xml(url)
        ));
    }
    rels_xml.push_str("</Relationships>");

    let styles_xml = docx_styles_xml(doc.preset);
    let core_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
                            xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\
           <dc:title>{}</dc:title>\
           <dc:creator>Jinr.ai</dc:creator>\
         </cp:coreProperties>",
        escape_xml(&doc.title)
    );

    let mut cursor = Cursor::new(Vec::<u8>::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let entries: [(&str, &str); 7] = [
            ("[Content_Types].xml", DOCX_CONTENT_TYPES_XML),
            ("_rels/.rels", DOCX_ROOT_RELS_XML),
            ("docProps/core.xml", &core_xml),
            ("word/_rels/document.xml.rels", &rels_xml),
            ("word/styles.xml", &styles_xml),
            ("word/numbering.xml", DOCX_NUMBERING_XML),
            ("word/document.xml", &document_xml),
        ];
        for (name, xml) in entries {
            zip.start_file(name, opts)
                .with_context(|| format!("failed to add {name} to docx archive"))?;
            zip.write_all(xml.as_bytes())?;
        }
        zip.finish()?;
    }

    Ok(cursor.into_inner())
}

const DOCX_HR_XML: &str = "<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"4\" w:color=\"CBD5E1\"/></w:pBdr><w:spacing w:before=\"120\" w:after=\"160\"/></w:pPr></w:p>";

const DOCX_CONTENT_TYPES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>
  <Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
</Types>"#;

const DOCX_ROOT_RELS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>
</Relationships>"#;

const DOCX_NUMBERING_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:abstractNum w:abstractNumId="0">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/>
      <w:numFmt w:val="bullet"/>
      <w:lvlText w:val="•"/>
      <w:lvlJc w:val="left"/>
      <w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr>
    </w:lvl>
  </w:abstractNum>
  <w:abstractNum w:abstractNumId="1">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/>
      <w:numFmt w:val="decimal"/>
      <w:lvlText w:val="%1."/>
      <w:lvlJc w:val="left"/>
      <w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr>
    </w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
  <w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>
</w:numbering>"#;

fn docx_styles_xml(preset: ExportPreset) -> String {
    let (body_font, body_sz, line_spacing, accent_hex) = match preset {
        ExportPreset::Manuscript => ("Georgia", 24, 480, "2B2B2B"), // 12pt double-spaced
        ExportPreset::Business => ("Calibri", 22, 276, "1E3A5F"),   // 11pt crisp corporate navy
        ExportPreset::Clean => ("Calibri", 22, 276, "1F2937"),      // 11pt modern slate
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault>
      <w:rPr>
        <w:rFonts w:ascii="{body_font}" w:hAnsi="{body_font}" w:cs="{body_font}"/>
        <w:sz w:val="{body_sz}"/>
        <w:szCs w:val="{body_sz}"/>
        <w:color w:val="1F2937"/>
      </w:rPr>
    </w:rPrDefault>
    <w:pPrDefault>
      <w:pPr>
        <w:spacing w:after="140" w:line="{line_spacing}" w:lineRule="auto"/>
      </w:pPr>
    </w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal"/>
  </w:style>
  <w:style w:type="paragraph" w:styleId="ManuscriptBody">
    <w:name w:val="Manuscript Body"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr>
      <w:ind w:firstLine="720"/>
      <w:spacing w:after="0" w:line="480" w:lineRule="auto"/>
    </w:pPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Title">
    <w:name w:val="Title"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:spacing w:before="120" w:after="120"/></w:pPr>
    <w:rPr><w:b/><w:color w:val="{accent_hex}"/><w:sz w:val="44"/><w:szCs w:val="44"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Subtitle">
    <w:name w:val="Subtitle"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:spacing w:before="0" w:after="180"/></w:pPr>
    <w:rPr><w:color w:val="64748B"/><w:sz w:val="20"/><w:szCs w:val="20"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading1">
    <w:name w:val="heading 1"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:before="320" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr>
    <w:rPr><w:b/><w:color w:val="{accent_hex}"/><w:sz w:val="36"/><w:szCs w:val="36"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading2">
    <w:name w:val="heading 2"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:before="260" w:after="100"/><w:outlineLvl w:val="1"/></w:pPr>
    <w:rPr><w:b/><w:color w:val="{accent_hex}"/><w:sz w:val="30"/><w:szCs w:val="30"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading3">
    <w:name w:val="heading 3"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:before="220" w:after="80"/><w:outlineLvl w:val="2"/></w:pPr>
    <w:rPr><w:b/><w:color w:val="334155"/><w:sz w:val="26"/><w:szCs w:val="26"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading4">
    <w:name w:val="heading 4"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:before="180" w:after="60"/><w:outlineLvl w:val="3"/></w:pPr>
    <w:rPr><w:b/><w:i/><w:color w:val="334155"/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading5">
    <w:name w:val="heading 5"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:before="140" w:after="60"/><w:outlineLvl w:val="4"/></w:pPr>
    <w:rPr><w:b/><w:color w:val="475569"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading6">
    <w:name w:val="heading 6"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:before="120" w:after="40"/><w:outlineLvl w:val="5"/></w:pPr>
    <w:rPr><w:i/><w:color w:val="475569"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Quote">
    <w:name w:val="Quote"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr>
      <w:pBdr><w:left w:val="single" w:sz="18" w:space="12" w:color="94A3B8"/></w:pBdr>
      <w:ind w:left="540" w:right="360"/>
      <w:spacing w:before="100" w:after="120"/>
    </w:pPr>
    <w:rPr><w:i/><w:color w:val="475569"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="CodeBlock">
    <w:name w:val="Code Block"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr>
      <w:shd w:val="clear" w:color="auto" w:fill="F1F5F9"/>
      <w:ind w:left="240" w:right="240"/>
      <w:spacing w:before="80" w:after="140" w:line="240" w:lineRule="auto"/>
    </w:pPr>
    <w:rPr>
      <w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/>
      <w:sz w:val="19"/><w:szCs w:val="19"/>
      <w:color w:val="0F172A"/>
    </w:rPr>
  </w:style>
</w:styles>"#
    )
}

fn docx_styled_para<F: FnMut(&str) -> String>(
    style: &str,
    spans: &[InlineSpan],
    register_link: &mut F,
) -> String {
    let mut out = format!("<w:p><w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr>");
    docx_append_runs(&mut out, spans, register_link);
    out.push_str("</w:p>");
    out
}

fn docx_list_para<F: FnMut(&str) -> String>(
    num_id: u32,
    spans: &[InlineSpan],
    register_link: &mut F,
) -> String {
    let mut out = format!(
        "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"{num_id}\"/></w:numPr>\
         <w:spacing w:after=\"80\"/></w:pPr>"
    );
    docx_append_runs(&mut out, spans, register_link);
    out.push_str("</w:p>");
    out
}

fn docx_append_runs<F: FnMut(&str) -> String>(
    out: &mut String,
    spans: &[InlineSpan],
    register_link: &mut F,
) {
    for span in spans {
        match span {
            InlineSpan::Text(t) => {
                if !t.is_empty() {
                    out.push_str(&format!(
                        "<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                        escape_xml(t)
                    ));
                }
            }
            InlineSpan::Bold(t) => {
                out.push_str(&format!(
                    "<w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                    escape_xml(t)
                ));
            }
            InlineSpan::Italic(t) => {
                out.push_str(&format!(
                    "<w:r><w:rPr><w:i/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                    escape_xml(t)
                ));
            }
            InlineSpan::BoldItalic(t) => {
                out.push_str(&format!(
                    "<w:r><w:rPr><w:b/><w:i/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                    escape_xml(t)
                ));
            }
            InlineSpan::Code(t) => {
                out.push_str(&format!(
                    "<w:r><w:rPr><w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/>\
                     <w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F1F5F9\"/>\
                     <w:sz w:val=\"20\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                    escape_xml(t)
                ));
            }
            InlineSpan::Link { label, url } => {
                let text = if label.is_empty() { url } else { label };
                if url.starts_with("http://")
                    || url.starts_with("https://")
                    || url.starts_with("mailto:")
                {
                    let rid = register_link(url);
                    out.push_str(&format!(
                        "<w:hyperlink r:id=\"{rid}\"><w:r><w:rPr><w:color w:val=\"2563EB\"/><w:u w:val=\"single\"/></w:rPr>\
                         <w:t xml:space=\"preserve\">{}</w:t></w:r></w:hyperlink>",
                        escape_xml(text)
                    ));
                } else {
                    out.push_str(&format!(
                        "<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                        escape_xml(text)
                    ));
                }
            }
        }
    }
}

fn docx_table_xml<F: FnMut(&str) -> String>(
    headers: &[String],
    alignments: &[TableAlign],
    rows: &[Vec<String>],
    register_link: &mut F,
) -> String {
    let col_count = headers.len().max(1);
    let col_w = 9360 / col_count; // 6.5 inches (9360 dxa) evenly distributed
    let mut out = String::from(
        "<w:tbl><w:tblPr>\
         <w:tblW w:w=\"9360\" w:type=\"dxa\"/>\
         <w:tblBorders>\
           <w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\
           <w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\
           <w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\
           <w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\
           <w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"E2E8F0\"/>\
           <w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"E2E8F0\"/>\
         </w:tblBorders>\
         <w:tblCellMar>\
           <w:top w:w=\"80\" w:type=\"dxa\"/><w:left w:w=\"120\" w:type=\"dxa\"/>\
           <w:bottom w:w=\"80\" w:type=\"dxa\"/><w:right w:w=\"120\" w:type=\"dxa\"/>\
         </w:tblCellMar>\
         </w:tblPr>",
    );

    let align_str = |ci: usize| match alignments.get(ci).copied().unwrap_or(TableAlign::Left) {
        TableAlign::Left => "left",
        TableAlign::Center => "center",
        TableAlign::Right => "right",
    };

    // Header row
    out.push_str("<w:tr><w:trPr><w:tblHeader/></w:trPr>");
    for (ci, cell) in headers.iter().enumerate() {
        out.push_str(&format!(
            "<w:tc><w:tcPr><w:tcW w:w=\"{col_w}\" w:type=\"dxa\"/>\
             <w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F1F5F9\"/></w:tcPr>\
             <w:p><w:pPr><w:jc w:val=\"{}\"/><w:spacing w:after=\"0\"/></w:pPr>\
             <w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:tc>",
            align_str(ci),
            escape_xml(cell)
        ));
    }
    out.push_str("</w:tr>");

    // Data rows
    for row in rows {
        out.push_str("<w:tr>");
        for ci in 0..col_count {
            let cell = row.get(ci).map(String::as_str).unwrap_or("");
            let spans = parse_inlines(cell);
            out.push_str(&format!(
                "<w:tc><w:tcPr><w:tcW w:w=\"{col_w}\" w:type=\"dxa\"/></w:tcPr>\
                 <w:p><w:pPr><w:jc w:val=\"{}\"/><w:spacing w:after=\"0\"/></w:pPr>",
                align_str(ci)
            ));
            docx_append_runs(&mut out, &spans, register_link);
            out.push_str("</w:p></w:tc>");
        }
        out.push_str("</w:tr>");
    }
    out.push_str("</w:tbl><w:p><w:pPr><w:spacing w:after=\"100\"/></w:pPr></w:p>");
    out
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(ch),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

// General Utility Helpers
// ---------------------------------------------------------------------------

fn normalize_output_rel(explicit: Option<&str>, default_stem: &str, format: ExportFormat) -> String {
    let ext = format.ext();
    match explicit {
        Some(raw) if !raw.trim().is_empty() => {
            let trimmed = raw.trim().trim_start_matches('/');
            if Path::new(trimmed).extension().is_none() {
                format!("{trimmed}.{ext}")
            } else {
                trimmed.to_string()
            }
        }
        _ => format!("{default_stem}.{ext}"),
    }
}

fn extract_first_h1(md: &str) -> Option<String> {
    let mut in_fence = false;
    for line in md.lines() {
        let t = line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence
            && let Some((1, title)) = parse_heading_line(t)
        {
            return Some(title);
        }
    }
    None
}

fn humanize_stem(stem: &str) -> String {
    let cleaned = stem
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '-' || c == '_')
        .trim();
    let src = if cleaned.is_empty() { stem } else { cleaned };
    src.split(['-', '_'])
        .filter(|p| !p.is_empty())
        .map(|w| {
            let mut chs = w.chars();
            match chs.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chs.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        "section".to_string()
    } else {
        trimmed.to_string()
    }
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn escape_md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

fn format_int(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::load_pdf_file;
    use tempfile::tempdir;

    #[test]
    fn exports_standalone_html_with_embedded_image_and_business_toc() {
        let dir = tempdir().unwrap();
        // Write a tiny 2x2 PNG image in workspace to verify base64 data-URI embedding
        let img = image::RgbImage::from_fn(2, 2, |_, _| image::Rgb([0, 168, 198]));
        img.save(dir.path().join("chart.png")).unwrap();

        let md = "\
# Aether Roasters — 2026 Plan

> **Mission:** Specialty roasting with direct-trade transparency.

## Revenue Model

| Quarter | Revenue | Margin |
| --- | ---: | ---: |
| Q1 | $142,000 | 64.2% |
| Q2 | $188,500 | 67.8% |

![Growth Chart](chart.png)

## Risks

- Supply chain seasonality
- Freight volatility
";
        std::fs::write(dir.path().join("plan.md"), md).unwrap();

        let req = parse_export_args("business out/plan.html", ExportFormat::Html);
        let outcome =
            export_workspace_document(dir.path(), Some("plan.md"), &req, ExportFormat::Html)
                .unwrap();
        assert_eq!(outcome.output_rel, "out/plan.html");
        assert_eq!(outcome.preset, ExportPreset::Business);
        let html = std::fs::read_to_string(dir.path().join("out/plan.html")).unwrap();
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(html.contains("class=\"cover\""));
        assert!(html.contains("class=\"toc\""));
        assert!(html.contains("data:image/png;base64,"));
        assert!(html.contains("$188,500"));
        assert!(html.contains("@media print"));
    }

    #[test]
    fn exports_print_ready_business_and_manuscript_pdfs_readable_by_phase11_reader() {
        let dir = tempdir().unwrap();
        let img = image::RgbImage::from_fn(8, 6, |_, _| image::Rgb([18, 52, 86]));
        img.save(dir.path().join("cover_fig.png")).unwrap();

        let biz_md = "\
# Aether Roasters Business Plan

> Executive summary callout with **bold** and *italic* emphasis.

## Financial Projections

| Month | Revenue | Net Profit |
| --- | ---: | ---: |
| 2026-01 | $42,000 | $27,300 |
| 2026-02 | $46,500 | $30,225 |

![Unit Economics](cover_fig.png)

## Milestones

1. Launch direct-to-consumer roastery
2. Expand regional cafe wholesale
";
        std::fs::write(dir.path().join("business_plan.md"), biz_md).unwrap();

        let req = parse_export_args("business", ExportFormat::Pdf);
        let outcome = export_workspace_document(
            dir.path(),
            Some("business_plan.md"),
            &req,
            ExportFormat::Pdf,
        )
        .unwrap();
        assert_eq!(outcome.output_rel, "business_plan.pdf");
        assert_eq!(outcome.preset, ExportPreset::Business);
        assert!(outcome.pages >= 2, "Business preset should emit Cover Page + Body");
        assert!(outcome.bytes > 1000);

        // Round-trip through Phase 11's own `load_pdf_file` reader!
        let parsed = load_pdf_file(&dir.path().join("business_plan.pdf"), "business_plan.pdf")
            .unwrap();
        assert_eq!(parsed.page_count(), outcome.pages);
        assert!(parsed.pages[0].text.contains("EXECUTIVE DOCUMENT"));
        assert!(parsed.pages[0].text.contains("Aether Roasters Business Plan"));
        assert!(parsed.pages[1].text.contains("Financial Projections"));
        assert!(parsed.pages[1].text.contains("$46,500"));

        // Manuscript compilation export (`chapters/*.md` -> `/export-pdf all`)
        std::fs::create_dir_all(dir.path().join("chapters")).unwrap();
        std::fs::write(
            dir.path().join("chapters/01-opening.md"),
            "# Chapter 1: Rain Over Harbor\n\nFirst opening paragraph.\n\nSecond indented paragraph with em-dash — crisp.\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("chapters/02-departure.md"),
            "# Chapter 2: Outbound\n\nThe ferry horn echoed across the bay.\n",
        )
        .unwrap();

        let ms_req = parse_export_args("all manuscript", ExportFormat::Pdf);
        let ms_out =
            export_workspace_document(dir.path(), None, &ms_req, ExportFormat::Pdf).unwrap();
        assert_eq!(ms_out.output_rel, "manuscript-export.pdf");
        assert_eq!(ms_out.preset, ExportPreset::Manuscript);
        assert!(ms_out.pages >= 2, "Each chapter starts on a clean page");
        let parsed_ms =
            load_pdf_file(&dir.path().join("manuscript-export.pdf"), "manuscript-export.pdf")
                .unwrap();
        assert!(parsed_ms.pages[0].text.contains("Rain Over Harbor"));
        assert!(parsed_ms.pages[1].text.contains("Outbound"));
    }

    #[test]
    fn exports_csv_table_directly_to_styled_html_and_pdf() {
        let dir = tempdir().unwrap();
        let csv_data = "Month,Revenue,Costs\n2026-01,42000,14700\n2026-02,46500,16275\n";
        std::fs::write(dir.path().join("revenue.csv"), csv_data).unwrap();

        let h_out = export_workspace_document(
            dir.path(),
            Some("revenue.csv"),
            &parse_export_args("", ExportFormat::Html),
            ExportFormat::Html,
        )
        .unwrap();
        let html = std::fs::read_to_string(dir.path().join(&h_out.output_rel)).unwrap();
        assert!(html.contains("Column Summary"));
        assert!(html.contains("88,500"));

        let p_out = export_workspace_document(
            dir.path(),
            Some("revenue.csv"),
            &parse_export_args("", ExportFormat::Pdf),
            ExportFormat::Pdf,
        )
        .unwrap();
        let parsed = load_pdf_file(&dir.path().join(&p_out.output_rel), &p_out.output_rel).unwrap();
        assert!(parsed.pages.iter().any(|p| p.text.contains("88,500")));
    }

    #[test]
    fn exports_markdown_to_styled_docx_and_roundtrips_via_reader() {
        let dir = tempdir().unwrap();
        let md = "\
# Project Roadmap

Executive summary with **bold**, *italic*, `inline_code`, and [Jinr.ai](https://jinr.ai).

## Milestones

- Build pure-Rust DOCX reader
- Add ODT support

## Metrics

| Quarter | Target |
| --- | ---: |
| Q1 | 95% |
| Q2 | 99% |

> Ship clean, zero-dependency documents.

```rust
fn hello() {}
```
";
        std::fs::write(dir.path().join("roadmap.md"), md).unwrap();

        let req = parse_export_args("business out/roadmap.docx", ExportFormat::Docx);
        let outcome =
            export_workspace_document(dir.path(), Some("roadmap.md"), &req, ExportFormat::Docx)
                .unwrap();
        assert_eq!(outcome.output_rel, "out/roadmap.docx");
        assert_eq!(outcome.format, ExportFormat::Docx);
        assert_eq!(outcome.preset, ExportPreset::Business);
        assert!(outcome.bytes > 800);

        let parsed = crate::reader::load_word_doc_file(
            &dir.path().join("out/roadmap.docx"),
            "out/roadmap.docx",
        )
        .unwrap();
        assert_eq!(parsed.kind, crate::reader::WordDocKind::Docx);
        assert_eq!(parsed.title, "Project Roadmap");
        assert!(parsed.sections.iter().any(|s| s.title == "Milestones"));
        assert!(parsed.sections.iter().any(|s| s.title == "Metrics"));
        assert!(parsed.full_markdown.contains("**bold**"));
        assert!(parsed.full_markdown.contains("*italic*"));
        assert!(parsed.full_markdown.contains("[Jinr.ai](https://jinr.ai)"));
        assert!(parsed.full_markdown.contains("| **Quarter** | **Target** |"));
        assert!(parsed.full_markdown.contains("| Q2 | 99% |"));
    }
}
