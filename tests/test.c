#include "boost.h"
#include <stdio.h>
#include <assert.h>
static Lift d;
int main(void){
 const float CEILING=amplitude(-2);
 prepare(&d,15.6f,1024,48000);
 // Check the lookahead delay and both polarities of an isolated peak.
 for(int i=0;i<2*LOOK+2;i++){
   float x=i==0?1.f:(i==LOOK+1?-1.f:0.f);
   float y=amplify(&d,x);
   float expected=i==LOOK?CEILING:(i==2*LOOK+1?-CEILING:0.f);
   assert(isfinite(y)&&fabsf(y-expected)<.00001f);
 }
 for(int ratio=-1;ratio<=1;ratio++){
   prepare(&d,15.6f,1024,48000);double phase=0;unsigned received=0;
   for(int i=0;i<8000;i++){
      phase+=512*(1+ratio*.0003);
      while(phase>=256){
       for(int j=0;j<256;j++)push(&d,.7*sin(.027*received++));
       phase-=256;
      }
      double step=rateFor(&d,512);
      for(int j=0;j<512;j++){float out=next(&d,step);assert(fabsf(out)<=CEILING+.00001f);}
   }
   fprintf(stderr,"drift %d ppm, overruns %u, underruns %u, queue %u, peak %.3f\n",300*ratio,d.overruns,d.underruns,d.w-d.r,d.outputPeak);
   assert(d.overruns==0&&d.underruns==0&&d.outputPeak>.785);
 }
}
