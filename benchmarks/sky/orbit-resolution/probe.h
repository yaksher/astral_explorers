// Offline sky sampling trial. Include in both hosts with host.patch.
#ifndef ORBIT_RESOLUTION_PROBE_H
#define ORBIT_RESOLUTION_PROBE_H
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Use the camera-to-cloud-top distance on a vertical ray as a lower
// bound. At the near limit even the stock cone is below the Balanced
// filter floor. Beyond the far limit it spans a whole base noise cell.
static inline double orbit_factor(const float s[92], uint32_t rows) {
    if (s[2] != 1 || s[10] != s[11] || !(s[11] >= 0 && s[11] <= 32767)
        || (float)(uint32_t)s[11] != s[11] || ((uint32_t)s[11] & 127)
        || !(s[18] == 2 || s[18] == 3) || !(s[12] >= 70000 && s[12] <= 500000)
        || !(s[34] > 0 && rows)) return 1;
    double footprint = (s[12] - 4500.) * s[1] / (rows * (double)s[34]);
    if (!(footprint >= 105. / .6 && footprint <= 124000. / 96)) return 1;
    return s[18] == 2 ? 1.125 : 1.25;
}

static inline void orbit_probe(const float s[92], uint32_t width, uint32_t height,
                               uint32_t *w, uint32_t *h) {
    const char *mode = getenv("ASTRAL_SKY_PROBE");
    if (!mode) return;
    uint32_t w0 = *w, h0 = *h;
    if (!strcmp(mode, "trial")) {
        double f = orbit_factor(s, h0);
        if (f > 1) {
            double scale = f * fmin(.5, 1152. / fmax(width, height));
            *w = (uint32_t)ceil(width * scale);
            *h = (uint32_t)ceil(height * scale);
        }
    } else if (!strcmp(mode, "full")) {
        *w = width;
        *h = height;
    } else if (strcmp(mode, "stock")) {
        abort();
    }
    fprintf(stderr, "sky %s %ux%u -> %ux%u\n", mode, w0, h0, *w, *h);
}
#endif
