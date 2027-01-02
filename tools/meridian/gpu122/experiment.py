"""Leakage-aware word recognition experiment with adapters on a pinned OpenOCRv2 AR."""

import base64
import hashlib
import io
import json
import math
import platform
import random
import time
import types
from collections import defaultdict
from html import escape
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

import numpy as np
import requests
import safetensors
import torch
from PIL import Image, ImageEnhance, ImageFilter, ImageOps
from safetensors.torch import load_file, save_file
from torch import nn
from torch.nn import functional as F

BUNDLE = "4fb92ef735aa8b70c5a22d2e0a81c6ea46aec6d18852d6d444a7460af193a5a4"
MISSES = "74c4142a9a28bfdc3117e5e9de6110a491f9617937fb33dbf38bf148726ccc19"
REV = "e315659c76f611c02b1062e11cc95d4d71aab605"
URL = "https://huggingface.co/Yesianrohn/OpenOCRv2/resolve/" + REV + "/"
PINS = {
    "modeling_openocrv2_rec_ar.py": "f540cc03116f7a9111eacf1397aad84a515014449792ea061b986013217ca5ed",
    "rec_ar/config.json": "2d2ddacc0ccf79b3c3c660176426705038cec8f868dd81d8a8c79b7065593ce4",
    "rec_ar/model.safetensors": "a7b3c3276dcb7e2341da435e38ce878b986b19174e9e61ab7c3c347f02f3b0a1",
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def sha(path):
    with Path(path).open("rb") as f:
        h = hashlib.sha256()
        for chunk in iter(lambda: f.read(1048576), b""):
            h.update(chunk)
        return h.hexdigest()


def canonical(data):
    return json.dumps(data, ensure_ascii=False, sort_keys=True, allow_nan=False)


def write(path, data):
    temp = path.with_suffix(path.suffix + ".tmp")
    temp.write_text(canonical(data) + "\n", encoding="utf-8")
    temp.replace(path)


def key(s):
    return " ".join(s.split()).casefold()


def base(r):
    return r["views"][r["chosen"]] if r["chosen"] is not None else ("", 0.0)


class Corpus:
    def __init__(self, path):
        if sha(path) != BUNDLE:
            raise ValueError("Wrong data file. Upload the original Meridian-122-Inputs.zip.")
        self.archive = ZipFile(path)
        self.rows = json.loads(self.archive.read("records.json"))
        self.ids = {r["id"]: r for r in self.rows}
        self.dev, self.validation, self.fresh = [
            [r for r in self.rows if r["split"] == s] for s in ("dev", "validation", "fresh")
        ]
        assert len(self.ids) == 1400
        assert tuple(map(len, [self.dev, self.validation, self.fresh])) == (900, 300, 200)
        groups = defaultdict(set)
        for r in self.rows:
            assert len(r["views"]) == 6 and digest(self.png(r)) == r["sha"]
            if r["split"] == "dev":
                assert r["fold"] == int(digest(r["source"].encode())[:8], 16) % 5
            for name in ("source", "photo", "sha", "pixels"):
                groups[name, r[name]].add((r["split"], r["fold"]))
        assert all(len(v) == 1 for v in groups.values())
        assert len({r["photo"] for r in self.rows}) == 360
        self.gold = self.answers("dev")
        self.hard = [
            r["id"]
            for r in self.dev
            if all(key(t) != key(self.gold[r["id"]]) for t, _ in r["views"])
        ]
        assert len(self.hard) == 122 and digest(("\n".join(self.hard) + "\n").encode()) == MISSES
        assert sum(base(r)[0] == self.gold[r["id"]] for r in self.dev) == 730
        assert sum(key(base(r)[0]) == key(self.gold[r["id"]]) for r in self.dev) == 742
        print("Verified 1,400 crops | 360 photos | 122 misses | 742/900 folded baseline")

    def answers(self, split):
        gold = json.loads(self.archive.read(split + "-labels.json"))
        assert set(gold) == {r["id"] for r in self.rows if r["split"] == split}
        return gold

    def png(self, r):
        return self.archive.read("images/" + r["sha"] + ".png")

    def image(self, r):
        with Image.open(io.BytesIO(self.png(r))) as im:
            return im.convert("RGB")


def artifacts(folder):
    for rel, expected in PINS.items():
        path = folder / rel
        if path.is_file() and sha(path) == expected:
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        temp = path.with_suffix(".partial")
        for attempt in range(3):
            print("Fetching verified OpenOCRv2 file", rel, "attempt", attempt + 1, flush=True)
            try:
                with requests.get(URL + rel, stream=True, timeout=(15, 90)) as resp:
                    resp.raise_for_status()
                    with temp.open("wb") as dst:
                        for data in resp.iter_content(1048576):
                            dst.write(data)
                if sha(temp) != expected:
                    raise ValueError("Model hash mismatch. Stopped before loading " + rel)
                temp.replace(path)
                break
            except requests.RequestException:
                if attempt == 2:
                    raise
                time.sleep(2**attempt)
            finally:
                temp.unlink(missing_ok=True)
    return folder


class LowRank(nn.Module):
    def __init__(self, frozen, rank):
        super().__init__()
        self.frozen = frozen
        self.down = nn.Linear(frozen.in_features, rank, bias=False)
        self.up = nn.Linear(rank, frozen.out_features, bias=False)
        nn.init.zeros_(self.up.weight)

    def forward(self, x):
        return self.frozen(x) + 2.0 * self.up(self.down(x))


class Reader:
    def __init__(self, root, device, cfg):
        self.device = device
        self.cfg = cfg
        artifacts(root)
        raw = (root / "modeling_openocrv2_rec_ar.py").read_bytes()
        assert digest(raw) == PINS["modeling_openocrv2_rec_ar.py"]
        # The pinned file is self-contained up to the optional Transformers wrappers.
        core = raw.decode().split("class OpenOCRv2RecConfig(")[0]
        core = "\n".join(
            x for x in core.splitlines() if not x.startswith("from transformers import ")
        )
        self.mod = types.ModuleType("openocr_pinned")
        exec(compile(core, "openocr_pinned", "exec"), self.mod.__dict__)  # noqa: S102
        config = json.loads((root / "rec_ar/config.json").read_bytes())
        self.alphabet = config["characters"]
        self.lookup = {c: i for i, c in enumerate(self.alphabet) if 0 < i < len(self.alphabet) - 2}
        self.pre = config["preprocess"]
        net = self.mod.ARRecognizer(config["architecture"])
        tensors = load_file(root / "rec_ar/model.safetensors")
        net.load_state_dict({k.removeprefix("model."): v for k, v in tensors.items()}, strict=True)
        net.requires_grad_(False)
        torch.manual_seed(cfg["seed"])
        for block in net.encoder.stages[2].blocks:
            block.qkv = LowRank(block.qkv, cfg["rank"])
        for block in net.decoder.decoder:
            block.cross_attn.kv = LowRank(block.cross_attn.kv, cfg["rank"])
        self.net = net.eval().to(device)
        self.params = {k: v for k, v in net.named_parameters() if v.requires_grad}
        self.initial = {k: v.detach().clone() for k, v in self.params.items()}
        print("Trainable parameters", sum(p.numel() for p in self.params.values()))
        assert len(self.params) == 16

    @torch.no_grad()
    def restore(self, path=None):
        source = load_file(path) if path else self.initial
        assert self.params.keys() == source.keys()
        for name, p in self.params.items():
            assert source[name].shape == p.shape and torch.isfinite(source[name]).all()
            p.copy_(source[name])

    def save(self, path):
        temp = path.with_suffix(".tmp")
        save_file({n: p.detach().cpu().contiguous() for n, p in self.params.items()}, temp)
        temp.replace(path)

    def logits(self, x, prefix):
        # Full causal pass with the same RoPE and frozen layers as incremental decoding.
        d = self.net.decoder
        memory = self.net.encoder(x)
        z = d.embedding(prefix)
        for block in d.decoder:
            a = block.self_attn
            cos, sin = self.mod.build_rope_1d(
                a.head_dim, torch.arange(z.shape[1], device=z.device), z.device, z.dtype
            )
            y, _, _ = a(block.norm1(z), cos, sin, [None, None], causal=True)
            z = z + y
            z = z + block.cross_attn(block.norm2(z), block.cross_attn.project_kv(memory))
            z = z + block.ffn(block.norm3(z))
        return d.tgt_word_prj(d.norm_out(z))

    def batches(self, corpus, rows, rng=None, *, sharpen=False):
        groups = defaultdict(list)
        for r in rows:
            im = corpus.image(r)
            if sharpen:
                im = ImageOps.autocontrast(im, cutoff=2).filter(
                    ImageFilter.UnsharpMask(radius=1, percent=150, threshold=3)
                )
            groups[self.mod.recognition_shape(im, self.pre)].append((r, im))
        batches = []
        size = self.cfg["batch"]
        for shape, items in groups.items():
            if rng:
                rng.shuffle(items)
            for start in range(0, len(items), size):
                batches.append((shape, items[start : start + size]))
        if rng:
            rng.shuffle(batches)
        for (h, w), items in batches:
            images = []
            for _, im in items:
                if rng and rng.random() < 0.45:
                    im = ImageEnhance.Contrast(im).enhance(rng.uniform(0.75, 1.30))
                    if rng.random() < 0.3:
                        im = im.filter(ImageFilter.GaussianBlur(rng.uniform(0.15, 0.55)))
                images.append(np.asarray(im.resize((w, h), Image.Resampling.BICUBIC)))
            x = torch.as_tensor(np.stack(images), device=self.device).permute(0, 3, 1, 2)
            yield [r for r, _ in items], x.contiguous().float().div_(255).sub_(0.5).div_(0.5)

    @torch.no_grad()
    def parity(self, corpus):
        self.restore()
        _, x = next(self.batches(corpus, corpus.dev[:8]))
        x = x[:1]
        ids, scores = self.net(x, return_token_scores=True)
        prefix = torch.full_like(ids, self.net.decoder.bos)
        prefix[:, 1:] = ids[:, :-1]
        peak, tokens = self.logits(x, prefix).softmax(-1).max(-1)
        assert torch.equal(ids, tokens)
        torch.testing.assert_close(peak, scores, atol=1e-4, rtol=1e-4)
        print("Causal training pass matches incremental decoding on", ids.numel(), "tokens")

    def epoch(self, corpus, rows, optimizer, number):
        assert all(r["split"] == "dev" for r in rows)
        rng = random.Random(self.cfg["seed"] + number)  # noqa: S311
        hard = set(corpus.hard)
        total = 0.0
        for group, x in self.batches(corpus, rows, rng):
            labels = [[self.lookup[c] for c in corpus.gold[r["id"]]] + [0] for r in group]
            targets = nn.utils.rnn.pad_sequence(
                [torch.tensor(t) for t in labels], batch_first=True, padding_value=-100
            ).to(self.device)
            prefix = torch.full_like(targets, self.net.decoder.bos)
            prefix[:, 1:] = targets[:, :-1].clamp(min=0)
            optimizer.zero_grad(set_to_none=True)
            logits = self.logits(x, prefix)
            ce = F.cross_entropy(
                logits.transpose(1, 2), targets, reduction="none", ignore_index=-100
            )
            loss = ce.sum(1) / (targets != -100).sum(1)
            weights = x.new_tensor([self.cfg["weight"] if r["id"] in hard else 1.0 for r in group])
            value = (loss * weights).mean()
            if not torch.isfinite(value):
                raise FloatingPointError("Nonfinite loss")
            value.backward()
            nn.utils.clip_grad_norm_(list(self.params.values()), 1.0, error_if_nonfinite=True)
            optimizer.step()
            total += float(value.detach()) * len(group)
        assert any(not torch.equal(p, self.initial[k]) for k, p in self.params.items())
        return total / len(rows)

    @torch.no_grad()
    def predict(self, corpus, rows, *, sharpen=False):
        output = {}
        for group, x in self.batches(corpus, rows, sharpen=sharpen):
            tokens, values = self.net(x, return_token_scores=True)
            texts, scores = self.mod.decode_ar(
                tokens.cpu().numpy(), values.cpu().numpy(), self.alphabet
            )
            for r, raw, score in zip(group, texts, scores, strict=True):
                output[r["id"]] = (
                    [self.mod._clean(raw, score), score] if math.isfinite(score) else ["", 0.0]
                )
        assert len(output) == len(rows)
        return output

    @torch.no_grad()
    def ranked(self, corpus, rows, width=5):
        """Bounded beam search over visible crop evidence with EOS-aware cache reordering."""
        if not 1 <= width <= 8:
            raise ValueError("Beam width must be in 1..8")
        out = {}
        d = self.net.decoder
        for group, x in self.batches(corpus, rows):
            batch = len(group)
            seq = torch.full((batch, width, 1), d.bos, dtype=torch.long, device=x.device)
            mem = self.net.encoder(x).repeat_interleave(width, dim=0)
            kv = [layer.cross_attn.project_kv(mem) for layer in d.decoder]
            caches = [[None, None] for _ in d.decoder]
            finished = torch.zeros((batch, width), dtype=torch.bool, device=x.device)
            totals = x.new_full((batch, width), -torch.inf)
            totals[:, 0] = 0
            base_index = torch.arange(batch, device=x.device)[:, None] * width
            for step in range(48):
                z = d.embedding(seq[:, :, -1].reshape(batch * width, 1))
                for layer, cross, cache in zip(d.decoder, kv, caches, strict=True):
                    z = layer.step(z, cross, cache, position=step)
                logp = d.tgt_word_prj(d.norm_out(z)[:, -1]).log_softmax(-1)
                vocab = logp.shape[-1]
                logp = logp.view(batch, width, vocab)
                # A completed sequence can survive with its exact original score.
                logp.masked_fill_(finished.unsqueeze(-1), -torch.inf)
                logp[:, :, 0].masked_fill_(finished, 0.0)
                scores = (logp + totals.unsqueeze(-1)).flatten(1)
                totals, indices = scores.topk(width, dim=-1)
                prev = indices // vocab
                token = indices % vocab
                seq = torch.cat(
                    [
                        seq.gather(1, prev.unsqueeze(-1).expand(-1, -1, seq.shape[2])),
                        token.unsqueeze(-1),
                    ],
                    dim=2,
                )
                finished = finished.gather(1, prev) | token.eq(d.eos)
                if finished.all():
                    break
                parents = (prev + base_index).flatten()
                for cache in caches:
                    cache[:] = [t.index_select(0, parents) for t in cache]
            for r, paths, values in zip(
                group, seq[:, :, 1:].tolist(), totals.tolist(), strict=True
            ):
                found = []
                for path, value in zip(paths, values, strict=True):
                    if d.eos not in path or not math.isfinite(value):
                        continue
                    size = path.index(d.eos)
                    text = "".join(self.alphabet[i] for i in path[:size])
                    confidence = math.exp(value / (size + 1))
                    text = self.mod._clean(text, confidence)
                    if text.strip() and all(text != t for t, _ in found):
                        found.append([text, confidence])
                out[r["id"]] = found
        assert len(rows) == len(out)
        return out

    def candidates(self, corpus, rows):
        original = self.predict(corpus, rows)
        paths = self.ranked(corpus, rows)
        contrast = self.predict(corpus, rows, sharpen=True)
        return {
            uid: dict(greedy=first, beam=paths[uid], contrast=contrast[uid])
            for uid, first in original.items()
        }


def proposals(evidence, decoder):
    if decoder == "beam":
        return {k: v["beam"][0] if v["beam"] else v["greedy"] for k, v in evidence.items()}
    if decoder not in ("greedy", "contrast"):
        raise ValueError(decoder)
    return {k: v[decoder] for k, v in evidence.items()}


def distance(a, b):
    prev = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        current = [i]
        for j, y in enumerate(b, 1):
            current.append(min(current[-1] + 1, prev[j] + 1, prev[j - 1] + (x != y)))
        prev = current
    return prev[-1]


# Each rule sees pixels, frozen candidates and a new prediction. Labels are used in scoring.
RULES = ["keep", "adapter", "novel", "conservative", "disagreement", "confident"]


def choose(rule, r, proposal):
    old, prior = base(r)
    new, score = proposal
    votes = [key(t) for t, _ in r["views"] if t.strip()]
    support = votes.count(key(old))
    if rule == "keep":
        return old
    if rule == "adapter":
        return new
    if not new.strip() or key(new) == key(old):
        return old
    if rule == "novel":
        take = score >= 0.84 and key(new) not in votes and support < 3
    elif rule == "conservative":
        take = score >= 0.90 and score >= prior + 0.08 and support < 3
    elif rule == "disagreement":
        take = score >= 0.78 and support <= 1
    elif rule == "confident":
        take = score >= 0.86 and (score >= prior or support <= 1)
    else:
        raise ValueError(rule)
    return new if take else old


def evaluate(rows, gold, proposals, rule, detail=False):
    assert len(rows) == len(proposals) == len(gold)
    pairs = []
    for r in rows:
        uid = r["id"]
        g = gold[uid]
        old = base(r)[0]
        candidate, confidence = proposals[uid]
        result = choose(rule, r, proposals[uid])
        hard = all(key(t) != key(g) for t, _ in r["views"])
        pairs.append(
            dict(
                id=uid,
                photo=r["photo"],
                fold=r["fold"],
                reference=g,
                baseline=old,
                adapter=candidate,
                confidence=confidence,
                selected=result,
                hard=hard,
                before=key(old) == key(g),
                after=key(result) == key(g),
                literal=result == g,
                errors=distance(key(result), key(g)),
            )
        )
    n = len(rows)
    correct = sum(p["after"] for p in pairs)
    chars = sum(len(key(p["reference"])) for p in pairs)
    m = dict(
        rule=rule,
        n=n,
        photos=len({r["photo"] for r in rows}),
        folded=correct,
        accuracy=round(100 * correct / n, 3),
        literal=sum(p["literal"] for p in pairs),
        empty=sum(not p["selected"].strip() for p in pairs),
        char_errors=sum(p["errors"] for p in pairs),
        characters=chars,
        hard=sum(p["hard"] for p in pairs),
        rescued=sum(p["hard"] and p["after"] for p in pairs),
        adapter_rescues=sum(p["hard"] and key(p["adapter"]) == key(p["reference"]) for p in pairs),
        wins=sum(p["after"] and not p["before"] for p in pairs),
        losses=sum(p["before"] and not p["after"] for p in pairs),
        short_of_99=max(0, (99 * n + 99) // 100 - correct),
    )
    m["cer_pct"] = round(100 * m["char_errors"] / chars, 4)
    m["net"] = m["wins"] - m["losses"]
    m["candidate_ceiling"] = n - m["hard"] + m["adapter_rescues"]
    if detail:
        # Draw whole photos, preserving the number of crops contributed by each.
        by_photo = defaultdict(lambda: [0, 0])
        for p in pairs:
            by_photo[p["photo"]][0] += int(p["after"]) - int(p["before"])
            by_photo[p["photo"]][1] += 1
        groups = np.array(list(by_photo.values()))
        rng = np.random.default_rng(122)
        samples = groups[rng.integers(len(groups), size=(4000, len(groups)))].sum(1)
        m["delta_percentage_points_95pct_photo_bootstrap"] = np.round(
            np.percentile(100 * samples[:, 0] / samples[:, 1], [2.5, 97.5]), 3
        ).tolist()
    return m, pairs


def tournament(corpus, history):
    grid = []
    for epoch, evidence in enumerate(history):
        hit5 = sum(
            any(key(t) == key(corpus.gold[uid]) for t, _ in evidence[uid]["beam"])
            for uid in corpus.hard
        )
        for decoder in ("greedy", "beam", "contrast"):
            pred = proposals(evidence, decoder)
            for rule in RULES:
                m, _ = evaluate(corpus.dev, corpus.gold, pred, rule)
                grid.append(dict(epoch=epoch, decoder=decoder, beam_hard_matches_at_5=hit5, **m))
    baseline = grid[0]
    eligible = [
        m
        for m in grid
        if m["literal"] >= baseline["literal"]
        and m["char_errors"] <= baseline["char_errors"]
        and m["empty"] <= baseline["empty"]
    ]
    chosen = max(
        eligible, key=lambda m: (m["folded"], -m["losses"], m["literal"], -m["char_errors"])
    )
    if chosen["net"] <= 0:
        chosen = baseline
    # Keep a diagnostic challenger even if no promotion clears every guard.
    diagnostic = max(
        (m for m in grid if m["rule"] == "adapter"),
        key=lambda m: (m["rescued"], m["folded"], -m["char_errors"]),
    )
    source = chosen if chosen["rule"] != "keep" else diagnostic
    return grid, dict(epoch=source["epoch"], decoder=source["decoder"], rule=chosen["rule"])


def report(split, rows, gold, evidence, policy, out):
    rule = policy["rule"]
    predictions = proposals(evidence, policy["decoder"])
    metrics = {}
    for name in ("keep", "adapter", "selected"):
        m, pairs = evaluate(rows, gold, predictions, rule if name == "selected" else name, True)
        metrics[name] = m
    for p in pairs:
        paths = evidence[p["id"]]["beam"]
        p["ranked"] = paths
        p["contrast"] = evidence[p["id"]]["contrast"][0]
        p["greedy"] = evidence[p["id"]]["greedy"][0]
        p["matched_rank"] = next(
            (i for i, (t, _) in enumerate(paths, 1) if key(t) == key(p["reference"])), None
        )
    metrics["beam_hard_matches_at_5"] = sum(
        p["hard"] and p["matched_rank"] is not None for p in pairs
    )
    metrics["beam_hard_matches_at_1"] = sum(p["hard"] and p["matched_rank"] == 1 for p in pairs)
    write(out / (split + "-pairs.json"), pairs)
    m = metrics["selected"]
    print(
        split,
        "| baseline",
        metrics["keep"]["folded"],
        "| selected",
        m["folded"],
        "/",
        m["n"],
        "| wins",
        m["wins"],
        "| losses",
        m["losses"],
        "| raw adapter hard recoveries",
        m["adapter_rescues"],
        "/",
        m["hard"],
        "| retained",
        m["rescued"],
    )
    return metrics, pairs


def gallery(corpus, pairs, folder):
    credits = json.loads(corpus.archive.read("credits.json"))
    html = [
        '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width">',
        "<title>Meridian | 122 words</title><style>body{max-width:850px;margin:auto;padding:20px;"
        "font:16px/1.45 system-ui;background:#f6f4ee;color:#192f36}article{background:white;"
        "margin:18px 0;padding:15px;border-left:5px solid #ae5229;overflow-wrap:anywhere}"
        "article.ok{border-color:#007968}img{max-width:100%;min-height:54px;max-height:180px;"
        "object-fit:contain}small{color:#455a65}code{font-size:1.1em}a{color:#00665d}</style>",
        "<h1>122 words for review</h1><p>Development crops from held-out photos in each fold. "
        "Green marks a selected match after case folding. Inspect the print before opening each "
        "answer. All references stay frozen. See NOTICE.txt and credits.json.</p>",
    ]
    hard = [p for p in pairs if p["hard"]]
    assert len(hard) == 122
    for i, p in enumerate(hard, 1):
        r = corpus.ids[p["id"]]
        c = credits[r["photo"]]
        b64 = base64.b64encode(corpus.png(r)).decode("ascii")
        html.append('<article class="' + ("ok" if p["after"] else "miss") + '">')
        html.append(f"<small>{i:03d} / 122 · {escape(p['id'])} · fold {r['fold'] + 1}</small><br>")
        html.append(f'<img alt="Word crop {i}" src="data:image/png;base64,{b64}">')
        html.append("<details><summary>Compare readings</summary>")
        for k in ("baseline", "greedy", "contrast", "adapter", "selected", "reference"):
            html.append(f"<p>{k.title()} <code>{escape(p[k]) or '(empty)'}</code></p>")
        html.append(
            "<p>Beam candidates · " + escape(" / ".join(t for t, _ in p["ranked"])) + "</p>"
        )
        html.append("</details><small>" + escape(c["Title"]) + " · " + escape(c["Author"]))
        html.append(
            ' · <a href="' + escape(c["OriginalLandingURL"]) + '">Photo</a> · '
            '<a href="https://creativecommons.org/licenses/by/2.0/">CC BY 2.0</a>'
            " · cropped RGB PNG</small></article>"
        )
    (folder / "Review-122.html").write_text("\n".join(html), encoding="utf-8")
    write(folder / "credits.json", credits)
    (folder / "NOTICE.txt").write_bytes(corpus.archive.read("NOTICE.txt"))


def train_fold(reader, corpus, train, hold, epochs, run, checkpoint):
    start = time.monotonic()
    train_photos = {r["source"] for r in train}
    assert train_photos.isdisjoint(r["source"] for r in hold)
    reader.restore()
    opt = torch.optim.AdamW(reader.params.values(), lr=reader.cfg["lr"], weight_decay=0.01)
    history = []
    if hold:
        print(run, "| measuring frozen control", flush=True)
        history.append(reader.candidates(corpus, hold))
    for epoch in range(1, epochs + 1):
        loss = reader.epoch(corpus, train, opt, epoch)
        if hold:
            history.append(reader.candidates(corpus, hold))
        print(
            run,
            "| epoch",
            epoch,
            "| weighted loss",
            round(loss, 5),
            "| elapsed",
            round(time.monotonic() - start, 1),
            "s",
            flush=True,
        )
    if hold:
        write(checkpoint, dict(run=run, history=history))
    return history


def sweep(reader, corpus, work, signature):
    history = [{} for _ in range(reader.cfg["epochs"] + 1)]
    for fold in range(5):
        train = [r for r in corpus.dev if r["fold"] != fold]
        hold = [r for r in corpus.dev if r["fold"] == fold]
        path = work / f"fold-{fold + 1}.json"
        run = f"{signature}/fold-{fold + 1}"
        if path.exists():
            prior = json.loads(path.read_bytes())
            assert prior["run"] == run
            preds = prior["history"]
            print("Reusing completed", run)
        else:
            preds = train_fold(reader, corpus, train, hold, len(history) - 1, run, path)
        for all_preds, pred in zip(history, preds, strict=True):
            assert set(pred) == {r["id"] for r in hold}
            assert set(pred).isdisjoint(all_preds)
            all_preds.update(pred)
    grid, policy = tournament(corpus, history)
    write(work / "grid.json", grid)
    oof = history[policy["epoch"]]
    metrics, pairs = report("development", corpus.dev, corpus.gold, oof, policy, work)
    gallery(corpus, pairs, work)
    print("Frozen choice", policy, "| Raw AR diagnostic is always retained.")
    return policy, metrics


def smoke(reader, corpus, work):
    # Small update, true decode and safetensors round trip. Reset before fitting any fold.
    hold = [r for r in corpus.dev if r["fold"] == 0][:3]
    train = [r for r in corpus.dev if r["fold"] != 0 and r["id"] in corpus.hard][:6]
    reader.parity(corpus)
    assert {r["source"] for r in train}.isdisjoint(r["source"] for r in hold)
    opt = torch.optim.AdamW(reader.params.values(), lr=reader.cfg["lr"])
    loss = reader.epoch(corpus, train, opt, 1)
    before = reader.predict(corpus, hold)
    assert len(reader.predict(corpus, hold, sharpen=True)) == len(hold)
    one = reader.ranked(corpus, hold, 1)
    assert all((one[k] or [["", 0]])[0][0] == v[0] for k, v in before.items())
    assert any(reader.ranked(corpus, hold).values())
    p = work / "probe.safetensors"
    reader.save(p)
    reader.restore()
    reader.restore(p)
    after = reader.predict(corpus, hold)
    assert all(after[k][0] == a[0] and abs(after[k][1] - a[1]) < 1e-5 for k, a in before.items())
    reader.restore()
    p.unlink()
    print("PREFLIGHT PASSED | weights updated, saved, reloaded and reset | loss", round(loss, 4))
    return dict(smoke="passed", train=len(train), check=len(hold), weighted_loss=loss)


def refit(reader, corpus, policy, work):
    path = work / "adapter.safetensors"
    lock = work / "locked.json"
    if not lock.exists():
        train_fold(reader, corpus, corpus.dev, [], policy["epoch"], "refit", None)
        reader.save(path)
        reader.restore(path)
        # Store all predictions before opening either transfer label file.
        for split, rows in [("validation", corpus.validation), ("fresh", corpus.fresh)]:
            write(work / (split + "-predictions.json"), reader.candidates(corpus, rows))
        files = [
            path,
            work / "validation-predictions.json",
            work / "fresh-predictions.json",
            work / "development-pairs.json",
            work / "grid.json",
            work / "config.json",
            work / "experiment.py",
        ]
        write(lock, dict(policy=policy, hashes={p.name: sha(p) for p in files}))
    frozen = json.loads(lock.read_bytes())
    assert frozen["policy"] == policy
    assert all(sha(work / k) == v for k, v in frozen["hashes"].items())
    print("Predictions, code, configuration, policy and adapter locked", sha(lock))
    return sha(lock)


def transfer(corpus, work, policy, metrics, lock_digest):
    assert sha(work / "locked.json") == lock_digest
    lock = json.loads((work / "locked.json").read_bytes())
    assert policy == lock["policy"] and all(sha(work / k) == v for k, v in lock["hashes"].items())
    results = {"development": metrics, "lock_sha256": lock_digest, "policy": policy}
    for split, rows in [("validation", corpus.validation), ("fresh", corpus.fresh)]:
        pred = json.loads((work / (split + "-predictions.json")).read_bytes())
        results[split], _ = report(split, rows, corpus.answers(split), pred, policy, work)
    v, f = results["validation"], results["fresh"]
    assert (v["keep"]["literal"], v["keep"]["folded"]) == (256, 257)
    results["review_candidate"] = policy["rule"] != "keep" and all(
        m["selected"]["net"] > 0
        and m["selected"]["literal"] >= m["keep"]["literal"]
        and m["selected"]["empty"] <= m["keep"]["empty"]
        and m["selected"]["char_errors"] <= m["keep"]["char_errors"]
        for m in [v, f]
    )
    results["decision"] = "REVIEW WITH ROOT" if results["review_candidate"] else "KEEP BASELINE"
    write(work / "metrics.json", results)
    lines = [
        results["decision"],
        "",
        "TextOCR training subsets. Read as a development experiment.",
        "The selected rule was chosen on development predictions grouped by photo.",
        "The earlier validation set has prior exposure. Use fresh once per research cycle.",
        f"Selected decoder {policy['decoder']} | epoch {policy['epoch']} | rule {policy['rule']}",
        "Epoch 0 uses the original weights. Its saved adapter has zero effect.",
        "The beam counts show review suggestions. Selected hits count final answers.",
        "Review every loss in the paired files before considering integration.",
        "No automatic deployment. The AR base and all six existing views remain external.",
        "To reload use Reader with config.json settings and restore(adapter.safetensors).",
        "Use choose(rule, record, proposal) with views in the original Meridian order.",
        "Base model https://huggingface.co/Yesianrohn/OpenOCRv2/tree/" + REV,
        "This result covers isolated scene words. OpenOCRv2-Eval remains separate.",
        "",
    ]
    for split in ("development", "validation", "fresh"):
        m = results[split]
        a, b = m["keep"], m["selected"]
        lines.extend(
            [
                split.upper(),
                f"Folded {a['folded']} to {b['folded']} of {b['n']}",
                f"Literal {a['literal']} to {b['literal']} | CER {a['cer_pct']}% to {b['cer_pct']}%",
                f"Won {b['wins']} | Lost {b['losses']} | Empty {b['empty']}",
                f"Hard words among five beam readings {m['beam_hard_matches_at_5']} | Beam first {m['beam_hard_matches_at_1']}",
                f"New candidates {b['adapter_rescues']} of {b['hard']} | Selected {b['rescued']}",
                f"Additional correct words needed for 99% on this split {b['short_of_99']}",
                f"95% photo bootstrap interval in points {b['delta_percentage_points_95pct_photo_bootstrap']}",
                "",
            ]
        )
    (work / "READ-ME.txt").write_text("\n".join(lines), encoding="utf-8")
    print("\n".join(lines))
    return results


def setup(corpus, cfg, device, model_path, storage, code):
    manifest = dict(
        settings=cfg,
        device=str(device),
        torch=str(torch.__version__),
        python=platform.python_version(),
        numpy=np.__version__,
        pillow=Image.__version__,
        cuda=torch.version.cuda,
        safetensors=safetensors.__version__,
        gpu=torch.cuda.get_device_name(0) if device == "cuda" else None,
        dataset_sha256=BUNDLE,
        model=URL,
        assets=PINS,
        engine_sha256=digest(code),
    )
    sig = digest(canonical(manifest).encode())[:16]
    work = storage / sig
    work.mkdir(parents=True, exist_ok=True)
    write(work / "config.json", manifest)
    (work / "experiment.py").write_bytes(code)
    torch.set_float32_matmul_precision("highest")
    torch.backends.cudnn.benchmark = False
    torch.backends.cudnn.allow_tf32 = False
    reader = Reader(model_path, device, cfg)
    status = smoke(reader, corpus, work)
    write(work / "preflight.json", status)
    return reader, work, sig


def finish(work, output, full, development=False):
    files = ["config.json", "experiment.py", "preflight.json"]
    if development and not full:
        files += [
            "development-pairs.json",
            "grid.json",
            "credits.json",
            "NOTICE.txt",
            "Review-122.html",
            "development.json",
        ]
        files += [f"fold-{i}.json" for i in range(1, 6)]
    if full:
        files += [
            "locked.json",
            "adapter.safetensors",
            "grid.json",
            "credits.json",
            "NOTICE.txt",
            "READ-ME.txt",
            "metrics.json",
            "Review-122.html",
            "fresh-predictions.json",
            "validation-predictions.json",
            "development-pairs.json",
            "validation-pairs.json",
            "fresh-pairs.json",
        ]
        files += [f"fold-{i}.json" for i in range(1, 6)]
    with ZipFile(output, "w", ZIP_DEFLATED) as z:
        for f in files:
            z.write(work / f, f)
        z.writestr("SHA256SUMS", "".join(f"{sha(work / f)}  {f}\n" for f in files))
    with ZipFile(output) as z:
        assert z.testzip() is None
    print("RESULTS READY", output, "| SHA-256", sha(output))
