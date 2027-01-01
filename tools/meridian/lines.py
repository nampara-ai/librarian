"""Direct recognition of isolated text. Input is always the final composited crop."""

import math
from pathlib import Path

import numpy as np
from PIL import Image, ImageOps


def bgr(image, stretch=1.0):
    width = max(12, min(1536, math.ceil(48 * stretch * image.width / image.height)))
    shape = (width, 48)
    rgb = image.convert("RGB").resize(shape, Image.Resampling.BILINEAR)
    return (np.asarray(rgb, dtype=np.float32)[:, :, ::-1].transpose(2, 0, 1) - 127.5) / 127.5


def decode(post, alphabet):
    if len(post.shape) != 2 or len(alphabet) != post.shape[1]:
        raise ValueError("CTC dictionary mismatch")
    if not np.isfinite(post).all():
        raise ValueError("nonfinite recognizer evidence")
    labels = post.argmax(axis=1)
    peaks = post[np.arange(len(labels)), labels]
    run_starts = np.r_[True, labels[1:] != labels[:-1]]
    starts = np.flatnonzero(run_starts)
    if not len(starts):
        return dict(text="", confidence=0.0, floor=0.0, steps=[])
    ends = np.r_[starts[1:], len(labels)]
    runs = []
    for a, b in zip(starts, ends, strict=True):
        if labels[a]:
            runs.append([alphabet[labels[a]], float(peaks[a:b].max()), int(a), int(b)])
    text = "".join(s[0] for s in runs).strip()
    confs = [s[1] for s in runs]
    return dict(
        text=text,
        confidence=sum(confs) / len(confs) if confs else 0.0,
        floor=min(confs, default=0.0),
        steps=runs,
    )


class LineReader:
    def __init__(self, folder):
        import onnxruntime as ort
        import yaml

        ort.disable_telemetry_events()
        path = Path(folder)
        with (path / "inference.yml").open() as stream:
            spec = yaml.safe_load(stream)
        if spec["PostProcess"]["name"] != "CTCLabelDecode":
            raise ValueError("Expected a CTC recognizer")
        self.alphabet = [""] + spec["PostProcess"]["character_dict"] + [" "]
        self.name = spec["Global"]["model_name"]
        opts = ort.SessionOptions()
        opts.intra_op_num_threads = 1
        opts.inter_op_num_threads = 1
        opts.enable_cpu_mem_arena = False
        opts.enable_mem_pattern = False
        self.session = ort.InferenceSession(
            str(path / "inference.onnx"), opts, providers=["CPUExecutionProvider"]
        )
        self.key = self.session.get_inputs()[0].name

    def batch(self, images, stretch=1.0, pad=64):
        planes = [bgr(image, stretch) for image in images]
        if not planes:
            return []
        width = max(pad, max(x.shape[2] for x in planes))
        aligned = 32 * ((width + 31) // 32)
        if len(planes) * aligned > 8192:
            middle = len(planes) // 2
            return self.batch(images[:middle], stretch, pad) + self.batch(
                images[middle:], stretch, pad
            )
        input_array = np.zeros((len(planes), 3, 48, aligned), np.float32)
        for j, array in enumerate(planes):
            input_array[j, :, :, : array.shape[2]] = array
        probs = self.session.run(None, {self.key: input_array})[0]
        if len(probs) != len(images):
            raise ValueError("Incomplete batch")
        return [
            dict(
                decode(post, self.alphabet),
                model=self.name,
                width=aligned,
                content_width=x.shape[2],
                stride=aligned / len(post),
            )
            for post, x in zip(probs, planes, strict=True)
        ]

    def read(self, image):
        return self.batch([image])[0]


def view(image, name):
    if name == "original":
        return image
    if name == "contrast":
        return ImageOps.autocontrast(image.convert("L"), cutoff=1).convert("RGB")
    if name == "edge":
        return Image.fromarray(
            np.pad(np.asarray(image.convert("RGB")), ((2, 2), (5, 5), (0, 0)), mode="edge")
        )
    if name == "turn_left":
        return image.transpose(Image.Transpose.ROTATE_90)
    if name == "turn_right":
        return image.transpose(Image.Transpose.ROTATE_270)
    raise ValueError("unknown view")
