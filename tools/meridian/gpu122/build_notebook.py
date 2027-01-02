"""Generate the self-contained Colab notebook from the reviewed experiment source."""

import hashlib
import sys
from pathlib import Path

import nbformat as nb


def generate(target):
    cells = []

    def md(source):
        cells.append(nb.v4.new_markdown_cell(source.strip()))

    def code(source, **meta):
        cells.append(nb.v4.new_code_cell(source.strip(), metadata=meta))

    md("""
# Meridian 122  ·  Librarian
### Can a seventh reading recover words all six existing views missed?

**01** &nbsp; Get the companion **Meridian-122-Inputs.zip**. Leave it zipped. &nbsp;
**02** &nbsp; Select **Runtime → Change runtime type → GPU**. A T4 is a sensible first choice. &nbsp;
**03** &nbsp; Choose **Runtime → Run all**. Select the ZIP when the upload prompt appears.

Default **FULL** uses one GPU, a small trainable adapter and a fixed sweep of five photo folds. It downloads about 147 MB of public [OpenOCRv2](https://huggingface.co/Yesianrohn/OpenOCRv2) files. The notebook verifies the model code, weights and data before use. You need no private repository access, API key or Drive mount. Keep the tab open and watch for the final ZIP.

**Baseline** &nbsp; 742 / 900 after case folding. An ideal selector over the six original views could reach 778. All six missed 122. Getting to 99% on this sample means 891 / 900. A model also needs to preserve existing correct readings.

[TextOCR](https://textvqa.org/textocr/dataset/) training subsets measure recognition of individual scene words. They do not measure PDF layout, detection or a full OpenOCRv2-Eval score. The target set includes ambiguous print and possible annotation errors. We keep every original label.
""")
    md("""
## 1 &nbsp; Choose the run

**FULL** runs preflight, development, final refit and both transfer checks. Use this for the first complete run. **SMOKE** tests a small training step and reload on CPU or GPU. **DEVELOP** runs the five folds and skips the transfer labels for subsequent research. Batch size 8 is the default. Try 4 if GPU memory runs out.

**SAVE_TO_DRIVE** is optional. Enabling it grants this notebook access to your mounted Drive. It saves completed folds under MyDrive/Meridian-122 so an interrupted session can resume with the same settings and environment. The input ZIP and model may need uploading or downloading again after a reset.
""")
    code("""# @title 1 · Settings and compute check
MODE = "FULL" # @param ["FULL", "DEVELOP", "SMOKE"]
BATCH = 8 # @param [2, 4, 8, 16] {type:"raw"}
SAVE_TO_DRIVE = False # @param {type:"boolean"}
from pathlib import Path
import hashlib, importlib.util, subprocess, sys, time, types
import torch
started = time.monotonic()
assert MODE in ("FULL", "DEVELOP", "SMOKE") and BATCH in (2, 4, 8, 16)
try:
    from google.colab import files
    colab = True
except ImportError:
    colab = False
home = Path("/content") if colab else Path.cwd()
device = "cuda" if torch.cuda.is_available() else "cpu"
if MODE != "SMOKE" and device != "cuda":
    raise RuntimeError("Select Runtime > Change runtime type > GPU, then Run all. CPU supports SMOKE.")
if device == "cpu":
    torch.set_num_threads(2)
else:
    torch.cuda.reset_peak_memory_stats()
print(MODE, torch.cuda.get_device_name(0) if device == "cuda" else "CPU", torch.__version__)
if importlib.util.find_spec("safetensors") is None:
    subprocess.check_call([sys.executable,"-m","pip","install","-q","safetensors>=0.5.3,<1"])
storage = home/"Meridian-122"
if SAVE_TO_DRIVE:
    if not colab:
        raise RuntimeError("Drive persistence requires Google Colab.")
    from google.colab import drive
    drive.mount("/content/drive")
    storage = Path("/content/drive/MyDrive/Meridian-122")
storage.mkdir(exist_ok=True, parents=True)
settings = dict(seed=122, epochs=3, rank=8, weight=2.0, batch=BATCH, lr=0.0003)""")
    md("""
## 2 &nbsp; Load the experiment and verify every input

The next cell contains the entire experiment. Expand it to inspect the Python source. Then select the companion ZIP in the upload prompt. If you already uploaded it through the Files pane, leave it at /content/Meridian-122-Inputs.zip.
""")
    source = Path(__file__).with_name("experiment.py").read_text(encoding="utf-8")
    assert "'''" not in source
    pin = hashlib.sha256(source.encode()).hexdigest()
    code(
        "# @title 2a · Embedded experiment source\nENGINE = r'''"
        + source
        + "'''.encode('utf-8')\nassert hashlib.sha256(ENGINE).hexdigest() == '"
        + pin
        + "'\nlab = types.ModuleType('meridian122')\nexec(compile(ENGINE, 'experiment.py', 'exec'), lab.__dict__)",
        cellView="form",
    )
    code("""# @title 2b · Choose Meridian-122-Inputs.zip when prompted
bundle = home/"Meridian-122-Inputs.zip"
if not bundle.exists() or lab.sha(bundle) != lab.BUNDLE:
    if not colab:
        raise FileNotFoundError("Place Meridian-122-Inputs.zip alongside this notebook.")
    print("Choose the single original Meridian-122-Inputs.zip file.")
    uploaded = files.upload()
    if len(uploaded) != 1:
        raise ValueError("Please select one ZIP file, then run this cell again.")
    blob = next(iter(uploaded.values()))
    if hashlib.sha256(blob).hexdigest() != lab.BUNDLE:
        raise ValueError("Unexpected input hash. Select the original, unopened input ZIP.")
    bundle.write_bytes(blob)
    del uploaded, blob
corpus = lab.Corpus(bundle)""")
    md("""
## 3 &nbsp; Test the training path

Look for **PREFLIGHT PASSED**. A smoke update uses six difficult examples. The reader compares causal training with greedy inference, saves and reloads the learned tensors, checks predictions and resets the model. Full training starts with clean adapters. The base network stays frozen in evaluation mode throughout.
""")
    code("""# @title 3 · Load the base model, test gradients and reload
reader, work, run_id = lab.setup(corpus, settings, device, home/"openocrweights", storage, ENGINE)
print("Run folder", work)""")
    md("""
## 4 &nbsp; Five independent folds

For each held-out group, the other four groups supply the training labels. Hard words in the training portion receive double loss weight. The held-out reader sees images. The selector sees candidate text, agreement and confidence. Every crop gets one held-out proposal per epoch. A completed fold is reusable.

Epoch 0 measures the frozen reader before any update. A winning epoch 0 saves a neutral adapter. The sweep compares this control and three trained epochs, using greedy decoding, a five-path beam search and an alternate image with contrast adjustment and unsharp masking. Each competes under six decision rules. The beam keeps competing character sequences for up to 48 steps. Its first complete reading can compete with the greedy answer. The report separately counts words found anywhere in its first five suggestions. The primary score gives credit for the selected answer alone. The selected rule must increase folded matches, preserve literal hits, and avoid increasing character errors or empty answers. Development scores include selection bias. The raw adapter and the final decisions appear separately.
""")
    code("""# @title 4 · Train, measure repairs and count any damage
if MODE != "SMOKE":
    policy, development = lab.sweep(reader, corpus, work, run_id)
    lab.write(work/"development.json", dict(policy=policy, metrics=development))
    print("Net development wins", development["selected"]["net"])
else:
    print("SMOKE complete. The last cell downloads the diagnostic ZIP.")""")
    md("""
## 5 &nbsp; Freeze and test once

FULL fits on all 900 development words for the selected epoch count. Before reading the remaining labels, it records hashes of the predictions, model, configuration, code, policy inputs and development evidence. The 300 earlier validation words provide a historical check. The 200 additional words from 52 other photographs provide a first-use transfer check. Public pretraining overlap remains possible.

**KEEP BASELINE** means the promotion checks failed. **REVIEW WITH ROOT** requires net gains and the character, literal and coverage safeguards on both transfer sets. This is an investigation flag. Deployment needs separate review. The reported intervals sample whole photos, conditional on this run.
""")
    code("""# @title 5 · Refit once, lock predictions and score
if MODE == "FULL":
    locked = lab.refit(reader, corpus, policy, work)
    result = lab.transfer(corpus, work, policy, development, locked)
else:
    print("Transfer labels remain unopened.")""")
    md("""
## 6 &nbsp; Take the results home

Wait for **RESULTS READY**. Keep the ZIP. If the download gets blocked, open Colab's Files pane, refresh it and download the ZIP from /content. For FULL, open **READ-ME.txt** first. **Review-122.html** shows each crop with expandable, independently held-out readings. Inspect the losses in the paired JSON files. The adapter needs the pinned base model and the supplied Python code.

Once you have a local copy, select **Runtime → Disconnect and delete runtime**. If the runtime stops early, rerun from the top. Completed folds survive a runtime deletion when Drive persistence was enabled before the run. A new GPU model, library version, batch size or code revision starts a fresh folder.

Treat the fresh sample as previously seen after the first scored run. Use DEVELOP for later iterations and obtain another untouched transfer set before making new claims.
""")
    code("""# @title 6 · Verify and download the ZIP
suffix = {"FULL":"Results", "DEVELOP":"Development", "SMOKE":"Smoke"}[MODE]
result_zip = home/f"Meridian-122-{suffix}.zip"
lab.finish(work, result_zip, MODE == "FULL", MODE == "DEVELOP")
print("Elapsed minutes", round((time.monotonic() - started)/60, 2))
if device == "cuda":
    print("Peak PyTorch allocated MiB", round(torch.cuda.max_memory_allocated()/2**20))
if SAVE_TO_DRIVE:
    import shutil
    shutil.copyfile(result_zip, work/result_zip.name)
    print("Saved a second copy in", work)
if colab:
    files.download(str(result_zip))""")
    for number, cell in enumerate(cells):
        cell.id = f"meridian-{number:02d}"
        cell.metadata["id"] = cell.id
        if cell.cell_type == "code":
            compile(cell.source, cell.id, "exec")
    book = nb.v4.new_notebook(
        cells=cells,
        metadata={
            "colab": {"name": "Meridian-122.ipynb", "provenance": []},
            "kernelspec": {"name": "python3", "display_name": "Python 3"},
            "language_info": {"name": "python"},
            "accelerator": "GPU",
        },
    )
    nb.validate(book)
    nb.write(book, target)


if __name__ == "__main__":
    generate(Path(sys.argv[1]))
