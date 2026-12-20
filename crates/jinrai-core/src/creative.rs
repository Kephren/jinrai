//! Phase 21: Creative & Ideation Toolkit core engine.
//!
//! Covers:
//! - Divergent Perspective Cards (`/diverge [--story | --visual | --product] <idea>`)
//! - Offline Creative Spark / Constraint Cards (`/spark [constraint | visual | story | palette | all]`)
//! - Concept-to-Mood-Strip 3-frame storyboard (`/mood [--go] <concept>`)
//! - Living Mood / Idea Board (`moodboard.md` in the active Workspace)

use anyhow::{Context, Result, anyhow};
use std::path::{Path, PathBuf};

pub const MOODBOARD_FILENAME: &str = "moodboard.md";

// ─── 1. Divergent Perspective Cards (/diverge) ───────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DivergePreset {
    Auto,
    Story,
    Visual,
    Product,
}

impl DivergePreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Creative Lenses",
            Self::Story => "Story Lenses",
            Self::Visual => "Visual Lenses",
            Self::Product => "Product Lenses",
        }
    }

    pub fn flag_name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Story => "story",
            Self::Visual => "visual",
            Self::Product => "product",
        }
    }

    pub fn lenses(self) -> [(&'static str, &'static str); 4] {
        match self {
            Self::Auto => [
                (
                    "Unconventional",
                    "Flip an unspoken assumption or combine two unexpected worlds.",
                ),
                (
                    "Minimal / Grounded",
                    "Strip away ornament until only the stark, essential core remains.",
                ),
                (
                    "Contrarian / Subversive",
                    "Invert the expected perspective, hero, or moral center.",
                ),
                (
                    "Visual / Sensory",
                    "Lead with striking imagery, texture, sound, light, and physical detail.",
                ),
            ],
            Self::Story => [
                (
                    "Character Twist",
                    "Reframe the idea around a secret contradiction or reluctant protagonist.",
                ),
                (
                    "Setting Shift",
                    "Transplant the premise into an unexpected era, climate, or social hierarchy.",
                ),
                (
                    "Conflict Escalation",
                    "Tighten the ticking clock or turn an ally into the primary obstacle.",
                ),
                (
                    "Subtext / Theme",
                    "Build around what goes unsaid—an emotional undercurrent driving every scene.",
                ),
            ],
            Self::Visual => [
                (
                    "Lighting & Mood",
                    "Anchor the image in bold light quality, shadow geometry, and atmosphere.",
                ),
                (
                    "Composition & Camera",
                    "Play with lens choice, negative space, scale contrast, and vantage point.",
                ),
                (
                    "Material & Color",
                    "Lead with tactile surfaces, patina, and an unexpected disciplined color palette.",
                ),
                (
                    "Wildcard",
                    "Push into surreal, graphic, or medium-bending visual territory.",
                ),
            ],
            Self::Product => [
                (
                    "First-Principles Minimal",
                    "Solve the root problem with 10% of the usual features and zero friction.",
                ),
                (
                    "Contrarian Niche",
                    "Design unapologetically for one overlooked, obsessive power-user group.",
                ),
                (
                    "Delight & Craft",
                    "Make one tactile micro-interaction or workflow feel unforgettable.",
                ),
                (
                    "10x Constraint",
                    "Assume offline-only, single-screen, or zero-config—turn the constraint into the moat.",
                ),
            ],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DivergeRequest {
    pub preset: DivergePreset,
    pub seed: String,
}

/// Parses `/diverge [--story | --visual | --product] <idea>` (also accepts `story:` / `visual:` / `product:`).
pub fn parse_diverge_args(raw: &str) -> DivergeRequest {
    let trimmed = raw.trim();
    let mut preset = DivergePreset::Auto;
    let mut rest = trimmed;

    let first_end = trimmed
        .find(char::is_whitespace)
        .unwrap_or(trimmed.len());
    let first = &trimmed[..first_end];
    let matched_preset = match first.to_ascii_lowercase().as_str() {
        "--story" | "-s" | "story:" => Some(DivergePreset::Story),
        "--visual" | "-v" | "visual:" => Some(DivergePreset::Visual),
        "--product" | "-p" | "product:" => Some(DivergePreset::Product),
        "--auto" => Some(DivergePreset::Auto),
        _ => None,
    };
    if let Some(p) = matched_preset {
        preset = p;
        rest = trimmed[first_end..].trim();
    }

    DivergeRequest {
        preset,
        seed: rest.to_string(),
    }
}

/// System prompt tuned for small & medium local LLMs (`gemma4`, `qwen3`) to output 4 crisp,
/// genuinely distinct creative perspective cards without rambling.
pub fn build_diverge_system_prompt(preset: DivergePreset) -> String {
    let lenses = preset.lenses();
    let mut out = String::from(
        "You are Jinrai's Divergent Ideation Partner. Given a seed idea, generate EXACTLY 4 genuinely contrasting creative directions—never repeat the same idea with cosmetic synonyms.\n\n",
    );
    out.push_str("Use this exact Markdown structure so Jinrai can attach interactive actions to each card:\n\n");
    for (i, (name, guidance)) in lenses.iter().enumerate() {
        out.push_str(&format!(
            "### {}. {} — <Punchy 3–6 word title>\n<2–3 concrete, vivid sentences following this lens: {}>\n\n",
            i + 1,
            name,
            guidance
        ));
    }
    out.push_str(
        "Rules:\n\
         - Output ONLY the 4 `### 1.`..`### 4.` sections (no intro, no conclusion, no extra headings).\n\
         - Be specific, concrete, and surprising. Avoid generic clichés and filler.\n\
         - Keep each card tight (45–85 words).",
    );
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DivergeCard {
    /// 1-based index (`1..=4`).
    pub index: usize,
    pub heading: String,
    pub body: String,
}

impl DivergeCard {
    /// Compact text suitable for pulling into Prompt or seeding a branched session.
    pub fn prompt_text(&self) -> String {
        if self.body.trim().is_empty() {
            self.heading.clone()
        } else {
            format!("{}\n\n{}", self.heading, self.body.trim())
        }
    }
}

/// Extracts `### 1. ...` through `### 4. ...` divergent perspective cards from an assistant reply.
pub fn extract_diverge_cards(markdown: &str) -> Vec<DivergeCard> {
    let mut cards: Vec<DivergeCard> = Vec::new();
    let mut cur_idx: Option<usize> = None;
    let mut cur_heading = String::new();
    let mut cur_lines: Vec<String> = Vec::new();

    let flush = |cards: &mut Vec<DivergeCard>,
                 idx: &mut Option<usize>,
                 heading: &mut String,
                 lines: &mut Vec<String>| {
        if let Some(n) = idx.take() {
            let body = lines.join("\n").trim().to_string();
            if !heading.trim().is_empty() || !body.is_empty() {
                cards.push(DivergeCard {
                    index: n,
                    heading: heading.trim().to_string(),
                    body,
                });
            }
            heading.clear();
            lines.clear();
        }
    };

    for line in markdown.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("### ").or_else(|| t.strip_prefix("## ")) {
            let r = rest.trim();
            // Match `1. ...`, `2. ...`, `3. ...`, `4. ...` (not `Frame 1`, which belongs to /mood)
            if let Some((num_s, after)) = r.split_once('.')
                && let Ok(n) = num_s.trim().parse::<usize>()
                && (1..=6).contains(&n)
                && !after.trim().is_empty()
            {
                flush(&mut cards, &mut cur_idx, &mut cur_heading, &mut cur_lines);
                cur_idx = Some(n);
                cur_heading = after.trim().to_string();
                continue;
            }
            // Any non-numbered section heading ends the current card so unrelated follow-up
            // sections (e.g. `## Two Common Follow-up Questions`) never bleed into card body.
            flush(&mut cards, &mut cur_idx, &mut cur_heading, &mut cur_lines);
            continue;
        }
        if t.starts_with("# ") || t.starts_with("#### ") || t == "---" || t == "***" {
            flush(&mut cards, &mut cur_idx, &mut cur_heading, &mut cur_lines);
            continue;
        }
        if cur_idx.is_some() {
            cur_lines.push(line.to_string());
        }
    }
    flush(&mut cards, &mut cur_idx, &mut cur_heading, &mut cur_lines);
    cards
}

// ─── 2. Offline Creative Spark / Constraint Cards (/spark) ───────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SparkCategory {
    All,
    Constraint,
    Visual,
    Story,
    Palette,
}

impl SparkCategory {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "constraint" | "constraints" | "oblique" | "rule" => Self::Constraint,
            "visual" | "vis" | "image" | "camera" | "light" => Self::Visual,
            "story" | "narrative" | "plot" | "writing" | "prose" => Self::Story,
            "palette" | "color" | "colour" | "colors" | "hex" => Self::Palette,
            _ => Self::All,
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Constraint => "constraint",
            Self::Visual => "visual",
            Self::Story => "story",
            Self::Palette => "palette",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Spark",
            Self::Constraint => "Constraint",
            Self::Visual => "Visual Spark",
            Self::Story => "Story Spark",
            Self::Palette => "Color Palette",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreativeSpark {
    pub category: SparkCategory,
    pub title: String,
    pub body: String,
    /// Optional hex swatches (non-empty for `Palette` sparks).
    pub hex_colors: Vec<String>,
}

const CONSTRAINT_SPARKS: &[(&str, &str)] = &[
    ("Remove the Centerpiece", "Take out the single most obvious element and let the negative space carry the weight."),
    ("Start Five Minutes Too Late", "Skip the setup entirely. Drop into the aftermath and let the reader infer what broke."),
    ("One Room, One Object", "Confine the entire scene or composition to a single physical space anchored by one worn object."),
    ("Invert the Temperature", "If the idea feels hot, frantic, or loud—make it glacial, patient, and hushed (or vice versa)."),
    ("Honor the Flaw", "Treat the weirdest mistake or roughest seam in your draft as the deliberate signature motif."),
    ("Cut Half the Adjectives", "Replace every atmospheric modifier with one concrete verb or physical measurement."),
    ("Tell It Through Maintenance", "Show the world through the people who sweep, oil, mend, or catalog it after hours."),
    ("Make the Background Loud", "Keep the main subject restrained while the periphery carries all the motion and drama."),
    ("Three-Material Limit", "Restrict the entire scene to exactly three materials (e.g., wet slate, oxidized copper, unbleached linen)."),
    ("Wrong Scale", "Make something monumental fit in a coat pocket, or blow a fragile miniature up to architectural scale."),
    ("No Explanations Allowed", "Refuse to justify how the strange thing works; behave as if everyone has lived with it for decades."),
    ("Echo the Opening in Reverse", "End on the same image you started with, altered by one quiet irreversible detail."),
    ("Borrow a Rival Medium", "Draft this prose scene as if it were an architectural blueprint, or compose this image like a chamber fugue."),
    ("Silence One Sense", "Remove sight or speech from the beat; build every cue from weight, temperature, grit, and echo."),
    ("Shift the Witness", "Tell the moment from the viewpoint of someone standing across the street who only catches half of it."),
    ("Half-Speed", "Slow a 3-second action into a deliberate ritual where every micro-hesitation matters."),
    ("Unreliable Artifact", "Anchor the idea in a found document, annotated map, ledger margin, or mislabeled photograph."),
    ("Cut the Safety Net", "Delete the comforting qualifier or hedged ending; commit to the sharpest version of the claim."),
    ("Second-Hand Glory", "Everything here was built for another purpose a century ago and repurposed with duct tape and brass."),
    ("Rule of One Color", "Desaturate the whole palette except for a single recurring accent hue that tracks tension."),
    ("Before the Crowd Arrives", "Capture the charged stillness twenty minutes before an event—chairs aligned, dust floating, lights warming."),
    ("Friction First", "Do not smooth out the obstacle; make the physical awkwardness of the tool the heart of the scene."),
    ("Compress to Postcard", "If the entire concept had to fit on the back of one stamped postcard, what single line survives?"),
    ("Wrong Weather for the Emotion", "Stage a grief scene under blinding midday sun, or a triumph in damp, indifferent drizzle."),
    ("Leave the Door Cracked", "End one beat before resolution so the audience's imagination finishes the final step."),
];

const VISUAL_SPARKS: &[(&str, &str)] = &[
    ("Sodium-Vapor Rain", "Wet asphalt reflecting amber streetlamps against deep petrol-blue shadow; 35mm lens, shallow haze."),
    ("Clerestory Dust Shafts", "High narrow windows cutting diagonal bars of pale gold through cool stone stillness; quiet architectural gravity."),
    ("Anamorphic Horizon", "Ultra-wide 21:9 framing with tiny human figure anchored in the lower third under an immense layered sky."),
    ("Tactile Macro Patina", "Tight 85mm close-up on hand-hammered brass, salt-pitted cedar, and frayed linen thread; soft north-window side light."),
    ("Overcast Chalk Light", "Diffused coastal fog eliminating harsh shadows; muted mineral tones with one saturated vermilion detail."),
    ("Backlit Rim Silhouette", "Strong low sun directly behind the subject igniting dust, steam, and hair edges while foreground falls into velvety shadow."),
    ("High-Angle Isometric Calm", "Elevated three-quarter vantage revealing intersecting geometry, tiny clues, and lived-in clutter."),
    ("Candlelit Chiaroscuro", "Single warm tungsten pool illuminating faces and polished wood while corners dissolve into warm umber darkness."),
    ("Glasshouse Condensation", "View partially obscured through misted botanical glass; crisp droplets in foreground, luminous emerald blur beyond."),
    ("Woodblock Graphic Contrast", "Bold silhouette shapes, crisp planar shadows, textured handmade paper grain, restrained four-ink palette."),
    ("Blue-Hour Windows", "Deep twilight exterior against glowing amber interior windows telling three separate stories at once."),
    ("Low-Angle Monumentality", "24mm lens near ground level looking upward to make an ordinary doorway or machine feel mythic."),
    ("Sun-Bleached Editorial", "High-key noon sunlight on whitewashed plaster, terracotta, and cobalt shadow; crisp medium-format film grain."),
    ("Reflected Twin", "Compose the primary subject upside-down inside a rain puddle, brass kettle, or train window."),
    ("Motion-Blurred Passage", "Long-exposure streak of moving lights or fabric slicing past one razor-sharp stationary anchor."),
    ("Museum Vitrine", "Curated artifacts arranged with scholarly precision on raw felt under tight overhead spot lighting."),
    ("Frost & Ember", "Crisp pale frost crystals framing a faint coal-orange glow deep inside dark ironwork."),
    ("Layered Fore-Mid-Back", "Frame through dark out-of-focus foliage or archway into a sunlit mid-ground subject and misty distant ridge."),
    ("Paper Cutout Depth", "Clean overlapping silhouette planes with soft cast shadows between each depth layer."),
    ("Nocturne Neon Mist", "Wet cedar eaves and drifting steam catching cyan and coral signage reflected across dark canal water."),
    ("Brutalist Sunlight", "Sharp geometric sunbeam slicing across poured board-formed concrete with one climbing green vine."),
    ("Golden Hour Dust Cloud", "Warm late-afternoon sun turning airborne flour, chalk, or road dust into a luminous theatrical curtain."),
    ("Storm-Lit Meadow", "Slate-black thunderhead backdrop behind foreground grass lit brightly by a narrow break in the clouds."),
    ("Ink & Wash Margin", "Loose expressive brushwork dissolving into clean cream paper at the edges, tight linework only at the focal eye."),
    ("Submerged Caustics", "Rippling sunlit caustic patterns dancing across tiled walls, submerged stone steps, and drifting silt."),
];

const STORY_SPARKS: &[(&str, &str)] = &[
    ("The Borrowed Key", "Someone returns a key they were never supposed to have—and the lock it fits no longer exists."),
    ("Polite Sabotage", "Two rivals forced to cooperate through an entire formal dinner while quietly dismantling each other's plan."),
    ("Outlived Prophecy", "The great event arrived ten years ago, nothing changed, and the keepers of the shrine still have bills to pay."),
    ("Translation Drift", "A treaty, recipe, or love letter has been mistranslated by one crucial word for three generations."),
    ("The Quiet Defector", "A lifelong true believer notices one small administrative cruelty and begins leaving tiny doors unlocked."),
    ("Inventory Discrepancy", "An archivist discovers one extra room on the original floorplan that does not appear from the hallway."),
    ("The Wrong Mentor", "The apprentice learns far more from watching the master's nervous habits than from any formal lesson."),
    ("Temporary Truce", "A blizzard, power outage, or ferry delay traps two strangers who recognize each other from a rumor."),
    ("Inherited Debt", "The protagonist receives a coveted workshop, ship, or title—along with a ledger of three bizarre favors owed."),
    ("Forged Original", "Everyone reveres a famous relic; only its restorer knows the real one is sitting in a kitchen drawer."),
    ("Too Late to Apologize", "A message sent years ago finally arrives on the exact morning the sender vowed to move on."),
    ("The Mapmaker's Lie", "A cartographer deliberately drew a non-existent island to catch plagiarists—now a ship claims to have landed there."),
    ("Small Mercy, Big Fallout", "Sparing one minor rule-breaker sets off an unexpected chain reaction across the whole institution."),
    ("Competent Antagonist", "The opposing side is neither foolish nor cruel—they are solving the same crisis with an incompatible priority."),
    ("The Last Day of a Craft", "Follow the final shift of an obsolete lighthouse, printshop, or telegraph station before automation takes over."),
    ("Uninvited Witness", "A child, courier, or night janitor overhears a pivotal decision and misunderstands the stakes just enough to act."),
    ("Ritual Without Memory", "A town fiercely maintains an annual custom whose original practical warning everyone has forgotten."),
    ("Two Clocks", "One character believes they have weeks; the other knows the deadline expires before sundown."),
    ("The Cost of Proof", "Proving innocence requires exposing the one secret the protagonist promised never to reveal."),
    ("Homecoming Stranger", "Returning to a childhood harbor after fifteen years—the landmarks shrank, the tides shifted, and one friend never left."),
    ("Double-Booked Sanctuary", "A secret hiding place is already occupied by someone fleeing the exact opposite faction."),
    ("The Helpful Ghost in the Ledger", "Marginalia left by a predecessor predicts the exact crises unfolding this week."),
    ("Broken Instrument", "A navigator's trusted compass, barometer, or astrolabe begins pointing toward something other than north."),
    ("Price of Convenience", "A miraculous shortcut saves hours every day—and quietly erodes the skill needed when it fails."),
    ("Unexpected Heir", "The estate, code, or craft passes not to the ambitious prodigy, but to the person who only wanted to keep it safe."),
];

const PALETTE_SPARKS: &[(&str, &str, &[&str])] = &[
    ("Harbor Brass & Fog", "Weathered maritime slate, damp limestone, oxidized lantern brass, and signal rust.", &["#1E2A32", "#526570", "#C89B3C", "#A44A3F", "#E6E2D6"]),
    ("Kyoto Moss & Cedar", "Shaded temple moss, charred cedar sugi-ban, stone lantern gray, and persimmon lacquer.", &["#232620", "#4A6144", "#7E8C6E", "#C95B34", "#ECE6D8"]),
    ("Desert Chalk & Cobalt", "Sun-bleached adobe, terracotta dust, deep shadow indigo, and glazed cobalt tile.", &["#1D3557", "#457B9D", "#C86D51", "#E0B98B", "#F5EFE6"]),
    ("Nocturne Rain & Sodium", "Midnight petrol, wet concrete, warm sodium amber, and distant cyan signage.", &["#111827", "#2A3B4C", "#38BDF8", "#F59E0B", "#E2E8F0"]),
    ("Botanical Vellum", "Archival cream paper, walnut ink, pressed sage, dried lavender, and ochre wash.", &["#2E2620", "#6B7F5E", "#9C89A6", "#C9963B", "#F4ECD8"]),
    ("Nordic Frost & Ember", "Glacial mist, pine shadow, birch bark, and hearth-coal vermilion.", &["#1B262C", "#4B6470", "#9CB4BF", "#D95D39", "#F1F5F7"]),
    ("Oxidized Copper Workshop", "Cast-iron charcoal, verdigris patina, burnished copper, and raw canvas.", &["#222426", "#3E7C74", "#72A89C", "#B86B43", "#E8DFD1"]),
    ("Velvet Cinema Dusk", "Deep plum twilight, muted rosewood, antique gold, and soft tungsten cream.", &["#1F172A", "#4C2A4F", "#9E4F5B", "#D4A359", "#F3E8D9"]),
    ("Tidepool Mineral", "Basalt rock, kelp olive, seafoam turquoise, bleached shell, and coral fleck.", &["#1F2421", "#3B5249", "#519872", "#E07A5F", "#EAE4D3"]),
    ("Editorial Risograph", "Soy-black ink, fluorescent coral, cobalt blue, mustard highlight, warm newsprint.", &["#1C1C1E", "#26547C", "#EF476F", "#FFD166", "#F7F3E9"]),
    ("Alpine Dawn", "Cold granite shadow, alpenglow rose, glacier blue, lichen gold, and crisp snow.", &["#242F40", "#5C7EA6", "#D98695", "#C7A94E", "#F4F6F8"]),
    ("Smoked Tea & Saffron", "Roasted oolong brown, smoked parchment, spiced saffron, and cardamom green.", &["#2B1E17", "#6B4423", "#D98E2B", "#6D8259", "#EFE5D1"]),
    ("Monochrome Ink & Vermilion", "Sumi ink charcoal, wet stone gray, misty silver, rice paper, and a single cinnabar seal.", &["#171717", "#404040", "#8C8C8C", "#D63A2F", "#F2EFE9"]),
    ("Storm-Lit Meadow", "Thunderhead navy, wet sage, sunlit chartreuse grass, and warm wheat.", &["#1C2536", "#4A5D52", "#9AB85D", "#D9B45A", "#EDF0E4"]),
    ("Solarpunk Glasshouse", "Deep forest canopy, sunlit leaf, brushed brass frame, sky glass, and cream limestone.", &["#1B3B2B", "#4F8A5B", "#9BD1E5", "#D4A24C", "#F6F2E7"]),
];

/// Rolls a zero-token offline [`CreativeSpark`] for the given category using the supplied seed
/// (e.g. monotonic counter XOR system nanos).
pub fn roll_spark(category: SparkCategory, seed: u64) -> CreativeSpark {
    let pick = |len: usize, mix: u64| -> usize {
        // SplitMix64 one-step avalanche so consecutive seeds spread cleanly across categories/items.
        let mut z = seed.wrapping_add(mix).wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z as usize) % len.max(1)
    };

    let resolved = match category {
        SparkCategory::All => match pick(4, 17) {
            0 => SparkCategory::Constraint,
            1 => SparkCategory::Visual,
            2 => SparkCategory::Story,
            _ => SparkCategory::Palette,
        },
        other => other,
    };

    match resolved {
        SparkCategory::Constraint => {
            let (t, b) = CONSTRAINT_SPARKS[pick(CONSTRAINT_SPARKS.len(), 101)];
            CreativeSpark {
                category: SparkCategory::Constraint,
                title: t.to_string(),
                body: b.to_string(),
                hex_colors: Vec::new(),
            }
        }
        SparkCategory::Visual => {
            let (t, b) = VISUAL_SPARKS[pick(VISUAL_SPARKS.len(), 211)];
            CreativeSpark {
                category: SparkCategory::Visual,
                title: t.to_string(),
                body: b.to_string(),
                hex_colors: Vec::new(),
            }
        }
        SparkCategory::Story => {
            let (t, b) = STORY_SPARKS[pick(STORY_SPARKS.len(), 307)];
            CreativeSpark {
                category: SparkCategory::Story,
                title: t.to_string(),
                body: b.to_string(),
                hex_colors: Vec::new(),
            }
        }
        SparkCategory::Palette => {
            let (t, b, hexes) = PALETTE_SPARKS[pick(PALETTE_SPARKS.len(), 409)];
            CreativeSpark {
                category: SparkCategory::Palette,
                title: t.to_string(),
                body: b.to_string(),
                hex_colors: hexes.iter().map(|s| (*s).to_string()).collect(),
            }
        }
        SparkCategory::All => unreachable!(),
    }
}

impl CreativeSpark {
    /// Clean single-paragraph text for pulling into Prompt or inserting into `moodboard.md`.
    pub fn prompt_text(&self) -> String {
        if self.hex_colors.is_empty() {
            format!("{}: {}", self.title, self.body)
        } else {
            format!(
                "{} ({}): {}",
                self.title,
                self.hex_colors.join(", "),
                self.body
            )
        }
    }

    /// Formats the spark as a crisp Markdown card for Results.
    pub fn to_markdown(&self) -> String {
        let mut md = format!("### ✦ {} — {}\n\n{}\n", self.category.label(), self.title, self.body);
        if !self.hex_colors.is_empty() {
            let codes = self
                .hex_colors
                .iter()
                .map(|c| format!("`{c}`"))
                .collect::<Vec<_>>()
                .join(" · ");
            md.push_str(&format!("\n**Palette:** {codes}\n"));
        }
        md
    }
}

// ─── 3. Concept-to-Mood-Strip (/mood [--go] <concept>) ───────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoodRequest {
    pub auto_render: bool,
    pub concept: String,
}

