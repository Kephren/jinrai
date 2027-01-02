# Sample ComfyUI Workflows (Templates)

These twelve ComfyUI **API-format** workflows ship with **Jinr.ai** as ready-to-use templates for **MOSS-Image**, **Qwen-Image 2.1**, **SDXL Fooocus Inpaint & Object Removal**, **LaMa Spot-Heal**, and **BiRefNet** (**Create**, **Edit**, **Pose**, **Inpaint / Outpaint**, **Erase Object**, and **Cutout**):

| Template | Role | Model Family | Default Settings | Notes |
| --- | --- | --- | --- | --- |
| `moss-quality.json` | Create | MOSS-Image (`moss_image_sft_int8_convrot.safetensors`) | 25 steps · CFG 3 · 2 MP | Full-quality MOSS-Image text-to-image |
| `moss-turbo.json` | Create | MOSS-Image + 4-step LoRA (`moss_image_sft_4step_v2.0.safetensors`) | 4 steps · CFG 1 · 1 MP | Fast iterative MOSS-Image drafting |
| `qwen-create-quality.json` | Create | Qwen-Image 2.1 GGUF (`qwen-image-2.1-Q8_0.gguf`) | 25 steps · CFG 2 · 2 MP | Full-quality Qwen-Image render (uses `ComfyUI-GGUF`) |
| `qwen-create-turbo.json` | Create | Qwen-Image 2.1 GGUF + 4-step Lightning LoRA (`0.85`) | 6 steps · CFG 1 · 1 MP | Fast iterative Qwen-Image drafting |
| `qwen-edit-quality.json` | Edit | Qwen-Image 2.1 GGUF (`qwen-image-2.1-Q8_0.gguf`) | 25 steps · CFG 2 · 1024px | High-fidelity visual Image Edit (supports 1–4 refs via `<image1>`–`<image4>`) |
| `qwen-edit-turbo.json` | Edit | Qwen-Image 2.1 GGUF + 4-step Lightning LoRA (`0.85`) | 6 steps · CFG 1 · 1024px | Fast iterative visual Image Edit (supports 1–4 refs via `<image1>`–`<image4>`) |
| `qwen-pose-quality.json` | Pose | Qwen-Image 2.1 INT8 + Qwen3-VL Multi-View Anchor | 28 steps · CFG 2.5 · 2 MP | Subject-agnostic multi-angle Pose (`MultiSelectSubjectImages` + `{SUBJECT}`) |
| `qwen-pose-turbo.json` | Pose | Qwen-Image 2.1 INT8 + 4-step Lightning LoRA (`0.85`) | 6 steps · CFG 1 · 2 MP | Fast subject-agnostic single-image Pose (`LoadImage` + `{SUBJECT}`) |
| `sdxl-fooocus-inpaint.json` | Inpaint / Outpaint | Uncensored SDXL (`CyberRealisticXLPlay_V10.0_FP16`) + Fooocus Inpaint v2.6 + LaMa pre-fill + `DifferentialDiffusion` | 26 steps · CFG 5 · denoise 0.76 · `dpmpp_2m_sde_gpu`/`karras` | Recommended uncensored default for Mask Inpaint & seamless Outpaint (zero-bleed clamped mask, bit-exact unmasked composite) |
| `sdxl-fooocus-remove.json` | Erase Object (0-prompt) | Uncensored SDXL (`CyberRealisticXLPlay_V10.0_FP16`) + Fooocus Inpaint v2.6 + Telea pre-fill + `DifferentialDiffusion` | 24 steps · CFG 5.5 · denoise 1.0 · `dpmpp_2m`/`karras` | Recommended default for Kōbō's **Erase Object** tool (clean generative removal across photos & illustrations, zero mosaic, bit-exact unmasked composite) |
| `lama-remove.json` | Erase Object (Spot-Heal) | LaMa (`big-lama.pt`) via `Acly/comfyui-inpaint-nodes` | ~1s · 0-prompt · bit-exact | Optional fast ~1s Spot-Heal (toggle Gauge in Kōbō Erase Object) best suited for tiny blemishes/wires (`<= 384px`) |
| `birefnet-cutout.json` | Cutout | Native ComfyUI `BiRefNet` (`birefnet-portrait.safetensors`) | 1024px RGBA PNG | 1-click transparent-background Cutout (100% native ComfyUI 0.48+ nodes + `CacheCleaner`) |

## How Jinr.ai Uses These Templates

