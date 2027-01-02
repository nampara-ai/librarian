#include "optical.h"
#include <float.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

enum { GW = 12, GH = 16 };
#ifdef MO_BASELINE
enum { ORIGINAL = 1, KEEP = 12 };
#else
enum { ORIGINAL = 0, KEEP = 8 };
#endif
typedef struct {
    int w, h;
    uint8_t *ink;
    int *profile;
} Surface;

static int min_i(int a, int b) { return a < b ? a : b; }
static int max_i(int a, int b) { return a > b ? a : b; }

/* Estimate two intensity classes by between-class variance, then use
   perimeter pixels to choose the background polarity. */
static int prepare(Surface *s, const uint8_t *src) {
    int hist[256] = {0};
    int border[256] = {0};
    int n = s->w * s->h, sum = 0;
    for (int i = 0; i < n; ++i) {
        ++hist[src[i]];
        sum += src[i];
        if (i < s->w || i >= n - s->w || i % s->w == 0 || i % s->w == s->w - 1)
            ++border[src[i]];
    }
    int count = 0, mass = 0, lo = 0, hi = 0;
    double best = -1;
    for (int t = 0; t < 255; ++t) {
        count += hist[t];
        mass += t * hist[t];
        if (!count || count == n) continue;
        double a = (double)mass / count;
        double b = (double)(sum - mass) / (n - count);
        double merit = (a - b) * (a - b) * count * (n - count);
        if (merit > best) { lo = (int)a; hi = (int)b; best = merit; }
    }
    if (hi - lo < 8) return 0;
    int balance = 0;
    for (int i = 0; i < 256; i++)
        balance += (2 * i > lo + hi ? 1 : -1) * border[i];
    uint8_t lut[256];
    for (int i = 0; i < 256; ++i) {
        int z = balance >= 0 ? hi - i : i - lo;
        lut[i] = (uint8_t)min_i(255, max_i(0, 255 * z / (hi - lo)));
    }
    for (int i = 0; i < n; ++i) {
        s->ink[i] = lut[src[i]];
        if (s->ink[i] >= 114) s->profile[i % s->w]++;
    }
    return 1;
}

static int trim(const Surface *s, mo_glyph *g) {
    while (g->x0 < g->x1 && !s->profile[g->x0]) ++g->x0;
    while (g->x0 < g->x1 && !s->profile[g->x1 - 1]) --g->x1;
    if (g->x0 == g->x1) return 0;
    g->y0 = s->h;
    g->y1 = 0;
    for (int y = 0; y < s->h; ++y) {
        for (int x = g->x0; x < g->x1; ++x) {
            if (s->ink[y * s->w + x] >= 114) {
                g->y0 = min_i(g->y0, y);
                g->y1 = y + 1;
                break;
            }
        }
    }
    return 1;
}

/* Exact box integration onto 12 x 16 cells avoids point-sampling artifacts.
   Add 12 signed gradient histograms and smooth geometric position channels. */
static void descriptor(const Surface *s, const mo_glyph *g,
                       int top, int bottom, float f[MO_INPUT]) {
    memset(f, 0, sizeof(float) * MO_INPUT);
    int w = g->x1 - g->x0, h = g->y1 - g->y0;
    float line = (float)(bottom - top);
    float scale = 1.0f / (255 * w * h);
    for (int y = 0; y < h; ++y) {
        for (int x = 0; x < w; ++x) {
            float intensity = s->ink[(y + g->y0) * s->w + x + g->x0] * scale;
            if (intensity == 0) continue;
            int l = x * GW, r = l + GW, t = y * GH, b = t + GH;
            for (int j = t / h; j * h < b; ++j) {
                int oy = min_i(b, (j + 1) * h) - max_i(t, j * h);
                for (int i = l / w; i * w < r; ++i) {
                    int ox = min_i(r, (i + 1) * w) - max_i(l, i * w);
                    f[j * GW + i] += intensity * ox * oy;
                }
            }
        }
    }
    for (int j = 0; j < GH; ++j) {
        for (int i = 0; i < GW; ++i) {
            int at = GW * j + i;
            float dx = (i + 1 < GW ? f[at + 1] : 0) - (i ? f[at - 1] : 0);
            float dy = (j + 1 < GH ? f[at + GW] : 0) - (j ? f[at - GW] : 0);
            float *v = &f[192 + ((j / 4) * 3 + i / 4) * 8];
            v[dx >= 0 ? 0 : 1] += fabsf(dx);
            v[dy >= 0 ? 2 : 3] += fabsf(dy);
            v[dx + dy >= 0 ? 4 : 5] += fabsf(dx + dy) * 0.707107f;
            v[dx - dy >= 0 ? 6 : 7] += fabsf(dx - dy) * 0.707107f;
        }
    }
    for (int j = 192; j < 288; j += 8) {
        float sum = 4.0f;
        for (int k = j; k < j + 8; ++k) sum += f[k] * f[k];
        float inv = 2.5f / sqrtf(sum);
        for (int k = j; k < j + 8; ++k) f[k] *= inv;
    }
    float values[] = {(float)w / (w + h), h / line, (g->y0 - top) / line,
                      w / (line + w), (bottom - g->y1) / line};
    int n = 288;
    for (int i = 0; i < 5; ++i) {
        for (int k = 0; k < 6; ++k) {
            float d = 5.0f * values[i] - k;
            f[n++] = expf(-d * d) * (i == 0 ? 3.0f : 1.8f);
        }
    }
    f[n++] = 1;
    f[n] = 2 * (float)(w - h) / (w + h);
}