pub fn parse_mood_args(raw: &str) -> MoodRequest {
    let trimmed = raw.trim();
    let first_end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    let first = &trimmed[..first_end];
    if matches!(
        first.to_ascii_lowercase().as_str(),
        "--go" | "--render" | "-g" | "go:"
    ) {
        MoodRequest {
            auto_render: true,
            concept: trimmed[first_end..].trim().to_string(),
        }
    } else {
        MoodRequest {
            auto_render: false,
            concept: trimmed.to_string(),
        }
    }
}

pub fn build_mood_strip_system_prompt() -> String {
    "You are Jinrai's Visual Storyboard Director. Given a concept, scene, or character note, craft a cohesive **3-frame visual mood strip** sharing consistent palette, lighting, and world texture.\n\n\
     Use this exact Markdown structure so Jinrai can render all 3 frames straight into ComfyUI & Deck:\n\n\
     ### Frame 1 — Establishing\n\
     ```prompt\n\
     <Rich, concrete image generation prompt for the wide establishing shot>\n\
     ```\n\n\
     ### Frame 2 — Focal Detail\n\
     ```prompt\n\
     <Rich, concrete image generation prompt for the intimate subject or tactile close-up>\n\
     ```\n\n\
     ### Frame 3 — Atmosphere\n\
     ```prompt\n\
     <Rich, concrete image generation prompt for the mood, light, or environmental beat>\n\
     ```\n\n\
     Rules:\n\
     - Output ONLY the 3 `### Frame N` sections with one ```prompt fenced block each.\n\
     - Keep each prompt natural, visual, and ready for diffusion (40–90 words, no technical jargon like '--ar' or '8k masterpiece')."
        .to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoodFrame {
    /// 1-based frame index (`1..=3`).
    pub index: usize,
    pub title: String,
    pub prompt: String,
}

/// Extracts `### Frame 1`..`### Frame 3` prompts from an assistant `/mood` reply.
pub fn extract_mood_frames(markdown: &str) -> Vec<MoodFrame> {
    let mut frames: Vec<MoodFrame> = Vec::new();
    let mut cur_idx: Option<usize> = None;
    let mut cur_title = String::new();
    let mut in_fence = false;
    let mut fence_lines: Vec<String> = Vec::new();
    let mut plain_lines: Vec<String> = Vec::new();

    let flush = |frames: &mut Vec<MoodFrame>,
                 idx: &mut Option<usize>,
                 title: &mut String,
                 fence: &mut Vec<String>,
                 plain: &mut Vec<String>| {
        if let Some(n) = idx.take() {
            let prompt = if !fence.is_empty() {
                fence.join("\n").trim().to_string()
            } else {
                plain.join("\n").trim().to_string()
            };
            if !prompt.is_empty() {
                frames.push(MoodFrame {
                    index: n,
                    title: title.trim().to_string(),
                    prompt,
                });
            }
            title.clear();
            fence.clear();
            plain.clear();
        }
    };

    for line in markdown.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("### ").or_else(|| t.strip_prefix("## ")) {
            let r = rest.trim();
            let low = r.to_ascii_lowercase();
            if low.starts_with("frame ") {
                let after_frame = r[6..].trim();
                let num_end = after_frame
                    .find(|c: char| !c.is_ascii_digit())
                    .unwrap_or(after_frame.len());
                if let Ok(n) = after_frame[..num_end].parse::<usize>()
                    && (1..=6).contains(&n)
                {
                    flush(
                        &mut frames,
                        &mut cur_idx,
                        &mut cur_title,
                        &mut fence_lines,
                        &mut plain_lines,
                    );
                    in_fence = false;
                    cur_idx = Some(n);
                    let title_rest = after_frame[num_end..]
                        .trim_start_matches([' ', '-', '—', '–', ':', '.'])
                        .trim();
                    cur_title = if title_rest.is_empty() {
                        format!("Frame {n}")
                    } else {
                        title_rest.to_string()
                    };
                    continue;
                }
            }
        }
        if cur_idx.is_some() {
            if t.starts_with("```") {
                in_fence = !in_fence;
                continue;
            }
            if in_fence {
                fence_lines.push(line.to_string());
            } else if !t.is_empty() {
                plain_lines.push(t.to_string());
            }
        }
    }
    flush(
        &mut frames,
        &mut cur_idx,
        &mut cur_title,
        &mut fence_lines,
        &mut plain_lines,
    );
    frames
}

