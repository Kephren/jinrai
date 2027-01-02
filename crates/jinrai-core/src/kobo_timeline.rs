//! Fusion 360–style parametric Milestone Timeline for Kōbō (工房) Mode.
//!
//! Tracks non-destructive edit lineage as a persistent DAG (auto-branching whenever the user
//! rolls back to an earlier milestone and applies a new edit), supports 0ms Undo/Redo and
//! scrubbing via cached on-disk PNGs, tracks Fusion-style Suppress & Stale/Dirty downstream
//! badges without auto-burning GPU, shifts downstream Inpaint masks on upstream Outpaint
//! edits, and drives explicit "Replay Downstream" queues.

use crate::kobo_finish::FinishRecipe;
use crate::kobo_image::{CropRectPx, MaskStroke, OutpaintPadding};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Exact reproducible recipe for a single Kōbō milestone step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MilestoneOp {
    /// Source image entering the timeline.
    Origin,
    /// Instant 0-VRAM local crop.
    Crop { rect: CropRectPx },
    /// Instant 0-VRAM parametric Local Finishing (Tone, Color, Detail, Geometry, Retouch, Seam).
    Finish { recipe: FinishRecipe },
    /// ComfyUI masked Inpaint (FLUX.1-Fill or Qwen).
    Inpaint {
        prompt: String,
        workflow: Option<String>,
        seed: Option<u64>,
        strokes: Vec<MaskStroke>,
        invert: bool,
        negative_prompt: Option<String>,
    },
    /// ComfyUI Outpaint / Expand Canvas.
    Outpaint {
        prompt: String,
        workflow: Option<String>,
        seed: Option<u64>,
        pad: OutpaintPadding,
        negative_prompt: Option<String>,
    },
    /// ComfyUI BiRefNet RGBA Cutout (full frame or dragged subject box).
    Cutout {
        workflow: Option<String>,
        region: Option<CropRectPx>,
        full_frame: bool,
    },
    /// ComfyUI Image Edit (1–3 reference images).
    Edit {
        prompt: String,
        workflow: Option<String>,
        seed: Option<u64>,
        extra_refs: Vec<String>,
        negative_prompt: Option<String>,
    },
    /// ComfyUI Subject Pose (1–4 reference images).
    Pose {
        prompt: String,
        workflow: Option<String>,
        seed: Option<u64>,
        refs: Vec<String>,
        negative_prompt: Option<String>,
    },
    /// ComfyUI Super-Resolution Upscale.
    Upscale {
        workflow: Option<String>,
        scale_factor: Option<f64>,
    },
}

impl MilestoneOp {
    /// True when this step is a 0-prompt Erase Object removal (`sdxl-fooocus-remove` / `lama-remove`).
    pub fn is_erase_op(&self) -> bool {
        matches!(
            self,
            Self::Inpaint {
                prompt,
                workflow,
                invert: false,
                ..
            } if prompt.trim().is_empty()
                && workflow.as_deref().is_some_and(|w| {
                    let low = w.to_ascii_lowercase();
                    low.contains("remove") || low.contains("lama")
                })
        )
    }