int mo_train_sample(const uint8_t *gray, int width, int height, int top,
                    int bottom, float out[MO_INPUT]) {
    if (!gray || !out || width < 1 || height < 1 || height > 512 ||
        width > 512 || top < 0 || bottom <= top || bottom > height) return -1;
    int profile[512] = {0};
    Surface s = {width, height, malloc((size_t)width * height), profile};
    if (!s.ink) return -1;
    mo_glyph g = {.x1 = width};
    int valid = prepare(&s, gray) && trim(&s, &g);
    if (valid) descriptor(&s, &g, min_i(top, g.y0), max_i(bottom, g.y1), out);
    free(s.ink);
    return valid;
}

static void classify(const float *linear, const float *templates,
                     int per_class, const float *f, mo_glyph *g) {
    int shortlist[KEEP] = {0};
    float score[KEEP];
    for (int j = 0; j < KEEP; ++j) score[j] = -FLT_MAX;
    for (int i = 0; i < MO_CLASSES; ++i) {
        /* Independent partial sums enable SIMD without fast-math. */
        float sums[8] = {0};
        for (int j = 0; j < MO_INPUT; j += 8)
            for (int k = 0; k < 8; ++k) sums[k] += linear[j + k] * f[j + k];
        float response = 0;
        for (int k = 0; k < 8; ++k) response += sums[k];
        linear += MO_INPUT;
        int j = KEEP - 1;
        if (response <= score[j]) continue;
        while (j && response > score[j - 1]) {
            score[j] = score[j - 1];
            shortlist[j] = shortlist[j - 1];
            --j;
        }
        score[j] = response;
        shortlist[j] = i;
    }

    /* Rerank plausible identities using class-specific prototypes. */
    for (int j = 0; j < MO_K; ++j) g->score[j] = -FLT_MAX;
    const float *base = templates;
    for (int r = 0; r < KEEP; ++r) {
        int i = shortlist[r];
        templates = base + i * per_class * MO_INPUT;
        float response = score[r];
        float closest = FLT_MAX;
        for (int p = 0; p < per_class; ++p) {
            float parts[8] = {0};
            for (int j = 0; j < MO_INPUT; j += 8) {
                for (int k = 0; k < 8; ++k) {
                    float delta = f[j + k] - templates[j + k];
                    parts[k] += delta * delta;
                }
            }
            float d = 0;
            for (int k = 0; k < 8; ++k) d += parts[k];
            templates += MO_INPUT;
            if (d < closest) closest = d;
        }
        float kernel = expf(-closest / 24.0f);
        float v = ORIGINAL ? 0.5f * response + 0.5f * kernel
                           : 0.15f * response + 0.85f * kernel;
        /* A literal pipe has indistinguishable forms in many sans faces. */
        if (i + 33 == '|') v -= 0.28f;
        int j = MO_K - 1;
        if (v <= g->score[j]) continue;
        while (j && v > g->score[j - 1]) {
            g->score[j] = g->score[j - 1];
            g->id[j] = g->id[j - 1];
            --j;
        }
        g->score[j] = v;
        g->id[j] = i + 33;
    }
}