// ─── 4. Living Mood / Idea Board (moodboard.md) ──────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardCommand {
    Open,
    Pin,
    AddNote(String),
    AddPalette { name: String, hex_colors: Vec<String> },
}

/// Parses `/board [open | pin | add <note> | palette #hex1,#hex2 [name]]`.
pub fn parse_board_args(raw: &str) -> BoardCommand {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("open") {
        return BoardCommand::Open;
    }
    let first_end = trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    let sub = trimmed[..first_end].to_ascii_lowercase();
    let rest = trimmed[first_end..].trim();

    match sub.as_str() {
        "pin" => BoardCommand::Pin,
        "add" | "note" => {
            if rest.is_empty() {
                BoardCommand::Open
            } else {
                BoardCommand::AddNote(rest.to_string())
            }
        }
        "palette" | "color" | "colors" => {
            let mut hexes = Vec::new();
            let mut name_parts = Vec::new();
            for tok in rest.split([',', ' ']).map(str::trim).filter(|s| !s.is_empty()) {
                let norm = tok.trim_start_matches('#');
                if (norm.len() == 6 || norm.len() == 3)
                    && norm.chars().all(|c| c.is_ascii_hexdigit())
                {
                    hexes.push(format!("#{}", norm.to_ascii_uppercase()));
                } else {
                    name_parts.push(tok);
                }
            }
            if hexes.is_empty() {
                BoardCommand::AddNote(rest.to_string())
            } else {
                let name = if name_parts.is_empty() {
                    "Custom Palette".to_string()
                } else {
                    name_parts.join(" ")
                };
                BoardCommand::AddPalette {
                    name,
                    hex_colors: hexes,
                }
            }
        }
        _ => BoardCommand::AddNote(trimmed.to_string()),
    }
}

