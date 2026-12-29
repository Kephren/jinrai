use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use directories::ProjectDirs;
use flate2::read::GzDecoder;
use futures_util::StreamExt;
use rusqlite::{Connection, params};
use serde_json::Value;

use crate::ollama::ChatMessage;

/// Optional pre-built compressed Core SQLite pack hosted on GitHub Releases (fast-path).
/// Falls back automatically to live upstream WordNet + Moby downloads when unavailable.
pub const JINRAI_LEXICON_CORE_GZ_URL: &str =
    "https://github.com/Kephren/jinrai/releases/download/lexicon-v1/jinrai-lexicon-core.db.gz";
pub const OEWN_XML_GZ_URL: &str = "https://en-word.net/static/english-wordnet-2026.xml.gz";
pub const OEWN_FALLBACK_XML_GZ_URL: &str = "https://en-word.net/static/english-wordnet-2025.xml.gz";
pub const MOBY_THESAURUS_URL: &str = "https://raw.githubusercontent.com/words/moby/master/words.txt";
pub const KAIKKI_EN_JSONL_GZ_URL: &str =
    "https://kaikki.org/dictionary/English/kaikki.org-dictionary-English.jsonl.gz";

const COLLOQUIAL_TAGS: &[&str] = &["slang", "vulgar", "internet", "texting", "colloquial", "informal"];
const LITERARY_TAGS: &[&str] = &["literary", "poetic", "archaic", "formal", "dated", "elevated"];
const TECHNICAL_TAGS: &[&str] = &[
    "technical",
    "formal",
    "computing",
    "science",
    "mathematics",
    "medicine",
    "law",
    "engineering",
    "physics",
    "chemistry",
    "biology",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LexiconPack {
    /// Open English WordNet + Moby Thesaurus II (~22 MB on disk).
    Core,
    /// Core + streamed English Wiktionary with IPA, etymology & register tags (~75 MB).
    Full,
}

impl LexiconPack {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Full => "full",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LexiconRegister {
    /// Clean novel/documentation prose: standard + literary first; slang/vulgar tucked aside.
    #[default]
    Prose,
    /// Brainstorming & naming: everything unlocked equally (idioms, slang, etymology, Moby).
    Ideation,
    /// Historical/fantasy/poetic prose: boosts literary, poetic, archaic, formal terms.
    Literary,
    /// Architecture/engineering docs: boosts technical and formal precision terms.
    Technical,
}

impl LexiconRegister {
    pub fn label(self) -> &'static str {
        match self {
            Self::Prose => "Prose",
            Self::Ideation => "Ideation",
            Self::Literary => "Literary",
            Self::Technical => "Technical",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Prose => Self::Ideation,
            Self::Ideation => Self::Literary,
            Self::Literary => Self::Technical,
            Self::Technical => Self::Prose,
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Prose => "Standard & literary prose (slang tucked aside)",
            Self::Ideation => "All registers unlocked (idioms, slang, etymology)",
            Self::Literary => "Boosts literary, poetic, archaic & formal words",
            Self::Technical => "Boosts technical & formal precision terms",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SensoryTexture {
    #[default]
    All,
    Visual,
    Tactile,
    Atmospheric,
    Archaic,
}

impl SensoryTexture {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Visual => "Visual",
            Self::Tactile => "Tactile",
            Self::Atmospheric => "Atmospheric",
            Self::Archaic => "Archaic",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::All => Self::Visual,
            Self::Visual => Self::Tactile,
            Self::Tactile => Self::Atmospheric,
            Self::Atmospheric => Self::Archaic,
            Self::Archaic => Self::All,
        }
    }

    pub fn from_label(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "visual" => Self::Visual,
            "tactile" => Self::Tactile,
            "atmospheric" => Self::Atmospheric,
            "archaic" => Self::Archaic,
            _ => Self::All,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordWebNode {
    pub word: String,
    /// `1` = direct neighbor, `2` = lateral associative leap via `via`.
    pub hop: u8,
    pub via: Option<String>,
    pub gloss_hint: Option<String>,
    pub texture_match: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordWebLeaf {
    pub word: String,
    pub gloss_hint: Option<String>,
    pub texture_match: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordWebSpoke {
    pub word: String,
    pub gloss_hint: Option<String>,
    pub texture_match: bool,
    pub leaves: Vec<WordWebLeaf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PositionedWordWebLeaf {
    pub word: String,
    pub via: String,
    pub gloss: Option<String>,
    pub texture_match: bool,
    pub flat_idx: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PositionedWordWebSpoke {
    pub word: String,
    pub gloss: Option<String>,
    pub texture_match: bool,
    pub flat_idx: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub leaves: Vec<PositionedWordWebLeaf>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WordWebLayout {
    pub seed_x: f32,
    pub seed_y: f32,
    pub seed_w: f32,
    pub seed_h: f32,
    pub rx1: f32,
    pub ry1: f32,
    pub rx2: f32,
    pub ry2: f32,
    pub spokes: Vec<PositionedWordWebSpoke>,
}

/// Computes an overlap-free, corner-balanced 2D constellation layout for `constellation` inside
/// `canvas_w × canvas_h` at `ui_font_px`:
/// 1. Font-aware pill sizing (real pill width + height matching rendered UI font).
/// 2. Superellipse (squircle) initial seeding + alternating outer radial stagger so diagonal
///    spokes naturally expand into the 4 spacious corners of a rectangular Deck.
/// 3. Deterministic iterative AABB overlap relaxation with pinned center seed, outward leaf
///    ordering, and automatic leaf-count step-down only when the viewport is genuinely tiny.
pub fn layout_word_web_constellation(
    constellation: &WordWebConstellation,
    canvas_w: f32,
    canvas_h: f32,
    ui_font_px: f32,
) -> WordWebLayout {
    let cw = canvas_w.max(220.0);
    let ch = canvas_h.max(160.0);
    let font_px = ui_font_px.clamp(11.0, 22.0);
    let char_w = (font_px * 0.62).max(7.2);

    let est_w = |w: &str, pad: f32, min_w: f32, max_frac: f32| -> f32 {
        let chars = w.chars().count().min(20) as f32;
        let cap = (cw * max_frac).clamp(96.0, 210.0);
        (chars * char_w + pad).clamp(min_w, cap)
    };

    let seed_h = (font_px * 1.95).clamp(30.0, 44.0);
    let spoke_h = (font_px * 1.80).clamp(27.0, 40.0);
    let leaf_h = (font_px * 1.72).clamp(25.0, 38.0);
    let seed_w = est_w(&constellation.seed, 34.0, 74.0, 0.34);

    let start_max_leaves: usize = if cw < 480.0 || ch < 260.0 { 2 } else { 3 };

    let mut chosen: Option<WordWebLayout> = None;
    for max_leaves in (1..=start_max_leaves).rev() {
        let (layout, had_overlap) = solve_constellation_pass(
            constellation,
            cw,
            ch,
            seed_w,
            seed_h,
            spoke_h,
            leaf_h,
            &est_w,
            max_leaves,
        );
        chosen = Some(layout);
        if !had_overlap {
            break;
        }
    }
    chosen.unwrap()
}

#[allow(clippy::too_many_arguments)]
fn solve_constellation_pass<F>(
    constellation: &WordWebConstellation,
    cw: f32,
    ch: f32,
    seed_w: f32,
    seed_h: f32,
    spoke_h: f32,
    leaf_h: f32,
    est_w: &F,
    max_leaves_per_spoke: usize,
) -> (WordWebLayout, bool)
where
    F: Fn(&str, f32, f32, f32) -> f32,
{
    use std::f32::consts::PI;

    let cx = cw * 0.5;
    let cy = ch * 0.5;
    let edge_pad = 10.0f32;

    // Inner & outer radii scale cleanly to use the whole rectangular Deck canvas
    let min_rx1 = (seed_w * 0.5 + 56.0).min(cw * 0.30);
    let min_ry1 = (seed_h * 0.5 + 36.0).min(ch * 0.30);
    let rx1 = (cw * 0.22).clamp(min_rx1, (cw * 0.28).max(min_rx1));
    let ry1 = (ch * 0.24).clamp(min_ry1, (ch * 0.30).max(min_ry1));
    let rx2 = (cw * 0.435).max(rx1 + 54.0).min(cw * 0.465);
    let ry2 = (ch * 0.435).max(ry1 + 42.0).min(ch * 0.465);

    // Superellipse (squircle, p = 2.6) expands diagonals naturally into the 4 spacious corners
    let squircle = |theta: f32, rx: f32, ry: f32| -> (f32, f32) {
        let c = theta.cos();
        let s = theta.sin();
        let exp = 2.0 / 2.6f32;
        (
            cx + c.signum() * c.abs().powf(exp) * rx,
            cy + s.signum() * s.abs().powf(exp) * ry,
        )
    };

    #[derive(Clone)]
    struct NodeBox {
        x: f32,
        y: f32,
        tx: f32,
        ty: f32,
        w: f32,
        h: f32,
        is_seed: bool,
        parent_idx: Option<usize>,
    }

    let clamp_box = |x: f32, y: f32, w: f32, h: f32| -> (f32, f32) {
        let hx = w * 0.5 + edge_pad;
        let hy = h * 0.5 + edge_pad;
        (
            x.clamp(hx, (cw - hx).max(hx)),
            y.clamp(hy, (ch - hy).max(hy)),
        )
    };

    let mut boxes: Vec<NodeBox> = Vec::new();
    // Index 0: pinned center seed
    boxes.push(NodeBox {
        x: cx,
        y: cy,
        tx: cx,
        ty: cy,
        w: seed_w,
        h: seed_h,
        is_seed: true,
        parent_idx: None,
    });

    let n_spokes = constellation.spokes.len().max(1);
    // For 6 spokes, starting at 0 rad puts 2 horizontal spokes (Right/Left) and 4 diagonal spokes
    // aiming cleanly into the 4 spacious corners of the canvas!
    let base_angle = if n_spokes == 6 { 0.0 } else { -PI / 2.0 };

    // Track mapping from boxes -> (spoke_idx, optional leaf_idx, flat_idx)
    struct SpokeBuild {
        box_idx: usize,
        flat_idx: usize,
        leaf_builds: Vec<(usize, usize, usize)>, // (leaf_src_idx, box_idx, flat_idx)
    }
    let mut spoke_builds: Vec<SpokeBuild> = Vec::with_capacity(n_spokes);
    let mut flat_cursor = 0usize;

    for (i, spoke) in constellation.spokes.iter().enumerate() {
        let spoke_flat = flat_cursor;
        flat_cursor += 1;
        let angle = base_angle + (i as f32) * (2.0 * PI / (n_spokes as f32));
        let sw = est_w(&spoke.word, 26.0, 58.0, 0.28);
        let (sx0, sy0) = squircle(angle, rx1, ry1);
        let (sx, sy) = clamp_box(sx0, sy0, sw, spoke_h);
        let spoke_box_idx = boxes.len();
        boxes.push(NodeBox {
            x: sx,
            y: sy,
            tx: sx,
            ty: sy,
            w: sw,
            h: spoke_h,
            is_seed: false,
            parent_idx: Some(0),
        });

        let shown = spoke.leaves.len().min(max_leaves_per_spoke);
        let mut leaf_builds = Vec::with_capacity(shown);
        for (j, leaf) in spoke.leaves.iter().enumerate() {
            let leaf_flat = flat_cursor;
            flat_cursor += 1;
            if j >= shown {
                continue;
            }
            let (d_angle, rad_scale) = match shown {
                1 => (0.0f32, 1.0f32),
                2 => {
                    let s = if j == 0 { -0.27 } else { 0.27 };
                    let r = if j == 0 { 0.96 } else { 1.02 };
                    (s, r)
                }
                _ => {
                    // Alternating radial stagger breaks horizontal/vertical alignment collisions
                    let offsets = [(-0.36f32, 0.91f32), (0.0f32, 1.04f32), (0.36f32, 0.91f32)];
                    offsets[j.min(2)]
                }
            };
            let l_angle = angle + d_angle;
            let lw = est_w(&leaf.word, 22.0, 52.0, 0.26);
            let (lx0, ly0) = squircle(l_angle, rx2 * rad_scale, ry2 * rad_scale);
            let (lx, ly) = clamp_box(lx0, ly0, lw, leaf_h);
            let leaf_box_idx = boxes.len();
            boxes.push(NodeBox {
                x: lx,
                y: ly,
                tx: lx,
                ty: ly,
                w: lw,
                h: leaf_h,
                is_seed: false,
                parent_idx: Some(spoke_box_idx),
            });
            leaf_builds.push((j, leaf_box_idx, leaf_flat));
        }

        spoke_builds.push(SpokeBuild {
            box_idx: spoke_box_idx,
            flat_idx: spoke_flat,
            leaf_builds,
        });
    }

    let relax = |boxes: &mut Vec<NodeBox>, iters: usize, gap_x: f32, gap_y: f32, use_springs: bool| {
        let len = boxes.len();
        for it in 0..iters {
            // Soft anchor spring in early iterations keeps clusters legible & untangled
            if use_springs && it < (iters * 3 / 4) {
                let fade = 1.0 - (it as f32) / ((iters * 3 / 4) as f32);
                let k = 0.055 * fade;
                for b in boxes.iter_mut().skip(1) {
                    b.x += (b.tx - b.x) * k;
                    b.y += (b.ty - b.y) * k;
                }
            }

            // Pairwise exact AABB overlap push-apart
            for i in 0..len {
                for j in (i + 1)..len {
                    let dx = boxes[j].x - boxes[i].x;
                    let dy = boxes[j].y - boxes[i].y;
                    let min_dx = (boxes[i].w + boxes[j].w) * 0.5 + gap_x;
                    let min_dy = (boxes[i].h + boxes[j].h) * 0.5 + gap_y;
                    let ox = min_dx - dx.abs();
                    let oy = min_dy - dy.abs();
                    if ox > 0.0 && oy > 0.0 {
                        let (wi, wj) = if boxes[i].is_seed {
                            (0.0f32, 1.0f32)
                        } else if boxes[i].parent_idx == Some(0) && boxes[j].parent_idx != Some(0) {
                            // Spokes have stronger inertia than outer leaves
                            (0.25, 0.75)
                        } else if boxes[j].parent_idx == Some(0) && boxes[i].parent_idx != Some(0) {
                            (0.75, 0.25)
                        } else {
                            (0.5, 0.5)
                        };

                        // Prefer vertical separation slightly because word pills are much wider than tall
                        let push_y = oy <= ox * 1.15;
                        if push_y {
                            let sy = if dy.abs() > 0.01 {
                                dy.signum()
                            } else if (i + j) % 2 == 0 {
                                1.0
                            } else {
                                -1.0
                            };
                            let step = oy * 0.58;
                            boxes[i].y -= sy * step * wi;
                            boxes[j].y += sy * step * wj;
                            // Tiny horizontal nudge avoids vertical stacking deadlocks near top/bottom wall
                            let sx = if dx.abs() > 0.01 {
                                dx.signum()
                            } else if i % 2 == 0 {
                                1.0
                            } else {
                                -1.0
                            };
                            let nudge = (ox * 0.12).min(4.0);
                            boxes[i].x -= sx * nudge * wi;
                            boxes[j].x += sx * nudge * wj;
                        } else {
                            let sx = if dx.abs() > 0.01 {
                                dx.signum()
                            } else if (i + j) % 2 == 0 {
                                1.0
                            } else {
                                -1.0
                            };
                            let step = ox * 0.58;
                            boxes[i].x -= sx * step * wi;
                            boxes[j].x += sx * step * wj;
                            let sy = if dy.abs() > 0.01 {
                                dy.signum()
                            } else if j % 2 == 0 {
                                1.0
                            } else {
                                -1.0
                            };
                            let nudge = (oy * 0.12).min(3.0);
                            boxes[i].y -= sy * nudge * wi;
                            boxes[j].y += sy * nudge * wj;
                        }
                    }
                }
            }

            // Keep outer leaves slightly outside their parent spoke radially when room allows
            if use_springs && it < (iters / 2) {
                for k in 1..len {
                    if let Some(pidx) = boxes[k].parent_idx
                        && pidx > 0
                    {
                        let px = boxes[pidx].x - cx;
                        let py = boxes[pidx].y - cy;
                        let p_dist = (px * px + py * py).sqrt();
                        let lx = boxes[k].x - cx;
                        let ly = boxes[k].y - cy;
                        let l_dist = (lx * lx + ly * ly).sqrt();
                        let min_out = p_dist + 20.0;
                        if l_dist < min_out && l_dist > 1.0 {
                            let push = (min_out - l_dist) * 0.25;
                            boxes[k].x += (lx / l_dist) * push;
                            boxes[k].y += (ly / l_dist) * push;
                        }
                    }
                }
            }

            // Clamp every non-seed box cleanly inside canvas bounds
            for b in boxes.iter_mut().skip(1) {
                let (nx, ny) = clamp_box(b.x, b.y, b.w, b.h);
                b.x = nx;
                b.y = ny;
            }
        }
    };

    // Pass 1: generous breathing room with soft structure springs
    relax(&mut boxes, 80, 10.0, 8.0, true);

    let has_overlap = |boxes: &[NodeBox], tol: f32| -> bool {
        for i in 0..boxes.len() {
            for j in (i + 1)..boxes.len() {
                let ox = (boxes[i].w + boxes[j].w) * 0.5 - (boxes[j].x - boxes[i].x).abs();
                let oy = (boxes[i].h + boxes[j].h) * 0.5 - (boxes[j].y - boxes[i].y).abs();
                if ox > tol && oy > tol {
                    return true;
                }
            }
        }
        false
    };

    // Pass 2: if anything is still touching on a tighter viewport, run pure separation pass
    if has_overlap(&boxes, 0.5) {
        relax(&mut boxes, 60, 6.0, 5.0, false);
    }
    let still_overlaps = has_overlap(&boxes, 0.5);

    let spokes = spoke_builds
        .into_iter()
        .enumerate()
        .map(|(si, sb)| {
            let src = &constellation.spokes[si];
            let sbox = &boxes[sb.box_idx];
            let leaves = sb
                .leaf_builds
                .into_iter()
                .map(|(li, lbox_idx, flat_idx)| {
                    let lsrc = &src.leaves[li];
                    let lbox = &boxes[lbox_idx];
                    PositionedWordWebLeaf {
                        word: lsrc.word.clone(),
                        via: src.word.clone(),
                        gloss: lsrc.gloss_hint.clone(),
                        texture_match: lsrc.texture_match,
                        flat_idx,
                        x: lbox.x,
                        y: lbox.y,
                        w: lbox.w,
                        h: lbox.h,
                    }
                })
                .collect();
            PositionedWordWebSpoke {
                word: src.word.clone(),
                gloss: src.gloss_hint.clone(),
                texture_match: src.texture_match,
                flat_idx: sb.flat_idx,
                x: sbox.x,
                y: sbox.y,
                w: sbox.w,
                h: sbox.h,
                leaves,
            }
        })
        .collect();

    (
        WordWebLayout {
            seed_x: cx,
            seed_y: cy,
            seed_w,
            seed_h,
            rx1,
            ry1,
            rx2,
            ry2,
            spokes,
        },
        still_overlaps,
    )
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WordWebConstellation {
    pub seed: String,
    pub seed_gloss: Option<String>,
    pub spokes: Vec<WordWebSpoke>,
}

#[derive(Debug, Clone)]
pub struct LexiconStatus {
    pub installed: bool,
    pub pack: Option<String>,
    pub sense_count: usize,
    pub moby_count: usize,
    pub db_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct LexiconProgress {
    pub stage: String,
    pub detail: String,
    pub fraction: Option<f32>,
}

impl LexiconProgress {
    pub fn format_status(&self) -> String {
        if let Some(f) = self.fraction {
            let pct = (f.clamp(0.0, 1.0) * 100.0).round() as u32;
            format!("Lexicon ({}): {} ({pct}%)", self.stage, self.detail)
        } else {
            format!("Lexicon ({}): {}", self.stage, self.detail)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexiconSynonym {
    pub word: String,
    pub source: String,
    pub register_tags: Vec<String>,
    pub gloss_hint: Option<String>,
    pub ai_note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexiconSense {
    pub pos: String,
    pub gloss: String,
    pub example: Option<String>,
    pub register_tags: Vec<String>,
    pub source: String,
    pub synonyms: Vec<LexiconSynonym>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReverseLookupHit {
    pub word: String,
    pub pos: String,
    pub gloss: String,
    pub ipa: Option<String>,
    /// `"local"` for offline SQLite FTS5 match, `"semantic"` for Tier 3 meaning embeddings,
    /// `"ai-verified"` when an LLM candidate exists in `lexicon.db`, or `"ai"` for an
    /// unverified LLM candidate.
    pub source: String,
    pub ai_note: Option<String>,
}

/// Curated headword candidate selected for Tier 3 semantic embedding in `lexicon.db`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexiconEmbedCandidate {
    pub word_lower: String,
    pub word: String,
    pub pos: String,
    pub gloss: String,
    pub ipa: String,
    pub register_tags: String,
    pub source: String,
}

impl LexiconEmbedCandidate {
    /// Formats a rich, compact gloss string for semantic embedding
    /// (e.g. `"nostalgia (noun): a longing for something past"`).
    pub fn embed_text(&self) -> String {
        if self.pos.is_empty() {
            format!("{}: {}", self.word, self.gloss)
        } else {
            format!("{} ({}): {}", self.word, self.pos, self.gloss)
        }
    }
}

/// Blends Tier 1 FTS5 exact/concept hits and Tier 3 Semantic meaning hits via Reciprocal Rank
/// Fusion (RRF), deduplicating by lowercase word while promoting words matched by both layers.
pub fn merge_reverse_hits_hybrid(
    fts_hits: &[ReverseLookupHit],
    semantic_hits: &[ReverseLookupHit],
    limit: usize,
) -> Vec<ReverseLookupHit> {
    if semantic_hits.is_empty() {
        return fts_hits.iter().take(limit).cloned().collect();
    }
    if fts_hits.is_empty() {
        return semantic_hits.iter().take(limit).cloned().collect();
    }
    const K: f64 = 12.0;
    let mut scores: HashMap<String, (f64, ReverseLookupHit)> = HashMap::new();
    for (rank, hit) in fts_hits.iter().enumerate() {
        let key = hit.word.to_ascii_lowercase();
        let rrf = 1.0 / (K + (rank as f64) + 1.0);
        scores
            .entry(key)
            .and_modify(|(s, _)| *s += rrf)
            .or_insert_with(|| (rrf, hit.clone()));
    }
    for (rank, hit) in semantic_hits.iter().enumerate() {
        let key = hit.word.to_ascii_lowercase();
        let rrf = 1.15 / (K + (rank as f64) + 1.0);
        scores
            .entry(key)
            .and_modify(|(s, existing)| {
                *s += rrf;
                if existing.ai_note.is_none() && hit.ai_note.is_some() {
                    existing.ai_note = hit.ai_note.clone();
                }
            })
            .or_insert_with(|| (rrf, hit.clone()));
    }
    let mut merged: Vec<(f64, ReverseLookupHit)> = scores.into_values().collect();
    merged.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.word.cmp(&b.1.word))
    });
    merged.into_iter().take(limit).map(|(_, h)| h).collect()
}

/// Returns `true` when `raw_query` looks like a tip-of-the-tongue reverse dictionary phrase
/// (explicit `?:` / `reverse:` prefix, or 2+ words that should search definitions rather than
/// requiring an exact headword match).
pub fn is_reverse_lookup_query(raw_query: &str) -> bool {
    let trimmed = raw_query.trim();
    if trimmed.is_empty() {
        return false;
    }
    let low = trimmed.to_ascii_lowercase();
    if low.starts_with("?:") || low.starts_with("reverse:") || low.starts_with("rev:") {
        return true;
    }
    trimmed.split_whitespace().count() >= 2
}

/// Strips optional `?:` / `reverse:` / `rev:` prefix from a reverse-dictionary query.
pub fn strip_reverse_query_prefix(raw_query: &str) -> &str {
    let trimmed = raw_query.trim();
    for pref in ["?:", "reverse:", "REVERSE:", "Reverse:", "rev:", "REV:", "Rev:"] {
        if let Some(rest) = trimmed.strip_prefix(pref) {
            return rest.trim();
        }
    }
    trimmed
}

#[derive(Debug, Clone)]
pub struct LexiconEntry {
    pub query: String,
    pub word: String,
    pub ipa: Option<String>,
    pub etymology: Option<String>,
    pub glossary_note: Option<String>,
    pub senses: Vec<LexiconSense>,
    pub related_synonyms: Vec<LexiconSynonym>,
    pub tucked_colloquial: Vec<LexiconSynonym>,
    pub antonyms: Vec<String>,
}

impl LexiconEntry {
    /// Collects flat selectable synonym candidates in display order (for keyboard navigation & AI Fit).
    pub fn selectable_synonyms(&self, max_total: usize) -> Vec<LexiconSynonym> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        seen.insert(self.word.to_lowercase());
        seen.insert(self.query.to_lowercase());

        for sense in &self.senses {
            for syn in &sense.synonyms {
                if seen.insert(syn.word.to_lowercase()) {
                    out.push(syn.clone());
                    if out.len() >= max_total {
                        return out;
                    }
                }
            }
        }
        for syn in &self.related_synonyms {
            if seen.insert(syn.word.to_lowercase()) {
                out.push(syn.clone());
                if out.len() >= max_total {
                    return out;
                }
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.glossary_note.is_none()
            && self.senses.is_empty()
            && self.related_synonyms.is_empty()
            && self.tucked_colloquial.is_empty()
            && self.antonyms.is_empty()
    }
}

pub fn default_lexicon_db_path() -> Result<PathBuf> {
    let proj = ProjectDirs::from("ai", "jinr", "jinrai")
        .ok_or_else(|| anyhow!("unable to resolve user data directory"))?;
    Ok(proj.data_dir().join("lexicon.db"))
}

pub struct LexiconStore {
    conn: Connection,
    db_path: PathBuf,
}

impl LexiconStore {
    pub fn open_readonly(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Err(anyhow!("lexicon database not installed at {}", path.display()));
        }
        let conn = Connection::open(path)
            .with_context(|| format!("failed to open lexicon db {}", path.display()))?;
        let _ = conn.execute_batch(
            "PRAGMA busy_timeout = 5000; PRAGMA query_only = ON; PRAGMA temp_store = MEMORY; PRAGMA cache_size = -16000; PRAGMA mmap_size = 134217728;",
        );
        Ok(Self {
            conn,
            db_path: path.to_path_buf(),
        })
    }

    pub fn open_readwrite(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Err(anyhow!("lexicon database not installed at {}", path.display()));
        }
        let conn = Connection::open(path)
            .with_context(|| format!("failed to open lexicon db {}", path.display()))?;
        let _ = conn.execute_batch(
            "PRAGMA busy_timeout = 5000; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA temp_store = MEMORY; PRAGMA cache_size = -16000;",
        );
        Ok(Self {
            conn,
            db_path: path.to_path_buf(),
        })
    }

    pub fn create_fresh(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        let conn = Connection::open(path)
            .with_context(|| format!("failed to create lexicon db {}", path.display()))?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = OFF;
            PRAGMA synchronous = OFF;
            PRAGMA temp_store = MEMORY;
            PRAGMA cache_size = -64000;

            CREATE TABLE meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE senses (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                word TEXT NOT NULL,
                word_lower TEXT NOT NULL,
                pos TEXT NOT NULL,
                gloss TEXT NOT NULL,
                example TEXT NOT NULL DEFAULT '',
                ipa TEXT NOT NULL DEFAULT '',
                etymology TEXT NOT NULL DEFAULT '',
                register_tags TEXT NOT NULL DEFAULT '',
                source TEXT NOT NULL,
                synset_id TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE relations (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                word_lower TEXT NOT NULL,
                target TEXT NOT NULL,
                rel TEXT NOT NULL,
                register_tags TEXT NOT NULL DEFAULT '',
                source TEXT NOT NULL
            );

            CREATE TABLE moby (
                word_lower TEXT PRIMARY KEY,
                synonyms TEXT NOT NULL
            );
            "#,
        )?;
        Ok(Self {
            conn,
            db_path: path.to_path_buf(),
        })
    }

    pub fn create_indexes(&self) -> Result<()> {
        self.conn.execute_batch(
            r#"
            CREATE INDEX IF NOT EXISTS idx_senses_word ON senses(word_lower);
            CREATE INDEX IF NOT EXISTS idx_senses_synset ON senses(synset_id) WHERE synset_id != '';
            CREATE INDEX IF NOT EXISTS idx_relations_word ON relations(word_lower, rel);
            CREATE VIRTUAL TABLE IF NOT EXISTS senses_fts USING fts5(
                word,
                gloss,
                example,
                content='senses',
                content_rowid='id',
                tokenize='porter unicode61'
            );
            INSERT INTO senses_fts(senses_fts) VALUES('rebuild');
            ANALYZE;
            "#,
        )?;
        Ok(())
    }

    /// Ensures the Porter-stemmed `senses_fts` virtual table exists for instant offline Reverse
    /// Lookup (`<5 ms`). If an existing `lexicon.db` predates `senses_fts`, opens a one-time
    /// write connection to build it in place (~1 s, cached forever on disk).
    pub fn ensure_reverse_index(&self) -> bool {
        let has_fts: bool = self
            .conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'senses_fts' LIMIT 1",
                [],
                |r| r.get::<_, i64>(0),
            )
            .is_ok();
        if has_fts {
            return true;
        }
        let Ok(rw) = Connection::open(&self.db_path) else {
            return false;
        };
        let build_res = rw.execute_batch(
            r#"
            PRAGMA busy_timeout = 5000;
            PRAGMA temp_store = MEMORY;
            CREATE VIRTUAL TABLE IF NOT EXISTS senses_fts USING fts5(
                word,
                gloss,
                example,
                content='senses',
                content_rowid='id',
                tokenize='porter unicode61'
            );
            INSERT INTO senses_fts(senses_fts) VALUES('rebuild');
            "#,
        );
        build_res.is_ok()
    }

    pub fn import_oewn_reader<R: Read>(&mut self, reader: R) -> Result<usize> {
        import_oewn_xml(reader, &mut self.conn)
    }

    pub fn import_moby_reader<R: Read>(&mut self, reader: R) -> Result<usize> {
        import_moby_txt(reader, &mut self.conn)
    }

    pub fn import_kaikki_reader<R: Read>(&mut self, reader: R) -> Result<usize> {
        import_kaikki_jsonl(reader, &mut self.conn)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }

    /// Instant O(1) check whether the lexicon database has any indexed entries
    /// (avoids scanning millions of rows with `SELECT COUNT(*)`).
    pub fn is_installed(&self) -> bool {
        if self
            .conn
            .prepare_cached("SELECT 1 FROM senses LIMIT 1")
            .and_then(|mut st| st.query_row([], |_| Ok(())))
            .is_ok()
        {
            return true;
        }
        self.conn
            .prepare_cached("SELECT 1 FROM moby LIMIT 1")
            .and_then(|mut st| st.query_row([], |_| Ok(())))
            .is_ok()
    }

    pub fn status(&self) -> LexiconStatus {
        let pack = self
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'pack'", [], |r| {
                r.get::<_, String>(0)
            })
            .ok();
        let sense_count = self
            .conn
            .query_row("SELECT COUNT(*) FROM senses", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize;
        let moby_count = self
            .conn
            .query_row("SELECT COUNT(*) FROM moby", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize;
        LexiconStatus {
            installed: sense_count > 0 || moby_count > 0,
            pack,
            sense_count,
            moby_count,
            db_path: self.db_path.clone(),
        }
    }

    pub fn status_at(path: &Path) -> LexiconStatus {
        if let Ok(store) = Self::open_readonly(path) {
            store.status()
        } else {
            LexiconStatus {
                installed: false,
                pack: None,
                sense_count: 0,
                moby_count: 0,
                db_path: path.to_path_buf(),
            }
        }
    }

    /// Fast `<1ms` lookup with English lemmatization fallback, register ranking,
    /// soft-filtering of slang in Prose mode, and optional Workspace `glossary.md` lookup.
    pub fn lookup(
        &self,
        raw_word: &str,
        register: LexiconRegister,
        workspace_dir: Option<&Path>,
    ) -> LexiconEntry {
        let trimmed = raw_word.trim();
        let glossary_note =
            workspace_dir.and_then(|dir| lookup_workspace_glossary(dir, trimmed));

        if trimmed.is_empty() {
            return LexiconEntry {
                query: String::new(),
                word: String::new(),
                ipa: None,
                etymology: None,
                glossary_note,
                senses: Vec::new(),
                related_synonyms: Vec::new(),
                tucked_colloquial: Vec::new(),
                antonyms: Vec::new(),
            };
        }

        let candidates = lemmatize_candidates(trimmed);
        let resolved_lower = candidates
            .iter()
            .find(|c| self.has_word(c))
            .cloned()
            .unwrap_or_else(|| trimmed.to_lowercase());
        let glossary_note = glossary_note
            .or_else(|| workspace_dir.and_then(|dir| lookup_workspace_glossary(dir, &resolved_lower)));

        // 1. Fetch all senses (WordNet + Wiktionary)
        let mut raw_senses: Vec<(String, String, String, String, String, String, String, String, String)> =
            Vec::new();
        if let Ok(mut stmt) = self.conn.prepare_cached(
            "SELECT word, pos, gloss, example, ipa, etymology, register_tags, source, synset_id
             FROM senses
             WHERE word_lower = ?1
             LIMIT 40",
        ) && let Ok(rows) = stmt.query_map(params![&resolved_lower], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, String>(8)?,
            ))
        }) {
            for r in rows.flatten() {
                raw_senses.push(r);
            }
        }

        let mut display_word = raw_senses
            .first()
            .map(|r| r.0.clone())
            .unwrap_or_else(|| resolved_lower.clone());
        let mut ipa: Option<String> = None;
        let mut etymology: Option<String> = None;
        for row in &raw_senses {
            if ipa.is_none() && !row.4.is_empty() {
                ipa = Some(row.4.clone());
            }
            if etymology.is_none() && !row.5.is_empty() {
                etymology = Some(row.5.clone());
            }
            if row.7 == "wiktionary" && !row.0.is_empty() {
                display_word = row.0.clone();
            }
        }

        // Gather exact WordNet synset peer words
        let mut synset_peers: HashMap<String, Vec<String>> = HashMap::new();
        let synset_ids: Vec<String> = raw_senses
            .iter()
            .filter(|r| !r.8.is_empty())
            .map(|r| r.8.clone())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        if let Ok(mut stmt) = self.conn.prepare_cached(
            "SELECT DISTINCT word FROM senses WHERE synset_id = ?1 AND synset_id != '' AND word_lower != ?2 LIMIT 24",
        ) {
            for sid in synset_ids {
                if let Ok(rows) = stmt.query_map(params![&sid, &resolved_lower], |r| {
                    r.get::<_, String>(0)
                }) {
                    let peers: Vec<String> = rows.flatten().collect();
                    synset_peers.insert(sid, peers);
                }
            }
        }

        // Build ranked senses
        let mut senses: Vec<LexiconSense> = Vec::new();
        let mut tucked_colloquial: Vec<LexiconSynonym> = Vec::new();
        let mut seen_gloss: HashSet<String> = HashSet::new();

        // Sort raw senses: prefer register match, then WordNet (has exact synset peers) + Wiktionary
        raw_senses.sort_by(|a, b| {
            let ta = parse_tags(&a.6);
            let tb = parse_tags(&b.6);
            let sa = score_register(&ta, register) + if !a.8.is_empty() { 4 } else { 0 };
            let sb = score_register(&tb, register) + if !b.8.is_empty() { 4 } else { 0 };
            sb.cmp(&sa)
        });

        for (_, pos, gloss, example, _, _, reg_str, source, synset_id) in raw_senses {
            let clean_gloss = gloss.trim().to_string();
            if clean_gloss.is_empty() {
                continue;
            }
            let gloss_key = clean_gloss.to_lowercase();
            if !seen_gloss.insert(gloss_key) {
                continue;
            }
            let tags = parse_tags(&reg_str);
            let is_colloquial = has_any_tag(&tags, COLLOQUIAL_TAGS);
            let mut syns = Vec::new();
            if !synset_id.is_empty()
                && let Some(peers) = synset_peers.get(&synset_id)
            {
                let hint = truncate_gloss(&clean_gloss, 48);
                for peer in peers {
                    let item = LexiconSynonym {
                        word: peer.clone(),
                        source: "wordnet".to_string(),
                        register_tags: tags.clone(),
                        gloss_hint: Some(hint.clone()),
                        ai_note: None,
                    };
                    if is_colloquial && register != LexiconRegister::Ideation {
                        tucked_colloquial.push(item);
                    } else {
                        syns.push(item);
                    }
                }
            }
            if is_colloquial && register != LexiconRegister::Ideation && senses.len() >= 3 {
                continue;
            }
            senses.push(LexiconSense {
                pos,
                gloss: clean_gloss,
                example: if example.trim().is_empty() {
                    None
                } else {
                    Some(example)
                },
                register_tags: tags,
                source,
                synonyms: syns,
            });
            if senses.len() >= 10 {
                break;
            }
        }

        // 2. Explicit relations (Wiktionary + WordNet synonyms & antonyms)
        let mut related_synonyms: Vec<LexiconSynonym> = Vec::new();
        let mut antonyms: Vec<String> = Vec::new();
        let mut seen_syn: HashSet<String> = HashSet::new();
        seen_syn.insert(resolved_lower.clone());
        seen_syn.insert(trimmed.to_lowercase());
        for s in &senses {
            for sy in &s.synonyms {
                seen_syn.insert(sy.word.to_lowercase());
            }
        }
        let mut seen_ant: HashSet<String> = HashSet::new();

        if let Ok(mut stmt) = self.conn.prepare_cached(
            "SELECT target, rel, register_tags, source FROM relations WHERE word_lower = ?1 LIMIT 120",
        ) && let Ok(rows) = stmt.query_map(params![&resolved_lower], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        }) {
            for (target, rel, reg_str, source) in rows.flatten() {
                let t_clean = target.trim().to_string();
                if t_clean.is_empty() {
                    continue;
                }
                if rel == "ant" {
                    if seen_ant.insert(t_clean.to_lowercase()) && antonyms.len() < 16 {
                        antonyms.push(t_clean);
                    }
                    continue;
                }
                if rel == "syn" && seen_syn.insert(t_clean.to_lowercase()) {
                    let tags = parse_tags(&reg_str);
                    let item = LexiconSynonym {
                        word: t_clean,
                        source,
                        register_tags: tags.clone(),
                        gloss_hint: None,
                        ai_note: None,
                    };
                    if has_any_tag(&tags, COLLOQUIAL_TAGS) && register != LexiconRegister::Ideation
                    {
                        tucked_colloquial.push(item);
                    } else {
                        related_synonyms.push(item);
                    }
                }
            }
        }

        // 3. Moby Thesaurus II broad associative cloud
        if let Ok(mut stmt) = self
            .conn
            .prepare_cached("SELECT synonyms FROM moby WHERE word_lower = ?1")
            && let Ok(moby_line) = stmt.query_row(params![&resolved_lower], |r| r.get::<_, String>(0))
        {
            for raw in moby_line.split(',') {
                let w = raw.trim();
                if w.is_empty() || w.len() > 36 {
                    continue;
                }
                if seen_syn.insert(w.to_lowercase()) {
                    related_synonyms.push(LexiconSynonym {
                        word: w.to_string(),
                        source: "moby".to_string(),
                        register_tags: Vec::new(),
                        gloss_hint: None,
                        ai_note: None,
                    });
                    if related_synonyms.len() >= 60 {
                        break;
                    }
                }
            }
        }

        // Rank related_synonyms cleanly according to active register lens
        related_synonyms.sort_by(|a, b| {
            let sa = score_register(&a.register_tags, register)
                + if a.source == "wiktionary" { 2 } else { 0 };
            let sb = score_register(&b.register_tags, register)
                + if b.source == "wiktionary" { 2 } else { 0 };
            sb.cmp(&sa)
        });

        // Deduplicate tucked colloquial list
        let mut seen_tuck = HashSet::new();
        tucked_colloquial.retain(|s| seen_tuck.insert(s.word.to_lowercase()));
        tucked_colloquial.truncate(24);

        LexiconEntry {
            query: trimmed.to_string(),
            word: display_word,
            ipa,
            etymology,
            glossary_note,
            senses,
            related_synonyms,
            tucked_colloquial,
            antonyms,
        }
    }

    /// Tier 1 Offline Reverse Dictionary (`<5 ms`, 0 tokens): finds exact words from a
    /// natural-language description (e.g. `"the sound a frog makes"` → `croak`, `ribbit`;
    /// `"fear of heights"` → `acrophobia`) using Porter-stemmed `senses_fts` + 1-hop concept
    /// expansion + concept-coverage & headword conciseness ranking.
    pub fn reverse_lookup(
        &self,
        raw_query: &str,
        register: LexiconRegister,
        limit: usize,
    ) -> Vec<ReverseLookupHit> {
        let clean_q = strip_reverse_query_prefix(raw_query);
        if clean_q.is_empty() || limit == 0 {
            return Vec::new();
        }
        let concepts = extract_reverse_concepts(clean_q);
        if concepts.is_empty() {
            return Vec::new();
        }

        // Build expanded FTS5 OR-groups per concept (e.g. `sound` -> `(sound OR cry OR call OR utterance OR voice OR noise)`)
        let groups: Vec<Vec<String>> = concepts
            .iter()
            .map(|c| expand_reverse_concept(c))
            .collect();

        let use_fts = self.ensure_reverse_index();
        let mut raw_rows: Vec<(String, String, String, String, String, String, String, f64)> =
            Vec::new();

        if use_fts {
            // Pass 1: Strict AND across all concept groups (highest precision)
            let strict_expr = groups
                .iter()
                .map(|g| {
                    let joined = g
                        .iter()
                        .map(|t| format!("\"{}\"", t.replace('"', "")))
                        .collect::<Vec<_>>()
                        .join(" OR ");
                    format!("({joined})")
                })
                .collect::<Vec<_>>()
                .join(" AND ");
            raw_rows.extend(self.run_reverse_fts_query(&strict_expr, 120));

            // Pass 2: If strict AND returned sparse hits and there are >= 2 concepts, relax to OR
            // over the most distinctive concepts and let concept-coverage ranking pick the winners.
            if raw_rows.len() < limit && groups.len() >= 2 {
                let relaxed_expr = groups
                    .iter()
                    .flat_map(|g| g.iter().take(4))
                    .map(|t| format!("\"{}\"", t.replace('"', "")))
                    .collect::<Vec<_>>()
                    .join(" OR ");
                raw_rows.extend(self.run_reverse_fts_query(&relaxed_expr, 140));
            }
        } else {
            // Read-only filesystem fallback without `senses_fts`: scan with SQL LIKE on primary concept
            if let Some(first) = concepts.last().or_else(|| concepts.first()) {
                let pat = format!("%{first}%");
                if let Ok(mut stmt) = self.conn.prepare_cached(
                    "SELECT word, word_lower, pos, gloss, ipa, register_tags, source
                     FROM senses
                     WHERE lower(gloss) LIKE ?1
                     LIMIT 140",
                ) && let Ok(rows) = stmt.query_map(params![pat], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        0.0_f64,
                    ))
                }) {
                    for row in rows.flatten() {
                        raw_rows.push(row);
                    }
                }
            }
        }

        let query_word_set: HashSet<String> = clean_q
            .split(|c: char| !c.is_alphanumeric())
            .map(|w| w.to_ascii_lowercase())
            .filter(|w| w.len() >= 2)
            .collect();

        // Score & deduplicate by `word_lower`
        let mut best_by_word: HashMap<String, (f64, ReverseLookupHit)> = HashMap::new();
        for (word, word_lower, pos, gloss, ipa, reg_tags, source, bm25_rank) in raw_rows {
            if word_lower.is_empty() || query_word_set.contains(&word_lower) {
                continue;
            }
            let gloss_low = gloss.to_ascii_lowercase();
            let mut groups_matched = 0usize;
            for g in &groups {
                if g.iter().any(|term| gloss_contains_stem(&gloss_low, term)) {
                    groups_matched += 1;
                }
            }
            if groups_matched == 0 && groups.len() > 1 {
                continue;
            }

            let word_count = word.split_whitespace().count();
            let single_word_bonus = if word_count == 1 && !word.contains('-') {
                18.0
            } else if word_count == 1 {
                12.0
            } else if word_count == 2 {
                3.0
            } else {
                -10.0
            };
            let length_bonus = if word_count == 1 && word.len() <= 14 {
                4.0
            } else {
                0.0
            };
            let coverage_score = (groups_matched as f64) * 35.0
                + if groups_matched == groups.len() {
                    25.0
                } else {
                    0.0
                };
            let parsed_tags = parse_tags(&reg_tags);
            let reg_bonus = if has_any_tag(&parsed_tags, COLLOQUIAL_TAGS)
                && register == LexiconRegister::Prose
            {
                -12.0
            } else {
                (score_register(&parsed_tags, register) as f64) * 2.0
            };
            let source_bonus = if source == "oewn" { 3.0 } else { 0.0 };
            // FTS5 `bm25()` returns negative numbers (closer to -inf = better match)
            let bm25_bonus = (-bm25_rank).clamp(-10.0, 25.0);
            let total_score =
                coverage_score + single_word_bonus + length_bonus + reg_bonus + source_bonus + bm25_bonus;

            let hit = ReverseLookupHit {
                word,
                pos,
                gloss: gloss.trim().to_string(),
                ipa: (!ipa.trim().is_empty()).then_some(ipa),
                source: "local".to_string(),
                ai_note: None,
            };
            match best_by_word.get_mut(&word_lower) {
                Some((prev_score, prev_hit)) => {
                    if total_score > *prev_score {
                        *prev_score = total_score;
                        *prev_hit = hit;
                    }
                }
                None => {
                    best_by_word.insert(word_lower, (total_score, hit));
                }
            }
        }

        let mut ranked: Vec<(f64, ReverseLookupHit)> = best_by_word.into_values().collect();
        ranked.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.1.word.len().cmp(&b.1.word.len()))
                .then_with(|| a.1.word.cmp(&b.1.word))
        });
        ranked.into_iter().take(limit).map(|(_, h)| h).collect()
    }

    /// Lazily ensures the Tier 3 `headword_embeddings` table exists in `lexicon.db` with
    /// composite `PRIMARY KEY (word_lower, model_key)` so switching providers caches every
    /// model's vectors side-by-side without overwriting earlier indexes.
    pub fn ensure_semantic_index(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS headword_embeddings (
                word_lower TEXT NOT NULL,
                word TEXT NOT NULL,
                pos TEXT NOT NULL,
                gloss TEXT NOT NULL,
                ipa TEXT NOT NULL DEFAULT '',
                register_tags TEXT NOT NULL DEFAULT '',
                source TEXT NOT NULL DEFAULT 'wordnet',
                model_key TEXT NOT NULL,
                dim INTEGER NOT NULL,
                vec_q8 BLOB NOT NULL,
                PRIMARY KEY (word_lower, model_key)
            );
            CREATE INDEX IF NOT EXISTS idx_headword_emb_model
                ON headword_embeddings(model_key);",
        )?;
        // Zero-loss migration for DBs created with single-column `word_lower PRIMARY KEY`
        let pk_cols: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('headword_embeddings') WHERE pk > 0",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if pk_cols == 1 {
            self.conn.execute_batch(
                "BEGIN IMMEDIATE;
                 CREATE TABLE headword_embeddings_v2 (
                     word_lower TEXT NOT NULL,
                     word TEXT NOT NULL,
                     pos TEXT NOT NULL,
                     gloss TEXT NOT NULL,
                     ipa TEXT NOT NULL DEFAULT '',
                     register_tags TEXT NOT NULL DEFAULT '',
                     source TEXT NOT NULL DEFAULT 'wordnet',
                     model_key TEXT NOT NULL,
                     dim INTEGER NOT NULL,
                     vec_q8 BLOB NOT NULL,
                     PRIMARY KEY (word_lower, model_key)
                 );
                 INSERT OR REPLACE INTO headword_embeddings_v2
                     (word_lower, word, pos, gloss, ipa, register_tags, source, model_key, dim, vec_q8)
                 SELECT word_lower, word, pos, gloss, ipa, register_tags, source, model_key, dim, vec_q8
                 FROM headword_embeddings;
                 DROP TABLE headword_embeddings;
                 ALTER TABLE headword_embeddings_v2 RENAME TO headword_embeddings;
                 CREATE INDEX IF NOT EXISTS idx_headword_emb_model
                     ON headword_embeddings(model_key);
                 COMMIT;",
            )?;
        }
        Ok(())
    }

    /// Lists up to `batch_limit` curated headwords not yet embedded for `model_key`,
    /// capped at `max_total_headwords` (e.g. 12,000 expressive single/short words)
    /// prioritizing rich WordNet synset definitions.
    pub fn list_unembedded_headwords(
        &self,
        model_key: &str,
        max_total_headwords: usize,
        batch_limit: usize,
    ) -> Result<Vec<LexiconEmbedCandidate>> {
        if batch_limit == 0 || max_total_headwords == 0 || model_key.trim().is_empty() {
            return Ok(Vec::new());
        }
        self.ensure_semantic_index()?;
        let current_embedded: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM headword_embeddings WHERE model_key = ?1",
            params![model_key],
            |r| r.get(0),
        )?;
        let remaining = max_total_headwords.saturating_sub(current_embedded.max(0) as usize);
        if remaining == 0 {
            return Ok(Vec::new());
        }
        let take_n = remaining.min(batch_limit);
        let mut stmt = self.conn.prepare(
            "SELECT s.word_lower, s.word, s.pos, s.gloss, s.ipa, s.register_tags, s.source
             FROM senses s
             LEFT JOIN headword_embeddings e
               ON e.word_lower = s.word_lower AND e.model_key = ?1
             WHERE e.word_lower IS NULL
               AND length(s.word_lower) BETWEEN 3 AND 24
               AND length(s.gloss) >= 12
               AND s.word_lower NOT LIKE '% % %'
             GROUP BY s.word_lower
             ORDER BY CASE WHEN s.synset_id != '' THEN 0 ELSE 1 END,
                      CASE WHEN instr(s.word_lower, ' ') = 0 THEN 0 ELSE 1 END,
                      s.id ASC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![model_key, take_n as i64], |r| {
            Ok(LexiconEmbedCandidate {
                word_lower: r.get(0)?,
                word: r.get(1)?,
                pos: r.get(2)?,
                gloss: r.get(3)?,
                ipa: r.get(4)?,
                register_tags: r.get(5)?,
                source: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Inserts or updates a batch of Tier 3 quantized headword embeddings in `lexicon.db`.
    pub fn upsert_headword_embeddings(
        &self,
        model_key: &str,
        dim: usize,
        items: &[(LexiconEmbedCandidate, Vec<u8>)],
    ) -> Result<usize> {
        if items.is_empty() || dim == 0 || model_key.trim().is_empty() {
            return Ok(0);
        }
        self.ensure_semantic_index()?;
        self.conn.execute_batch("BEGIN IMMEDIATE;")?;
        let res = (|| -> Result<usize> {
            let mut stmt = self.conn.prepare(
                "INSERT INTO headword_embeddings
                   (word_lower, word, pos, gloss, ipa, register_tags, source, model_key, dim, vec_q8)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(word_lower, model_key) DO UPDATE SET
                   word = excluded.word,
                   pos = excluded.pos,
                   gloss = excluded.gloss,
                   ipa = excluded.ipa,
                   register_tags = excluded.register_tags,
                   source = excluded.source,
                   dim = excluded.dim,
                   vec_q8 = excluded.vec_q8",
            )?;
            let mut written = 0usize;
            for (cand, vec_q8) in items {
                stmt.execute(params![
                    cand.word_lower,
                    cand.word,
                    cand.pos,
                    cand.gloss,
                    cand.ipa,
                    cand.register_tags,
                    cand.source,
                    model_key,
                    dim as i64,
                    vec_q8
                ])?;
                written += 1;
            }
            Ok(written)
        })();
        match res {
            Ok(w) => {
                self.conn.execute_batch("COMMIT;")?;
                Ok(w)
            }
            Err(err) => {
                let _ = self.conn.execute_batch("ROLLBACK;");
                Err(err)
            }
        }
    }

    /// Returns `(embedded_for_model, available_target_count)` for Tier 3 semantic reverse lookup.
    /// Caches the static `senses` headword count per `(db_path, sense_count)` so opening `Alt+A`
    /// never repeats an expensive 180k-row `COUNT(DISTINCT)` full table scan on the UI thread.
    pub fn semantic_index_stats(&self, model_key: &str, cap: usize) -> (usize, usize) {
        static AVAIL_CACHE: std::sync::OnceLock<
            std::sync::Mutex<std::collections::HashMap<(PathBuf, i64), usize>>,
        > = std::sync::OnceLock::new();
        let sense_rows: i64 = self
            .conn
            .query_row("SELECT COALESCE(MAX(id), 0) FROM senses", [], |r| r.get(0))
            .unwrap_or(0);
        let cache = AVAIL_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
        let cache_key = (self.db_path.clone(), sense_rows);
        let total_avail = if let Ok(g) = cache.lock()
            && let Some(&cached) = g.get(&cache_key)
        {
            cached
        } else {
            let computed = self
                .conn
                .query_row(
                    "SELECT COUNT(DISTINCT word_lower) FROM senses
                     WHERE length(word_lower) BETWEEN 3 AND 24
                       AND length(gloss) >= 12
                       AND word_lower NOT LIKE '% % %'",
                    [],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                .max(0) as usize;
            if let Ok(mut g) = cache.lock() {
                g.insert(cache_key, computed);
            }
            computed
        };
        let target = total_avail.min(cap);
        if model_key.trim().is_empty() {
            return (0, target);
        }
        let table_exists: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='headword_embeddings')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !table_exists {
            return (0, target);
        }
        let embedded: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM headword_embeddings WHERE model_key = ?1",
                params![model_key],
                |r| r.get(0),
            )
            .unwrap_or(0);
        (embedded.max(0) as usize, target)
    }

    /// Clears all cached Tier 3 headword embeddings from `lexicon.db`.
    pub fn clear_semantic_index(&self) -> Result<usize> {
        let table_exists: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='headword_embeddings')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !table_exists {
            return Ok(0);
        }
        let n = self.conn.execute("DELETE FROM headword_embeddings", [])?;
        Ok(n)
    }

    /// Clears cached Tier 3 headword embeddings for a single `model_key` without disturbing
    /// other cached local models.
    pub fn clear_semantic_index_for_model(&self, model_key: &str) -> Result<usize> {
        if model_key.trim().is_empty() {
            return Ok(0);
        }
        let table_exists: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='headword_embeddings')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !table_exists {
            return Ok(0);
        }
        let n = self.conn.execute(
            "DELETE FROM headword_embeddings WHERE model_key = ?1",
            params![model_key],
        )?;
        Ok(n)
    }

    /// Returns the number of cached headword embeddings for `model_key` (cheap O(log N) count
    /// used to validate the in-memory RAM vector slab).
    pub fn semantic_embedded_count(&self, model_key: &str) -> usize {
        if model_key.trim().is_empty() {
            return 0;
        }
        let table_exists: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='headword_embeddings')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !table_exists {
            return 0;
        }
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM headword_embeddings WHERE model_key = ?1",
                params![model_key],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0)
            .max(0) as usize
    }

    /// Loads all cached headword embeddings for `model_key` in one shot to hydrate the hot
    /// contiguous RAM vector slab (`< 0.5 ms` cosine scan across 12,000 headwords).
    pub fn load_all_headword_embeddings(
        &self,
        model_key: &str,
    ) -> Result<Vec<(LexiconEmbedCandidate, Vec<u8>)>> {
        if model_key.trim().is_empty() {
            return Ok(Vec::new());
        }
        let table_exists: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='headword_embeddings')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !table_exists {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn.prepare(
            "SELECT word_lower, word, pos, gloss, ipa, register_tags, source, vec_q8
             FROM headword_embeddings
             WHERE model_key = ?1",
        )?;
        let rows = stmt.query_map(params![model_key], |r| {
            Ok((
                LexiconEmbedCandidate {
                    word_lower: r.get(0)?,
                    word: r.get(1)?,
                    pos: r.get(2)?,
                    gloss: r.get(3)?,
                    ipa: r.get(4)?,
                    register_tags: r.get(5)?,
                    source: r.get(6)?,
                },
                r.get::<_, Vec<u8>>(7)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Fetches cached `vec_q8` blobs for a specific set of `words_lower` under `model_key`.
    /// Used by Hybrid Cascade Stage 2 (`bge-small-en-v1.5`) so previously reranked headwords
    /// skip CPU transformer encoding completely.
    pub fn fetch_headword_embeddings_map(
        &self,
        model_key: &str,
        words_lower: &[String],
    ) -> Result<std::collections::HashMap<String, Vec<u8>>> {
        let mut out = std::collections::HashMap::new();
        if model_key.trim().is_empty() || words_lower.is_empty() {
            return Ok(out);
        }
        let table_exists: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='headword_embeddings')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !table_exists {
            return Ok(out);
        }
        let mut stmt = self.conn.prepare_cached(
            "SELECT vec_q8 FROM headword_embeddings WHERE word_lower = ?1 AND model_key = ?2",
        )?;
        for w in words_lower {
            if let Ok(vec_q8) = stmt.query_row(params![w, model_key], |r| r.get::<_, Vec<u8>>(0)) {
                out.insert(w.clone(), vec_q8);
            }
        }
        Ok(out)
    }

    /// Scores a candidate headword's register preference against the active `LexiconRegister`.
    pub fn register_boost_for_tags(register_tags: &str, register: LexiconRegister) -> f32 {
        let tags = parse_tags(register_tags);
        (score_register(&tags, register) as f32) * 0.004
    }

    /// Tier 3 Reverse Dictionary: scans `headword_embeddings` for `model_key` via integer cosine
    /// similarity, returning top semantic matches (`source = "semantic"`) with subtle register &
    /// conciseness preference.
    pub fn reverse_lookup_semantic(
        &self,
        query_q8: &[u8],
        model_key: &str,
        register: LexiconRegister,
        min_score: f32,
        limit: usize,
    ) -> Vec<ReverseLookupHit> {
        if query_q8.is_empty() || limit == 0 || model_key.trim().is_empty() {
            return Vec::new();
        }
        let table_exists: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='headword_embeddings')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !table_exists {
            return Vec::new();
        }
        let Ok(mut stmt) = self.conn.prepare_cached(
            "SELECT word, pos, gloss, ipa, register_tags, vec_q8
             FROM headword_embeddings
             WHERE model_key = ?1",
        ) else {
            return Vec::new();
        };
        let Ok(rows) = stmt.query_map(params![model_key], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Vec<u8>>(5)?,
            ))
        }) else {
            return Vec::new();
        };

        let mut scored: Vec<(f32, f32, ReverseLookupHit)> = Vec::new();
        for row in rows.flatten() {
            let (word, pos, gloss, ipa, reg_tags, vec_q8) = row;
            let raw_sim = crate::embeddings::cosine_similarity_q8(query_q8, &vec_q8);
            if raw_sim < min_score {
                continue;
            }
            let tags = parse_tags(&reg_tags);
            let reg_boost = (score_register(&tags, register) as f32) * 0.004;
            let single_word_boost = if !word.contains(' ') { 0.02 } else { 0.0 };
            let rank = raw_sim + reg_boost + single_word_boost;
            let pct = (raw_sim * 100.0).round().clamp(0.0, 100.0) as u32;
            scored.push((
                rank,
                raw_sim,
                ReverseLookupHit {
                    word,
                    pos,
                    gloss,
                    ipa: (!ipa.trim().is_empty()).then_some(ipa),
                    source: "semantic".to_string(),
                    ai_note: Some(format!("{pct}% meaning match")),
                },
            ));
        }
        scored.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.2.word.len().cmp(&b.2.word.len()))
        });
        scored.into_iter().take(limit).map(|(_, _, h)| h).collect()
    }

    fn run_reverse_fts_query(
        &self,
        fts_expr: &str,
        limit: usize,
    ) -> Vec<(String, String, String, String, String, String, String, f64)> {
        let mut out = Vec::new();
        let Ok(mut stmt) = self.conn.prepare_cached(
            "SELECT s.word, s.word_lower, s.pos, s.gloss, s.ipa, s.register_tags, s.source,
                    bm25(senses_fts, 0.4, 3.0, 1.0) AS rank_score
             FROM senses_fts
             JOIN senses s ON s.id = senses_fts.rowid
             WHERE senses_fts MATCH ?1
             ORDER BY rank_score
             LIMIT ?2",
        ) else {
            return out;
        };
        if let Ok(rows) = stmt.query_map(params![fts_expr, limit as i64], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, f64>(7)?,
            ))
        }) {
            for r in rows.flatten() {
                out.push(r);
            }
        }
        out
    }

    /// Cross-checks AI Reverse candidates `(word, note)` against `lexicon.db`, enriching every
    /// real dictionary headword with its verified `pos`, `gloss`, and `ipa` (`source = "ai-verified"`),
    /// while keeping modern coinages or phrases cleanly marked `source = "ai"`.
    pub fn verify_ai_reverse_candidates(
        &self,
        ai_pairs: &[(String, String)],
        register: LexiconRegister,
    ) -> Vec<ReverseLookupHit> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for (raw_word, note) in ai_pairs {
            let w = raw_word.trim();
            if w.is_empty() || !seen.insert(w.to_ascii_lowercase()) {
                continue;
            }
            let entry = self.lookup(w, register, None);
            if let Some(first_sense) = entry.senses.first() {
                out.push(ReverseLookupHit {
                    word: entry.word.clone(),
                    pos: first_sense.pos.clone(),
                    gloss: first_sense.gloss.clone(),
                    ipa: entry.ipa.clone(),
                    source: "ai-verified".to_string(),
                    ai_note: (!note.trim().is_empty()).then(|| note.trim().to_string()),
                });
            } else {
                out.push(ReverseLookupHit {
                    word: w.to_string(),
                    pos: String::new(),
                    gloss: note.trim().to_string(),
                    ipa: None,
                    source: "ai".to_string(),
                    ai_note: None,
                });
            }
        }
        out
    }

    /// Case-aware, guarded spellcheck authority backed by `lexicon.db` (`<0.02 ms` indexed).
    ///
    /// Resolves split-brain false positives where system Hunspell (e.g., `en_US-large.dic`)
    /// lacks legitimate English words that Lexicon itself serves (such as `ribbit`, `petrichor`,
    /// `sonder`), while strictly refusing to bless typos via proper-noun/acronym coincidences
    /// (e.g. `Teh` surname / `TEH` acronym never validates lowercase `teh`) or Wiktionary
    /// misspelling / eye-dialect / obsolete-spelling entries.
    pub fn is_valid_spelled_word(&self, word: &str) -> bool {
        let trimmed = word.trim();
        if trimmed.chars().count() < 2
            || trimmed.chars().any(char::is_whitespace)
            || !trimmed
                .chars()
                .all(|c| c.is_alphabetic() || c == '\'' || c == '’' || c == '-')
        {
            return false;
        }
        let normalized_buf;
        let w = if trimmed.contains('’') {
            normalized_buf = trimmed.replace('’', "'");
            normalized_buf.as_str()
        } else {
            trimmed
        };
        let low = w.to_lowercase();
        let is_all_lower = w == low;

        // Possessive `'s`: validate the base noun lemma
        if let Some(stem) = low.strip_suffix("'s")
            && stem.chars().count() >= 2
        {
            let stem_orig = &w[..w.len().saturating_sub(2)];
            return self.has_clean_spelled_lemma(stem_orig, stem, is_all_lower, Some(&["noun"]));
        }

        // 1. Direct exact/lowercase lemma hit
        if self.has_clean_spelled_lemma(w, &low, is_all_lower, None) {
            return true;
        }

        // 2. Regular English inflection fallback gated by matching POS
        //    (e.g., `ribbits` / `ribbited` / `ribbiting` -> `ribbit`, `petrichors` -> `petrichor`).
        if low.chars().count() >= 4 {
            // Plural / 3rd-person singular `-s` / `-es` / `-ies`
            if let Some(stem) = low.strip_suffix("ies")
                && stem.chars().count() >= 2
            {
                let cand = format!("{stem}y");
                if self.has_clean_spelled_lemma(&cand, &cand, true, Some(&["noun", "verb"])) {
                    return true;
                }
            }
            if let Some(stem) = low.strip_suffix("es")
                && stem.chars().count() >= 3
                && self.has_clean_spelled_lemma(stem, stem, true, Some(&["noun", "verb"]))
            {
                return true;
            }
            if let Some(stem) = low.strip_suffix('s')
                && !stem.ends_with('s')
                && stem.chars().count() >= 3
                && self.has_clean_spelled_lemma(stem, stem, true, Some(&["noun", "verb"]))
            {
                return true;
            }

            // Regular verb past / participle `-ed` (`ribbited`, `ribbitted`, `croaked`, `tried`, `liked`)
            if let Some(stem) = low.strip_suffix("ied")
                && stem.chars().count() >= 2
            {
                let cand = format!("{stem}y");
                if self.has_clean_spelled_lemma(&cand, &cand, true, Some(&["verb"])) {
                    return true;
                }
            }
            if let Some(stem) = low.strip_suffix("ed")
                && stem.chars().count() >= 3
            {
                if self.has_clean_spelled_lemma(stem, stem, true, Some(&["verb"])) {
                    return true;
                }
                let with_e = format!("{stem}e");
                if self.has_clean_spelled_lemma(&with_e, &with_e, true, Some(&["verb"])) {
                    return true;
                }
                // Doubled final consonant (`ribbitted` -> `ribbit`)
                let mut cs = stem.chars().rev();
                if let (Some(c1), Some(c2)) = (cs.next(), cs.next())
                    && c1 == c2
                {
                    let undoubled = &stem[..stem.len() - c1.len_utf8()];
                    if undoubled.chars().count() >= 3
                        && self.has_clean_spelled_lemma(
                            undoubled,
                            undoubled,
                            true,
                            Some(&["verb"]),
                        )
                    {
                        return true;
                    }
                }
            }

            // Regular verb progressive `-ing` (`ribbiting`, `ribbitting`, `liking`)
            if let Some(stem) = low.strip_suffix("ing")
                && stem.chars().count() >= 3
            {
                if self.has_clean_spelled_lemma(stem, stem, true, Some(&["verb"])) {
                    return true;
                }
                let with_e = format!("{stem}e");
                if self.has_clean_spelled_lemma(&with_e, &with_e, true, Some(&["verb"])) {
                    return true;
                }
                let mut cs = stem.chars().rev();
                if let (Some(c1), Some(c2)) = (cs.next(), cs.next())
                    && c1 == c2
                {
                    let undoubled = &stem[..stem.len() - c1.len_utf8()];
                    if undoubled.chars().count() >= 3
                        && self.has_clean_spelled_lemma(
                            undoubled,
                            undoubled,
                            true,
                            Some(&["verb"]),
                        )
                    {
                        return true;
                    }
                }
            }

            // Regular adverb `-ly` / comparative `-er` / superlative `-est` from valid adjective
            if let Some(stem) = low.strip_suffix("ly")
                && stem.chars().count() >= 3
                && self.has_clean_spelled_lemma(stem, stem, true, Some(&["adj"]))
            {
                return true;
            }
            if let Some(stem) = low.strip_suffix("er")
                && stem.chars().count() >= 3
                && self.has_clean_spelled_lemma(stem, stem, true, Some(&["adj", "verb"]))
            {
                return true;
            }
            if let Some(stem) = low.strip_suffix("est")
                && stem.chars().count() >= 3
                && self.has_clean_spelled_lemma(stem, stem, true, Some(&["adj"]))
            {
                return true;
            }
        }

        false
    }

    fn has_clean_spelled_lemma(
        &self,
        typed_word: &str,
        word_lower: &str,
        require_lowercase_lemma: bool,
        required_pos: Option<&[&str]>,
    ) -> bool {
        let Ok(mut stmt) = self.conn.prepare_cached(
            "SELECT word, pos, register_tags, gloss FROM senses WHERE word_lower = ?1 LIMIT 24",
        ) else {
            return false;
        };
        let Ok(rows) = stmt.query_map(params![word_lower], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        }) else {
            return false;
        };

        for row in rows.flatten() {
            let (row_word, pos, reg_tags, gloss) = row;
            if let Some(allowed) = required_pos
                && !allowed.iter().any(|p| p.eq_ignore_ascii_case(pos.trim()))
            {
                continue;
            }
            // Case discipline:
            // - Lowercase typed words ONLY match genuine lowercase dictionary lemmas
            //   (so `Teh` surname / `TEH` acronym never blesses lowercase `teh`).
            // - Capitalized typed words match either a lowercase lemma (sentence-initial `Ribbit`)
            //   or an exact-case non-surname/non-place proper entry (e.g., `Kafkaesque`).
            let case_ok = if require_lowercase_lemma {
                row_word == word_lower
            } else {
                row_word == word_lower || row_word == typed_word
            };
            if !case_ok {
                continue;
            }

            let tags = parse_tags(&reg_tags);
            if tags.iter().any(|t| {
                matches!(
                    t.as_str(),
                    "misspelling"
                        | "eye-dialect"
                        | "obsolete"
                        | "archaic"
                        | "dated"
                        | "nonstandard"
                )
            }) {
                continue;
            }

            let gl = gloss.trim().to_ascii_lowercase();
            let bad_gloss = gl.starts_with("misspelling of")
                || gl.starts_with("common misspelling of")
                || gl.starts_with("deliberate misspelling of")
                || gl.starts_with("eye dialect")
                || gl.starts_with("obsolete spelling of")
                || gl.starts_with("archaic spelling of")
                || gl.starts_with("nonstandard spelling of")
                || gl.starts_with("dated spelling of")
                || gl.starts_with("uncommon spelling of")
                || gl.starts_with("informal spelling of")
                || gl.starts_with("proscribed")
                || gl.starts_with("acronym of")
                || gl.starts_with("initialism of")
                || gl.starts_with("abbreviation of");
            if bad_gloss {
                continue;
            }

            // When matching a capitalized-only entry (not a lowercase common lemma),
            // never accept generic surname / place-name stubs so sentence-start typos
            // like "Teh cat" or "Hella world" stay flagged!
            if row_word != word_lower {
                let is_generic_name_stub = gl.starts_with("a surname")
                    || gl.starts_with("surname")
                    || gl.starts_with("a male given name")
                    || gl.starts_with("a female given name")
                    || gl.starts_with("a given name")
                    || gl.starts_with("any of various place names")
                    || gl.starts_with("a village")
                    || gl.starts_with("a town")
                    || gl.starts_with("a city")
                    || gl.starts_with("a river")
                    || gl.starts_with("a municipality");
                if is_generic_name_stub {
                    continue;
                }
            }

            return true;
        }
        false
    }

    /// Looks up the concise primary gloss for a word from `senses` (indexed `<0.02 ms`),
    /// used for lazy scroll-hydration of Wiktionary/Moby synonym definitions.
    pub fn lookup_primary_gloss(&self, word: &str) -> Option<String> {
        let wl = word.trim().to_lowercase();
        if wl.is_empty() {
            return None;
        }
        let raw = self
            .conn
            .query_row(
                "SELECT gloss FROM senses WHERE word_lower = ?1 LIMIT 1",
                params![&wl],
                |r| r.get::<_, String>(0),
            )
            .ok()?;
        let clean = raw.trim();
        if clean.is_empty() {
            return None;
        }
        if clean.chars().count() > 96 {
            Some(format!("{}…", clean.chars().take(96).collect::<String>()))
        } else {
            Some(clean.to_string())
        }
    }

    fn fetch_all_assoc_neighbors(&self, w: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        if let Ok(mut stmt) = self.conn.prepare_cached(
            "SELECT target FROM relations WHERE word_lower = ?1 AND rel != 'ant' LIMIT 160",
        ) && let Ok(rows) = stmt.query_map(params![w], |r| r.get::<_, String>(0))
        {
            for t in rows.flatten() {
                let tl = t.trim().to_lowercase();
                if !tl.is_empty() && tl != w && seen.insert(tl) {
                    out.push(t.trim().to_string());
                }
            }
        }
        // Read the ENTIRE Moby cluster (not truncated to A-D!) so scoring has zero A-Z bias.
        if let Ok(csv) = self.conn.query_row(
            "SELECT synonyms FROM moby WHERE word_lower = ?1",
            params![w],
            |r| r.get::<_, String>(0),
        ) {
            for tok in csv.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                let tl = tok.to_lowercase();
                if tl != w && seen.insert(tl) {
                    out.push(tok.to_string());
                }
            }
        }
        out
    }

    fn has_reciprocal_link(&self, word_lower: &str, target_lower: &str) -> bool {
        if let Ok(csv) = self.conn.query_row(
            "SELECT synonyms FROM moby WHERE word_lower = ?1",
            params![word_lower],
            |r| r.get::<_, String>(0),
        ) && csv
            .split(',')
            .any(|tok| tok.trim().eq_ignore_ascii_case(target_lower))
        {
            return true;
        }
        self.conn
            .query_row(
                "SELECT 1 FROM relations WHERE word_lower = ?1 AND lower(target) = ?2 AND rel != 'ant' LIMIT 1",
                params![word_lower, target_lower],
                |r| r.get::<_, i32>(0),
            )
            .is_ok()
    }

    fn score_web_candidate(
        &self,
        word: &str,
        parent_lower: &str,
        hop: u8,
        texture: SensoryTexture,
        shuffle_seed: u64,
    ) -> (i32, u64, Option<String>, bool) {
        let texture_keywords: &[&str] = match texture {
            SensoryTexture::All => &[],
            SensoryTexture::Visual => &[
                "light", "glow", "shadow", "color", "colour", "bright", "dark", "shimmer",
                "gleam", "pale", "vivid", "flash", "mist", "mirror", "hue", "prism", "flame",
                "glass", "radiant", "luminous", "dim", "tint", "glint", "spark", "beam",
                "luster", "lustre", "shine", "glare", "silhouette", "dusk", "gilded", "crimson",
                "amber", "silver", "golden", "translucent", "visible", "sight", "eye",
            ],
            SensoryTexture::Tactile => &[
                "rough", "smooth", "cold", "warm", "sharp", "soft", "heavy", "damp", "wet",
                "dry", "grit", "grain", "metal", "wood", "stone", "velvet", "silk", "coarse",
                "brittle", "rust", "wax", "salt", "frost", "ember", "iron", "brass", "leather",
                "touch", "feel", "surface", "texture", "crust", "slick", "crisp", "dense",
                "burn", "chill", "hard", "fragile", "woven", "tactile",
            ],
            SensoryTexture::Atmospheric => &[
                "quiet", "hush", "echo", "wind", "rain", "fog", "storm", "dusk", "dawn",
                "twilight", "silence", "murmur", "hum", "drift", "still", "hollow", "distant",
                "mist", "haunt", "somber", "sombre", "serene", "vast", "solitude", "tempest",
                "gale", "breeze", "chill", "aura", "mood", "weather", "sky", "sea", "tide",
                "night", "air", "cloud", "thunder", "whisper", "brooding",
            ],
            SensoryTexture::Archaic => &[
                "archaic", "literary", "poetic", "dated", "elevated", "obsolete", "rare",
                "ancient", "old ", "myth", "folklore", "medieval", "antique", "herald",
            ],
        };

        let wl = word.to_lowercase();
        let (gloss_hint, reg_tags) = self
            .conn
            .query_row(
                "SELECT gloss, register_tags FROM senses WHERE word_lower = ?1 LIMIT 1",
                params![&wl],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .map(|(g, t)| (Some(g), t))
            .unwrap_or((None, String::new()));

        let haystack = format!(
            "{} {} {}",
            wl,
            gloss_hint.as_deref().unwrap_or("").to_lowercase(),
            reg_tags.to_lowercase()
        );
        let mut hits = 0i32;
        for kw in texture_keywords {
            if haystack.contains(kw) {
                hits += 1;
            }
        }
        if texture == SensoryTexture::Archaic
            && LITERARY_TAGS.iter().any(|t| reg_tags.to_lowercase().contains(t))
        {
            hits += 2;
        }
        let texture_match = texture != SensoryTexture::All && hits > 0;
        let reciprocal = self.has_reciprocal_link(&wl, parent_lower);

        let mut score = if texture == SensoryTexture::All {
            if hop == 1 { 14 } else { 10 }
        } else if texture_match {
            45 + hits * 10 + if hop == 1 { 4 } else { 2 }
        } else if hop == 1 {
            6
        } else {
            3
        };
        if reciprocal {
            score += 18;
        }
        if gloss_hint.is_some() {
            score += 5;
        }
        if word.contains(' ') {
            score -= 6;
        }
        let short_gloss = gloss_hint.map(|g| {
            let clean = g.trim();
            if clean.chars().count() > 80 {
                format!("{}…", clean.chars().take(80).collect::<String>())
            } else {
                clean.to_string()
            }
        });
        let tie = word_tie_hash(&wl, shuffle_seed);
        (score, tie, short_gloss, texture_match)
    }

    /// Builds a 2D Radial Constellation (`W1`) around `seed_word`:
    /// - Scans the full associative neighborhood (zero A-Z bias!)
    /// - Picks 6 strong, diverse 1-hop spokes around the center
    /// - Attaches 2–3 distinct 2-hop lateral leaves radiating off each spoke
    /// - Uses `shuffle_seed` so pressing `Fresh leaps` samples new branches cleanly
    pub fn word_web_constellation(
        &self,
        seed_word: &str,
        texture: SensoryTexture,
        shuffle_seed: u64,
    ) -> WordWebConstellation {
        let trimmed = seed_word.trim();
        if trimmed.is_empty() {
            return WordWebConstellation::default();
        }
        let seed_lower = trimmed.to_lowercase();
        let canonical = lemmatize_candidates(&seed_lower)
            .into_iter()
            .find(|c| self.has_word(c))
            .unwrap_or_else(|| seed_lower.clone());
        let seed_gloss = self.lookup_primary_gloss(&canonical);

        let mut used: HashSet<String> = HashSet::new();
        used.insert(seed_lower);
        used.insert(canonical.clone());

        let mut hop1_raw = self.fetch_all_assoc_neighbors(&canonical);
        // Hash-sample down to at most 96 candidates across the full alphabet before scoring
        // so even 300-word Moby clusters stay <2ms with zero A-Z bias.
        if hop1_raw.len() > 96 {
            hop1_raw.sort_by_key(|w| word_tie_hash(&w.to_lowercase(), shuffle_seed));
            hop1_raw.truncate(96);
        }

        let mut hop1_scored: Vec<(i32, u64, String, Option<String>, bool)> = hop1_raw
            .into_iter()
            .filter(|w| !w.contains(' ') && w.chars().count() <= 18)
            .map(|w| {
                let (sc, tie, gl, tm) =
                    self.score_web_candidate(&w, &canonical, 1, texture, shuffle_seed);
                (sc, tie, w, gl, tm)
            })
            .collect();
        hop1_scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        let mut spokes: Vec<WordWebSpoke> = Vec::new();
        for (_, _, spoke_word, spoke_gloss, spoke_tm) in hop1_scored {
            if spokes.len() >= 6 {
                break;
            }
            let swl = spoke_word.to_lowercase();
            if !used.insert(swl.clone()) {
                continue;
            }
            let mut hop2_raw = self.fetch_all_assoc_neighbors(&swl);
            if hop2_raw.len() > 48 {
                hop2_raw.sort_by_key(|w| {
                    word_tie_hash(&w.to_lowercase(), shuffle_seed.wrapping_add(31))
                });
                hop2_raw.truncate(48);
            }
            let mut hop2_scored: Vec<(i32, u64, String, Option<String>, bool)> = hop2_raw
                .into_iter()
                .filter(|w| {
                    let wl = w.to_lowercase();
                    !used.contains(&wl) && !w.contains(' ') && w.chars().count() <= 18
                })
                .map(|w| {
                    let (sc, tie, gl, tm) = self.score_web_candidate(
                        &w,
                        &swl,
                        2,
                        texture,
                        shuffle_seed.wrapping_add(17),
                    );
                    (sc, tie, w, gl, tm)
                })
                .collect();
            hop2_scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

            let mut leaves: Vec<WordWebLeaf> = Vec::new();
            for (_, _, lw, lg, ltm) in hop2_scored {
                if leaves.len() >= 3 {
                    break;
                }
                let lwl = lw.to_lowercase();
                if used.insert(lwl) {
                    leaves.push(WordWebLeaf {
                        word: lw,
                        gloss_hint: lg,
                        texture_match: ltm,
                    });
                }
            }
            spokes.push(WordWebSpoke {
                word: spoke_word,
                gloss_hint: spoke_gloss,
                texture_match: spoke_tm,
                leaves,
            });
        }

        WordWebConstellation {
            seed: canonical,
            seed_gloss,
            spokes,
        }
    }

    /// Offline Associative Word-Web (Phase 21): walks 1-hop & lateral 2-hop concept leaps
    /// across `moby` + `relations` + `senses` in `<2 ms`, optionally filtered/boosted by
    /// [`SensoryTexture`] (`Visual`, `Tactile`, `Atmospheric`, `Archaic`), with zero A-Z bias.
    pub fn word_web(
        &self,
        seed_word: &str,
        texture: SensoryTexture,
        limit: usize,
    ) -> Vec<WordWebNode> {
        let c = self.word_web_constellation(seed_word, texture, 0);
        let mut flat: Vec<WordWebNode> = Vec::new();
        for sp in c.spokes {
            let parent = sp.word.clone();
            flat.push(WordWebNode {
                word: sp.word,
                hop: 1,
                via: None,
                gloss_hint: sp.gloss_hint,
                texture_match: sp.texture_match,
            });
            for lf in sp.leaves {
                flat.push(WordWebNode {
                    word: lf.word,
                    hop: 2,
                    via: Some(parent.clone()),
                    gloss_hint: lf.gloss_hint,
                    texture_match: lf.texture_match,
                });
            }
        }
        flat.sort_by(|a, b| {
            b.texture_match
                .cmp(&a.texture_match)
                .then_with(|| a.hop.cmp(&b.hop))
        });
        flat.truncate(limit);
        flat
    }

    /// Fast `<2 ms` fuzzy / misspelling & prefix word suggestions verified to exist in `lexicon.db`.
    /// Combines external spellchecker hints (Hunspell) with indexed B-tree range scans (`moby` + `senses`)
    /// ranked by Damerau-Levenshtein edit distance — zero full-table scans!
    pub fn suggest_words(
        &self,
        raw_query: &str,
        spell_hints: &[String],
        limit: usize,
    ) -> Vec<String> {
        let q = raw_query.trim().to_lowercase();
        if q.is_empty() || limit == 0 {
            return Vec::new();
        }
        let q_has_space = q.contains(char::is_whitespace);
        let q_chars: Vec<char> = q.chars().collect();
        let q_len = q_chars.len();
        let max_dist: usize = match q_len {
            0..=2 => 1,
            3..=4 => 2,
            5..=8 => 2,
            _ => 3,
        };

        let mut hint_set: HashSet<String> = HashSet::new();
        let mut pool: HashSet<String> = HashSet::new();

        // 1. Verify external spellchecker hints directly via O(log N) index lookup
        for h in spell_hints {
            let hl = h.trim().to_lowercase();
            if hl.is_empty() || hl == q || (!q_has_space && hl.contains(char::is_whitespace)) {
                continue;
            }
            if self.has_word(&hl) {
                hint_set.insert(hl.clone());
                pool.insert(hl);
            } else {
                for lem in lemmatize_candidates(&hl) {
                    if lem != q && self.has_word(&lem) {
                        hint_set.insert(lem.clone());
                        pool.insert(lem);
                        break;
                    }
                }
            }
        }

        // 2. Indexed prefix & stem range scans on `moby` (30k clean English roots) + `senses`
        let mut prefixes: Vec<(String, usize, bool)> = Vec::new();
        if q_len >= 2 {
            prefixes.push((q.clone(), 40, true));
        }
        if q_len >= 4 {
            let p_minus1: String = q_chars[..q_len - 1].iter().collect();
            prefixes.push((p_minus1, 60, true));
        }
        if q_len >= 3 {
            let p3: String = q_chars[..3].iter().collect();
            prefixes.push((p3, 120, true));
        }
        if q_len >= 2 {
            let p2: String = q_chars[..2].iter().collect();
            prefixes.push((p2, 200, false));
            // Catch transposed first two chars (e.g. "rseilient" / "teh")
            if q_chars[0] != q_chars[1] {
                let swapped: String = [q_chars[1], q_chars[0]].into_iter().collect();
                prefixes.push((swapped, 80, false));
            }
        }
        if q_len >= 3 {
            // Catch extra/wrong 2nd char (e.g. "lbright" -> "li"/"br", "accomodate")
            let skip2: String = [q_chars[0], q_chars[2]].into_iter().collect();
            prefixes.push((skip2, 80, false));
            let drop1: String = [q_chars[1], q_chars[2]].into_iter().collect();
            prefixes.push((drop1, 80, false));
        }

        let mut seen_pref: HashSet<String> = HashSet::new();
        for (pref, cap, also_senses) in prefixes {
            if !seen_pref.insert(pref.clone()) {
                continue;
            }
            let Some(upper) = prefix_upper_bound(&pref) else {
                continue;
            };
            if let Ok(mut stmt) = self.conn.prepare_cached(
                "SELECT word_lower FROM moby WHERE word_lower >= ?1 AND word_lower < ?2 LIMIT ?3",
            ) && let Ok(rows) = stmt.query_map(params![&pref, &upper, cap as i64], |r| {
                r.get::<_, String>(0)
            }) {
                for w in rows.flatten() {
                    if w != q && (q_has_space || !w.contains(char::is_whitespace)) {
                        pool.insert(w);
                    }
                }
            }
            if also_senses
                && let Ok(mut stmt) = self.conn.prepare_cached(
                    "SELECT DISTINCT word_lower FROM senses WHERE word_lower >= ?1 AND word_lower < ?2 LIMIT ?3",
                )
                && let Ok(rows) = stmt.query_map(params![&pref, &upper, cap as i64], |r| {
                    r.get::<_, String>(0)
                })
            {
                for w in rows.flatten() {
                    if w != q && (q_has_space || !w.contains(char::is_whitespace)) {
                        pool.insert(w);
                    }
                }
            }
        }

        // 3. Score by Damerau-Levenshtein edit distance + prefix match + spell hint
        let mut scored: Vec<(u8, usize, u8, usize, String)> = Vec::new();
        for w in pool {
            let w_len = w.chars().count();
            let is_prefix = w.starts_with(&q);
            let from_hint = hint_set.contains(&w);
            let len_diff = w_len.abs_diff(q_len);
            if !is_prefix && !from_hint && len_diff > max_dist {
                continue;
            }
            let dist = crate::spell::damerau_levenshtein(&q, &w);
            if !is_prefix && dist > max_dist && !(from_hint && dist <= max_dist + 1) {
                continue;
            }
            let tier: u8 = if dist <= 1 {
                0
            } else if is_prefix {
                1
            } else if from_hint {
                2
            } else {
                3
            };
            let hint_rank: u8 = if from_hint { 0 } else { 1 };
            scored.push((tier, dist, hint_rank, len_diff, w));
        }

        scored.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| a.3.cmp(&b.3))
                .then_with(|| a.4.cmp(&b.4))
        });

        // Re-rank top finalists preferring headwords present in Moby (rich synonyms)
        scored.truncate(limit.saturating_mul(3).max(24));
        let mut finalists: Vec<(u8, usize, u8, u8, usize, String)> = scored
            .into_iter()
            .map(|(tier, dist, hint_rank, len_diff, w)| {
                let moby_rank: u8 = if self.has_moby_word(&w) { 0 } else { 1 };
                (tier, dist, hint_rank, moby_rank, len_diff, w)
            })
            .collect();
        finalists.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| a.3.cmp(&b.3))
                .then_with(|| a.4.cmp(&b.4))
                .then_with(|| a.5.cmp(&b.5))
        });

        finalists
            .into_iter()
            .take(limit)
            .map(|(_, _, _, _, _, w)| w)
            .collect()
    }

    fn has_moby_word(&self, lower: &str) -> bool {
        self.conn
            .prepare_cached("SELECT 1 FROM moby WHERE word_lower = ?1 LIMIT 1")
            .and_then(|mut st| st.query_row(params![lower], |_| Ok(())))
            .is_ok()
    }

    fn has_word(&self, lower: &str) -> bool {
        let in_senses = self
            .conn
            .prepare_cached("SELECT 1 FROM senses WHERE word_lower = ?1 LIMIT 1")
            .and_then(|mut st| st.query_row(params![lower], |_| Ok(())))
            .is_ok();
        if in_senses {
            return true;
        }
        self.has_moby_word(lower)
    }
}