typedef struct {
    int edge;
    int gap;
    float penalty;
    float cost;
    int prev;
    mo_glyph g;
} Cut;

/* A long ink run can become unreachable if every proposed cut violates a
   descriptor constraint. Split that run at low overlap and keep the neighboring
   DP paths. Each fallback candidate owns at least one column, so all repairs
   together consume at most one extra descriptor per image column. */
static int recover_run(const Surface *s, const mo_glyph *line, const float *linear,
                       const float *templates, int per_class, mo_glyph *out,
                       int capacity, int left, int right) {
    int h = line->y1 - line->y0;
    int n = 0;
    mo_glyph envelope = {.x0 = left, .x1 = right};
    if (!trim(s, &envelope)) return -1;
    /* Preserve a long horizontal rule as one object. */
    int shallow = envelope.y1 - envelope.y0 < h * 0.45f;
    while (left < right) {
        if (n == capacity) return -3;
        int start = left;
        if (!shallow && right - left > 1.35f * h) {
            int best = 1000 * h;
            int lo = max_i(left + 1, right - h);
            int hi = right - max_i(1, h / 3);
            for (int edge = lo; edge <= hi; ++edge) {
                int bridge = 0;
                for (int y = line->y0; y < line->y1; ++y) {
                    const uint8_t *p = s->ink + y * s->w + edge;
                    bridge += p[-1] >= 114 && p[0] >= 114;
                }
                int cost = 50 * bridge + abs(10 * (right - edge) - 7 * h);
                if (cost < best) { best = cost; start = edge; }
            }
        }
        mo_glyph g = {.x0 = start, .x1 = right};
        if (!trim(s, &g)) return -1;
        float vec[MO_INPUT];
        descriptor(s, &g, line->y0, line->y1, vec);
        classify(linear, templates, per_class, vec, &g);
        out[n++] = g;
        right = start;
    }
    return n;
}