const DEFAULT_MOODBOARD_TEMPLATE: &str = "# Mood & Idea Board\n\n\
> Living creative board — pin with `/pin moodboard.md` to feed visuals, snippets, palettes, and notes directly into context.\n\n\
## Visuals\n\n\
## Snippets\n\n\
## Palettes\n\n\
## Notes\n";

/// Ensures `<workspace_dir>/moodboard.md` exists and returns its path.
pub fn ensure_moodboard(workspace_dir: &Path) -> Result<PathBuf> {
    let path = workspace_dir.join(MOODBOARD_FILENAME);
    if !path.exists() {
        std::fs::write(&path, DEFAULT_MOODBOARD_TEMPLATE)
            .with_context(|| format!("failed to create {}", path.display()))?;
    }
    Ok(path)
}

/// Inserts `entry_block` at the end of a `## <section>` in `moodboard.md` without disturbing
/// any other user edits. Creates the section if missing.
fn append_to_moodboard_section(
    workspace_dir: &Path,
    section_name: &str,
    entry_block: &str,
) -> Result<PathBuf> {
    let path = ensure_moodboard(workspace_dir)?;
    let existing = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let target_hdr = format!("## {section_name}");
    let entry_clean = entry_block.trim();
    if entry_clean.is_empty() {
        return Err(anyhow!("cannot append empty entry to moodboard"));
    }

    let lines: Vec<&str> = existing.lines().collect();
    let mut sec_start: Option<usize> = None;
    let mut sec_end: usize = lines.len();

    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        if sec_start.is_none() {
            if t.eq_ignore_ascii_case(&target_hdr) {
                sec_start = Some(i);
            }
        } else if t.starts_with("## ") {
            sec_end = i;
            break;
        }
    }

    let updated = if let Some(_start) = sec_start {
        let mut out_lines: Vec<String> = lines[..sec_end]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        // Trim trailing blank lines right before insertion so spacing stays tidy
        while out_lines.last().is_some_and(|l| l.trim().is_empty()) {
            out_lines.pop();
        }
        out_lines.push(String::new());
        for l in entry_clean.lines() {
            out_lines.push(l.to_string());
        }
        if sec_end < lines.len() {
            out_lines.push(String::new());
            for l in &lines[sec_end..] {
                out_lines.push((*l).to_string());
            }
        }
        let mut s = out_lines.join("\n");
        if !s.ends_with('\n') {
            s.push('\n');
        }
        s
    } else {
        let mut s = existing;
        if !s.ends_with('\n') {
            s.push('\n');
        }
        s.push_str(&format!("\n{target_hdr}\n\n{entry_clean}\n"));
        s
    };

    std::fs::write(&path, updated)
        .with_context(|| format!("failed to write {}", path.display()))?;
    Ok(path)
}

