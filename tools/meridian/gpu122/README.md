# Meridian 122

This isolated GPU experiment studies 122 whole-word misses in the 900-crop TextOCR development sample. All six original views missed these words after whitespace folding and case folding. There are 85 parent photos in that subset. On 85 of the 122 crops, the closest reading was one edit away. The other 36 errors in the 742/900 selected baseline had a correct candidate available. Getting to 99% on 900 words needs 891 correct, a net gain of 149. The 800 English OpenOCRv2-Eval requests use a separate evaluator.

## Run

Build the notebook from the repository root with Python 3.12 and nbformat 5.

```sh
python tools/meridian/gpu122/build_notebook.py Meridian-122.ipynb
```

In [Colab](https://colab.research.google.com/) use File → Upload notebook. Use Runtime → Change runtime type to select a GPU for FULL or DEVELOP. For a CPU plumbing check use SMOKE. Select Runtime → Run all and supply the original Meridian-122-Inputs.zip when prompted. The owner has the 9,773,983-byte companion archive with SHA-256 `4fb92ef735aa8b70c5a22d2e0a81c6ea46aec6d18852d6d444a7460af193a5a4`. Preserve the included notices and image credits. Weights and crops stay outside this repository.

The notebook uses the runtime PyTorch, NumPy, Pillow and requests packages and installs safetensors if missing. It checks the source, config and weight hashes for [OpenOCRv2 AR](https://huggingface.co/Yesianrohn/OpenOCRv2/tree/e315659c76f611c02b1062e11cc95d4d71aab605). It loads the neural modules before the optional Transformers wrappers. Each of six final encoder attention projections and two decoder cross-attention projections receives an additive rank-eight adapter. Only 92,160 parameters update. Training uses a causal decoder with target padding ignored, EOS included, per-word normalization, a twofold weight for training-fold misses and mild contrast and blur augmentation. Preflight checks the teacher-forced distribution against incremental greedy output, a real gradient update, width-one search and a safetensors round trip. The base stays frozen with batch normalization in evaluation mode.

The development sweep holds out complete photographs. Each fold starts from identical untrained adapters. Epoch zero tests the original weights. Epochs one to three test learned adapters. Each checkpoint compares greedy reads, five-beam search and contrast-adjusted sharpened crops. Search ranks by cumulative log probability including EOS. It discards paths still incomplete after 48 steps, keeps the greedy fallback and reports geometric mean token probabilities for complete hypotheses. Confidence values are heuristic. The six rules and checkpoint selection use development data. Development performance is subject to selection bias.

FULL refits on all development photos at the selected epoch. Epoch zero emits a neutral adapter. A lock records SHA-256 values for the adapter, configuration, code, development results and both transfer prediction files before the scorer loads transfer answers. The 300 historical validation words are previously measured. The final 200 come from 52 separate photos. All 1,400 words are TextOCR training crops with possible pretraining overlap. The split boundary guards against accidental reuse. Anyone with the archive can access the labels. Use DEVELOP after the first assessment and reserve a new independent sample for subsequent claims.

## CPU pilot

The [pilot metrics](pilot.json) cover one exploratory fold. Train on 680 words, hold 220 words on 55 photos, including 34 hard misses. The pilot processed four chunks of at most 175 training words in one pass. The notebook shuffles the complete fold. Results may vary with batching, tensor kernels and device.

The baseline selected 184/220 folded. Greedy AR matched 179/220 before and after adaptation. A five-beam decoder plus the disagreement rule recovered one and lost zero for 185/220. The original weights yielded the same correction. The adapted model included a correct transcription among five options for 16 of 34 hard words. The frozen control did so for 15. Only one ranked first in either. The photo bootstrap interval for the observed net gain included zero. Treat the pilot as evidence for an experiment. Promotion requires fresh measurements, manual inspection and a separate benchmark run.

Run with the same Python dependencies as the notebook. The model directory can start empty. A fresh output directory is required.

```sh
python tools/meridian/gpu122/reproduce_pilot.py Meridian-122-Inputs.zip ./openocrweights ./pilot-results
```

## Inputs and artifacts

The archive uses the original development and validation manifests from [scene_data.py](../scene_data.py), six frozen candidate logs per split from [the Meridian reader](../READERS.md), and the extra TextOCR sample documented in fresh-freeze.json. The fresh sampler takes the next eligible photos in archive order from the same 160 MiB prefix, excluding previous photo IDs and original digests, sorting annotations by their ID digests, taking up to five eligible words per photo. Source and crop bytes were screened against 9,049 unique benchmark hashes. Exact hashing cannot identify re-encodings. The archival packer takes the frozen scene-dev, fresh and linecache directories. It refits the existing selector on development folds, verifies the exact ordered set of 122 IDs and embeds all 360 image credits.

```sh
python tools/meridian/gpu122/pack_inputs.py /path/to/frozen-workspace Meridian-122-Inputs.zip
```

For a rebuilt archive, review the input provenance, byte-level differences and sample identities before updating the pin. The training bundle includes no client documents. Keep Drive persistence optional. FULL exports the adapter, Python inference code, run metadata, 5 fold files, rule grid, lock, paired results, photo-block bootstrap intervals, 122-word review gallery and checksums. The app and release configuration remain unchanged.

## Portable launch kit and local replay

Regenerate the private one-file Colab notebook and backup ZIP from the original pinned inputs with Python 3.12 and nbformat 5. Choose a new output directory outside the repository.

```sh
python tools/meridian/gpu122/build_kit.py Meridian-122-Inputs.zip "$HOME/meridian-launch"
```

Meridian-122-One-File.ipynb embeds all 1,400 crops and the original notices. Upload this notebook to Colab and run all cells on a GPU. The runtime downloads and checks the three public OpenOCRv2 files. Meridian-122-Backup-Kit.zip contains the original smaller notebook, intact input archive, instructions and checksums. Use one launch path per assessment.

The [Rust selector](contextual/native/README.md) replays the exported development predictions on CPU. It uses a precompiled language index. Keep the results ZIP intact for the separate audit.