    /// Short human-readable label for the milestone timeline tile and menus.
    pub fn short_label(&self) -> &'static str {
        if self.is_erase_op() {
            return "Erase";
        }
        match self {
            Self::Origin => "Origin",
            Self::Crop { .. } => "Crop",
            Self::Finish { .. } => "Finish",
            Self::Inpaint { .. } => "Inpaint",
            Self::Outpaint { .. } => "Outpaint",
            Self::Cutout { region, .. } => {
                if region.is_some() {
                    "Cutout Box"
                } else {
                    "Cutout"
                }
            }
            Self::Edit { .. } => "Edit",
            Self::Pose { .. } => "Pose",
            Self::Upscale { .. } => "Upscale",
        }
    }

    /// True if this step runs locally at 0 VRAM (<100ms) instead of queueing ComfyUI.
    pub fn is_local_instant(&self) -> bool {
        matches!(self, Self::Origin | Self::Crop { .. } | Self::Finish { .. })
    }

    /// Optional prompt text stored on prompt-driven milestones.
    pub fn prompt_text(&self) -> Option<&str> {
        match self {
            Self::Inpaint { prompt, .. }
            | Self::Outpaint { prompt, .. }
            | Self::Edit { prompt, .. }
            | Self::Pose { prompt, .. } => Some(prompt.as_str()),
            _ => None,
        }
    }

    /// Optional seed pinned on ComfyUI milestones.
    pub fn seed(&self) -> Option<u64> {
        match self {
            Self::Inpaint { seed, .. }
            | Self::Outpaint { seed, .. }
            | Self::Edit { seed, .. }
            | Self::Pose { seed, .. } => *seed,
            _ => None,
        }
    }

    pub fn set_seed(&mut self, next_seed: Option<u64>) {
        match self {
            Self::Inpaint { seed, .. }
            | Self::Outpaint { seed, .. }
            | Self::Edit { seed, .. }
            | Self::Pose { seed, .. } => *seed = next_seed,
            _ => {}
        }
    }

    pub fn set_prompt(&mut self, next_prompt: String) {
        match self {
            Self::Inpaint { prompt, .. }
            | Self::Outpaint { prompt, .. }
            | Self::Edit { prompt, .. }
            | Self::Pose { prompt, .. } => *prompt = next_prompt,
            _ => {}
        }
    }

    pub fn workflow(&self) -> Option<&str> {
        match self {
            Self::Inpaint { workflow, .. }
            | Self::Outpaint { workflow, .. }
            | Self::Cutout { workflow, .. }
            | Self::Edit { workflow, .. }
            | Self::Pose { workflow, .. }
            | Self::Upscale { workflow, .. } => workflow.as_deref(),
            _ => None,
        }
    }

    pub fn set_workflow(&mut self, next_workflow: Option<String>) {
        match self {
            Self::Inpaint { workflow, .. }
            | Self::Outpaint { workflow, .. }
            | Self::Cutout { workflow, .. }
            | Self::Edit { workflow, .. }
            | Self::Pose { workflow, .. }
            | Self::Upscale { workflow, .. } => *workflow = next_workflow,
            _ => {}
        }
    }

    /// Compact settings-only summary (workflow, geometry/strokes/refs/scale, seed — without prompt)
    /// so milestone tooltips can display the prompt snippet on its own dedicated line above settings.
    pub fn settings_summary(&self) -> String {
        match self {
            Self::Origin => String::new(),
            Self::Crop { rect } => {
                format!("{}×{} at ({}, {})", rect.width, rect.height, rect.x, rect.y)
            }
            Self::Finish { recipe } => recipe.summary(),
            Self::Inpaint {
                workflow,
                seed,
                strokes,
                invert,
                ..
            } => {
                let mut parts = Vec::new();
                if let Some(wf) = workflow {
                    parts.push(wf.clone());
                }
                parts.push(format!(
                    "{} stroke{}{}",
                    strokes.len(),
                    if strokes.len() == 1 { "" } else { "s" },
                    if *invert { " (inverted)" } else { "" }
                ));
                if self.is_erase_op() {
                    parts.push("0-prompt".to_string());
                }
                if let Some(s) = seed {
                    parts.push(format!("seed {s}"));
                }
                parts.join(" · ")
            }
            Self::Outpaint {
                workflow,
                seed,
                pad,
                ..
            } => {
                let mut sides = Vec::new();
                if pad.left > 0 {
                    sides.push(format!("L+{}", pad.left));
                }
                if pad.right > 0 {
                    sides.push(format!("R+{}", pad.right));
                }
                if pad.top > 0 {
                    sides.push(format!("T+{}", pad.top));
                }
                if pad.bottom > 0 {
                    sides.push(format!("B+{}", pad.bottom));
                }
                let mut parts = Vec::new();
                if let Some(wf) = workflow {
                    parts.push(wf.clone());
                }
                if !sides.is_empty() {
                    parts.push(sides.join(" "));
                }
                if let Some(s) = seed {
                    parts.push(format!("seed {s}"));
                }
                parts.join(" · ")
            }
            Self::Cutout {
                workflow,
                region,
                full_frame,
            } => {
                let mut parts = Vec::new();
                if let Some(wf) = workflow {
                    parts.push(wf.clone());
                }
                if let Some(r) = region {
                    parts.push(format!("{}×{} box", r.width, r.height));
                    parts.push(if *full_frame {
                        "full-frame alpha".to_string()
                    } else {
                        "trimmed RGBA".to_string()
                    });
                } else {
                    parts.push("full frame RGBA".to_string());
                }
                parts.join(" · ")
            }
            Self::Edit {
                workflow,
                seed,
                extra_refs,
                ..
            } => {
                let mut parts = Vec::new();
                if let Some(wf) = workflow {
                    parts.push(wf.clone());
                }
                if !extra_refs.is_empty() {
                    parts.push(format!("{} refs", extra_refs.len() + 1));
                }
                if let Some(s) = seed {
                    parts.push(format!("seed {s}"));
                }
                parts.join(" · ")
            }
            Self::Pose {
                workflow,
                seed,
                refs,
                ..
            } => {
                let mut parts = Vec::new();
                if let Some(wf) = workflow {
                    parts.push(wf.clone());
                }
                parts.push(format!(
                    "{} ref{}",
                    refs.len(),
                    if refs.len() == 1 { "" } else { "s" }
                ));
                if let Some(s) = seed {
                    parts.push(format!("seed {s}"));
                }
                parts.join(" · ")
            }
            Self::Upscale {
                workflow,
                scale_factor,
            } => {
                let mut parts = Vec::new();
                if let Some(wf) = workflow {
                    parts.push(wf.clone());
                }
                if let Some(sf) = scale_factor {
                    parts.push(format!("{sf:.1}×"));
                }
                parts.join(" · ")
            }
        }
    }

    /// Compact parameter summary for tooltips and Inspector details.
    pub fn detail_summary(&self) -> String {
        match self {
            Self::Origin => "Original source image".to_string(),
            Self::Crop { rect } => {
                format!("{}×{} at ({}, {})", rect.width, rect.height, rect.x, rect.y)
            }
            Self::Finish { recipe } => {
                let s = recipe.summary();
                if let Some(ref note) = recipe.note
                    && !note.trim().is_empty()
                {
                    format!("{} · {}", note.trim(), s)
                } else {
                    s
                }
            }
            Self::Inpaint {
                prompt,
                workflow,
                seed,
                strokes,
                invert,
                ..
            } => {
                let mut parts = Vec::new();
                if let Some(wf) = workflow {
                    parts.push(wf.clone());
                }
                parts.push(format!(
                    "{} stroke{}{}",
                    strokes.len(),
                    if strokes.len() == 1 { "" } else { "s" },
                    if *invert { " (inverted)" } else { "" }
                ));
                if let Some(s) = seed {
                    parts.push(format!("seed {s}"));
                }
                if !prompt.trim().is_empty() {
                    parts.push(format!("\"{}\"", prompt.trim()));
                }
                parts.join(" · ")
            }
            Self::Outpaint {
                prompt,
                workflow,
                seed,
                pad,
                ..
            } => {
                let mut sides = Vec::new();
                if pad.left > 0 {
                    sides.push(format!("L+{}", pad.left));
                }
                if pad.right > 0 {
                    sides.push(format!("R+{}", pad.right));
                }
                if pad.top > 0 {
                    sides.push(format!("T+{}", pad.top));
                }
                if pad.bottom > 0 {
                    sides.push(format!("B+{}", pad.bottom));
                }
                let mut parts = Vec::new();
                if let Some(wf) = workflow {
                    parts.push(wf.clone());
                }
                if !sides.is_empty() {
                    parts.push(sides.join(" "));
                }
                if let Some(s) = seed {
                    parts.push(format!("seed {s}"));
                }
                if !prompt.trim().is_empty() {
                    parts.push(format!("\"{}\"", prompt.trim()));
                }
                parts.join(" · ")
            }
            Self::Cutout {
                workflow,
                region,
                full_frame,
            } => {
                let mut parts = Vec::new();
                if let Some(wf) = workflow {
                    parts.push(wf.clone());
                }
                if let Some(r) = region {
                    parts.push(format!("{}×{} box", r.width, r.height));
                    parts.push(if *full_frame {
                        "full-frame alpha".to_string()
                    } else {
                        "trimmed RGBA".to_string()
                    });
                } else {
                    parts.push("full frame RGBA".to_string());
                }
                parts.join(" · ")
            }
            Self::Edit {
                prompt,
                workflow,
                seed,
                extra_refs,
                ..
            } => {
                let mut parts = Vec::new();
                if let Some(wf) = workflow {
                    parts.push(wf.clone());
                }
                if !extra_refs.is_empty() {
                    parts.push(format!("{} refs", extra_refs.len() + 1));
                }
                if let Some(s) = seed {
                    parts.push(format!("seed {s}"));
                }
                if !prompt.trim().is_empty() {
                    parts.push(format!("\"{}\"", prompt.trim()));
                }
                parts.join(" · ")
            }
            Self::Pose {
                prompt,
                workflow,
                seed,
                refs,
                ..
            } => {
                let mut parts = Vec::new();
                if let Some(wf) = workflow {
                    parts.push(wf.clone());
                }
                parts.push(format!("{} ref{}", refs.len(), if refs.len() == 1 { "" } else { "s" }));
                if let Some(s) = seed {
                    parts.push(format!("seed {s}"));
                }
                if !prompt.trim().is_empty() {
                    parts.push(format!("\"{}\"", prompt.trim()));
                }
                parts.join(" · ")
            }
            Self::Upscale {
                workflow,
                scale_factor,
            } => {
                let mut parts = Vec::new();
                if let Some(wf) = workflow {
                    parts.push(wf.clone());
                }
                if let Some(sf) = scale_factor {
                    parts.push(format!("{sf:.1}×"));
                }
                parts.join(" · ")
            }
        }
    }
}