pub fn append_moodboard_visual(
    workspace_dir: &Path,
    image_path: &Path,
    caption: &str,
    prompt_excerpt: &str,
) -> Result<PathBuf> {
    let encoded = image_path
        .to_string_lossy()
        .replace(' ', "%20");
    let cap = if caption.trim().is_empty() {
        image_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Render")
    } else {
        caption.trim()
    };
    let mut block = format!("![{cap}](file://{encoded})\n*{cap}*");
    let excerpt = prompt_excerpt.trim();
    if !excerpt.is_empty() {
        let clipped: String = excerpt.chars().take(220).collect();
        let ellipsis = if excerpt.chars().count() > 220 { "…" } else { "" };
        block.push_str(&format!("\n> {clipped}{ellipsis}"));
    }
    append_to_moodboard_section(workspace_dir, "Visuals", &block)
}

pub fn append_moodboard_snippet(
    workspace_dir: &Path,
    title: &str,
    text: &str,
) -> Result<PathBuf> {
    let t = title.trim();
    let body = text.trim();
    let block = if t.is_empty() {
        format!("- {body}")
    } else {
        format!("### {t}\n{body}")
    };
    append_to_moodboard_section(workspace_dir, "Snippets", &block)
}

pub fn append_moodboard_palette(
    workspace_dir: &Path,
    name: &str,
    hex_colors: &[String],
    note: &str,
) -> Result<PathBuf> {
    let chips = hex_colors
        .iter()
        .map(|h| format!("`{h}`"))
        .collect::<Vec<_>>()
        .join(" · ");
    let mut block = format!("- **{}:** {chips}", name.trim());
    if !note.trim().is_empty() {
        block.push_str(&format!(" — {}", note.trim()));
    }
    append_to_moodboard_section(workspace_dir, "Palettes", &block)
}