- On first launch (when your `comfy-workflows/` folder is first created), Jinr.ai automatically copies these templates into your config folder (`~/.config/jinrai/comfy-workflows/` on Linux, `~/Library/Application Support/ai.jinr.jinrai/comfy-workflows/` on macOS, `%APPDATA%\jinr\jinrai\config\comfy-workflows\` on Windows). Existing files are **never** overwritten.
- You can also re-install any missing sample templates anytime from **Providers → Kōbō (ComfyUI) (`Alt+G`)** using the **Install Sample Templates** (`✦`) button next to **Import…**.
- Jinr.ai automatically detects each workflow's role (**Create**, **Edit**, **Pose**, **Inpaint / Erase**, **Cutout**, or **Upscale**) and patches the Positive Prompt, Negative Prompt, Input/Subject Image(s), Mask Image, Seed, Steps, CFG, Sampler, Scheduler, Denoise, Resolution/Aspect Ratio, Batch Size, and SaveImage prefix on every render—no manual node ID configuration needed.
- **Multi-Image Reference Edit (1–4 refs):** `qwen-edit-turbo.json` and `qwen-edit-quality.json` support up to 4 reference images (`<image1>`–`<image4>`) out of the box—Jinr.ai patches only the active slots and automatically prunes unused optional `LoadImage` slots on 1–3 image edits so single-image edits never fail or waste vision tokens.
- **In-Line VRAM Cleanup (`CacheCleaner`):** Every bundled workflow wires `CacheCleaner` **in-line** (`final_image → CacheCleaner.image_pass → SaveImage.images`) rather than as a dead-end leaf so ComfyUI's DAG pruner never skips it, releasing VRAM cleanly right after each render finishes.
- The bundled **Pose** templates work across any subject (people, animals, vehicles, products, or objects), preserving structural identity from your reference photo(s) while leaving outfits, styling, and custom paint/surface finishes open to your scene prompt via `{SUBJECT}`.

## Required Custom Nodes & Models

- **`cache-cleaner`** (`CacheCleaner`) — used across all bundled workflows for automatic post-render VRAM release.
- **`Acly/comfyui-inpaint-nodes`** (`INPAINT_LoadInpaintModel`, `INPAINT_InpaintWithModel`, `INPAINT_MaskedFill`, `INPAINT_LoadFooocusInpaint`, `INPAINT_ApplyFooocusInpaint`, `INPAINT_VAEEncodeInpaintConditioning`, `INPAINT_ExpandMask`, plus `opencv-python-headless` / `opencv-python`) — required for `sdxl-fooocus-inpaint.json`, `sdxl-fooocus-remove.json`, and `lama-remove.json`.
- **`ComfyUI-GGUF`** (`UnetLoaderGGUF`) — required for Qwen-Image 2.1 GGUF workflows (`qwen-create-*`, `qwen-edit-*`).
- **Zero extra custom nodes** beyond `cache-cleaner` are needed for `birefnet-cutout.json` (uses ComfyUI 0.48+ built-in `LoadBackgroundRemovalModel`, `RemoveBackground`, `InvertMask`, and `JoinImageWithAlpha`).
- **Cross-GPU Portability:** All bundled API workflows run identically on both local AMD ROCm and remote NVIDIA CUDA / Modal ComfyUI deployments once the listed custom nodes and models are installed.

### Model Files (Kōbō Inpaint, Outpaint, Erase & Cutout)
- **SDXL Fooocus Inpaint / Outpaint & Generative Erase (`sdxl-fooocus-inpaint.json`, `sdxl-fooocus-remove.json`):**
  - `models/checkpoints/CyberRealisticXLPlay_V10.0_FP16.safetensors` *(uncensored photorealistic non-distilled SDXL 1.0)*
  - `models/inpaint/fooocus_inpaint_head.pth`
  - `models/inpaint/inpaint_v26.fooocus.patch`
  - `models/inpaint/big-lama.pt` *(seamless pre-fill + optional fast Spot-Heal via `lama-remove.json`)*
- **Cutout:** `models/background_removal/birefnet-portrait.safetensors`
- **Qwen-Image 2.1 Create / Edit:** `models/diffusion_models/qwen-image-2.1-Q8_0.gguf`, `models/text_encoders/qwen3vl_8b_int8_convrot.safetensors`, `models/vae/texture_fix_vae_for_qwen_image_2.1_bf16.safetensors`, `models/loras/qwen-image-2.1-lightning-4step.safetensors` *(Turbo only)*

## Adapting to Your Local Checkpoints

Model filenames vary across ComfyUI installations. If your ComfyUI server uses different checkpoint, CLIP, VAE, or LoRA filenames (or doesn't have optional custom nodes such as `cache-cleaner`, `ComfyUI-GGUF`, `comfyui-inpaint-nodes`, `comfyui-multi-subject-ref`, or `comfyui-smart-prompt-crop` installed):

1. Open your workflow in ComfyUI and select the model files installed on your machine.
2. Export via **File → Export (API)** (not standard Save).
3. Import the `.json` into Jinr.ai via **Providers → Kōbō (ComfyUI) (`Alt+G`) → Import…** (or save it directly into your `comfy-workflows/` folder and click Reload).

Pair `moss-*` workflows with the bundled `moss` skill and `qwen-*` workflows with the bundled `qwen-image` skill in **Skills Manager (`Alt+K`)** for best prompt quality.