fn prefix_upper_bound(prefix: &str) -> Option<String> {
    let mut chars: Vec<char> = prefix.chars().collect();
    while let Some(last) = chars.pop() {
        if let Some(next_ch) = char::from_u32(last as u32 + 1) {
            chars.push(next_ch);
            return Some(chars.into_iter().collect());
        }
    }
    None
}

fn parse_tags(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

fn has_any_tag(tags: &[String], set: &[&str]) -> bool {
    tags.iter()
        .any(|t| set.iter().any(|k| t.eq_ignore_ascii_case(k)))
}

fn score_register(tags: &[String], register: LexiconRegister) -> i32 {
    let mut score = 0i32;
    match register {
        LexiconRegister::Prose => {
            if has_any_tag(tags, COLLOQUIAL_TAGS) {
                score -= 20;
            }
            if has_any_tag(tags, &["obsolete"]) {
                score -= 10;
            }
            if has_any_tag(tags, &["literary", "formal"]) {
                score += 4;
            }
        }
        LexiconRegister::Ideation => {
            if has_any_tag(tags, &["idiomatic", "colloquial", "slang"]) {
                score += 3;
            }
        }
        LexiconRegister::Literary => {
            if has_any_tag(tags, LITERARY_TAGS) {
                score += 12;
            }
            if has_any_tag(tags, COLLOQUIAL_TAGS) || has_any_tag(tags, &["computing", "internet"]) {
                score -= 18;
            }
        }
        LexiconRegister::Technical => {
            if has_any_tag(tags, TECHNICAL_TAGS) {
                score += 12;
            }
            if has_any_tag(tags, COLLOQUIAL_TAGS) || has_any_tag(tags, &["poetic", "archaic"]) {
                score -= 12;
            }
        }
    }
    score
}

fn truncate_gloss(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}

/// Returns candidate base forms (lowercase) for common English inflections so
/// looking up `walking`, `brighter`, `shadows`, or `cried` resolves cleanly.
pub fn lemmatize_candidates(word: &str) -> Vec<String> {
    let low = word.trim().to_lowercase();
    let mut out = vec![low.clone()];
    let mut push = |cand: String| {
        if cand.len() >= 2 && !out.contains(&cand) {
            out.push(cand);
        }
    };
    if let Some(stem) = low.strip_suffix("ies")
        && stem.len() >= 2
    {
        push(format!("{stem}y"));
    }
    if let Some(stem) = low.strip_suffix("ied")
        && stem.len() >= 2
    {
        push(format!("{stem}y"));
    }
    if let Some(stem) = low.strip_suffix("ier")
        && stem.len() >= 2
    {
        push(format!("{stem}y"));
    }
    if let Some(stem) = low.strip_suffix("iest")
        && stem.len() >= 2
    {
        push(format!("{stem}y"));
    }
    if let Some(stem) = low.strip_suffix("ing")
        && stem.len() >= 3
    {
        push(stem.to_string());
        push(format!("{stem}e"));
        let bytes = stem.as_bytes();
        if bytes.len() >= 2 && bytes[bytes.len() - 1] == bytes[bytes.len() - 2] {
            push(stem[..stem.len() - 1].to_string());
        }
    }
    if let Some(stem) = low.strip_suffix("ed")
        && stem.len() >= 2
    {
        push(stem.to_string());
        push(format!("{stem}e"));
        let bytes = stem.as_bytes();
        if bytes.len() >= 2 && bytes[bytes.len() - 1] == bytes[bytes.len() - 2] {
            push(stem[..stem.len() - 1].to_string());
        }
    }
    if let Some(stem) = low.strip_suffix("es")
        && stem.len() >= 2
    {
        push(stem.to_string());
        push(format!("{stem}e"));
    }
    if let Some(stem) = low.strip_suffix('s')
        && stem.len() >= 2
        && !low.ends_with("ss")
    {
        push(stem.to_string());
    }
    if let Some(stem) = low.strip_suffix("er")
        && stem.len() >= 2
    {
        push(stem.to_string());
        push(format!("{stem}e"));
    }
    if let Some(stem) = low.strip_suffix("est")
        && stem.len() >= 2
    {
        push(stem.to_string());
        push(format!("{stem}e"));
    }
    if let Some(stem) = low.strip_suffix("ly")
        && stem.len() >= 3
    {
        push(stem.to_string());
    }
    out
}

/// Finds the `(start_byte, end_byte, word)` span under or immediately before `cursor_byte`.
pub fn word_span_at_cursor(text: &str, cursor_byte: usize) -> Option<(usize, usize, String)> {
    if text.is_empty() {
        return None;
    }
    let mut cur = cursor_byte.min(text.len());
    while cur > 0 && !text.is_char_boundary(cur) {
        cur -= 1;
    }
    let is_word_char = |c: char| c.is_alphabetic() || c == '\'' || c == '’' || c == '-';

    // Check char at cursor first; if non-word (e.g. cursor at end of word), step back 1 char
    let at_word = text[cur..]
        .chars()
        .next()
        .map(is_word_char)
        .unwrap_or(false);
    if !at_word {
        if let Some((prev_idx, prev_ch)) = text[..cur].char_indices().next_back()
            && is_word_char(prev_ch)
        {
            cur = prev_idx;
        } else {
            return None;
        }
    }

    let mut start = cur;
    for (idx, ch) in text[..cur].char_indices().rev() {
        if is_word_char(ch) {
            start = idx;
        } else {
            break;
        }
    }
    let mut end = cur;
    for (off, ch) in text[cur..].char_indices() {
        if is_word_char(ch) {
            end = cur + off + ch.len_utf8();
        } else {
            break;
        }
    }

    // Trim outer apostrophes/hyphens (e.g. `'hello'` or `’hello’` -> `hello`)
    while start < end
        && let Some(first) = text[start..end].chars().next()
        && matches!(first, '\'' | '’' | '-')
    {
        start += first.len_utf8();
    }
    while start < end
        && let Some(last) = text[start..end].chars().next_back()
        && matches!(last, '\'' | '’' | '-')
    {
        end -= last.len_utf8();
    }
    if start >= end {
        return None;
    }
    Some((start, end, text[start..end].to_string()))
}

/// Preserves original capitalization (`Bright` -> `Luminous`, `BRIGHT` -> `LUMINOUS`) when swapping.
pub fn match_word_case(original: &str, replacement: &str) -> String {
    if original.chars().count() >= 2
        && original
            .chars()
            .filter(|c| c.is_alphabetic())
            .all(char::is_uppercase)
    {
        return replacement.to_uppercase();
    }
    if original
        .chars()
        .next()
        .map(char::is_uppercase)
        .unwrap_or(false)
    {
        let mut chars = replacement.chars();
        if let Some(first) = chars.next() {
            return format!("{}{}", first.to_uppercase(), chars.as_str());
        }
    }
    replacement.to_string()
}

/// Extracts the single sentence containing `cursor_byte` for sub-second `AI Fit` reranking.
pub fn extract_sentence_at_cursor(text: &str, cursor_byte: usize) -> String {
    let cur = cursor_byte.min(text.len());
    let before = &text[..cur];
    let after = &text[cur..];

    let start = before
        .rfind(['.', '!', '?', '\n'])
        .map(|i| i + 1)
        .unwrap_or(0);
    let end = after
        .find(['.', '!', '?', '\n'])
        .map(|i| cur + i + 1)
        .unwrap_or(text.len());

    let raw = text[start..end].trim();
    if raw.len() > 360 {
        raw.chars().take(360).collect()
    } else {
        raw.to_string()
    }
}

/// Scans a workspace's `glossary.md` or `bible/glossary.md` for a custom project definition.
pub fn lookup_workspace_glossary(workspace_dir: &Path, word: &str) -> Option<String> {
    let target = word.trim().to_lowercase();
    if target.is_empty() {
        return None;
    }
    for rel in ["glossary.md", "bible/glossary.md", "GLOSSARY.md"] {
        let p = workspace_dir.join(rel);
        let Ok(content) = std::fs::read_to_string(&p) else {
            continue;
        };
        let lines: Vec<&str> = content.lines().collect();
        for (idx, line) in lines.iter().enumerate() {
            let trimmed = line.trim();
            // Pattern 1: `- **Term**: Definition` or `**Term** — Definition`
            let stripped = trimmed
                .trim_start_matches(['-', '*', '•'])
                .trim();
            if let Some(rest) = stripped.strip_prefix("**")
                && let Some(end_bold) = rest.find("**")
            {
                let term = rest[..end_bold].trim().trim_end_matches(':').to_lowercase();
                if term == target {
                    let def = rest[end_bold + 2..]
                        .trim()
                        .trim_start_matches([':', '-', '—', '–'])
                        .trim();
                    if !def.is_empty() {
                        return Some(def.to_string());
                    }
                }
            }
            // Pattern 2: `## Term` or `### Term` followed by paragraph
            if let Some(heading) = trimmed
                .strip_prefix("### ")
                .or_else(|| trimmed.strip_prefix("## "))
                && heading.trim().to_lowercase() == target
            {
                let next = lines
                    .iter()
                    .skip(idx + 1)
                    .map(|l| l.trim())
                    .find(|l| !l.is_empty() && !l.starts_with('#'));
                if let Some(def) = next {
                    return Some(def.to_string());
                }
            }
            // Pattern 3: Markdown table `| Term | Definition |`
            if trimmed.starts_with('|') {
                let cols: Vec<&str> = trimmed
                    .trim_matches('|')
                    .split('|')
                    .map(str::trim)
                    .collect();
                if cols.len() >= 2
                    && cols[0].trim_matches('*').trim().to_lowercase() == target
                    && !cols[1].is_empty()
                    && !cols[1].chars().all(|c| c == '-' || c == ':')
                {
                    return Some(cols[1].to_string());
                }
            }
        }
    }
    None
}

/// Builds a tight (~120-token) Tier 2 AI Reverse Dictionary prompt for tip-of-the-tongue
/// descriptions (e.g. `"the sound a frog makes"` or `"nostalgia for a place never visited"`).
pub fn build_ai_reverse_prompt(
    description: &str,
    register: LexiconRegister,
    existing_hits: &[String],
) -> Vec<ChatMessage> {
    let clean = strip_reverse_query_prefix(description);
    let system = "You are a master lexicographer and reverse dictionary. Given a tip-of-the-tongue description, output 6 to 8 exact English words (or established phrases) that match best. Put the single most natural everyday word first, then evocative, literary, or precise alternatives. Output strictly one item per line in the exact format `word — concise 4-8 word definition/nuance`. No preamble, no numbering, no markdown.";
    let mut user = format!(
        "Register: {} ({})\nDescription: {}\n",
        register.label(),
        register.description(),
        clean
    );
    if !existing_hits.is_empty() {
        let list = existing_hits.iter().take(6).cloned().collect::<Vec<_>>().join(", ");
        user.push_str(&format!(
            "Offline dictionary already suggested: {list} (include the best ones plus any stronger matches it missed).\n"
        ));
    }
    user.push_str("Best matching words:");
    vec![
        ChatMessage {
            role: "system".to_string(),
            content: system.to_string(),
        },
        ChatMessage {
            role: "user".to_string(),
            content: user,
        },
    ]
}

/// Parses Tier 2 AI Reverse Dictionary `word — note` lines (stripping reasoning blocks, bullets,
/// numbering, and quotes).
pub fn parse_ai_reverse_response(raw: &str) -> Vec<(String, String)> {
    let cleaned_all = crate::output_normalizer::normalize_assistant_output(raw, "").content;
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for line in cleaned_all.lines() {
        let cleaned = line
            .trim()
            .trim_start_matches(|c: char| {
                c.is_ascii_digit() || matches!(c, '.' | ')' | '-' | '*' | '•')
            })
            .trim();
        if cleaned.is_empty() {
            continue;
        }
        let (raw_w, note) = if let Some((w, n)) = cleaned.split_once('—') {
            (w, n)
        } else if let Some((w, n)) = cleaned.split_once(" - ") {
            (w, n)
        } else if let Some((w, n)) = cleaned.split_once(" – ") {
            (w, n)
        } else if let Some((w, n)) = cleaned.split_once(':') {
            (w, n)
        } else {
            continue;
        };
        let word = raw_w
            .trim()
            .trim_matches(|c: char| matches!(c, '`' | '*' | '"' | '\'' | '(' | ')'))
            .trim()
            .to_string();
        if word.is_empty()
            || word.len() > 48
            || word.split_whitespace().count() > 4
            || !word.chars().any(char::is_alphabetic)
        {
            continue;
        }
        let key = word.to_ascii_lowercase();
        if seen.insert(key) {
            out.push((word, note.trim().to_string()));
            if out.len() >= 8 {
                break;
            }
        }
    }
    out
}

fn extract_reverse_concepts(query: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "a", "an", "the", "what", "word", "words", "for", "that", "which", "who", "whom",
        "whose", "someone", "something", "somebody", "person", "people", "thing", "things",
        "makes", "make", "made", "making", "does", "do", "doing", "is", "are", "was", "were",
        "be", "been", "being", "of", "in", "on", "at", "to", "from", "with", "by", "about",
        "into", "onto", "when", "where", "you", "your", "they", "their", "it", "its", "like",
        "very", "used", "called", "means", "meaning", "describe", "describes", "describing",
        "feeling", "having", "has", "have", "had", "or", "and", "but", "as", "not", "no",
        "one", "two", "another", "other", "between", "after", "before", "during", "over",
        "under", "through", "without", "out", "up", "down",
    ];
    let stop_set: HashSet<&'static str> = STOP.iter().copied().collect();
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for raw in query.split(|c: char| !(c.is_alphanumeric() || c == '-')) {
        let low = raw.trim_matches('-').to_ascii_lowercase();
        if low.len() < 2 || stop_set.contains(low.as_str()) {
            continue;
        }
        if seen.insert(low.clone()) {
            out.push(low);
        }
    }
    if out.is_empty() {
        for raw in query.split(|c: char| !c.is_alphanumeric()) {
            let low = raw.to_ascii_lowercase();
            if low.len() >= 2 && seen.insert(low.clone()) {
                out.push(low);
            }
        }
    }
    out
}

