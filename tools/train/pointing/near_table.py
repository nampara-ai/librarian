"""Make the small table of word meanings that the pointing uses to find captions worded differently from the key.
usage: near_table.py POTION_DIR OUT   (POTION_DIR: minishlab/potion-base-2M, MIT)
Keeps 16 directions of the 64, one byte each with one scale per token. Layout, little endian: "LNR1", count u32,
count+1 offsets u32 into the names, the names, count scales f32, count*16 bytes. Names are sorted by their bytes."""
import json, struct, sys
import numpy as np
SIZE = 16
raw = open(f"{sys.argv[1]}/model.safetensors", "rb").read(); n = struct.unpack("<Q", raw[:8])[0]; h = json.loads(raw[8:8 + n])
(_, m), = [x for x in h.items() if x[0] != "__metadata__"]
t = np.frombuffer(raw[8 + n:][slice(*m["data_offsets"])], {"F32": "<f4", "F16": "<f2"}[m["dtype"]]).reshape(m["shape"]).astype("f4")
_, _, vt = np.linalg.svd(t, full_matrices=False); t = t @ vt[:SIZE].T
vocab = json.load(open(f"{sys.argv[1]}/tokenizer.json"))["model"]["vocab"]
keep = sorted((k.encode(), i) for k, i in vocab.items() if not (k.startswith("[") and k.endswith("]") and len(k) > 1))
rows = t[[i for _, i in keep]]; scale = np.abs(rows).max(1) / 127 + 1e-12; whole = np.round(rows / scale[:, None]).astype("i1")
names = [k for k, _ in keep]; offsets = np.cumsum([0] + [len(k) for k in names]).astype("<u4")
out = b"LNR1" + struct.pack("<I", len(names)) + offsets.tobytes() + b"".join(names) + scale.astype("<f4").tobytes() + whole.tobytes()
open(sys.argv[2], "wb").write(out); print(len(names), "tokens,", len(out), "bytes")
