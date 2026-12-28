# Sample ComfyUI Workflows (Templates)

These four ComfyUI **API-format** workflows ship with **Jinr.ai** as ready-to-use templates for **MOSS-Image** and **Qwen-Image**:

| Template | Model Family | Default Mode | Notes |
| --- | --- | --- | --- |
| `moss-quality.json` | MOSS-Image (`moss_image_sft_int8_convrot.safetensors`) | 25 steps · CFG 3 · 2 MP | Full-quality MOSS-Image render |
| `moss-turbo.json` | MOSS-Image + 4-step LoRA (`moss_image_sft_4step_v2.0.safetensors`) | 4 steps · CFG 1 · 1 MP | Fast iterative drafting |
| `qwen-quality.json` | Qwen-Image 2.1 GGUF (`qwen-image-2.1-Q8_0.gguf`) | 25 steps · CFG 2 · 2 MP | Full-quality Qwen-Image render (uses `ComfyUI-GGUF`) |
| `qwen-turbo.json` | Qwen-Image 2.1 GGUF + 4-step Lightning LoRA | 6 steps · CFG 1 · 1 MP | Fast iterative drafting |

## How Jinr.ai Uses These Templates

- On first launch (when your `comfy-workflows/` folder is first created), Jinr.ai automatically copies these templates into your config folder (`~/.config/jinrai/comfy-workflows/` on Linux, `~/Library/Application Support/ai.jinr.jinrai/comfy-workflows/` on macOS, `%APPDATA%\jinrai\comfy-workflows\` on Windows). Existing files are **never** overwritten.
- You can also re-install any missing sample templates anytime from **Providers → ComfyUI (`Alt+G`)** using the **Install Sample Templates** (`✦`) button next to **Import…**.
- Jinr.ai automatically detects and patches the Positive Prompt, Negative Prompt, Seed, Steps, CFG, Sampler, Scheduler, Resolution/Aspect Ratio, Batch Size, and SaveImage prefix on every render—no manual node ID configuration needed.

## Adapting to Your Local Checkpoints

Model filenames vary across ComfyUI installations. If your ComfyUI server uses different checkpoint, CLIP, VAE, or LoRA filenames (or doesn't have the optional `cache-cleaner` or `ComfyUI-GGUF` custom nodes installed):

1. Open your workflow in ComfyUI and select the model files installed on your machine.
2. Export via **File → Export (API)** (not standard Save).
3. Import the `.json` into Jinr.ai via **Providers → ComfyUI (`Alt+G`) → Import…** (or save it directly into your `comfy-workflows/` folder and click Reload).

Pair `moss-*` workflows with the bundled `moss` skill and `qwen-*` workflows with the bundled `qwen-image` skill in **Skills Manager (`Alt+K`)** for best prompt quality.
