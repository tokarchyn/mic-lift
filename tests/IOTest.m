#define main appMain
#include "Lift.m"
#undef main
#include <assert.h>
int main(void){
  @autoreleasepool {
    assert([normalized(routeName()) isEqualToString:@"blackhole 2ch"]);
    for(int freq=0;freq<2;freq++){
    outRate=freq?44100:48000;
    for(int planar=0;planar<=1;planar++){
      for(int smart=0;smart<=1;smart++){
      prepare(&dsp,smart?0:15.6f,768,outRate);
      if(smart)applyControls((Controls){.smart=true,.boost=15.6f,.floor=-55,.goal=-12,.peak=-2});
      float a[512],b[512],l[256],r[256];
      AudioBufferList *in=calloc(1,sizeof(AudioBufferList)+sizeof(AudioBuffer)),*out=calloc(1,sizeof(AudioBufferList)+sizeof(AudioBuffer));
      in->mNumberBuffers=out->mNumberBuffers=planar?2:1;
      in->mBuffers[0]=(AudioBuffer){planar?1:2,planar?1024:2048,a};
      out->mBuffers[0]=(AudioBuffer){planar?1:2,planar?1024:2048,b};
      if(planar){in->mBuffers[1]=(AudioBuffer){1,1024,l};out->mBuffers[1]=(AudioBuffer){1,1024,r};}
      float peak=0; int valid=0;
      double clock=0;
      for(int k=0;k<200;k++){
        clock+=48000./outRate;
        while(clock>=1){
        clock-=1;
        for(int i=0;i<256;i++){
           float val=(k>100?.85f:.05f)*sinf((k*256+i)*.04f);
           if(planar)a[i]=l[i]=val;else a[i*2]=a[i*2+1]=val;
        }
        receiveAudio(0,NULL,in,NULL,NULL,NULL,NULL);
        }
        sendAudio(0,NULL,NULL,NULL,out,NULL,NULL);
        for(int i=0;i<256;i++){
           float y=planar?b[i]:b[2*i];
           assert(y==(planar?r[i]:b[2*i+1])&&isfinite(y)&&fabsf(y)<.795);
           if(k<95)peak=fmaxf(peak,fabsf(y));
           if(fabsf(y)>.79)valid++;
        }
      }
      printf("%.0f Hz %s %s IO: +%.2f dB; limited peak %.2f dBFS; overruns %u; underruns %u\n",outRate,smart?"smart":"manual",planar?"planar":"interleaved",decibel(peak/.05f),decibel(dsp.outputPeak),dsp.overruns,dsp.underruns);
      assert(valid>0&&fabs(decibel(peak/.05f)-15.6)<.01&&!dsp.overruns&&!dsp.underruns);
      free(in);free(out);
      }
    }
  }}return 0;
}