fn expand_reverse_concept(term: &str) -> Vec<String> {
    let mut out = vec![term.to_string()];
    let extras: &[&str] = match term {
        "sound" | "sounds" | "noise" => &["sound", "cry", "call", "utterance", "voice", "noise"],
        "smell" | "smells" | "scent" | "odor" | "odour" => {
            &["smell", "odor", "odour", "scent", "aroma", "fragrance"]
        }
        "fear" | "afraid" | "scared" | "phobia" => &["fear", "phobia", "dread", "terror", "morbid"],
        "love" | "loves" | "lover" | "loving" => &["love", "lover", "fond", "enthusiast", "passion"],
        "eat" | "eats" | "eating" => &["eat", "eating", "feed", "feeding", "consume", "devour"],
        "sleep" | "sleeping" => &["sleep", "sleeping", "slumber", "drowsy"],
        "walk" | "walking" => &["walk", "walking", "stroll", "stride", "gait"],
        "talk" | "talking" | "speak" | "speaking" => {
            &["talk", "speak", "speech", "utterance", "chatter"]
        }
        "small" | "tiny" | "little" => &["small", "tiny", "little", "miniature", "diminutive"],
        "big" | "huge" | "large" => &["large", "big", "huge", "enormous", "giant"],
        "fast" | "quick" | "rapid" => &["fast", "quick", "rapid", "swift"],
        "slow" => &["slow", "sluggish", "gradual"],
        "sad" | "sadness" => &["sad", "sorrow", "grief", "melancholy", "mourn"],
        "happy" | "happiness" => &["happy", "joy", "glad", "cheer", "delight"],
        "angry" | "anger" => &["angry", "anger", "rage", "wrath", "fury"],
        "bright" | "light" => &["bright", "light", "glow", "shine", "luminous"],
        "dark" | "darkness" => &["dark", "darkness", "shadow", "gloom", "dim"],
        "rain" | "raining" => &["rain", "rainfall", "shower", "downpour"],
        "earth" | "ground" | "soil" | "dirt" => &["earth", "soil", "ground", "land"],
        "heights" | "height" | "high" => &["height", "heights", "high", "altitude"],
        "books" | "book" => &["book", "books", "reading", "library"],
        "spiders" | "spider" => &["spider", "spiders", "arachnid"],
        "old" | "ancient" => &["old", "ancient", "aged", "archaic", "antique"],
        "kill" | "killing" => &["kill", "killing", "murder", "slaughter"],
        "group" | "collection" => &["group", "collection", "cluster", "flock", "herd"],
        _ => &[],
    };
    for &e in extras {
        if !out.iter().any(|x| x == e) {
            out.push(e.to_string());
        }
    }
    out
}

