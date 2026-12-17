#pragma once
#include <math.h>
#include <stdatomic.h>
#include <stdint.h>
#include <string.h>
#include <stdbool.h>
#include "voice.h"

// One writer, one reader. A short buffer accommodates the two device clocks.
#define CAP 32768
#define MASK (CAP-1)
#define LOOK 192

typedef struct {
    float q[CAP], samples[LOOK], peaks[LOOK+1];
    unsigned times[LOOK+1],head,tail,t,fill;
    _Atomic unsigned w,r,overruns,underruns;
    _Atomic float inputPeak, outputPeak, reduction;
    double phase, drift;
    Voice voice;
    float lim;
    bool primed;
} Lift;
static inline void prepare(Lift *p,float gainDB, unsigned fill, double rate) {
    memset(p,0,sizeof *p);p->lim=1;p->fill=fill;
    initVoice(&p->voice,rate,gainDB);
}
static inline void push(Lift *p,float a) {
    unsigned w=atomic_load_explicit(&p->w,memory_order_relaxed);
    if(w-atomic_load_explicit(&p->r,memory_order_acquire)>=CAP){p->overruns++;return;}
    p->q[w&MASK]=isfinite(a)?a:0;
    atomic_store_explicit(&p->w,w+1,memory_order_release);
}
static inline void seen(_Atomic float *v,float f) {
    float x=atomic_load_explicit(v,memory_order_relaxed);
    while(x<f&&!atomic_compare_exchange_weak_explicit(v,&x,f,memory_order_relaxed,memory_order_relaxed)){}
}
// Peak protection with a 4 ms delay. A rolling maximum keeps gain at or
// below the required ceiling until the peak has passed. Release ~120 ms.
static inline float amplify(Lift *p,float a) {
    float u=voiceSample(&p->voice,a), pk=fabsf(u);
    unsigned t=p->t++, slot=t%LOOK;
    float old=p->samples[slot];p->samples[slot]=u;
    unsigned h=p->head,e=p->tail;
    while(e!=h && t-p->times[h%(LOOK+1)]>=LOOK)h++;
    while(e!=h && p->peaks[(e-1)%(LOOK+1)]<=pk)e--;
    p->peaks[e%(LOOK+1)]=pk;p->times[e%(LOOK+1)]=t;
    p->head=h;p->tail=e+1;
    float maxpk=fmaxf(p->peaks[h%(LOOK+1)],fabsf(old));
    float ceiling=atomic_load_explicit(&p->voice.ceiling,memory_order_relaxed);
    float need=maxpk>ceiling?ceiling/maxpk:1;
    p->lim=fminf(need,p->lim+(1-p->lim)*.0001736f);
    float y=old*p->lim;
    seen(&p->inputPeak,fabsf(a));seen(&p->outputPeak,fabsf(y));seen(&p->reduction,1-p->lim);
    return y;
}
static inline double rateFor(Lift *p,unsigned frames) {
    unsigned avail=p->w-p->r;
    if(!p->primed){
        if(avail < p->fill+frames)return 0;
        p->primed=true;
    }
    if(avail>p->fill+frames+8192){p->r+=avail-p->fill-frames;avail=p->fill+frames;}
    double diff=(double)avail-p->fill-frames;
    p->drift+=.025*(diff-p->drift);
    return 1+fmin(.0025,fmax(-.0025,p->drift*.000002));
}
static inline float next(Lift *p,double step) {
    if(!step||!p->primed)return 0;
    unsigned r=p->r;
    if(p->w-r<3){p->underruns++;p->primed=false;p->phase=0;return 0;}
    float a=p->q[r&MASK],b=p->q[(r+1)&MASK];
    float v=a+(b-a)*p->phase;
    p->phase+=step;unsigned delta=(unsigned)p->phase;p->phase-=delta;p->r=r+delta;
    return amplify(p,v);
}
