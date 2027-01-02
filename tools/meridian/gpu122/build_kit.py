"""Regenerate the portable Colab notebook and fallback kit from the pinned private inputs."""

import argparse
import base64
import hashlib
import zipfile
from pathlib import Path
from tempfile import TemporaryDirectory

import nbformat as nb
from build_notebook import generate


def sha(data):
    return hashlib.sha256(data).hexdigest()


def build(source, destination):
    data = source.read_bytes()
    if sha(data) != "4fb92ef735aa8b70c5a22d2e0a81c6ea46aec6d18852d6d444a7460af193a5a4":
        raise ValueError("Unexpected Meridian 122 dataset")
    inputs = "Meridian-122-Inputs.zip"
    original = "Meridian-122.ipynb"
    with TemporaryDirectory() as tmp:
        target = Path(tmp) / original
        generate(target)
        original_bytes = target.read_bytes()
        book = nb.read(target, 4)
    if len(book.cells) != 14 or "files.upload(" not in book.cells[5].source:
        raise ValueError("Notebook structure changed. Check the embedding cells.")
    destination.mkdir(parents=True, exist_ok=False)
    standalone = "Meridian-122-One-File.ipynb"
    fallback = "Meridian-122-Backup-Kit.zip"
    book.metadata.colab.name = standalone
    book.cells[0].source = """# Librarian  /  Meridian 122
## One-file GPU experiment
**All 1,400 word crops and their original labels are included.**

1. Choose **Runtime → Change runtime type**. Select **Python 3** and an available **GPU**. A T4 is a good first choice. Review the credit rate, then save.
2. For your first complete run, leave the defaults at **FULL**, batch **8**, and Drive backup **off**. If you already completed FULL on these 200 fresh words, choose **DEVELOP** to keep later work on the development split.
3. Select **Runtime → Run all** once. Keep this tab open. The dataset loads automatically. Expect **Verified 1,400 crops**, **PREFLIGHT PASSED**, then five folds.
4. Wait for **RESULTS READY**. Save **Meridian-122-Results.zip** and return it intact for the selector audit. Confirm the file downloaded before choosing **Runtime → Disconnect and delete runtime**.

The runtime downloads about 147 MB of public [OpenOCRv2](https://huggingface.co/Yesianrohn/OpenOCRv2/tree/e315659c76f611c02b1062e11cc95d4d71aab605) files. It checks the file hashes before loading. The default run needs a Colab account and internet access. Drive mounting stays optional. You can inspect the embedded Python source in section 2.

**What this measures** · The original reader selected 742 of 900 development words correctly after case folding. All six views missed 122. This run generates five-candidate readings for the later context audit. The GPU experiment uses its own frozen scoring rules. 99% requires 891 correct on these 900 words.

**Dataset** · Selected scene-word crops from [TextOCR v0.1 train](https://textvqa.org/textocr/dataset/), Singh et al., CVPR 2021. The archive includes annotation terms, individual photo credits and the RGB crop history. The task covers recognition of isolated words. PDF layout and OpenOCRv2-Eval have separate tests."""
    book.cells[1].source = book.cells[1].source.replace(
        "The input ZIP and model may need uploading or downloading again after a reset.",
        "After a reset this notebook restores its data automatically and fetches the model again.",
    )
    book.cells[3].source = """## 2 &nbsp; Verify the experiment and embedded dataset

The next cells contain the pinned reader and numbered pieces of the input ZIP. Run all of them in order. The notebook reconstructs the original ZIP in the runtime and checks its SHA-256, every image and all five fold assignments. Leave these cells unchanged."""
    book.cells[4].source += "\n_meridian_parts = {}"
    book.cells[12].source = book.cells[12].source.replace(
        "If the runtime stops early, rerun from the top.",
        "If the runtime stops early, rerun from the top. An out-of-memory error may require a fresh runtime and BATCH 4.",
    )
    book.cells[13].source = book.cells[13].source.replace(
        "    files.download(str(result_zip))",
        """    try:
        files.download(str(result_zip))
    except Exception as exc:
        print("Your result is ready. Use the Files pane to download", result_zip.name)
        print("Browser download message", str(exc))""",
    )

    def hidden(uid, text):
        c = nb.v4.new_code_cell(text, metadata={"id": uid, "cellView": "form"})
        c.id = uid
        return c

    chunks = []
    part_size = 3 * 1024 * 224
    n = (len(data) + part_size - 1) // part_size
    for i in range(n):
        part = data[part_size * i : part_size * (i + 1)]
        b64 = base64.b64encode(part).decode("ascii")
        lines = "\n".join(b64[j : j + 2048] for j in range(0, len(b64), 2048))
        chunks.append(
            hidden(
                f"meridian-zip-{i + 1:02d}",
                f'''# @title 2b · Dataset {i + 1:02d} / {n:02d}
_meridian_parts[{i}] = lab.base64.b64decode(b"""
{lines}
""")''',
            )
        )
    finish = f"""# @title 2c · Check all 1,400 word crops
if set(_meridian_parts) != set(range({n})):
    raise RuntimeError("Part of the dataset is missing. Choose Runtime > Run all to restore every piece.")
_meridian_archive = b"".join(_meridian_parts[i] for i in range({n}))
if lab.digest(_meridian_archive) != lab.BUNDLE:
    raise RuntimeError("Data verification failed. Reopen the original one-file notebook and choose Runtime > Run all.")
bundle = home / "Meridian-122-Inputs.zip"
if bundle.exists() and lab.sha(bundle) != lab.BUNDLE:
    bundle = storage / ("embedded-" + lab.BUNDLE[:16] + ".zip")
if not bundle.exists():
    with bundle.open("xb") as destination:
        destination.write(_meridian_archive)
del _meridian_archive
corpus = lab.Corpus(bundle)"""
    book.cells[5:6] = chunks + [hidden("meridian-verify", finish)]
    for c in book.cells:
        if c.cell_type == "code":
            assert not c.outputs and c.execution_count is None
            assert len(c.source) < 1_000_000
            compile(c.source, c.id, "exec")
            assert "files.upload(" not in c.source
    nb.validate(book)
    nb.write(book, destination / standalone)
    files = {"START-HERE.txt": GUIDE.encode(), original: original_bytes, inputs: data}
    sums = "".join(sha(payload) + "  " + k + "\n" for k, payload in files.items())
    files["SHA256SUMS.txt"] = sums.encode()
    with zipfile.ZipFile(
        destination / fallback, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6
    ) as z:
        for k, v in files.items():
            info = zipfile.ZipInfo(k, (2027, 1, 2, 0, 0, 0))
            info.compress_type = zipfile.ZIP_STORED if k == inputs else zipfile.ZIP_DEFLATED
            z.writestr(info, v)
    with zipfile.ZipFile(destination / fallback) as z:
        assert z.testzip() is None
        assert all(z.read(k) == v for k, v in files.items())


