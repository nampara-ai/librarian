"""An optional local text detector with rectified reading and original pixel coordinates."""

import math

import cv2
import numpy as np
import onnxruntime as ort
from PIL import Image

if __package__:
    from .assets import verified_pair
    from .lines import LineReader, visible
else:
    from assets import verified_pair
    from lines import LineReader, visible


def unclip(contour, ratio):
    """Expand the oriented rectangle by the area / perimeter text-band estimate."""
    (x, y), (w, h), angle = cv2.minAreaRect(contour)
    if min(w, h) < 2:
        return None
    pad = ratio * cv2.contourArea(contour) / max(1, cv2.arcLength(contour, True))
    w, h = w + 2 * pad, h + 2 * pad
    if h > w:
        w, h, angle = h, w, angle + 90
    if angle > 90:
        angle -= 180
    if angle < -90:
        angle += 180
    radians = math.radians(angle)
    a = np.array([math.cos(radians), math.sin(radians)]) * w / 2
    b = np.array([-math.sin(radians), math.cos(radians)]) * h / 2
    center = np.array([x, y])
    return np.float32([center - a - b, center + a - b, center + a + b, center - a + b])


def rectify(image, quad):
    # Horizontal reading coordinates follow the long side. Extremely tall text
    # can still be ambiguous and receives an orientation warning.
    w, h = (np.linalg.norm(quad[i] - quad[0]) for i in (1, 3))
    width = min(1536, max(12, round(48 * w / max(1, h))))
    dst = np.float32([[0, 0], [width, 0], [width, 48], [0, 48]])
    matrix = cv2.getPerspectiveTransform(quad, dst)
    return Image.fromarray(
        cv2.warpPerspective(image, matrix, (width, 48), borderMode=cv2.BORDER_REPLICATE)
    )


def split_words(obs, quad, width, height):
    """Use CTC spaces to partition a strip and map it back to the source quadrilateral."""
    runs = obs["steps"]
    if not runs:
        return
    clusters = []
    active = []
    for glyph in runs:
        if glyph[0].isspace():
            if active:
                clusters.append(active)
            active = []
        else:
            active.append(glyph)
    if active:
        clusters.append(active)
    endpoints = [0.0]
    for left, right in zip(clusters, clusters[1:], strict=False):
        # Candidate step centers are measured before the padded end of the strip.
        split = (left[-1][3] + right[0][2]) / 2 * obs["stride"] / obs["content_width"]
        endpoints.append(min(1.0, max(endpoints[-1], split)))
    endpoints.append(1.0)
    for i, group in enumerate(clusters):
        first, last = endpoints[i : i + 2]
        corners = np.array(
            [
                quad[u] + t * (quad[v] - quad[u])
                for u, v, t in [(0, 1, first), (0, 1, last), (3, 2, last), (3, 2, first)]
            ]
        )
        corners = np.clip(corners, [0, 0], [width, height])
        x, y = corners.min(axis=0)
        r, b = corners.max(axis=0)
        if r <= x or b <= y:
            continue
        yield dict(
            text="".join(g[0] for g in group),
            box=[float(x), float(y), float(r), float(b)],
            polygon=corners.round(2).tolist(),
            confidence=sum(g[1] for g in group) / len(group),
        )


class Spotter:
    def __init__(self, detector, recognizer, edge=960):
        ort.disable_telemetry_events()
        cv2.setNumThreads(1)
        opts = ort.SessionOptions()
        opts.intra_op_num_threads = opts.inter_op_num_threads = 1
        opts.enable_cpu_mem_arena = False
        opts.enable_mem_pattern = False
        _, graph, _ = verified_pair(detector, "detector")
        self.detector = ort.InferenceSession(graph, opts, providers=["CPUExecutionProvider"])
        self.reader = LineReader(recognizer)
        self.edge = edge

    def regions(self, image):
        h, w = image.shape[:2]
        scale = min(2.0, self.edge / max(h, w))
        tw, th = (max(32, 32 * round(x * scale / 32)) for x in (w, h))
        bgr = cv2.resize(image, (tw, th))[:, :, ::-1].astype(np.float32) / 255.0
        bgr = (bgr - np.float32([0.485, 0.456, 0.406])) / np.float32([0.229, 0.224, 0.225])
        key = self.detector.get_inputs()[0].name
        heat = self.detector.run(None, {key: bgr.transpose(2, 0, 1)[None]})[0][0, 0]
        contours, _ = cv2.findContours(
            (heat >= 0.2).astype(np.uint8), cv2.RETR_LIST, cv2.CHAIN_APPROX_SIMPLE
        )
        regions = []
        for contour in sorted(contours, key=cv2.contourArea, reverse=True)[:3000]:
            if len(contour) < 3:
                continue
            x, y, r, b = cv2.boundingRect(contour)
            if min(r, b) < 3:
                continue
            mask = np.zeros((b, r), np.uint8)
            cv2.fillPoly(mask, [contour], 1, offset=(-x, -y))
            score = cv2.mean(heat[y : y + b, x : x + r], mask)[0]
            if score < 0.45:
                continue
            quad = unclip(contour, 1.4)
            if quad is None:
                continue
            quad *= np.float32([w / heat.shape[1], h / heat.shape[0]])
            regions.append((quad, score))
        return sorted(
            regions, key=lambda pair: (float(pair[0][:, 1].mean()), float(pair[0][:, 0].mean()))
        )

    def page(self, im):
        image = np.asarray(visible(im))
        regions = self.regions(image)
        words = []
        groups = {}
        for i, (quad, _score) in enumerate(regions):
            strip = rectify(image, quad)
            groups.setdefault((strip.width + 31) // 32, []).append((i, strip))
        reads = []
        for group in groups.values():
            for j in range(0, len(group), 12):
                items = group[j : j + 12]
                obs = self.reader.batch([strip for _, strip in items])
                reads.extend((i, r) for (i, _), r in zip(items, obs, strict=True))
        for i, obs in sorted(reads):
            quad, score = regions[i]
            if obs["confidence"] < 0.5:
                continue
            for word in split_words(obs, quad, *im.size):
                word.update(id=len(words), source="local_ctc", line=i, detector_score=score)
                words.append(word)
        return words, dict(regions=len(regions), reader=self.reader.name, edge=self.edge)