/// One node inside a persistent Kōbō Milestone Timeline DAG.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MilestoneNode {
    pub id: String,
    pub parent_id: Option<String>,
    pub op: MilestoneOp,
    /// Cached rendered PNG path on disk (enables instant 0ms scrubbing & Undo/Redo).
    pub output_path: String,
    /// Fusion 360 Suppress flag: skipped during replay without deleting the milestone.
    #[serde(default)]
    pub suppressed: bool,
    /// True while this milestone's cached PNG is sitting in recoverable Deck Trash (hidden from
    /// active timeline, automatically restored if the user restores the image from Trash).
    #[serde(default)]
    pub trashed: bool,
    /// True when an upstream milestone changed/suppressed/deleted and this step needs Replay.
    #[serde(default)]
    pub stale: bool,
    /// Optional non-blocking warning when an upstream Crop changed pixel coordinates.
    #[serde(default)]
    pub geometry_warning: Option<String>,
    /// Unix epoch seconds.
    pub created_at: i64,
}

/// Persistent Fusion 360–style Milestone Timeline with auto-branching and rollback cursor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KoboTimeline {
    pub root_id: String,
    pub nodes: Vec<MilestoneNode>,
    /// Current rollback / view cursor (the milestone currently displayed on Kōbō's canvas).
    pub active_node_id: String,
    /// Remembers which child branch was last active at every fork (`parent_id -> child_id`).
    #[serde(default)]
    pub preferred_child: HashMap<String, String>,
}

fn now_epoch_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// One horizontal track in Kōbō's multi-track swimlane Milestone Bar.
/// Row `0` is always the active lineage (`fork_from_col == None`); forked sibling branches appear
/// on subsequent rows indented to `parent_col + 1` with a visual branch drop from `parent_col`.
#[derive(Debug, Clone, PartialEq)]
pub struct SwimlaneRow {
    pub start_col: usize,
    pub fork_from_col: Option<usize>,
    pub is_active_track: bool,
    pub nodes: Vec<MilestoneNode>,
}

/// Summary of one live branch tip (leaf) in a `KoboTimeline`, used to collapse intermediate steps
/// into clean Gallery Stacks while keeping **every branch tip** visible as its own Gallery card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchTipInfo {
    pub root_id: String,
    pub tip_node_id: String,
    pub tip_path: String,
    /// Ancestor output paths from origin down to the parent of this tip (excluding the tip itself).
    pub ancestor_paths: Vec<String>,
    /// Total live steps in this branch's lineage (including origin + tip).
    pub step_count: usize,
    /// True when the timeline has more than 1 live branch tip (forked).
    pub has_forks: bool,
}

impl KoboTimeline {
    /// Creates a fresh timeline rooted at `origin_path`.
    pub fn new_origin(origin_path: impl Into<String>) -> Self {
        let root_id = uuid::Uuid::new_v4().to_string();
        let node = MilestoneNode {
            id: root_id.clone(),
            parent_id: None,
            op: MilestoneOp::Origin,
            output_path: origin_path.into(),
            suppressed: false,
            trashed: false,
            stale: false,
            geometry_warning: None,
            created_at: now_epoch_secs(),
        };
        Self {
            root_id: root_id.clone(),
            nodes: vec![node],
            active_node_id: root_id,
            preferred_child: HashMap::new(),
        }
    }

    pub fn node(&self, id: &str) -> Option<&MilestoneNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn node_mut(&mut self, id: &str) -> Option<&mut MilestoneNode> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    pub fn active_node(&self) -> Option<&MilestoneNode> {
        self.node(&self.active_node_id)
    }