fn gloss_contains_stem(gloss_lower: &str, term: &str) -> bool {
    let stem = term
        .strip_suffix("ing")
        .or_else(|| term.strip_suffix("ed"))
        .or_else(|| term.strip_suffix("es"))
        .or_else(|| term.strip_suffix('s'))
        .filter(|s| s.len() >= 3)
        .unwrap_or(term);
    gloss_lower.contains(stem)
}

/// Builds a tiny (~150-token) prompt for Ollama to rank verified local candidates by scene tone.
pub fn build_ai_fit_prompt(
    word: &str,
    sentence: &str,
    candidates: &[String],
    register: LexiconRegister,
) -> Vec<ChatMessage> {
    let list = candidates.iter().take(35).cloned().collect::<Vec<_>>().join(", ");
    let system = "You are a precise literary editor. Given a sentence, a target word, and a list of verified dictionary synonyms, pick the 5 best replacements from ONLY that list that fit the sentence's tone and meaning. Output strictly 5 lines in the format `word — concise 4-8 word tonal note`. No preamble, no numbering, no markdown.";
    let user = format!(
        "Register: {} ({})\nSentence: {}\nTarget word: {}\nAllowed candidates: {}\nPick the top 5:",
        register.label(),
        register.description(),
        if sentence.is_empty() { word } else { sentence },
        word,
        list
    );
    vec![
        ChatMessage {
            role: "system".to_string(),
            content: system.to_string(),
        },
        ChatMessage {
            role: "user".to_string(),
            content: user,
        },
    ]
}

