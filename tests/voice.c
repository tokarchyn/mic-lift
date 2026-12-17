#include "boost.h"
#include <assert.h>
#include <stdio.h>

static Lift d;
static int rate;

static void start(float maxDB, bool smart) {
    prepare(&d, smart ? 0 : maxDB, 1024, rate);
    d.voice.maxDB = maxDB;
    d.voice.smart = smart;
}

// Exercise the same filter, gain and final limiter as the callback. Measure
// the last 200 ms to exclude envelope transitions and the lookahead delay.
static float tone(float db, int hz) {
    double sum = 0;
    for (int i = 0; i < rate; ++i) {
        float x = amplitude(db) * sqrt(2.) * sin(6.283185307179586 * hz * i / rate);
        float y = amplify(&d, x);
        assert(isfinite(y) && fabsf(y) <= d.voice.ceiling + .000001f);
        if (i >= rate - rate/5) sum += (double)y*y;
    }
    return levelDB(sqrt(sum / (rate/5)));
}

static void expect(float db, float expected) {
    float measured = tone(db, 1000);
    printf("%d Hz: %+.1f dBFS RMS in, %+.2f out, %+.2f dB boost\n",
           rate, db, measured, (double)d.voice.appliedDB);
    assert(fabsf(measured - expected) < .15f);
}

static void checkVoice(void) {
    start(15.6f, true);
    expect(-65, -65);
    expect(-40, -24.4f);
    expect(-24, -18);
    expect(-12, -12);
    expect(-65, -65);

    start(60, true);
    expect(-60, -60);
    expect(-49, -33.5f); // Halfway through the 12 dB transition.
    expect(-40, -18);
    d.voice.goalDB = -22;
    expect(-40, -22);
    d.voice.floorDB = -90;
    d.voice.goalDB = -18;
    expect(-78, -18);
    // A sudden full-scale transient after maximum gain must remain bounded.
    d.voice.ceiling = amplitude(-9);
    float peak = 0;
    for (int i = 0; i <= 2*LOOK; ++i)
        peak = fmaxf(peak, fabsf(amplify(&d, i == 0 ? -1 : 0)));
    assert(fabsf(levelDB(peak) + 9) < .001f);
    tone(-70, 1000);  // Allow recovery from the 69 dB reduction.
    expect(-70, -18);

    start(60, false);
    expect(-84, -24);
    for (int db = -12; db <= 0; ++db) {
        d.voice.ceiling = amplitude(db);
        float out = amplify(&d, 1);
        assert(fabsf(out) <= d.voice.ceiling + .000001f);
        for (int j = 0; j < LOOK; ++j) out = amplify(&d, 0);
        assert(fabsf(out - d.voice.ceiling) < .000001f);
    }

    start(0, false);
    d.voice.lowCut = true;
    float bass = tone(-30, 25);
    float mid = tone(-30, 1000);
    printf("75 Hz low cut: 25 Hz %+.2f dB, 1 kHz %+.2f dB\n",bass+30,mid+30);
    assert(bass < -48 && fabsf(mid+30) < .05f);
    d.voice.lowCut = false;
    assert(fabsf(tone(-30,25) + 30) < .05f);
}

int main(void) {
    rate = 48000;
    checkVoice();
    rate = 44100;
    checkVoice();
}