    pub fn find_node_by_path(&self, path: &str) -> Option<&MilestoneNode> {
        self.nodes.iter().rev().find(|n| n.output_path == path)
    }

    /// Direct non-trashed children (branches) hanging off `parent_id`, in chronological creation order.
    pub fn children_of(&self, parent_id: &str) -> Vec<&MilestoneNode> {
        self.nodes
            .iter()
            .filter(|n| !n.trashed && n.parent_id.as_deref() == Some(parent_id))
            .collect()
    }

    /// Nearest non-trashed ancestor of `node_id` (skipping over trashed intermediate nodes).
    fn nearest_live_parent_id(&self, node_id: &str) -> Option<String> {
        let mut cur = self.node(node_id)?.parent_id.as_deref()?;
        let mut guard = 0usize;
        while let Some(n) = self.node(cur) {
            if !n.trashed {
                return Some(n.id.clone());
            }
            cur = n.parent_id.as_deref()?;
            guard += 1;
            if guard > self.nodes.len() {
                break;
            }
        }
        None
    }

    /// Sibling branches sharing the same parent as `node_id` (returns `(index, total, ids)`).
    pub fn branch_info(&self, node_id: &str) -> Option<(usize, usize, Vec<String>)> {
        let parent_id = self.node(node_id)?.parent_id.as_deref()?;
        let kids: Vec<String> = self
            .children_of(parent_id)
            .into_iter()
            .map(|n| n.id.clone())
            .collect();
        if kids.len() <= 1 {
            return None;
        }
        let idx = kids.iter().position(|id| id == node_id).unwrap_or(0);
        Some((idx, kids.len(), kids))
    }

    /// Walks from `Origin` → `active_node_id` → down `preferred_child` to the active branch tip.
    /// This is the linear strip rendered in Fusion 360's bottom timeline bar, with the rollback
    /// marker drawn immediately after `active_node_id`!
    pub fn active_lineage(&self) -> Vec<&MilestoneNode> {
        // 1. Walk backward from active_node_id to root
        let mut prefix: Vec<&MilestoneNode> = Vec::new();
        let mut seen = HashSet::new();
        let mut cur_id = Some(self.active_node_id.as_str());
        while let Some(id) = cur_id {
            if !seen.insert(id.to_string()) {
                break;
            }
            if let Some(n) = self.node(id) {
                if !n.trashed {
                    prefix.push(n);
                }
                cur_id = n.parent_id.as_deref();
            } else {
                break;
            }
        }
        prefix.reverse();

        // 2. Walk forward from active_node_id following preferred_child (falling back to latest live child)
        let mut cur = self.active_node_id.clone();
        loop {
            let next_id = self
                .preferred_child
                .get(&cur)
                .filter(|cid| self.node(cid).is_some_and(|n| !n.trashed))
                .cloned()
                .or_else(|| {
                    self.children_of(&cur)
                        .last()
                        .map(|n| n.id.clone())
                });
            let Some(nid) = next_id else {
                break;
            };
            if !seen.insert(nid.clone()) {
                break;
            }
            if let Some(n) = self.node(&nid) {
                prefix.push(n);
                cur = nid;
            } else {
                break;
            }
        }
        prefix
    }

    /// Returns the index of `active_node_id` within `active_lineage()`.
    pub fn active_lineage_index(&self) -> usize {
        self.active_lineage()
            .iter()
            .position(|n| n.id == self.active_node_id)
            .unwrap_or(0)
    }