/// Builds a concise, local-lexicon-grounded prompt asking Ollama for tone, connotation, and
/// usage nuance on a looked-up word (and its top verified synonyms) without inventing definitions.
pub fn build_lexicon_nuance_prompt(
    entry: &LexiconEntry,
    register: LexiconRegister,
) -> Vec<ChatMessage> {
    let senses: Vec<String> = entry
        .senses
        .iter()
        .take(4)
        .map(|s| format!("({}) {}", s.pos, s.gloss))
        .collect();
    let syns: Vec<String> = entry
        .selectable_synonyms(10)
        .into_iter()
        .map(|s| s.word)
        .collect();
    let system = "You are a sharp editorial & writing coach. Given a verified local dictionary entry and its top synonyms, give a tight 3-bullet breakdown: (1) core connotation/tone, (2) when to choose 2-3 of the strongest listed synonyms instead, and (3) one crisp example sentence matching the requested register. Keep total output under 90 words. Use ONLY the provided facts—do not invent etymology.";
    let mut user = format!(
        "Word: {}\nRegister: {} ({})\n",
        entry.word,
        register.label(),
        register.description()
    );
    if let Some(ref g) = entry.glossary_note {
        user.push_str(&format!("Project Glossary: {g}\n"));
    }
    if !senses.is_empty() {
        user.push_str(&format!("Definitions:\n- {}\n", senses.join("\n- ")));
    }
    if !syns.is_empty() {
        user.push_str(&format!("Top synonyms: {}\n", syns.join(", ")));
    }
    if let Some(ref et) = entry.etymology {
        user.push_str(&format!("Etymology: {et}\n"));
    }
    vec![
        ChatMessage {
            role: "system".to_string(),
            content: system.to_string(),
        },
        ChatMessage {
            role: "user".to_string(),
            content: user,
        },
    ]
}