static int decode(Surface *s, const mo_glyph *line, const float *linear,
                  const float *templates, int per_class, mo_glyph *out, int capacity,
                  unsigned *flags, int repair) {
    int h = line->y1 - line->y0;
    if (h < 3) return 0;
    Cut *cuts = calloc(s->w + 1, sizeof(Cut));
    if (!cuts) return -2;
    cuts[0].edge = line->x0;
    int n = 1;
    /* Never fragment compact connected shapes with a speculative cut. */
    int start_ink = line->x0, end_ink = line->x0;
    for (int i = line->x0 + 1; i < line->x1; ++i) {
        if (!s->profile[i]) {
            int start = i;
            while (i < line->x1 && !s->profile[i]) ++i;
            cuts[n++] = (Cut){.edge = i, .gap = i - start};
            start_ink = end_ink = i;
            continue;
        }
        while (end_ink < line->x1 && s->profile[end_ink]) ++end_ink;
        int bridge = 0;
        for (int y = line->y0; y < line->y1; ++y) {
            const uint8_t *point = s->ink + y * s->w + i;
            bridge += point[-1] >= 114 && point[0] >= 114;
        }
        if (bridge > h / 8 || (bridge && end_ink - start_ink < 0.8f * h)) continue;
        if (bridge && i - cuts[n - 1].edge < max_i(2, h / 10)) continue;
        float penalty = (bridge == 0 ? 0.04f : 0.17f) + (float)bridge / h;
        if (n > 1 && !cuts[n - 1].gap && i - cuts[n - 1].edge < max_i(2, h / 5)) {
            if (penalty >= cuts[n - 1].penalty) continue;
            --n;
        }
        cuts[n++] = (Cut){.edge = i, .penalty = penalty};
    }
    /* Each cut stores the best path to that edge. Limit both span width and
       total candidate count so dense textures cannot trigger quadratic work. */
    cuts[n] = (Cut){.edge = line->x1};
    int budget = (repair ? 3 : 4) * s->w;
    int anchor = 0;
    for (int end = 1; end <= n; ++end) {
        cuts[end].cost = FLT_MAX;
        int gaps = 0;
        for (int begin = end - 1; begin >= 0; --begin) {
            int width = cuts[end].edge - cuts[end].gap - cuts[begin].edge;
            if (begin < end - 1 && (width > 1.6f * h || gaps > 1)) break;
            /* Skip spans which break off tiny connected fragments. */
            if (repair && budget == 0) { *flags |= MO_BUDGET; break; }
            if (cuts[begin].cost < FLT_MAX &&
                (width >= h / 10 || (cuts[begin].penalty <= 0.04f &&
                                      cuts[end].penalty <= 0.04f))) {
                mo_glyph g = {.x0 = cuts[begin].edge, .x1 = cuts[end].edge};
                int valid = trim(s, &g) &&
                            ((!cuts[begin].penalty && !cuts[end].penalty) ||
                             (g.y1 - g.y0) >= h * 0.45f);
                /* The original pass skips gap accounting on a rejected span. */
                if (!valid && !repair) continue;
                if (valid) {
                    if (--budget < 0) { free(cuts); return -4; }
                    float vec[MO_INPUT];
                    descriptor(s, &g, line->y0, line->y1, vec);
                    classify(linear, templates, per_class, vec, &g);
                    float cost = cuts[begin].cost + cuts[begin].penalty + 0.37f
                               + 0.43f * gaps - g.score[0];
                    if (cost < cuts[end].cost) {
                        cuts[end].cost = cost;
                        cuts[end].prev = begin;
                        cuts[end].g = g;
                    }
                }
            }
            if (cuts[begin].gap) {
                if (cuts[begin].gap > h / 12 || width > h * 0.35f) break;
                ++gaps;
            }
        }
        /* Whitespace boundaries and the last edge are mandatory checkpoints.
           Keep a route across every ink run even after geometric pruning. */
        if (repair && (end == n || cuts[end].gap)) {
            if (cuts[end].cost == FLT_MAX) {
                cuts[end].prev = anchor;
                cuts[end].cost = cuts[anchor].cost + 1.0f;
                /* Zeroed glyph id marks a repair arc, decoded on backtrack. */
            }
            anchor = end;
        }
    }
    if (cuts[n].cost == FLT_MAX) { free(cuts); return -4; }
    int size = 0;
    for (int i = n; i; i = cuts[i].prev) {
        if (size == capacity) { free(cuts); return -3; }
        if (cuts[i].g.id[0]) {
            out[size++] = cuts[i].g;
        } else {
            *flags |= MO_REPAIRED;
            int count = recover_run(s, line, linear, templates, per_class, out + size,
                                    capacity - size, cuts[cuts[i].prev].edge,
                                    cuts[i].edge - cuts[i].gap);
            if (count < 0) { free(cuts); return count; }
            size += count;
        }
    }
    free(cuts);
    for (int i = 0; i < size / 2; ++i) {
        mo_glyph tmp = out[i];
        out[i] = out[size - i - 1];
        out[size - i - 1] = tmp;
    }
    return size;
}

int mo_read_ex(const uint8_t *gray, int width, int height, const float *linear,
            const float *templates, int per_class, mo_glyph *out, int capacity,
                  unsigned *flags) {
    if (!flags) return -1;
    *flags = 0;
    if (!gray || !linear || !templates || !out || width < 1 || width > MO_LIMIT ||
        height < 1 || height > 512 || capacity <= 0 || per_class < 1 || per_class > 32) return -1;
    Surface s = {width, height, malloc((size_t)width * height), calloc(width, sizeof(int))};
    int size = 0;
    if (!s.ink || !s.profile) size = -2;
    else {
        mo_glyph line = {.x1 = width};
        if (prepare(&s, gray) && trim(&s, &line)) {
            size = decode(&s, &line, linear, templates, per_class, out, capacity, flags, !ORIGINAL);
            /* Retry only a disconnected or budget-exhausted original pass.
               Every previously successful reading follows its original path. */
            if (ORIGINAL && size == -4) {
                *flags |= MO_REPAIRED;
                size = decode(&s, &line, linear, templates, per_class, out, capacity, flags, 1);
            }
        }
    }
    free(s.profile);
    free(s.ink);
    return size;
}

int mo_read(const uint8_t *gray, int width, int height, const float *linear,
            const float *templates, int per_class, mo_glyph *out, int capacity) {
    unsigned flags;
    return mo_read_ex(gray, width, height, linear, templates, per_class, out, capacity, &flags);
}
