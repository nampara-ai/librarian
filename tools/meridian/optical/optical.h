#ifndef MERIDIAN_OPTICAL_H
#define MERIDIAN_OPTICAL_H

#include <stdint.h>

enum { MO_INPUT = 320, MO_K = 5, MO_LIMIT = 4096, MO_CLASSES = 94 };

typedef struct {
    int x0, y0, x1, y1;
    int id[MO_K];
    float score[MO_K];
} mo_glyph;

/* Input is one already-composited 8-bit grayscale row-major plane, stride=width.
   Descriptor training takes the vertical interval [top,bottom) of a line
   containing the isolated glyph. Returns 1 on success, 0 for insufficient
   optical evidence and -1 for invalid input or allocation failure. */
int mo_train_sample(const uint8_t *gray, int width, int height,
                    int top, int bottom, float out[MO_INPUT]);

/* linear[94][320] and templates[94][per_class][320] use ASCII order 33..126.
   Returns glyph count, 0 for insufficient optical evidence, -1 for invalid
   arguments, -2 for allocation failure or -3 for insufficient output capacity.
   Each glyph reports its [x0,x1) x [y0,y1) box and five ranked ASCII codes. */
int mo_read(const uint8_t *gray, int width, int height,
            const float *linear, const float *templates, int per_class,
            mo_glyph *out, int capacity);

/* Same output as mo_read, plus optional-quality diagnostics.
   MO_REPAIRED means a disconnected ink run needed lower-confidence segmentation.
   MO_BUDGET means the candidate search hit its work ceiling. */
enum { MO_REPAIRED = 1, MO_BUDGET = 2 };
int mo_read_ex(const uint8_t *gray, int width, int height,
               const float *linear, const float *templates, int per_class,
               mo_glyph *out, int capacity, unsigned *flags);

#endif