/// Cleans & normalizes AI nuance replies from Gemma 4, Qwen 3, DeepSeek, Claude, GPT, and Gemini
/// into crisp, render-ready Markdown for the Lexicon popover:
/// - Strips `<thought>`, `<|thought|>`, `<think>`, and `<|channel|>thought` reasoning leaks
/// - Unwraps stray outer ```` ```markdown ```` code fences
/// - Converts leading `• ` dots to Markdown `- ` bullets and ensures clean list spacing
///   so GPUI `TextView` renders crisp lists & bold/italic formatting.
pub fn normalize_lexicon_ai_markdown(raw: &str) -> String {
    let norm = crate::output_normalizer::normalize_assistant_output(raw, "");
    let mut text = norm.content.trim().to_string();
    if text.is_empty() {
        return String::new();
    }

    // Unwrap accidental outer ```markdown ... ``` or ``` ... ``` wrapper
    if let Some(first_nl) = text.find('\n') {
        let first_line = text[..first_nl].trim();
        let rest = text[first_nl + 1..].trim_end();
        if first_line.starts_with("```")
            && first_line.len() <= 16
            && rest.ends_with("```")
        {
            let inner = rest[..rest.len() - 3].trim();
            if !inner.is_empty() {
                text = inner.to_string();
            }
        }
    }

    let mut normalized_lines: Vec<String> = Vec::new();
    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            normalized_lines.push(String::new());
            continue;
        }
        let line = if let Some(rest) = trimmed.strip_prefix("• ") {
            format!("- {rest}")
        } else if let Some(rest) = trimmed.strip_prefix("•") {
            format!("- {}", rest.trim_start())
        } else {
            trimmed.to_string()
        };

        let is_list = line.starts_with("- ")
            || line.starts_with("* ")
            || (line.len() > 2
                && line.as_bytes()[0].is_ascii_digit()
                && (line[1..].starts_with(". ") || line[1..].starts_with(") ")));
        if is_list
            && let Some(prev) = normalized_lines.last()
            && !prev.is_empty()
            && !prev.starts_with("- ")
            && !prev.starts_with("* ")
            && !(prev.len() > 2
                && prev.as_bytes()[0].is_ascii_digit()
                && (prev[1..].starts_with(". ") || prev[1..].starts_with(") ")))
        {
            normalized_lines.push(String::new());
        }
        normalized_lines.push(line);
    }

    normalized_lines.join("\n").trim().to_string()
}

/// Parses Ollama's `word — note` lines, keeping ONLY words grounded in `allowed_candidates`.
pub fn parse_ai_fit_response(raw: &str, allowed_candidates: &[String]) -> Vec<(String, String)> {
    let allowed_map: HashMap<String, String> = allowed_candidates
        .iter()
        .map(|w| (w.to_lowercase(), w.clone()))
        .collect();
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for line in raw.lines() {
        let cleaned = line
            .trim()
            .trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | ')' | '-' | '*' | '•'))
            .trim();
        if cleaned.is_empty() {
            continue;
        }
        let (raw_w, note) = if let Some((w, n)) = cleaned.split_once('—') {
            (w, n)
        } else if let Some((w, n)) = cleaned.split_once(" - ") {
            (w, n)
        } else if let Some((w, n)) = cleaned.split_once(':') {
            (w, n)
        } else {
            continue;
        };
        let key = raw_w
            .trim()
            .trim_matches(|c: char| matches!(c, '`' | '*' | '"' | '\''))
            .to_lowercase();
        if let Some(canonical) = allowed_map.get(&key)
            && seen.insert(key)
        {
            out.push((canonical.clone(), note.trim().to_string()));
            if out.len() >= 5 {
                break;
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Streaming Importers (OEWN XML.gz, Moby TXT, Kaikki Wiktionary JSONL.gz)
// ---------------------------------------------------------------------------

struct ChannelReader {
    rx: std::sync::mpsc::Receiver<Vec<u8>>,
    cur: Vec<u8>,
    pos: usize,
}

impl Read for ChannelReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        while self.pos >= self.cur.len() {
            match self.rx.recv() {
                Ok(chunk) => {
                    self.cur = chunk;
                    self.pos = 0;
                }
                Err(_) => return Ok(0), // EOF
            }
        }
        let avail = &self.cur[self.pos..];
        let take = avail.len().min(buf.len());
        buf[..take].copy_from_slice(&avail[..take]);
        self.pos += take;
        Ok(take)
    }
}

async fn download_stream_to_blocking<F, R>(
    http: &reqwest::Client,
    url: &str,
    cancel: &AtomicBool,
    stage: &str,
    mut on_progress: F,
    worker: impl FnOnce(ChannelReader) -> Result<R> + Send + 'static,
) -> Result<R>
where
    F: FnMut(LexiconProgress),
    R: Send + 'static,
{
    let resp = http
        .get(url)
        .timeout(Duration::from_secs(600))
        .send()
        .await
        .with_context(|| format!("failed to fetch {url}"))?
        .error_for_status()
        .with_context(|| format!("HTTP error fetching {url}"))?;

    let total_bytes = resp.content_length();
    let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(32);
    let reader = ChannelReader {
        rx,
        cur: Vec::new(),
        pos: 0,
    };

    let join = tokio::task::spawn_blocking(move || worker(reader));

    let mut stream = resp.bytes_stream();
    let mut downloaded = 0u64;
    let mut last_pct_step = 999u64;

    while let Some(chunk_res) = stream.next().await {
        if cancel.load(Ordering::SeqCst) {
            drop(tx);
            return Err(anyhow!("Lexicon installation cancelled"));
        }
        let chunk = chunk_res.context("network error while streaming lexicon")?;
        downloaded += chunk.len() as u64;
        if tx.send(chunk.to_vec()).is_err() {
            break;
        }
        let step = downloaded / (512 * 1024); // update roughly every 512 KB
        if step != last_pct_step {
            last_pct_step = step;
            let mb = downloaded as f64 / (1024.0 * 1024.0);
            let frac = total_bytes.map(|t| (downloaded as f32 / t.max(1) as f32).clamp(0.0, 0.99));
            let detail = match total_bytes {
                Some(t) => format!("{mb:.1} / {:.1} MB", t as f64 / (1024.0 * 1024.0)),
                None => format!("{mb:.1} MB"),
            };
            on_progress(LexiconProgress {
                stage: stage.to_string(),
                detail,
                fraction: frac,
            });
        }
    }
    drop(tx);

    join.await
        .map_err(|e| anyhow!("lexicon worker panicked: {e}"))?
}

fn xml_unescape(s: &str) -> String {
    s.replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn xml_attr<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let start = line.find(&needle)? + needle.len();
    let rest = &line[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn xml_tag_text<'a>(line: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let s = line.find(&open)? + open.len();
    let e = line[s..].find(&close)?;
    Some(&line[s..s + e])
}

fn map_wn_pos(p: &str) -> &'static str {
    match p {
        "n" => "noun",
        "v" => "verb",
        "a" | "s" => "adj",
        "r" => "adv",
        _ => "other",
    }
}

/// Parses Open English WordNet WN-LMF XML directly from any `Read` stream into SQLite.
pub fn import_oewn_xml<R: Read>(reader: R, conn: &mut Connection) -> Result<usize> {
    let buf = BufReader::with_capacity(128 * 1024, reader);

    // Entry lemmas: (word, pos, synset_id) and sense_id -> word for antonym resolution
    let mut entry_senses: Vec<(String, &'static str, String)> = Vec::with_capacity(220_000);
    let mut sense_id_to_word: HashMap<String, String> = HashMap::with_capacity(220_000);
    let mut raw_antonyms: Vec<(String, String)> = Vec::new(); // (word_lower, target_sense_id)

    // Synsets: synset_id -> (pos, def, example)
    let mut synsets: HashMap<String, (&'static str, String, String)> = HashMap::with_capacity(120_000);

    let mut cur_word = String::new();
    let mut cur_pos: &'static str = "other";
    let mut cur_synset_id = String::new();
    let mut cur_synset_pos: &'static str = "other";
    let mut cur_def = String::new();
    let mut cur_ex = String::new();

    for line_res in buf.lines() {
        let line = line_res?;
        let t = line.trim();
        if t.starts_with("<Lemma ") {
            cur_word = xml_attr(t, "writtenForm")
                .map(xml_unescape)
                .unwrap_or_default();
            cur_pos = xml_attr(t, "partOfSpeech").map(map_wn_pos).unwrap_or("other");
        } else if t.starts_with("<Sense ") {
            if let (Some(sid), Some(synset)) = (xml_attr(t, "id"), xml_attr(t, "synset"))
                && !cur_word.is_empty()
            {
                sense_id_to_word.insert(sid.to_string(), cur_word.clone());
                entry_senses.push((cur_word.clone(), cur_pos, synset.to_string()));
            }
        } else if t.starts_with("<SenseRelation ")
            && xml_attr(t, "relType") == Some("antonym")
            && let Some(target_sid) = xml_attr(t, "target")
            && !cur_word.is_empty()
        {
            raw_antonyms.push((cur_word.to_lowercase(), target_sid.to_string()));
        } else if t.starts_with("<Synset ") {
            cur_synset_id = xml_attr(t, "id").unwrap_or_default().to_string();
            cur_synset_pos = xml_attr(t, "partOfSpeech").map(map_wn_pos).unwrap_or("other");
            cur_def.clear();
            cur_ex.clear();
        } else if !cur_synset_id.is_empty() && t.starts_with("<Definition>") {
            if let Some(d) = xml_tag_text(t, "Definition") {
                cur_def = xml_unescape(d);
            }
        } else if !cur_synset_id.is_empty() && cur_ex.is_empty() && t.starts_with("<Example>") {
            if let Some(e) = xml_tag_text(t, "Example") {
                cur_ex = xml_unescape(e);
            }
        } else if t == "</Synset>" && !cur_synset_id.is_empty() {
            if !cur_def.is_empty() {
                synsets.insert(
                    std::mem::take(&mut cur_synset_id),
                    (
                        cur_synset_pos,
                        std::mem::take(&mut cur_def),
                        std::mem::take(&mut cur_ex),
                    ),
                );
            } else {
                cur_synset_id.clear();
            }
        }
    }

    let tx = conn.transaction()?;
    let mut inserted = 0usize;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO senses (word, word_lower, pos, gloss, example, ipa, etymology, register_tags, source, synset_id)
             VALUES (?1, ?2, ?3, ?4, ?5, '', '', '', 'wordnet', ?6)",
        )?;
        for (word, pos, synset_id) in entry_senses {
            if let Some((spos, def, ex)) = synsets.get(&synset_id) {
                let final_pos = if pos == "other" { *spos } else { pos };
                stmt.execute(params![
                    word,
                    word.to_lowercase(),
                    final_pos,
                    def,
                    ex,
                    synset_id
                ])?;
                inserted += 1;
            }
        }
    }
    {
        let mut stmt = tx.prepare(
            "INSERT INTO relations (word_lower, target, rel, register_tags, source)
             VALUES (?1, ?2, 'ant', '', 'wordnet')",
        )?;
        for (wl, target_sid) in raw_antonyms {
            if let Some(target_word) = sense_id_to_word.get(&target_sid) {
                stmt.execute(params![wl, target_word])?;
            }
        }
    }
    tx.commit()?;
    Ok(inserted)
}

/// Parses Moby Thesaurus II CSV (`root,syn1,syn2,...`) directly into SQLite.
pub fn import_moby_txt<R: Read>(reader: R, conn: &mut Connection) -> Result<usize> {
    let buf = BufReader::with_capacity(128 * 1024, reader);
    let tx = conn.transaction()?;
    let mut count = 0usize;
    {
        let mut stmt = tx.prepare("INSERT OR REPLACE INTO moby (word_lower, synonyms) VALUES (?1, ?2)")?;
        for line_res in buf.lines() {
            let line = line_res?;
            let Some((root, rest)) = line.split_once(',') else {
                continue;
            };
            let root_clean = root.trim().to_lowercase();
            let syns = rest.trim();
            if root_clean.is_empty() || syns.is_empty() {
                continue;
            }
            stmt.execute(params![root_clean, syns])?;
            count += 1;
        }
    }
    tx.commit()?;
    Ok(count)
}

fn clean_etymology(raw: &str) -> String {
    // Kaikki sometimes prepends a verbose multi-line "Etymology tree\n..." block; skip straight to prose.
    let paragraphs: Vec<&str> = raw
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty() && !p.starts_with("Etymology tree"))
        .collect();
    let chosen = paragraphs.first().copied().unwrap_or(raw).trim();
    let single: String = chosen.split_whitespace().collect::<Vec<_>>().join(" ");
    if single.chars().count() > 220 {
        let mut s: String = single.chars().take(220).collect();
        s.push('…');
        s
    } else {
        single
    }
}

fn extract_register_tags(raw_tags: Option<&Value>) -> Vec<String> {
    const KEEP: &[&str] = &[
        "slang",
        "colloquial",
        "informal",
        "vulgar",
        "internet",
        "texting",
        "literary",
        "poetic",
        "archaic",
        "obsolete",
        "dated",
        "formal",
        "idiomatic",
        "technical",
        "computing",
        "science",
        "mathematics",
        "medicine",
        "law",
        "engineering",
        "US",
        "UK",
    ];
    let Some(arr) = raw_tags.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for v in arr {
        if let Some(t) = v.as_str()
            && let Some(&k) = KEEP.iter().find(|k| k.eq_ignore_ascii_case(t))
            && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(k))
        {
            out.push(k.to_string());
        }
    }
    out
}

/// Streams Kaikki English Wiktionary JSONL directly into SQLite (filters boilerplate form-of entries).
pub fn import_kaikki_jsonl<R: Read>(reader: R, conn: &mut Connection) -> Result<usize> {
    let buf = BufReader::with_capacity(256 * 1024, reader);
    let mut inserted = 0usize;
    let mut tx = conn.transaction()?;

    for (line_idx, line_res) in buf.lines().enumerate() {
        let line = line_res?;
        if line.is_empty() {
            continue;
        }
        // Commit in batches of 25k entries to keep memory flat
        if line_idx > 0 && line_idx % 25_000 == 0 {
            tx.commit()?;
            tx = conn.transaction()?;
        }

        let Ok(val) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(word) = val.get("word").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if word.is_empty() || word.len() > 48 {
            continue;
        }
        let pos_raw = val.get("pos").and_then(Value::as_str).unwrap_or("other");
        let pos = match pos_raw {
            "noun" | "name" => "noun",
            "verb" => "verb",
            "adj" => "adj",
            "adv" => "adv",
            "intj" => "interj",
            "prep" => "prep",
            "conj" => "conj",
            "pron" => "pron",
            "phrase" | "proverb" => "phrase",
            _ => continue, // skip affixes, characters, symbols, contractions
        };

        let ipa = val
            .get("sounds")
            .and_then(Value::as_array)
            .and_then(|arr| {
                // Prefer US/GA IPA if tagged, else first IPA
                arr.iter()
                    .find(|s| {
                        s.get("ipa").is_some()
                            && s.get("tags")
                                .and_then(Value::as_array)
                                .map(|ts| ts.iter().any(|t| t.as_str() == Some("US") || t.as_str() == Some("General-American")))
                                .unwrap_or(false)
                    })
                    .or_else(|| arr.iter().find(|s| s.get("ipa").is_some()))
                    .and_then(|s| s.get("ipa"))
                    .and_then(Value::as_str)
            })
            .unwrap_or("")
            .to_string();

        let etym = val
            .get("etymology_text")
            .and_then(Value::as_str)
            .map(clean_etymology)
            .unwrap_or_default();

        let word_lower = word.to_lowercase();
        let mut added_for_word = 0usize;

        if let Some(senses) = val.get("senses").and_then(Value::as_array) {
            let mut sense_stmt = tx.prepare_cached(
                "INSERT INTO senses (word, word_lower, pos, gloss, example, ipa, etymology, register_tags, source, synset_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'wiktionary', '')",
            )?;
            let mut rel_stmt = tx.prepare_cached(
                "INSERT INTO relations (word_lower, target, rel, register_tags, source)
                 VALUES (?1, ?2, ?3, ?4, 'wiktionary')",
            )?;

            for s in senses {
                // Skip inflection-only boilerplate (`form-of`, `alt-of`) to keep DB fast & clean
                if let Some(tags) = s.get("tags").and_then(Value::as_array)
                    && tags.iter().any(|t| matches!(t.as_str(), Some("form-of" | "alt-of")))
                {
                    continue;
                }
                let Some(gloss) = s
                    .get("glosses")
                    .and_then(Value::as_array)
                    .and_then(|g| g.first())
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|g| !g.is_empty())
                else {
                    continue;
                };

                let reg_tags = extract_register_tags(s.get("tags")).join(",");
                let example = s
                    .get("examples")
                    .and_then(Value::as_array)
                    .and_then(|es| es.first())
                    .and_then(|e| e.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();

                let store_ipa = if added_for_word == 0 { ipa.as_str() } else { "" };
                let store_etym = if added_for_word == 0 { etym.as_str() } else { "" };
                sense_stmt.execute(params![
                    word,
                    &word_lower,
                    pos,
                    gloss,
                    example,
                    store_ipa,
                    store_etym,
                    &reg_tags,
                ])?;
                inserted += 1;
                added_for_word += 1;

                if let Some(syns) = s.get("synonyms").and_then(Value::as_array) {
                    for sy in syns.iter().take(12) {
                        if let Some(w) = sy.get("word").and_then(Value::as_str).map(str::trim)
                            && !w.is_empty()
                            && w.len() <= 40
                        {
                            let sy_tags = extract_register_tags(sy.get("tags"));
                            let merged = if sy_tags.is_empty() {
                                reg_tags.clone()
                            } else {
                                sy_tags.join(",")
                            };
                            rel_stmt.execute(params![&word_lower, w, "syn", merged])?;
                        }
                    }
                }
                if let Some(ants) = s.get("antonyms").and_then(Value::as_array) {
                    for an in ants.iter().take(8) {
                        if let Some(w) = an.get("word").and_then(Value::as_str).map(str::trim)
                            && !w.is_empty()
                            && w.len() <= 40
                        {
                            rel_stmt.execute(params![&word_lower, w, "ant", ""])?;
                        }
                    }
                }

                if added_for_word >= 6 {
                    break;
                }
            }
        }

        // Top-level synonyms / antonyms
        if added_for_word > 0 {
            let mut rel_stmt = tx.prepare_cached(
                "INSERT INTO relations (word_lower, target, rel, register_tags, source)
                 VALUES (?1, ?2, ?3, ?4, 'wiktionary')",
            )?;
            if let Some(syns) = val.get("synonyms").and_then(Value::as_array) {
                for sy in syns.iter().take(16) {
                    if let Some(w) = sy.get("word").and_then(Value::as_str).map(str::trim)
                        && !w.is_empty()
                        && w.len() <= 40
                    {
                        let tags = extract_register_tags(sy.get("tags")).join(",");
                        rel_stmt.execute(params![&word_lower, w, "syn", tags])?;
                    }
                }
            }
            if let Some(ants) = val.get("antonyms").and_then(Value::as_array) {
                for an in ants.iter().take(10) {
                    if let Some(w) = an.get("word").and_then(Value::as_str).map(str::trim)
                        && !w.is_empty()
                        && w.len() <= 40
                    {
                        rel_stmt.execute(params![&word_lower, w, "ant", ""])?;
                    }
                }
            }
        }
    }

    tx.commit()?;
    Ok(inserted)
}

