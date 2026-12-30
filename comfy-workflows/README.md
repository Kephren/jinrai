# Sample ComfyUI Workflows (Templates)

These eight ComfyUI **API-format** workflows ship with **Jinr.ai** as ready-to-use templates for **MOSS-Image** and **Qwen-Image** (**Create**, **Edit**, and **Pose**):

| Template | Role | Model Family | Default Settings | Notes |
| --- | --- | --- | --- | --- |
| `moss-quality.json` | Create | MOSS-Image (`moss_image_sft_int8_convrot.safetensors`) | 25 steps · CFG 3 · 2 MP | Full-quality MOSS-Image text-to-image |
| `moss-turbo.json` | Create | MOSS-Image + 4-step LoRA (`moss_image_sft_4step_v2.0.safetensors`) | 4 steps · CFG 1 · 1 MP | Fast iterative MOSS-Image drafting |
| `qwen-quality.json` | Create | Qwen-Image 2.1 GGUF (`qwen-image-2.1-Q8_0.gguf`) | 25 steps · CFG 2 · 2 MP | Full-quality Qwen-Image render (uses `ComfyUI-GGUF`) |
| `qwen-turbo.json` | Create | Qwen-Image 2.1 GGUF + 4-step Lightning LoRA (`0.85`) | 6 steps · CFG 1 · 1 MP | Fast iterative Qwen-Image drafting |
| `qwen-edit-quality.json` | Edit | Qwen-Image 2.1 GGUF (`qwen-image-2.1-Q8_0.gguf`) | 25 steps · CFG 2 · 1024px | High-fidelity visual Image Edit (`LoadImage` + `TextEncodeQwenImage21`) |
| `qwen-edit-turbo.json` | Edit | Qwen-Image 2.1 GGUF + 4-step Lightning LoRA (`0.85`) | 6 steps · CFG 1 · 1024px | Fast iterative visual Image Edit |
| `qwen-pose-quality.json` | Pose | Qwen-Image 2.1 INT8 + Qwen3-VL Multi-View Anchor | 28 steps · CFG 2.5 · 2 MP | Subject-agnostic multi-angle Pose (`MultiSelectSubjectImages` + `{SUBJECT}`) |
| `qwen-pose-turbo.json` | Pose | Qwen-Image 2.1 INT8 + 4-step Lightning LoRA (`0.85`) | 6 steps · CFG 1 · 2 MP | Fast subject-agnostic single-image Pose (`LoadImage` + `{SUBJECT}`) |

## How Jinr.ai Uses These Templates

- On first launch (when your `comfy-workflows/` folder is first created), Jinr.ai automatically copies these templates into your config folder (`~/.config/jinrai/comfy-workflows/` on Linux, `~/Library/Application Support/ai.jinr.jinrai/comfy-workflows/` on macOS, `%APPDATA%\jinr\jinrai\config\comfy-workflows\` on Windows). Existing files are **never** overwritten.
- You can also re-install any missing sample templates anytime from **Providers → ComfyUI (`Alt+G`)** using the **Install Sample Templates** (`✦`) button next to **Import…**.
- Jinr.ai automatically detects each workflow's role (**Create**, **Edit**, **Pose**, or **Upscale**) and patches the Positive Prompt, Negative Prompt, Input/Subject Image(s), Seed, Steps, CFG, Sampler, Scheduler, Resolution/Aspect Ratio, Batch Size, and SaveImage prefix on every render—no manual node ID configuration needed.
- The bundled **Pose** templates work across any subject (people, animals, vehicles, products, or objects), preserving structural identity from your reference photo(s) while leaving outfits, styling, and custom paint/surface finishes open to your scene prompt via `{SUBJECT}`.

## Adapting to Your Local Checkpoints

Model filenames vary across ComfyUI installations. If your ComfyUI server uses different checkpoint, CLIP, VAE, or LoRA filenames (or doesn't have optional custom nodes such as `cache-cleaner`, `ComfyUI-GGUF`, `comfyui-multi-subject-ref`, or `comfyui-smart-prompt-crop` installed):

1. Open your workflow in ComfyUI and select the model files installed on your machine.
2. Export via **File → Export (API)** (not standard Save).
3. Import the `.json` into Jinr.ai via **Providers → ComfyUI (`Alt+G`) → Import…** (or save it directly into your `comfy-workflows/` folder and click Reload).

Pair `moss-*` workflows with the bundled `moss` skill and `qwen-*` workflows with the bundled `qwen-image` skill in **Skills Manager (`Alt+K`)** for best prompt quality.
