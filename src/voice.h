#pragma once
#include <math.h>
#include <stdatomic.h>
#include <stdbool.h>

// UI writes only atomic controls. The output callback owns the filter and envelopes.
typedef struct {
    _Atomic bool smart, lowCut;
    _Atomic float floorDB, goalDB, maxDB, ceiling;
    _Atomic float appliedDB, rmsDB;
    float power, slowPower, peak, wet, boostDB, wantedDB, speed;
    double b, a1, a2, z1, z2;
    unsigned countdown, interval;
} Voice;

static inline float amplitude(float db) { return exp2f(db / 6.020599913f); }
static inline float levelDB(float x) { return 20.f * log10f(fmaxf(x, .000001f)); }

static inline void initVoice(Voice *v, double rate, float db) {
    v->floorDB = -55;
    v->goalDB = -18;
    v->maxDB = db;
    v->ceiling = amplitude(-2);
    v->boostDB = db;
    v->interval = (unsigned)round(rate * .001);
    // Second-order Butterworth high-pass, 75 Hz at the output sample rate.
    double k = tan(3.141592653589793 * 75 / rate);
    v->b = 1 / (1 + sqrt(2.) * k + k*k);
    v->a1 = 2 * (k*k - 1) * v->b;
    v->a2 = (1 - sqrt(2.) * k + k*k) * v->b;
}

static inline float voiceSample(Voice *v, float x) {
    double y = v->b*x + v->z1;
    v->z1 = -2*v->b*x - v->a1*y + v->z2;
    v->z2 = v->b*x - v->a2*y;
    v->wet += ((float)atomic_load_explicit(&v->lowCut, memory_order_relaxed) - v->wet) * .004f;
    float a = x + v->wet * ((float)y - x);

    // Short RMS opens the gate. Slower recovery prevents gain surges between words.
    float square = a*a;
    v->power += (square - v->power) * .0021f;
    v->slowPower = fmaxf(v->power, v->slowPower * .99974f);
    v->peak = fmaxf(fabsf(a), v->peak * .99974f);
    if (!v->countdown) {
        v->countdown = v->interval;
        float rms = levelDB(sqrtf(v->power));
        atomic_store_explicit(&v->rmsDB, rms, memory_order_relaxed);
        float wanted = v->maxDB;
        float ms = 10;
        if (v->smart) {
            // Fade only the extra boost in over 12 dB above the room floor.
            float t = fminf(1, fmaxf(0, (rms - v->floorDB) / 12));
            float gate = t*t*(3 - 2*t);
            float room = v->goalDB - levelDB(sqrtf(v->slowPower));
            float headroom = -6 - levelDB(v->peak);
            float available = fmaxf(0, fminf(wanted, fminf(room, headroom)));
            wanted = gate * available;
            if (available < v->boostDB) ms = 2;
            else if (wanted < v->boostDB) ms = 32;
            else ms = v->boostDB < 1 ? 8 : 25;
        }
        v->wantedDB = wanted;
        v->speed = 1 / (ms * v->interval);
        atomic_store_explicit(&v->appliedDB, v->boostDB, memory_order_relaxed);
    }
    --v->countdown;
    v->boostDB += (v->wantedDB - v->boostDB) * v->speed;
    return a * amplitude(v->boostDB);
}