/// Downloads and builds `~/.local/share/jinrai/lexicon.db` atomically (Core or Full pack).
/// TLS and CA certificate configuration for downloading lexicon packs.
#[derive(Debug, Clone, Default)]
pub struct LexiconInstallOptions {
    /// Bypass TLS certificate verification (explicit opt-in via `--insecure`,
    /// `JINRAI_INSECURE_TLS=1`, or the UI force-override button when behind a corporate proxy
    /// or custom CA store).
    pub insecure_tls: bool,
    /// Optional path to a PEM root CA bundle (auto-detected from `JINRAI_CA_BUNDLE` or
    /// `SSL_CERT_FILE`).
    pub ca_bundle_path: Option<PathBuf>,
}

impl LexiconInstallOptions {
    /// Builds options from `JINRAI_INSECURE_TLS` (`1`/`true`/`yes`) and
    /// `JINRAI_CA_BUNDLE` / `SSL_CERT_FILE`, merged with an explicit `force_insecure` flag.
    pub fn from_env(force_insecure: bool) -> Self {
        let env_insecure = std::env::var("JINRAI_INSECURE_TLS")
            .ok()
            .map(|v| {
                matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "on"
                )
            })
            .unwrap_or(false);
        let ca_bundle_path = std::env::var("JINRAI_CA_BUNDLE")
            .ok()
            .or_else(|| std::env::var("SSL_CERT_FILE").ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        Self {
            insecure_tls: force_insecure || env_insecure,
            ca_bundle_path,
        }
    }
}

/// Returns `true` when an install error string looks like a TLS / certificate verification failure.
pub fn is_tls_cert_error(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    [
        "certificate",
        "unknownissuer",
        "unknown issuer",
        "invalidpeer",
        "invalid peer",
        "self signed",
        "self-signed",
        "cert verify",
        "verify failed",
        "x509",
        "webpki",
        "tls handshake",
        "ssl error",
        "native certs",
    ]
    .iter()
    .any(|needle| low.contains(needle))
}

fn build_lexicon_http_client(opts: &LexiconInstallOptions) -> Result<reqwest::Client> {
    let mut builder = reqwest::Client::builder()
        .user_agent(concat!("Jinrai/", env!("CARGO_PKG_VERSION"), " (local lexicon installer)"));
    if let Some(ref ca_path) = opts.ca_bundle_path {
        let pem = std::fs::read(ca_path)
            .with_context(|| format!("failed to read CA bundle at {}", ca_path.display()))?;
        let certs = reqwest::Certificate::from_pem_bundle(&pem)
            .or_else(|_| reqwest::Certificate::from_pem(&pem).map(|c| vec![c]))
            .with_context(|| format!("failed to parse PEM certificates in {}", ca_path.display()))?;
        for cert in certs {
            builder = builder.add_root_certificate(cert);
        }
    }
    if opts.insecure_tls {
        builder = builder.danger_accept_invalid_certs(true);
    }
    builder.build().context("failed to build HTTP client")
}

pub async fn install_lexicon<F>(
    db_path: &Path,
    pack: LexiconPack,
    cancel: &AtomicBool,
    on_progress: F,
) -> Result<LexiconStatus>
where
    F: FnMut(LexiconProgress),
{
    let opts = LexiconInstallOptions::from_env(false);
    install_lexicon_with_options(db_path, pack, &opts, cancel, on_progress).await
}

/// Formats a raw lexicon download/TLS/parse error into calm, user-facing prose for the GUI.
pub fn sanitize_lexicon_error_for_ui(raw: &str) -> String {
    let low = raw.to_ascii_lowercase();
    if low.contains("cancelled") {
        "Download cancelled.".to_string()
    } else if is_tls_cert_error(raw) {
        "Could not verify the HTTPS certificate (common behind a VPN or corporate proxy). Click 'Retry (Skip TLS)' to download anyway.".to_string()
    } else if low.contains("dns error") || low.contains("failed to lookup") || low.contains("connection refused") {
        "Could not reach the dictionary server. Check your internet connection and click Retry.".to_string()
    } else if low.contains("timed out") {
        "Dictionary download timed out. Click Retry to try again.".to_string()
    } else {
        format!("Dictionary download failed: {}", raw.lines().next().unwrap_or(raw).trim())
    }
}

fn replace_db_file_atomically(tmp_path: &Path, db_path: &Path) -> Result<()> {
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::rename(tmp_path, db_path) {
        Ok(()) => Ok(()),
        Err(first_err) => {
            // On Windows, `rename` fails with AlreadyExists when replacing an existing file.
            if db_path.exists() {
                let _ = std::fs::remove_file(db_path);
                std::fs::rename(tmp_path, db_path).with_context(|| {
                    format!(
                        "failed to move lexicon db into {} (initial error: {first_err})",
                        db_path.display()
                    )
                })
            } else {
                Err(first_err).with_context(|| {
                    format!("failed to move lexicon db into {}", db_path.display())
                })
            }
        }
    }
}

/// Attempts the fast pre-built `.db.gz` Core Lexicon mirror (single verified SQLite download),
/// returning `Ok(Some(status))` on success or `Ok(None)` so caller seamlessly falls back to upstream.
async fn try_install_prebuilt_core_lexicon<F>(
    http: &reqwest::Client,
    db_path: &Path,
    tmp_path: &Path,
    cancel: &AtomicBool,
    on_progress: &mut F,
) -> Option<LexiconStatus>
where
    F: FnMut(LexiconProgress),
{
    let mirror_url = std::env::var("JINRAI_LEXICON_MIRROR_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| JINRAI_LEXICON_CORE_GZ_URL.to_string());

    on_progress(LexiconProgress {
        stage: "Fast Pack".to_string(),
        detail: "Checking pre-built offline dictionary pack…".to_string(),
        fraction: Some(0.05),
    });

    let resp = http
        .get(&mirror_url)
        .timeout(Duration::from_secs(25))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }

    let total = resp.content_length();
    let mut stream = resp.bytes_stream();
    let mut gz_bytes: Vec<u8> = Vec::with_capacity(total.unwrap_or(8 * 1024 * 1024) as usize);
    let mut last_tick = std::time::Instant::now();
    while let Some(chunk_res) = stream.next().await {
        if cancel.load(Ordering::SeqCst) {
            return None;
        }
        let chunk = chunk_res.ok()?;
        gz_bytes.extend_from_slice(&chunk);
        if last_tick.elapsed() >= Duration::from_millis(120) {
            last_tick = std::time::Instant::now();
            let mb = gz_bytes.len() as f64 / (1024.0 * 1024.0);
            let frac = total.map(|t| (gz_bytes.len() as f64 / t.max(1) as f64).clamp(0.0, 1.0) as f32);
            on_progress(LexiconProgress {
                stage: "Fast Pack".to_string(),
                detail: format!("Downloading pre-built dictionary ({mb:.1} MB)…"),
                fraction: frac,
            });
        }
    }

    let tmp_unpack = tmp_path.to_path_buf();
    let unpacked_ok = tokio::task::spawn_blocking(move || -> Result<()> {
        let mut decoder = GzDecoder::new(&gz_bytes[..]);
        let mut out_file = std::fs::File::create(&tmp_unpack)?;
        std::io::copy(&mut decoder, &mut out_file)?;
        // Verify SQLite header magic bytes before accepting
        let mut magic = [0u8; 16];
        let mut f = std::fs::File::open(&tmp_unpack)?;
        f.read_exact(&mut magic)?;
        if &magic != b"SQLite format 3\0" {
            return Err(anyhow!("downloaded lexicon pack is not a valid SQLite database"));
        }
        Ok(())
    })
    .await
    .ok()?
    .is_ok();

    if !unpacked_ok {
        let _ = std::fs::remove_file(tmp_path);
        return None;
    }

    if let Ok(store) = LexiconStore::open_readonly(tmp_path) {
        // Ensure pre-built Core packs ship with Porter-stemmed `senses_fts` ready immediately
        // so Reverse Lookup is `<5 ms` on the very first query with zero lazy-rebuild pause.
        let _ = store.ensure_reverse_index();
        let st = store.status();
        drop(store);
        if st.installed && st.sense_count >= 10_000 {
            if replace_db_file_atomically(tmp_path, db_path).is_ok() {
                return Some(LexiconStatus {
                    db_path: db_path.to_path_buf(),
                    ..st
                });
            }
        }
    }
    let _ = std::fs::remove_file(tmp_path);
    None
}

pub async fn install_lexicon_with_options<F>(
    db_path: &Path,
    pack: LexiconPack,
    opts: &LexiconInstallOptions,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<LexiconStatus>
where
    F: FnMut(LexiconProgress),
{
    let tmp_path = db_path.with_extension("db.tmp");
    let http = build_lexicon_http_client(opts)?;

    // Fast-path: try pre-built compressed Core SQLite pack first (falls back cleanly to live upstream)
    if pack == LexiconPack::Core
        && let Some(status) = try_install_prebuilt_core_lexicon(
            &http,
            db_path,
            &tmp_path,
            cancel,
            &mut on_progress,
        )
        .await
    {
        return Ok(status);
    }

    let store = LexiconStore::create_fresh(&tmp_path)?;
    drop(store);

    // 1. Open English WordNet (.xml.gz)
    on_progress(LexiconProgress {
        stage: "WordNet".to_string(),
        detail: "Downloading Open English WordNet…".to_string(),
        fraction: Some(0.0),
    });
    let tmp1 = tmp_path.clone();
    let oewn_res = download_stream_to_blocking(
        &http,
        OEWN_XML_GZ_URL,
        cancel,
        "WordNet",
        |p| on_progress(p),
        move |reader| {
            let mut conn = Connection::open(&tmp1)?;
            let _ = conn.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;");
            import_oewn_xml(GzDecoder::new(reader), &mut conn)
        },
    )
    .await;

    let _wn_count = match oewn_res {
        Ok(n) => n,
        Err(_) if !cancel.load(Ordering::SeqCst) => {
            let tmp1b = tmp_path.clone();
            download_stream_to_blocking(
                &http,
                OEWN_FALLBACK_XML_GZ_URL,
                cancel,
                "WordNet",
                |p| on_progress(p),
                move |reader| {
                    let mut conn = Connection::open(&tmp1b)?;
                    let _ = conn.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;");
                    import_oewn_xml(GzDecoder::new(reader), &mut conn)
                },
            )
            .await?
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(e);
        }
    };

    if cancel.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(anyhow!("Lexicon installation cancelled"));
    }

    // 2. Moby Thesaurus II
    on_progress(LexiconProgress {
        stage: "Moby".to_string(),
        detail: "Downloading Moby Thesaurus II…".to_string(),
        fraction: Some(0.0),
    });
    let tmp2 = tmp_path.clone();
    if let Err(e) = download_stream_to_blocking(
        &http,
        MOBY_THESAURUS_URL,
        cancel,
        "Moby",
        |p| on_progress(p),
        move |reader| {
            let mut conn = Connection::open(&tmp2)?;
            let _ = conn.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;");
            import_moby_txt(reader, &mut conn)
        },
    )
    .await
    {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }

    // 3. Optional Full pack: streamed English Wiktionary (Kaikki)
    if pack == LexiconPack::Full {
        if cancel.load(Ordering::SeqCst) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(anyhow!("Lexicon installation cancelled"));
        }
        on_progress(LexiconProgress {
            stage: "Wiktionary".to_string(),
            detail: "Streaming English Wiktionary…".to_string(),
            fraction: Some(0.0),
        });
        let tmp3 = tmp_path.clone();
        if let Err(e) = download_stream_to_blocking(
            &http,
            KAIKKI_EN_JSONL_GZ_URL,
            cancel,
            "Wiktionary",
            |p| on_progress(p),
            move |reader| {
                let mut conn = Connection::open(&tmp3)?;
                let _ = conn.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;");
                import_kaikki_jsonl(GzDecoder::new(reader), &mut conn)
            },
        )
        .await
        {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(e);
        }
    }

    // 4. Build indexes + metadata + atomic swap
    on_progress(LexiconProgress {
        stage: "Indexing".to_string(),
        detail: "Building SQLite indexes…".to_string(),
        fraction: Some(0.95),
    });
    let tmp_idx = tmp_path.clone();
    let pack_str = pack.as_str().to_string();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let store = LexiconStore {
            conn: Connection::open(&tmp_idx)?,
            db_path: tmp_idx,
        };
        store.create_indexes()?;
        store.set_meta("pack", &pack_str)?;
        store.set_meta("installed_at", &chrono::Utc::now().to_rfc3339())?;
        Ok(())
    })
    .await
    .map_err(|e| anyhow!("index build panicked: {e}"))??;

    replace_db_file_atomically(&tmp_path, db_path)?;

    let status = LexiconStore::status_at(db_path);
    on_progress(LexiconProgress {
        stage: "Ready".to_string(),
        detail: format!(
            "{} pack installed ({} senses, {} thesaurus roots)",
            pack.as_str(),
            status.sense_count,
            status.moby_count
        ),
        fraction: Some(1.0),
    });
    Ok(status)
}