    /// Appends a new milestone under `parent_id` (auto-branching if `parent_id` already has a
    /// child!), selects it as the active branch, and advances `active_node_id`.
    pub fn append_child(
        &mut self,
        parent_id: &str,
        op: MilestoneOp,
        output_path: impl Into<String>,
    ) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        let node = MilestoneNode {
            id: id.clone(),
            parent_id: Some(parent_id.to_string()),
            op,
            output_path: output_path.into(),
            suppressed: false,
            trashed: false,
            stale: false,
            geometry_warning: None,
            created_at: now_epoch_secs(),
        };
        self.nodes.push(node);
        self.preferred_child
            .insert(parent_id.to_string(), id.clone());
        self.active_node_id = id.clone();
        id
    }

    pub fn can_undo(&self) -> bool {
        self.nearest_live_parent_id(&self.active_node_id).is_some()
    }

    pub fn can_redo(&self) -> bool {
        !self.children_of(&self.active_node_id).is_empty()
    }

    /// Instant 0ms Undo: steps the rollback cursor to the active milestone's nearest live parent.
    pub fn undo(&mut self) -> Option<&MilestoneNode> {
        let cur_id = self.active_node_id.clone();
        let parent_id = self.nearest_live_parent_id(&cur_id)?;
        // Remember where we came from so immediate Redo returns to this exact branch!
        self.preferred_child.insert(parent_id.clone(), cur_id);
        self.active_node_id = parent_id;
        self.active_node()
    }

    /// Instant 0ms Redo: steps the rollback cursor forward along the preferred live branch.
    pub fn redo(&mut self) -> Option<&MilestoneNode> {
        let next_id = self
            .preferred_child
            .get(&self.active_node_id)
            .filter(|cid| self.node(cid).is_some_and(|n| !n.trashed))
            .cloned()
            .or_else(|| {
                self.children_of(&self.active_node_id)
                    .last()
                    .map(|n| n.id.clone())
            })?;
        self.active_node_id = next_id;
        self.active_node()
    }

    /// Instant 0ms scrub to any milestone in the timeline (updates `preferred_child` along the
    /// path from root so the chosen branch stays selected).
    pub fn scrub_to(&mut self, node_id: &str) -> Option<&MilestoneNode> {
        if self.node(node_id).is_none() {
            return None;
        }
        // Record preferred edges from root down to `node_id`
        let mut cur = node_id.to_string();
        let mut guard = 0usize;
        while let Some(pid) = self.node(&cur).and_then(|n| n.parent_id.clone()) {
            self.preferred_child.insert(pid.clone(), cur);
            cur = pid;
            guard += 1;
            if guard > self.nodes.len() {
                break;
            }
        }
        self.active_node_id = node_id.to_string();
        self.active_node()
    }

    /// Cycles to the next sibling branch at a forked milestone and scrubs onto it.
    pub fn cycle_branch(&mut self, node_id: &str) -> Option<&MilestoneNode> {
        let (idx, total, kids) = self.branch_info(node_id)?;
        let next_id = kids[(idx + 1) % total].clone();
        self.scrub_to(&next_id)
    }

    /// Returns all descendant node IDs below `start_id` (excluding `start_id` itself).
    fn collect_descendants(&self, start_id: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![start_id.to_string()];
        let mut seen = HashSet::new();
        seen.insert(start_id.to_string());
        while let Some(cur) = stack.pop() {
            for child in self.children_of(&cur) {
                if seen.insert(child.id.clone()) {
                    out.push(child.id.clone());
                    stack.push(child.id.clone());
                }
            }
        }
        out
    }

    /// Fusion 360 Suppress toggle: marks the milestone suppressed/unsuppressed and marks all
    /// downstream descendants `stale = true` (never auto-burning GPU!). Returns stale count.
    pub fn toggle_suppress(&mut self, node_id: &str) -> usize {
        if node_id == self.root_id {
            return 0;
        }
        let Some(node) = self.node_mut(node_id) else {
            return 0;
        };
        node.suppressed = !node.suppressed;
        node.stale = !node.suppressed;
        let mut stale_count = usize::from(node.stale);
        let descendants = self.collect_descendants(node_id);
        for did in descendants {
            if let Some(d) = self.node_mut(&did) {
                d.stale = true;
                if !d.suppressed {
                    stale_count += 1;
                }
            }
        }
        stale_count
    }

    /// Edits a milestone's parameters, shifts downstream Inpaint masks if an upstream Outpaint
    /// padding changed, flags downstream masks if an upstream Crop changed, and marks this node +
    /// descendants `stale = true` for explicit Replay Downstream.
    pub fn update_node_op(&mut self, node_id: &str, new_op: MilestoneOp) -> usize {
        if node_id == self.root_id {
            return 0;
        }
        let Some(old_op) = self.node(node_id).map(|n| n.op.clone()) else {
            return 0;
        };
        let pad_delta = match (&old_op, &new_op) {
            (
                MilestoneOp::Outpaint { pad: old_p, .. },
                MilestoneOp::Outpaint { pad: new_p, .. },
            ) => Some((
                new_p.left as f32 - old_p.left as f32,
                new_p.top as f32 - old_p.top as f32,
            )),
            _ => None,
        };
        let crop_changed = matches!(
            (&old_op, &new_op),
            (MilestoneOp::Crop { rect: a }, MilestoneOp::Crop { rect: b }) if a != b
        );
        if let Some(n) = self.node_mut(node_id) {
            n.op = new_op;
            n.stale = !n.suppressed;
            n.geometry_warning = None;
        }
        let descendants = self.collect_descendants(node_id);
        let mut stale_count = 1usize;
        for did in descendants {
            if let Some(d) = self.node_mut(&did) {
                d.stale = true;
                if !d.suppressed {
                    stale_count += 1;
                }
                if let Some((dx, dy)) = pad_delta
                    && (dx.abs() > 0.01 || dy.abs() > 0.01)
                    && let MilestoneOp::Inpaint { strokes, .. } = &mut d.op
                {
                    for s in strokes.iter_mut() {
                        for pt in &mut s.points {
                            pt.0 = (pt.0 + dx).max(0.0);
                            pt.1 = (pt.1 + dy).max(0.0);
                        }
                    }
                }
                if crop_changed
                    && matches!(d.op, MilestoneOp::Inpaint { .. } | MilestoneOp::Cutout { region: Some(_), .. })
                {
                    d.geometry_warning = Some(
                        "Upstream Crop changed — review mask/box placement before replay"
                            .to_string(),
                    );
                }
            }
        }
        stale_count
    }

    /// Removes a non-origin milestone, reparenting its children to its parent and marking
    /// downstream descendants `stale = true`. Returns the new active node ID.
    pub fn delete_node(&mut self, node_id: &str) -> Option<String> {
        if node_id == self.root_id {
            return None;
        }
        let parent_id = self.node(node_id)?.parent_id.clone()?;
        let descendants = self.collect_descendants(node_id);
        let direct_kids: Vec<String> = self
            .children_of(node_id)
            .into_iter()
            .map(|c| c.id.clone())
            .collect();
        for cid in &direct_kids {
            if let Some(c) = self.node_mut(cid) {
                c.parent_id = Some(parent_id.clone());
            }
        }
        for did in descendants {
            if let Some(d) = self.node_mut(&did) {
                d.stale = true;
            }
        }
        self.nodes.retain(|n| n.id != node_id);
        self.preferred_child.remove(node_id);
        if let Some(first_kid) = direct_kids.first() {
            self.preferred_child.insert(parent_id.clone(), first_kid.clone());
        } else if self.preferred_child.get(&parent_id).map(String::as_str) == Some(node_id) {
            self.preferred_child.remove(&parent_id);
        }
        if self.active_node_id == node_id {
            self.active_node_id = parent_id.clone();
        }
        Some(self.active_node_id.clone())
    }

    /// Returns the effective input image path for `node_id` (skipping over any suppressed or
    /// trashed ancestors all the way back to `Origin`!).
    pub fn effective_input_path(&self, node_id: &str) -> Option<String> {
        let mut cur = self.node(node_id)?.parent_id.as_deref()?;
        let mut guard = 0usize;
        while let Some(n) = self.node(cur) {
            if (!n.suppressed && !n.trashed) || n.parent_id.is_none() {
                return Some(n.output_path.clone());
            }
            cur = n.parent_id.as_deref()?;
            guard += 1;
            if guard > self.nodes.len() {
                break;
            }
        }
        None
    }

    /// True if at least one non-trashed milestone remains in this timeline.
    pub fn has_live_nodes(&self) -> bool {
        self.nodes.iter().any(|n| !n.trashed)
    }

    /// Marks any milestone referencing `path` as trashed (hidden from active timeline, recoverable
    /// on Restore from Trash), marks its descendants stale, and moves `active_node_id` onto the
    /// nearest surviving live milestone if needed. Returns `true` if a matching node was updated.
    pub fn mark_path_trashed(&mut self, path: &str) -> bool {
        let matching_ids: Vec<String> = self
            .nodes
            .iter()
            .filter(|n| n.output_path == path && !n.trashed)
            .map(|n| n.id.clone())
            .collect();
        if matching_ids.is_empty() {
            return false;
        }
        for id in &matching_ids {
            let desc = self.collect_descendants(id);
            if let Some(n) = self.node_mut(id) {
                n.trashed = true;
            }
            for did in desc {
                if let Some(d) = self.node_mut(&did) {
                    d.stale = true;
                }
            }
        }
        if self.active_node().is_some_and(|n| n.trashed) {
            if let Some(live_parent) = self.nearest_live_parent_id(&self.active_node_id) {
                self.active_node_id = live_parent;
            } else if let Some(any_live) = self.nodes.iter().find(|n| !n.trashed) {
                self.active_node_id = any_live.id.clone();
            }
        }
        true
    }

    /// Restores any previously trashed milestone referencing `path` back onto the active timeline.
    pub fn mark_path_restored(&mut self, path: &str) -> bool {
        let mut changed = false;
        for n in &mut self.nodes {
            if n.output_path == path && n.trashed {
                n.trashed = false;
                changed = true;
            }
        }
        changed
    }

    /// Permanently removes any milestone referencing `path` (reparenting any surviving children and
    /// marking them stale). Returns `true` if a node was removed.
    pub fn prune_path_permanently(&mut self, path: &str) -> bool {
        let matching_ids: Vec<String> = self
            .nodes
            .iter()
            .filter(|n| n.output_path == path)
            .map(|n| n.id.clone())
            .collect();
        if matching_ids.is_empty() {
            return false;
        }
        for id in matching_ids {
            if id == self.root_id {
                // Root deleted permanently: promote first surviving child (if any) to new Origin
                let first_child = self
                    .nodes
                    .iter()
                    .find(|n| n.parent_id.as_deref() == Some(id.as_str()))
                    .map(|n| n.id.clone());
                self.nodes.retain(|n| n.id != id);
                self.preferred_child.remove(&id);
                if let Some(new_root) = first_child {
                    for n in &mut self.nodes {
                        if n.id == new_root {
                            n.parent_id = None;
                            n.op = MilestoneOp::Origin;
                        } else if n.parent_id.as_deref() == Some(id.as_str()) {
                            n.parent_id = Some(new_root.clone());
                            n.stale = true;
                        }
                    }
                    self.root_id = new_root.clone();
                    if self.active_node_id == id {
                        self.active_node_id = new_root;
                    }
                }
            } else {
                let _ = self.delete_node(&id);
            }
        }
        true
    }

    /// Returns `true` iff `node_id` is a **historic milestone** (i.e., has at least one live
    /// downstream child). Newest branch tips are NOT historic milestones and stay in Action Panel.
    pub fn is_historic(&self, node_id: &str) -> bool {
        !self.children_of(node_id).is_empty()
    }

    /// Returns the newest tip node ID along the current active lineage.
    pub fn active_tip_id(&self) -> String {
        self.active_lineage()
            .last()
            .map(|n| n.id.clone())
            .unwrap_or_else(|| self.active_node_id.clone())
    }

    /// Marks `node_id` (if non-origin & non-suppressed) and all its downstream descendants stale
    /// so an explicit Replay from a clean historic milestone re-runs this step + downstream.
    pub fn mark_node_and_descendants_stale(&mut self, node_id: &str) -> usize {
        let mut count = 0usize;
        if node_id != self.root_id
            && let Some(n) = self.node_mut(node_id)
            && !n.suppressed
            && !n.trashed
        {
            n.stale = true;
            count += 1;
        }
        let descendants = self.collect_descendants(node_id);
        for did in descendants {
            if let Some(d) = self.node_mut(&did)
                && !d.trashed
            {
                d.stale = true;
                if !d.suppressed {
                    count += 1;
                }
            }
        }
        count
    }

    /// Builds multi-track swimlane rows in **strictly stable chronological creation order**
    /// (clicking any fork highlights it in place and NEVER swaps rows around!):
    /// - Row 0 starts at `root_id` and always follows each node's first-created live child.
    /// - Each sibling fork off any node at column `col` gets its own stable swimlane row below
    ///   starting at `start_col = col + 1` with `fork_from_col = Some(col)`.
    /// - Linear timelines return exactly 1 row (zero vertical overhead).
    pub fn swimlane_rows(&self) -> Vec<SwimlaneRow> {
        let mut rows: Vec<SwimlaneRow> = Vec::new();
        let mut placed: HashSet<String> = HashSet::new();
        let active_set: HashSet<String> = self
            .active_lineage()
            .into_iter()
            .map(|n| n.id.clone())
            .collect();

        // Row 0: strictly chronological primary track from root_id -> first-created child
        let mut main_nodes: Vec<MilestoneNode> = Vec::new();
        let mut cur_id = self.root_id.clone();
        let mut guard = 0usize;
        while guard <= self.nodes.len() {
            guard += 1;
            if placed.contains(&cur_id) {
                break;
            }
            let Some(node) = self.node(&cur_id).cloned() else {
                break;
            };
            if node.trashed {
                break;
            }
            placed.insert(cur_id.clone());
            main_nodes.push(node);
            let next_kids = self.children_of(&cur_id);
            let Some(first_kid) = next_kids.first() else {
                break;
            };
            cur_id = first_kid.id.clone();
        }
        if main_nodes.is_empty() {
            return rows;
        }
        let main_is_active = main_nodes.iter().any(|n| active_set.contains(&n.id));
        rows.push(SwimlaneRow {
            start_col: 0,
            fork_from_col: None,
            is_active_track: main_is_active,
            nodes: main_nodes,
        });

        // Stable creation-order pass over placed rows so forks stay permanently on their row!
        let mut row_idx = 0usize;
        while row_idx < rows.len() {
            let row_start = rows[row_idx].start_col;
            let row_node_ids: Vec<String> =
                rows[row_idx].nodes.iter().map(|n| n.id.clone()).collect();
            for (offset, nid) in row_node_ids.iter().enumerate() {
                let parent_col = row_start + offset;
                let kids: Vec<String> = self
                    .children_of(nid)
                    .into_iter()
                    .map(|c| c.id.clone())
                    .collect();
                for kid_id in kids {
                    if placed.contains(&kid_id) {
                        continue;
                    }
                    let mut branch_nodes: Vec<MilestoneNode> = Vec::new();
                    let mut cur_id = kid_id;
                    let mut guard = 0usize;
                    while guard <= self.nodes.len() {
                        guard += 1;
                        if placed.contains(&cur_id) {
                            break;
                        }
                        let Some(node) = self.node(&cur_id).cloned() else {
                            break;
                        };
                        if node.trashed {
                            break;
                        }
                        placed.insert(cur_id.clone());
                        branch_nodes.push(node);
                        let next_kids = self.children_of(&cur_id);
                        let Some(first_kid) = next_kids.first() else {
                            break;
                        };
                        cur_id = first_kid.id.clone();
                    }
                    if !branch_nodes.is_empty() {
                        let lane_active = branch_nodes.iter().any(|n| active_set.contains(&n.id));
                        rows.push(SwimlaneRow {
                            start_col: parent_col + 1,
                            fork_from_col: Some(parent_col),
                            is_active_track: lane_active,
                            nodes: branch_nodes,
                        });
                    }
                }
            }
            row_idx += 1;
        }
        rows
    }

    /// Returns every live branch tip (leaf) in this timeline along with its ancestor paths,
    /// enabling Gallery Stacks to hide intermediate steps while keeping **every branch tip** visible.
    pub fn live_branch_tips(&self) -> Vec<BranchTipInfo> {
        let mut leaves: Vec<&MilestoneNode> = self
            .nodes
            .iter()
            .filter(|n| !n.trashed && self.children_of(&n.id).is_empty())
            .collect();
        // Sort newest-created tip first so deterministic
        leaves.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| a.id.cmp(&b.id)));
        let has_forks = leaves.len() > 1;
        let mut out = Vec::with_capacity(leaves.len());
        for leaf in leaves {
            let mut chain: Vec<String> = Vec::new();
            let mut cur_parent = leaf.parent_id.clone();
            let mut guard = 0usize;
            while let Some(pid) = cur_parent {
                guard += 1;
                if guard > self.nodes.len() {
                    break;
                }
                let Some(pnode) = self.node(&pid) else {
                    break;
                };
                if !pnode.trashed {
                    chain.push(pnode.output_path.clone());
                }
                cur_parent = pnode.parent_id.clone();
            }
            chain.reverse();
            let step_count = chain.len() + 1;
            out.push(BranchTipInfo {
                root_id: self.root_id.clone(),
                tip_node_id: leaf.id.clone(),
                tip_path: leaf.output_path.clone(),
                ancestor_paths: chain,
                step_count,
                has_forks,
            });
        }
        out
    }

    /// Ordered stale (non-suppressed) milestones along the active lineage that need replay.
    pub fn stale_replay_chain(&self) -> Vec<MilestoneNode> {
        self.active_lineage()
            .into_iter()
            .filter(|n| n.stale && !n.suppressed && n.parent_id.is_some())
            .cloned()
            .collect()
    }

    /// Clears ONLY the pinned seed on `node_id` (NEVER touching its prompt or geometry!) and
    /// marks `node_id` + its downstream descendants stale for explicit Replay.
    pub fn reroll_node_seed(&mut self, node_id: &str) -> usize {
        if node_id == self.root_id {
            return 0;
        }
        if let Some(n) = self.node_mut(node_id) {
            n.op.set_seed(None);
        }
        self.mark_node_and_descendants_stale(node_id)
    }

    /// Marks `node_id` cleanly replayed with a fresh cached PNG path and optional resolved seed.
    pub fn mark_replayed(
        &mut self,
        node_id: &str,
        new_output_path: impl Into<String>,
        resolved_seed: Option<u64>,
    ) {
        self.mark_replayed_with_workflow(node_id, new_output_path, resolved_seed, None);
    }

    /// Marks `node_id` cleanly replayed with a fresh cached PNG path, optional resolved seed,
    /// and optional resolved workflow (reflecting live top-bar workflow overrides used on replay).
    pub fn mark_replayed_with_workflow(
        &mut self,
        node_id: &str,
        new_output_path: impl Into<String>,
        resolved_seed: Option<u64>,
        resolved_workflow: Option<String>,
    ) {
        if let Some(n) = self.node_mut(node_id) {
            n.output_path = new_output_path.into();
            n.stale = false;
            n.geometry_warning = None;
            if resolved_seed.is_some() {
                n.op.set_seed(resolved_seed);
            }
            if resolved_workflow.is_some() {
                n.op.set_workflow(resolved_workflow);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kobo_image::MaskBrushMode;

    #[test]
    fn timeline_undo_redo_auto_branch_suppress_mask_shift_and_replay_chain() {
        let mut tl = KoboTimeline::new_origin("/tmp/orig.png");
        let root = tl.root_id.clone();
        assert!(!tl.can_undo());
        assert!(!tl.can_redo());

        // Step 1: Outpaint +100 left
        let s1 = tl.append_child(
            &root,
            MilestoneOp::Outpaint {
                prompt: String::new(),
                workflow: Some("flux-inpaint-turbo".into()),
                seed: Some(111),
                pad: OutpaintPadding {
                    left: 100,
                    right: 100,
                    top: 0,
                    bottom: 0,
                },
                negative_prompt: None,
            },
            "/tmp/outpaint_1.png",
        );
        // Step 2: Inpaint mask at (200, 150)
        let s2 = tl.append_child(
            &s1,
            MilestoneOp::Inpaint {
                prompt: "brass compass".into(),
                workflow: Some("flux-inpaint-turbo".into()),
                seed: Some(222),
                strokes: vec![MaskStroke {
                    mode: MaskBrushMode::Paint,
                    radius_px: 20.0,
                    points: vec![(200.0, 150.0)],
                }],
                invert: false,
                negative_prompt: None,
            },
            "/tmp/inpaint_2.png",
        );
        assert!(tl.can_undo());
        assert!(!tl.can_redo());
        assert_eq!(tl.active_lineage().len(), 3);

        // Undo back to s1 -> auto-branch with a Cutout!
        assert_eq!(tl.undo().unwrap().id, s1);
        assert!(tl.can_redo());
        let s2_branch_b = tl.append_child(
            &s1,
            MilestoneOp::Cutout {
                workflow: Some("birefnet-cutout".into()),
                region: None,
                full_frame: false,
            },
            "/tmp/cutout_b.png",
        );
        let (b_idx, b_total, _) = tl.branch_info(&s2_branch_b).unwrap();
        assert_eq!((b_idx, b_total), (1, 2));

        // Cycle branch back to Attempt A (Inpaint s2)!
        assert_eq!(tl.cycle_branch(&s2_branch_b).unwrap().id, s2);
        assert_eq!(tl.active_node_id, s2);

        // Editing s1's Outpaint padding from L+100 -> L+160 auto-shifts s2's Inpaint mask by +60px
        // and marks s1 + s2 stale for explicit Replay Downstream!
        let stale_n = tl.update_node_op(
            &s1,
            MilestoneOp::Outpaint {
                prompt: String::new(),
                workflow: Some("flux-inpaint-turbo".into()),
                seed: Some(111),
                pad: OutpaintPadding {
                    left: 160,
                    right: 100,
                    top: 0,
                    bottom: 0,
                },
                negative_prompt: None,
            },
        );
        assert!(stale_n >= 2);
        if let MilestoneOp::Inpaint { strokes, .. } = &tl.node(&s2).unwrap().op {
            assert_eq!(strokes[0].points[0], (260.0, 150.0));
        } else {
            panic!("expected Inpaint op");
        }
        let chain = tl.stale_replay_chain();
        assert_eq!(chain.len(), 2);
        assert_eq!(chain[0].id, s1);
        assert_eq!(chain[1].id, s2);

        // Suppressing s1 skips it cleanly when computing s2's effective input path!
        tl.toggle_suppress(&s1);
        assert!(tl.node(&s1).unwrap().suppressed);
        assert_eq!(
            tl.effective_input_path(&s2).as_deref(),
            Some("/tmp/orig.png")
        );
        let chain_sup = tl.stale_replay_chain();
        assert_eq!(chain_sup.len(), 1);
        assert_eq!(chain_sup[0].id, s2);

        // Mark replayed clears stale cleanly
        tl.mark_replayed(&s2, "/tmp/inpaint_2_replayed.png", Some(333));
        assert!(!tl.node(&s2).unwrap().stale);
        assert_eq!(tl.node(&s2).unwrap().op.seed(), Some(333));

        // Historic vs Tip classification + Multi-track swimlanes + Every branch tip for Gallery Stacks!
        assert!(tl.is_historic(&root));
        assert!(tl.is_historic(&s1));
        assert!(!tl.is_historic(&s2));
        assert!(!tl.is_historic(&s2_branch_b));
        assert_eq!(tl.active_tip_id(), s2);
        let lanes = tl.swimlane_rows();
        assert_eq!(lanes.len(), 2, "Forked timeline must produce 2 swimlane rows");
        assert!(lanes[0].is_active_track && lanes[0].start_col == 0 && lanes[0].fork_from_col.is_none());
        assert_eq!(lanes[0].nodes.len(), 3);
        assert_eq!(lanes[0].nodes[2].id, s2);
        assert!(!lanes[1].is_active_track && lanes[1].start_col == 2 && lanes[1].fork_from_col == Some(1));
        assert_eq!(lanes[1].nodes.len(), 1);
        assert_eq!(lanes[1].nodes[0].id, s2_branch_b);
        // Stability invariant: scrubbing to s2_branch_b on Row 1 MUST keep Row 0 & Row 1 in the exact
        // same order (never jumping the clicked fork up to Row 0!).
        tl.scrub_to(&s2_branch_b);
        let lanes_after = tl.swimlane_rows();
        assert_eq!(lanes_after[0].nodes[2].id, s2, "Row 0 must remain stable when clicking Row 1");
        assert_eq!(lanes_after[1].nodes[0].id, s2_branch_b, "Row 1 must stay on Row 1 when clicked");
        assert!(lanes_after[1].is_active_track, "Row 1 highlights as active in place");
        tl.scrub_to(&s2);
        let tips = tl.live_branch_tips();
        assert_eq!(tips.len(), 2, "Forked timeline must expose both branch tips");
        assert!(tips.iter().all(|t| t.has_forks && t.step_count == 3));
        assert!(tips.iter().any(|t| t.tip_path == "/tmp/inpaint_2_replayed.png" && t.ancestor_paths == vec!["/tmp/orig.png", "/tmp/outpaint_1.png"]));
        assert!(tips.iter().any(|t| t.tip_path == "/tmp/cutout_b.png" && t.ancestor_paths == vec!["/tmp/orig.png", "/tmp/outpaint_1.png"]));
    }
}