GUIDE = """LIBRARIAN  /  MERIDIAN 122
Backup launch kit
2 January 2027

Use this kit if Colab has trouble opening the one-file notebook.
Pick one launch method for the first full run.

1. Extract the outer kit once.
   Keep Meridian-122-Inputs.zip zipped. It contains the 1,400 crops,
   six earlier readings, fixed splits, labels, photo credits and notices.

2. Open https://colab.research.google.com/ and sign in.
   Choose File > Upload notebook and select Meridian-122.ipynb.

3. Select Runtime > Change runtime type, Python 3 and a GPU.
   A T4 is a reasonable choice. Review the credit rate, then save.

4. Leave MODE at FULL, BATCH at 8 and SAVE_TO_DRIVE off.
   The optional Drive setting stores completed folds. It asks to mount
   your Drive. Turn it on before starting if you want resumable storage.

5. Select Runtime > Run all once. When cell 2b asks, choose the intact
   Meridian-122-Inputs.zip from step 1. Leave Colab open.
   The runtime fetches about 147 MB of verified OpenOCRv2 files online.
   The notebook needs no API key or private GitHub access.

6. Watch for "Verified 1,400 crops", "PREFLIGHT PASSED", then five folds.
   When "RESULTS READY" appears, save Meridian-122-Results.zip.
   If the automatic download stalls, click the folder icon in Colab,
   refresh the list and download the ZIP from /content.

7. Confirm the download, then select Runtime > Disconnect and delete runtime
   to stop using that GPU. Return the complete result ZIP for CPU reranking.

Troubleshooting

* Missing upload button. Use Colab's folder icon to upload the intact
  Meridian-122-Inputs.zip to /content. Run all again.
* GPU memory error. Restart the session, reduce BATCH to 4 and rerun.
* Download interrupted. Retry cell 3 if the model fetch failed.
* To check setup cheaply, choose CPU and MODE = SMOKE. Its diagnostic ZIP
  covers a small training and reload check. Use GPU and FULL to train.
* After one complete assessment, choose DEVELOP for later iterations.
  It produces Meridian-122-Development.zip and leaves transfer labels alone.

Scope

The experiment studies 122 difficult TextOCR words in 900 development
crops, plus 300 historical validation crops and 200 fresh transfer crops.
The GPU notebook records candidates for a separate contextual-selector
audit. PDF layout and OpenOCRv2-Eval scores require separate tests.
See NOTICE.txt and credits.json inside the input ZIP for sources and terms.
"""

if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("inputs", type=Path)
    p.add_argument("new_directory", type=Path)
    a = p.parse_args()
    build(a.inputs, a.new_directory)