/// Fast deterministic hash tie-breaker (FNV-1a + SplitMix64) so Word-Web never defaults
/// to arbitrary A–Z alphabetical ordering.
fn word_tie_hash(word: &str, seed: u64) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    for b in word.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn imports_wordnet_moby_wiktionary_and_applies_register_lenses() {
        let dir = TempDir::new().unwrap();
        let db = dir.path().join("lexicon.db");
        let mut store = LexiconStore::create_fresh(&db).unwrap();

        let wn_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<LexicalResource>
  <Lexicon id="oewn">
    <LexicalEntry id="oewn-bright-a">
      <Lemma writtenForm="bright" partOfSpeech="a"/>
      <Sense id="s-bright-1" synset="syn-1">
        <SenseRelation relType="antonym" target="s-dim-1"/>
      </Sense>
      <Sense id="s-bright-2" synset="syn-2"/>
    </LexicalEntry>
    <LexicalEntry id="oewn-luminous-a">
      <Lemma writtenForm="luminous" partOfSpeech="a"/>
      <Sense id="s-lum-1" synset="syn-1"/>
    </LexicalEntry>
    <LexicalEntry id="oewn-astute-a">
      <Lemma writtenForm="astute" partOfSpeech="a"/>
      <Sense id="s-ast-2" synset="syn-2"/>
    </LexicalEntry>
    <LexicalEntry id="oewn-dim-a">
      <Lemma writtenForm="dim" partOfSpeech="a"/>
      <Sense id="s-dim-1" synset="syn-dim"/>
    </LexicalEntry>
    <Synset id="syn-1" partOfSpeech="a">
      <Definition>emitting or reflecting abundant light</Definition>
      <Example>a bright star overhead</Example>
    </Synset>
    <Synset id="syn-2" partOfSpeech="a">
      <Definition>having quick intelligence and sharp wit</Definition>
    </Synset>
    <Synset id="syn-dim" partOfSpeech="a">
      <Definition>lacking light</Definition>
    </Synset>
  </Lexicon>
</LexicalResource>"#;
        let wn_n = import_oewn_xml(wn_xml.as_bytes(), &mut store.conn).unwrap();
        assert_eq!(wn_n, 5);

        let moby = "bright,radiant,incandescent,gleaming,vivid\n";
        assert_eq!(import_moby_txt(moby.as_bytes(), &mut store.conn).unwrap(), 1);

        let kaikki = concat!(
            r#"{"word":"bright","pos":"adj","sounds":[{"ipa":"/bɹaɪt/","tags":["US"]}],"etymology_text":"From Old English beorht (shining, clear).","senses":[{"glosses":["Visually dazzling; full of light."],"tags":["literary"],"synonyms":[{"word":"lambent","tags":["literary"]},{"word":"lit","tags":["slang"]}],"antonyms":[{"word":"dull"}]}]}"#,
            "\n"
        );
        assert_eq!(import_kaikki_jsonl(kaikki.as_bytes(), &mut store.conn).unwrap(), 1);
        store.create_indexes().unwrap();
        store.set_meta("pack", "full").unwrap();

        // Workspace glossary pin
        let ws = dir.path().join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(
            ws.join("glossary.md"),
            "- **Bright**: The northern beacon spire above Storm Harbor.\n",
        )
        .unwrap();

        // Prose lens: slang ("lit") is tucked aside, not in main synonyms; lemmatization works on "brighter"
        let prose = store.lookup("brighter", LexiconRegister::Prose, Some(&ws));
        assert_eq!(prose.word, "bright");
        assert_eq!(prose.ipa.as_deref(), Some("/bɹaɪt/"));
        assert!(prose.etymology.as_deref().unwrap().contains("Old English"));
        assert_eq!(
            prose.glossary_note.as_deref(),
            Some("The northern beacon spire above Storm Harbor.")
        );
        assert!(prose.antonyms.iter().any(|a| a == "dim"));
        let prose_syns: Vec<String> = prose
            .selectable_synonyms(40)
            .into_iter()
            .map(|s| s.word)
            .collect();
        assert!(prose_syns.contains(&"luminous".to_string()));
        assert!(prose_syns.contains(&"lambent".to_string()));
        assert!(prose_syns.contains(&"radiant".to_string()));
        assert!(!prose_syns.contains(&"lit".to_string()));
        assert!(prose.tucked_colloquial.iter().any(|s| s.word == "lit"));

        // Ideation lens: slang ("lit") IS surfaced!
        let idea = store.lookup("bright", LexiconRegister::Ideation, None);
        let idea_syns: Vec<String> = idea
            .selectable_synonyms(40)
            .into_iter()
            .map(|s| s.word)
            .collect();
        assert!(idea_syns.contains(&"lit".to_string()));
        assert!(idea.tucked_colloquial.is_empty());

        // Fast is_installed() & fuzzy misspelling recovery
        assert!(store.is_installed());
        let miss1 = store.suggest_words("brght", &[], 5);
        assert_eq!(miss1.first().map(String::as_str), Some("bright"));
        let miss2 = store.suggest_words("lumious", &["luminous".to_string()], 5);
        assert_eq!(miss2.first().map(String::as_str), Some("luminous"));
    }

    #[test]
    fn word_span_case_matching_and_ai_fit_parsing_work() {
        let text = "The Bright lantern flickered. Another sentence follows.";
        let (s, e, w) = word_span_at_cursor(text, 7).unwrap();
        assert_eq!((s, e, w.as_str()), (4, 10, "Bright"));
        assert_eq!(match_word_case("Bright", "luminous"), "Luminous");
        assert_eq!(match_word_case("BRIGHT", "luminous"), "LUMINOUS");
        assert_eq!(match_word_case("bright", "luminous"), "luminous");
        assert_eq!(
            extract_sentence_at_cursor(text, 7),
            "The Bright lantern flickered."
        );

        let allowed = vec!["luminous".into(), "radiant".into(), "gleaming".into()];
        let parsed = parse_ai_fit_response(
            "1. luminous — soft glowing light\n- gleaming — sharper metallic flicker\n- hallucinated — ignored\n",
            &allowed,
        );
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].0, "luminous");
        assert_eq!(parsed[1].0, "gleaming");
    }

    #[test]
    fn associative_word_web_walks_two_hops_and_scores_sensory_texture() {
        let dir = TempDir::new().unwrap();
        let db = dir.path().join("lexicon.db");
        let mut store = LexiconStore::create_fresh(&db).unwrap();

        let oewn = r#"<?xml version="1.0" encoding="UTF-8"?>
<LexicalResource>
  <Lexicon id="oewn" language="en">
    <LexicalEntry id="e1">
      <Lemma writtenForm="storm" partOfSpeech="n"/>
      <Sense id="s1" synset="ss-storm"/>
    </LexicalEntry>
    <LexicalEntry id="e2">
      <Lemma writtenForm="lantern" partOfSpeech="n"/>
      <Sense id="s2" synset="ss-lantern"/>
    </LexicalEntry>
    <LexicalEntry id="e3">
      <Lemma writtenForm="salt" partOfSpeech="n"/>
      <Sense id="s3" synset="ss-salt"/>
    </LexicalEntry>
    <Synset id="ss-storm" partOfSpeech="n">
      <Definition>A violent wind and rain tempest across dark sea</Definition>
    </Synset>
    <Synset id="ss-lantern" partOfSpeech="n">
      <Definition>A warm glowing brass light carried in shadow</Definition>
    </Synset>
    <Synset id="ss-salt" partOfSpeech="n">
      <Definition>Coarse crystalline mineral grit with rough coastal texture</Definition>
    </Synset>
  </Lexicon>
</LexicalResource>"#;
        let moby = "storm,gale,beacon\nbeacon,lantern,salt\n";
        store.import_oewn_reader(oewn.as_bytes()).unwrap();
        store.import_moby_reader(moby.as_bytes()).unwrap();
        store.create_indexes().unwrap();

        // 2-hop associative web from "storm" reaches "lantern" and "salt" via "beacon"
        let all_nodes = store.word_web("storm", SensoryTexture::All, 20);
        assert!(all_nodes.iter().any(|n| n.word == "beacon" && n.hop == 1));
        assert!(all_nodes.iter().any(|n| n.word == "lantern" && n.hop == 2 && n.via.as_deref() == Some("beacon")));
        assert!(all_nodes.iter().any(|n| n.word == "salt" && n.hop == 2));

        // Visual texture ranks "lantern" (warm glowing light) to the very top!
        let vis = store.word_web("storm", SensoryTexture::Visual, 10);
        assert_eq!(vis[0].word, "lantern");
        assert!(vis[0].texture_match);

        // Tactile texture ranks "salt" (coarse grit, rough texture) to the very top!
        let tac = store.word_web("storm", SensoryTexture::Tactile, 10);
        assert_eq!(tac[0].word, "salt");
        assert!(tac[0].texture_match);
    }

    #[test]
    fn normalizes_gemma4_and_local_model_lexicon_ai_markdown() {
        let raw = "<thought>Let me analyze the register carefully...</thought>\n\
                   ```markdown\n\
                   **Connotation**\n\
                   • **Tone:** Warm and evocative.\n\
                   • **Swap:** Choose *luminous* for soft glow.\n\
                   ```";
        let clean = normalize_lexicon_ai_markdown(raw);
        assert!(!clean.contains("<thought>"));
        assert!(!clean.contains("```"));
        assert!(clean.contains("**Connotation**\n\n- **Tone:** Warm and evocative."));
        assert!(clean.contains("- **Swap:** Choose *luminous* for soft glow."));
    }

    #[test]
    fn constellation_breaks_alphabetical_bias_and_hydrates_primary_gloss() {
        let dir = TempDir::new().unwrap();
        let db = dir.path().join("lexicon.db");
        let mut store = LexiconStore::create_fresh(&db).unwrap();

        let oewn = r#"<?xml version="1.0" encoding="UTF-8"?>
<LexicalResource>
  <Lexicon id="oewn" language="en">
    <LexicalEntry id="e1">
      <Lemma writtenForm="storm" partOfSpeech="n"/>
      <Sense id="s1" synset="ss-storm"/>
    </LexicalEntry>
    <LexicalEntry id="e2">
      <Lemma writtenForm="zephyr" partOfSpeech="n"/>
      <Sense id="s2" synset="ss-zephyr"/>
    </LexicalEntry>
    <LexicalEntry id="e3">
      <Lemma writtenForm="velvet" partOfSpeech="n"/>
      <Sense id="s3" synset="ss-velvet"/>
    </LexicalEntry>
    <Synset id="ss-storm" partOfSpeech="n">
      <Definition>A violent wind and rain tempest across dark sea</Definition>
    </Synset>
    <Synset id="ss-zephyr" partOfSpeech="n">
      <Definition>A soft gentle west breeze across warm twilight water</Definition>
    </Synset>
    <Synset id="ss-velvet" partOfSpeech="n">
      <Definition>A smooth plush woven silk texture</Definition>
    </Synset>
  </Lexicon>
</LexicalResource>"#;
        // Put 12 A-Z candidates in Moby where late-alphabet "zephyr" has a reciprocal edge back to "storm"
        // and reaches "velvet" at hop 2.
        let moby = "storm,alpha,amber,anchor,anvil,arrow,ashen,tempest,squall,thunder,vortex,whisper,zephyr\n\
                    zephyr,storm,velvet,breeze,mist\n\
                    vortex,maelstrom,eddy,whirlpool\n\
                    thunder,crack,rumble,echo\n";
        store.import_oewn_reader(oewn.as_bytes()).unwrap();
        store.import_moby_reader(moby.as_bytes()).unwrap();
        store.create_indexes().unwrap();

        // Primary gloss hydration works for any single word
        assert_eq!(
            store.lookup_primary_gloss("zephyr").as_deref(),
            Some("A soft gentle west breeze across warm twilight water")
        );
        assert!(store.lookup_primary_gloss("nonexistentwordxyz").is_none());

        // Constellation picks reciprocal + high-scoring spokes (including late-alphabet "zephyr")
        let c0 = store.word_web_constellation("storm", SensoryTexture::All, 0);
        assert_eq!(c0.seed, "storm");
        assert!(c0.spokes.len() == 6);
        assert!(
            c0.spokes.iter().any(|s| s.word == "zephyr"),
            "reciprocal late-alphabet neighbor 'zephyr' must not be truncated by A-Z bias: {:?}",
            c0.spokes.iter().map(|s| &s.word).collect::<Vec<_>>()
        );
        let z_spoke = c0.spokes.iter().find(|s| s.word == "zephyr").unwrap();
        assert!(z_spoke.leaves.iter().any(|l| l.word == "velvet"));

        // Different shuffle seed produces a fresh ordering/sample among peer candidates
        let c1 = store.word_web_constellation("storm", SensoryTexture::All, 7);
        let words0: Vec<&str> = c0.spokes.iter().map(|s| s.word.as_str()).collect();
        let words1: Vec<&str> = c1.spokes.iter().map(|s| s.word.as_str()).collect();
        assert_ne!(words0, words1, "shuffle seed should re-sample constellation spokes");
    }

    #[test]
    fn word_web_layout_prevents_overlaps_across_viewports_and_long_words() {
        let mk_leaf = |w: &str| WordWebLeaf {
            word: w.to_string(),
            gloss_hint: None,
            texture_match: false,
        };
        let constellation = WordWebConstellation {
            seed: "luminescence".to_string(),
            seed_gloss: Some("soft cool glow".to_string()),
            spokes: vec![
                WordWebSpoke {
                    word: "phosphorescence".to_string(),
                    gloss_hint: None,
                    texture_match: true,
                    leaves: vec![mk_leaf("bioluminescent"), mk_leaf("shimmering"), mk_leaf("radiance")],
                },
                WordWebSpoke {
                    word: "incandescent".to_string(),
                    gloss_hint: None,
                    texture_match: false,
                    leaves: vec![mk_leaf("glowing"), mk_leaf("effulgence"), mk_leaf("gleaming")],
                },
                WordWebSpoke {
                    word: "iridescence".to_string(),
                    gloss_hint: None,
                    texture_match: false,
                    leaves: vec![mk_leaf("opalescent"), mk_leaf("prismatic"), mk_leaf("nacreous")],
                },
                WordWebSpoke {
                    word: "twilight".to_string(),
                    gloss_hint: None,
                    texture_match: true,
                    leaves: vec![mk_leaf("crepuscular"), mk_leaf("eventide"), mk_leaf("gloaming")],
                },
                WordWebSpoke {
                    word: "lantern".to_string(),
                    gloss_hint: None,
                    texture_match: false,
                    leaves: vec![mk_leaf("beacon"), mk_leaf("candelabra"), mk_leaf("wick")],
                },
                WordWebSpoke {
                    word: "gossamer".to_string(),
                    gloss_hint: None,
                    texture_match: false,
                    leaves: vec![mk_leaf("diaphanous"), mk_leaf("translucent"), mk_leaf("filigree")],
                },
            ],
        };

        for (w, h, font_px) in [
            (460.0, 280.0, 14.0),
            (640.0, 420.0, 14.0),
            (840.0, 540.0, 15.0),
            (1080.0, 680.0, 16.0),
        ] {
            let layout = layout_word_web_constellation(&constellation, w, h, font_px);
            let mut rects: Vec<(&str, f32, f32, f32, f32)> = vec![(
                constellation.seed.as_str(),
                layout.seed_x,
                layout.seed_y,
                layout.seed_w,
                layout.seed_h,
            )];
            for sp in &layout.spokes {
                rects.push((sp.word.as_str(), sp.x, sp.y, sp.w, sp.h));
                for lf in &sp.leaves {
                    rects.push((lf.word.as_str(), lf.x, lf.y, lf.w, lf.h));
                }
            }
            // 1. Every node strictly inside canvas bounds
            for &(name, x, y, pw, ph) in &rects {
                assert!(
                    x - pw * 0.5 >= 0.0 && x + pw * 0.5 <= w + 0.5,
                    "node {name:?} out of X bounds on {w}x{h}: x={x} pw={pw}"
                );
                assert!(
                    y - ph * 0.5 >= 0.0 && y + ph * 0.5 <= h + 0.5,
                    "node {name:?} out of Y bounds on {w}x{h}: y={y} ph={ph}"
                );
            }
            // 2. ZERO AABB overlaps between any pair of nodes
            for i in 0..rects.len() {
                for j in (i + 1)..rects.len() {
                    let (n1, x1, y1, w1, h1) = rects[i];
                    let (n2, x2, y2, w2, h2) = rects[j];
                    let ox = (w1 + w2) * 0.5 - (x2 - x1).abs();
                    let oy = (h1 + h2) * 0.5 - (y2 - y1).abs();
                    assert!(
                        !(ox > 0.5 && oy > 0.5),
                        "overlap on {w}x{h}@{font_px}px between {n1:?} and {n2:?}: ox={ox:.1} oy={oy:.1}"
                    );
                }
            }
        }
    }

    #[test]
    fn lexicon_tls_cert_error_detection_and_client_options() {
        assert!(is_tls_cert_error(
            "error sending request: invalid peer certificate: UnknownIssuer"
        ));
        assert!(is_tls_cert_error("TLS handshake failed: self-signed certificate in chain"));
        assert!(!is_tls_cert_error("HTTP 404 Not Found"));
        assert!(!is_tls_cert_error("cancelled by user"));

        assert!(build_lexicon_http_client(&LexiconInstallOptions {
            insecure_tls: false,
            ca_bundle_path: None,
        })
        .is_ok());
        assert!(build_lexicon_http_client(&LexiconInstallOptions {
            insecure_tls: true,
            ca_bundle_path: None,
        })
        .is_ok());
        assert!(build_lexicon_http_client(&LexiconInstallOptions {
            insecure_tls: false,
            ca_bundle_path: Some(PathBuf::from("/nonexistent/jinrai-missing-ca.pem")),
        })
        .is_err());

        let tls_ui = sanitize_lexicon_error_for_ui("invalid peer certificate: UnknownIssuer");
        assert!(tls_ui.contains("Retry (Skip TLS)"));
        assert!(!tls_ui.contains("JINRAI_CA_BUNDLE"));
        let dns_ui = sanitize_lexicon_error_for_ui("dns error: failed to lookup address");
        assert!(dns_ui.contains("internet connection"));
    }

    #[test]
    fn reverse_lookup_fts5_concept_expansion_lazy_migration_and_ai_verification() {
        assert!(is_reverse_lookup_query("the sound a frog makes"));
        assert!(is_reverse_lookup_query("?: frog"));
        assert!(is_reverse_lookup_query("reverse: fear of heights"));
        assert!(!is_reverse_lookup_query("croak"));
        assert!(!is_reverse_lookup_query("   "));
        assert_eq!(strip_reverse_query_prefix("?: sound a frog makes"), "sound a frog makes");
        assert_eq!(strip_reverse_query_prefix("reverse: fear of heights"), "fear of heights");

        let tmp = std::env::temp_dir().join(format!(
            "jinrai_rev_lex_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let db_path = tmp.join("lexicon.db");

        {
            let mut store = LexiconStore::create_fresh(&db_path).unwrap();
            let wn_xml = r#"<LexicalResource>
<Lexicon id="oewn">
<LexicalEntry id="e1">
  <Lemma writtenForm="croak" partOfSpeech="n"/>
  <Sense id="s1" synset="syn1"/>
</LexicalEntry>
<LexicalEntry id="e2">
  <Lemma writtenForm="ribbit" partOfSpeech="n"/>
  <Sense id="s2" synset="syn2"/>
</LexicalEntry>
<LexicalEntry id="e3">
  <Lemma writtenForm="acrophobia" partOfSpeech="n"/>
  <Sense id="s3" synset="syn3"/>
</LexicalEntry>
<LexicalEntry id="e4">
  <Lemma writtenForm="petrichor" partOfSpeech="n"/>
  <Sense id="s4" synset="syn4"/>
</LexicalEntry>
<LexicalEntry id="e5">
  <Lemma writtenForm="ice cream" partOfSpeech="n"/>
  <Sense id="s5" synset="syn5"/>
</LexicalEntry>
<Synset id="syn1" partOfSpeech="n">
  <Definition>a harsh hoarse utterance made by a frog or a crow</Definition>
</Synset>
<Synset id="syn2" partOfSpeech="n">
  <Definition>the characteristic sound made by a frog</Definition>
</Synset>
<Synset id="syn3" partOfSpeech="n">
  <Definition>a morbid fear of great heights</Definition>
</Synset>
<Synset id="syn4" partOfSpeech="n">
  <Definition>the earthy scent produced when rain falls on dry soil</Definition>
</Synset>
<Synset id="syn5" partOfSpeech="n">
  <Definition>frozen dessert containing cream and sugar and flavoring</Definition>
</Synset>
</Lexicon>
</LexicalResource>"#;
            let imported = store.import_oewn_reader(wn_xml.as_bytes()).unwrap();
            assert_eq!(imported, 5);
            store.create_indexes().unwrap();
            store.set_meta("pack", "core").unwrap();
        }

        // 1. Standard FTS5 + 1-hop concept expansion (`sound` -> `utterance`, `smell` -> `scent`)
        {
            let ro = LexiconStore::open_readonly(&db_path).unwrap();
            let frog_hits = ro.reverse_lookup("the sound a frog makes", LexiconRegister::Prose, 8);
            let words: Vec<&str> = frog_hits.iter().map(|h| h.word.as_str()).collect();
            assert!(
                words.contains(&"croak") && words.contains(&"ribbit"),
                "expected croak & ribbit for frog sound, got {words:?}"
            );
            assert!(frog_hits.iter().all(|h| h.source == "local"));

            let fear_hits = ro.reverse_lookup("fear of heights", LexiconRegister::Prose, 8);
            assert_eq!(fear_hits.first().map(|h| h.word.as_str()), Some("acrophobia"));

            let rain_hits = ro.reverse_lookup("smell of rain on dry soil", LexiconRegister::Prose, 8);
            assert_eq!(rain_hits.first().map(|h| h.word.as_str()), Some("petrichor"));
        }

        // 2. Lazy migration on pre-existing lexicon.db without `senses_fts`
        {
            let rw = Connection::open(&db_path).unwrap();
            rw.execute("DROP TABLE senses_fts", []).unwrap();
        }
        {
            let ro = LexiconStore::open_readonly(&db_path).unwrap();
            let hits = ro.reverse_lookup("the sound a frog makes", LexiconRegister::Prose, 8);
            assert!(
                hits.iter().any(|h| h.word == "croak"),
                "expected lazy senses_fts rebuild to return croak, got {hits:?}"
            );
            // Verify `senses_fts` was persisted on disk
            let has_fts: i64 = ro
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='senses_fts'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(has_fts, 1);
        }

        // 3. Tier 2 AI Reverse parser + lexicon.db verification
        let raw_ai = "<think>Thinking about frog calls...</think>\n1. croak — harsh low frog call\n- anemoia: nostalgia for a time you never knew\n3. ribbit - classic frog sound\n";
        let parsed = parse_ai_reverse_response(raw_ai);
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].0, "croak");
        assert_eq!(parsed[1].0, "anemoia");
        assert_eq!(parsed[2].0, "ribbit");

        let ro = LexiconStore::open_readonly(&db_path).unwrap();
        let verified = ro.verify_ai_reverse_candidates(&parsed, LexiconRegister::Prose);
        assert_eq!(verified.len(), 3);
        assert_eq!(verified[0].word, "croak");
        assert_eq!(verified[0].source, "ai-verified");
        assert!(verified[0].gloss.contains("frog"));
        assert_eq!(verified[1].word, "anemoia");
        assert_eq!(verified[1].source, "ai");
        assert!(verified[1].gloss.contains("nostalgia"));
        assert_eq!(verified[2].word, "ribbit");
        assert_eq!(verified[2].source, "ai-verified");
        drop(ro);

        // 4. macOS smart-quote apostrophe handling in `word_span_at_cursor` + cross-platform atomic replace
        let smart = "The frog’s ribbit echoed";
        let (_, _, w) = word_span_at_cursor(smart, 6).unwrap();
        assert_eq!(w, "frog’s");
        let quoted = "’ribbit’";
        let (_, _, wq) = word_span_at_cursor(quoted, 4).unwrap();
        assert_eq!(wq, "ribbit");

        let tmp_next = tmp.join("lexicon.db.tmp");
        std::fs::copy(&db_path, &tmp_next).unwrap();
        replace_db_file_atomically(&tmp_next, &db_path).unwrap();
        assert!(db_path.is_file());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn lexicon_tier3_semantic_reverse_lookup_and_hybrid_rrf_blending_work() {
        let tmp = std::env::temp_dir().join(format!(
            "jinrai_lex_sem_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let db_path = tmp.join("lexicon.db");

        {
            let mut st = LexiconStore::create_fresh(&db_path).unwrap();
            let wn_xml = r#"<LexicalResource>
<Lexicon id="oewn">
<LexicalEntry id="e1">
  <Lemma writtenForm="nostalgia" partOfSpeech="n"/>
  <Sense id="s1" synset="syn1"/>
</LexicalEntry>
<LexicalEntry id="e2">
  <Lemma writtenForm="wistful" partOfSpeech="a"/>
  <Sense id="s2" synset="syn2"/>
</LexicalEntry>
<LexicalEntry id="e3">
  <Lemma writtenForm="hammer" partOfSpeech="n"/>
  <Sense id="s3" synset="syn3"/>
</LexicalEntry>
<Synset id="syn1" partOfSpeech="n">
  <Definition>longing for something past and unattainable</Definition>
</Synset>
<Synset id="syn2" partOfSpeech="a">
  <Definition>showing pensive sadness and gentle yearning</Definition>
</Synset>
<Synset id="syn3" partOfSpeech="n">
  <Definition>hand tool with a heavy metal head for driving nails</Definition>
</Synset>
</Lexicon>
</LexicalResource>"#;
            assert_eq!(st.import_oewn_reader(wn_xml.as_bytes()).unwrap(), 3);
            st.create_indexes().unwrap();
        }

        let rw = LexiconStore::open_readwrite(&db_path).unwrap();
        let mk = "ollama:nomic-embed-text";
        let cands = rw.list_unembedded_headwords(mk, 100, 16).unwrap();
        assert_eq!(cands.len(), 3);

        let v_nostalgia = crate::embeddings::quantize_l2_normalized(&[0.95, 0.25, 0.02]).unwrap();
        let v_wistful = crate::embeddings::quantize_l2_normalized(&[0.88, 0.42, 0.05]).unwrap();
        let v_hammer = crate::embeddings::quantize_l2_normalized(&[0.02, 0.05, 0.99]).unwrap();
        let batch: Vec<(LexiconEmbedCandidate, Vec<u8>)> = cands
            .into_iter()
            .map(|c| {
                let v = match c.word_lower.as_str() {
                    "nostalgia" => v_nostalgia.clone(),
                    "wistful" => v_wistful.clone(),
                    _ => v_hammer.clone(),
                };
                (c, v)
            })
            .collect();
        assert_eq!(rw.upsert_headword_embeddings(mk, 3, &batch).unwrap(), 3);
        assert_eq!(rw.semantic_index_stats(mk, 100), (3, 3));

        // Multi-provider caching: indexing a second model keeps the first model cached side-by-side!
        let mk2 = "gemini:gemini-embedding-001";
        assert_eq!(rw.upsert_headword_embeddings(mk2, 3, &batch).unwrap(), 3);
        assert_eq!(rw.semantic_index_stats(mk2, 100), (3, 3));
        assert_eq!(
            rw.semantic_index_stats(mk, 100),
            (3, 3),
            "indexing Gemini must NEVER overwrite Ollama's cached lexicon embeddings"
        );

        let q_bittersweet = crate::embeddings::quantize_l2_normalized(&[0.94, 0.28, 0.01]).unwrap();
        let sem_hits = rw.reverse_lookup_semantic(&q_bittersweet, mk, LexiconRegister::Prose, 0.5, 5);
        assert_eq!(sem_hits.len(), 2);
        assert_eq!(sem_hits[0].word, "nostalgia");
        assert_eq!(sem_hits[0].source, "semantic");
        assert_eq!(sem_hits[1].word, "wistful");

        // RRF hybrid blending deduplicates and boosts words found in both FTS5 & semantic layers
        let fts_hits = vec![ReverseLookupHit {
            word: "wistful".into(),
            pos: "a".into(),
            gloss: "showing pensive sadness".into(),
            ipa: None,
            source: "local".into(),
            ai_note: None,
        }];
        let merged = merge_reverse_hits_hybrid(&fts_hits, &sem_hits, 8);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].word, "wistful");
        assert!(merged.iter().any(|h| h.word == "nostalgia"));

        assert_eq!(rw.clear_semantic_index().unwrap(), 6);
        assert_eq!(rw.semantic_index_stats(mk, 100).0, 0);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