pub fn append_moodboard_note(workspace_dir: &Path, note: &str) -> Result<PathBuf> {
    let block = format!("- {}", note.trim());
    append_to_moodboard_section(workspace_dir, "Notes", &block)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn parses_diverge_presets_and_extracts_cards() {
        let r1 = parse_diverge_args("--visual brass lighthouse in fog");
        assert_eq!(r1.preset, DivergePreset::Visual);
        assert_eq!(r1.seed, "brass lighthouse in fog");

        let r2 = parse_diverge_args("story: reluctant mapmaker");
        assert_eq!(r2.preset, DivergePreset::Story);
        assert_eq!(r2.seed, "reluctant mapmaker");

        let r3 = parse_diverge_args("quiet harbor café");
        assert_eq!(r3.preset, DivergePreset::Auto);
        assert_eq!(r3.seed, "quiet harbor café");

        let md = "### 1. Unconventional — Tidal Clockwork\nThe lighthouse only shines at low tide.\n\n\
                  ### 2. Minimal / Grounded — Salt & Slate\nA single oil wick in wet stone.\n\n\
                  ### 3. Contrarian / Subversive — The Wreckers' Beacon\nBuilt to lure ships in, not warn them.\n\n\
                  ### 4. Visual / Sensory — Amber Glass & Spray\nSodium light refracting through salt crust.";
        let cards = extract_diverge_cards(md);
        assert_eq!(cards.len(), 4);
        assert_eq!(cards[0].index, 1);
        assert_eq!(cards[0].heading, "Unconventional — Tidal Clockwork");
        assert!(cards[2].body.contains("lure ships"));

        // Non-numbered follow-up headings must NOT bleed into the last card's body!
        let with_followup = "### 1. First Angle\nShort body one.\n\n### 2. Second Angle\nShort body two.\n\n## Two Common Follow-up Questions\n* **Why isn't the sky violet?** Because of our eyes.";
        let bounded = extract_diverge_cards(with_followup);
        assert_eq!(bounded.len(), 2);
        assert!(!bounded[1].body.contains("Follow-up"));
        assert!(!bounded[1].body.contains("violet"));
    }

    #[test]
    fn rolls_offline_sparks_across_all_categories() {
        for cat in [
            SparkCategory::All,
            SparkCategory::Constraint,
            SparkCategory::Visual,
            SparkCategory::Story,
            SparkCategory::Palette,
        ] {
            let s = roll_spark(cat, 42);
            assert!(!s.title.is_empty());
            assert!(!s.body.is_empty());
            if cat == SparkCategory::Palette {
                assert!(s.hex_colors.len() >= 4);
                assert!(s.to_markdown().contains("**Palette:**"));
            }
        }
    }

    #[test]
    fn parses_mood_args_and_extracts_three_frames() {
        let req = parse_mood_args("--go misty harbor astrolabe");
        assert!(req.auto_render);
        assert_eq!(req.concept, "misty harbor astrolabe");

        let md = "### Frame 1 — Establishing\n```prompt\nWide coastal harbor at dawn in thick salt mist.\n```\n\n\
                  ### Frame 2 — Focal Detail\n```prompt\nMacro shot of a salt-pitted brass astrolabe on wet oak.\n```\n\n\
                  ### Frame 3 — Atmosphere\n```prompt\nDiagonal golden sunbeam slicing through pale sea spray.\n```";
        let frames = extract_mood_frames(md);
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].title, "Establishing");
        assert!(frames[1].prompt.contains("brass astrolabe"));
        assert_eq!(frames[2].index, 3);
    }

    #[test]
    fn moodboard_creates_and_appends_sections_idempotently() {
        let dir = TempDir::new().unwrap();
        let ws = dir.path();

        let p = append_moodboard_note(ws, "Keep brass and fog motif consistent").unwrap();
        assert!(p.exists());
        append_moodboard_palette(
            ws,
            "Harbor Brass",
            &["#1E2A32".into(), "#C89B3C".into()],
            "Muted maritime warmth",
        )
        .unwrap();
        append_moodboard_snippet(ws, "Visual Lens", "Sodium light cutting salt mist.").unwrap();
        append_moodboard_visual(
            ws,
            Path::new("/tmp/render_01.png"),
            "moss · 1024×768",
            "A brass astrolabe in coastal fog",
        )
        .unwrap();

        let txt = std::fs::read_to_string(&p).unwrap();
        assert!(txt.contains("## Visuals"));
        assert!(txt.contains("![moss · 1024×768](file:///tmp/render_01.png)"));
        assert!(txt.contains("## Snippets"));
        assert!(txt.contains("### Visual Lens"));
        assert!(txt.contains("## Palettes"));
        assert!(txt.contains("`#1E2A32` · `#C89B3C`"));
        assert!(txt.contains("## Notes"));
        assert!(txt.contains("- Keep brass and fog motif consistent"));

        // Parse `/board` CLI variations
        assert_eq!(parse_board_args(""), BoardCommand::Open);
        assert_eq!(parse_board_args("pin"), BoardCommand::Pin);
        assert_eq!(
            parse_board_args("add Check lantern silhouette"),
            BoardCommand::AddNote("Check lantern silhouette".into())
        );
        assert_eq!(
            parse_board_args("palette #1e2a32,#c89b3c Harbor"),
            BoardCommand::AddPalette {
                name: "Harbor".into(),
                hex_colors: vec!["#1E2A32".into(), "#C89B3C".into()],
            }
        );
    }
}
