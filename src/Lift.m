#import <Cocoa/Cocoa.h>
#import <AVFoundation/AVFoundation.h>
#import <CoreAudio/CoreAudio.h>
#import "boost.h"

static Lift dsp;
static AudioDeviceID mic, bus;
static double outRate=48000;
static NSString *routeName(void){return @"BlackHole 2ch";}
static AudioDeviceIOProcID inProc, outProc;
static _Atomic bool badStream;
static _Atomic unsigned callbacks;
static OSStatus receiveAudio(AudioDeviceID d,const AudioTimeStamp *now,const AudioBufferList *in,const AudioTimeStamp *ts,AudioBufferList *out,const AudioTimeStamp *ot,void *ctx) {
    if(!in || !in->mNumberBuffers)return 0;
    unsigned n=in->mNumberBuffers,c=in->mBuffers[0].mNumberChannels;
    if(!c||!in->mBuffers[0].mData)return 0;
    unsigned len=in->mBuffers[0].mDataByteSize/(4*c);
    const float *l=in->mBuffers[0].mData,*r=l;
    if(c==2 && n==1)r=l+1;
    else if(c==1 && n==2 && in->mBuffers[1].mData && in->mBuffers[1].mDataByteSize>=len*4) r=in->mBuffers[1].mData;
    else if(c!=1||n!=1){badStream=true;return 0;}
    for(unsigned i=0;i<len;i++)push(&dsp,.5f*(l[i*c]+r[i*c]));
    callbacks++;return 0;
}
static OSStatus sendAudio(AudioDeviceID d,const AudioTimeStamp *now,const AudioBufferList *in,const AudioTimeStamp *ts,AudioBufferList *out,const AudioTimeStamp *ot,void *ctx) {
    if(!out||!out->mNumberBuffers)return 0;
    unsigned count=out->mNumberBuffers;
    for(unsigned j=0;j<count;j++)if(out->mBuffers[j].mData)memset(out->mBuffers[j].mData,0,out->mBuffers[j].mDataByteSize);
    unsigned c=out->mBuffers[0].mNumberChannels;
    if(!((c==1&&count==2)||(c==2&&count==1))){badStream=true;return 0;}
    unsigned len=out->mBuffers[0].mDataByteSize/(4*c);
    float *l=out->mBuffers[0].mData;
    if(!l)return 0;
    if(c==1&&(!out->mBuffers[1].mData||out->mBuffers[1].mDataByteSize<len*4))return 0;
    float *r=c==1?out->mBuffers[1].mData:l+1;
    double ratio=48000./outRate;
    double step=ratio*rateFor(&dsp,(unsigned)ceil(len*ratio));
    for(unsigned i=0;i<len;i++)l[i*c]=r[i*c]=next(&dsp,step);
    return 0;
}
static bool get(AudioObjectID device,AudioObjectPropertySelector key,AudioObjectPropertyScope scope,void *v,UInt32 size){
    AudioObjectPropertyAddress addr={key,scope,kAudioObjectPropertyElementMain};
    return AudioObjectGetPropertyData(device,&addr,0,NULL,&size,v)==0;
}
#define GLOBAL kAudioObjectPropertyScopeGlobal
static NSString *nameFor(AudioDeviceID d) {
    CFStringRef s=NULL;
    if(!get(d,kAudioObjectPropertyName,GLOBAL,&s,sizeof s))return @"";
    return CFBridgingRelease(s);
}
static NSString *normalized(NSString *s) {
    return [[s.lowercaseString stringByReplacingOccurrencesOfString:@"ø" withString:@"o"] stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
}
static AudioDeviceID findDevice(NSArray *names) {
    AudioObjectPropertyAddress addr={kAudioHardwarePropertyDevices,GLOBAL,kAudioObjectPropertyElementMain};
    UInt32 sz=0;
    if(AudioObjectGetPropertyDataSize(1,&addr,0,NULL,&sz)||!sz)return 0;
    NSMutableData *data=[NSMutableData dataWithLength:sz];
    if(!get(1,kAudioHardwarePropertyDevices,GLOBAL,data.mutableBytes,sz))return 0;
    AudioDeviceID *list=data.mutableBytes;
    for(unsigned i=0;i<sz/4;i++)if([names containsObject:normalized(nameFor(list[i]))])return list[i];
    return 0;
}
static bool formatOK(AudioDeviceID d,bool input){
    AudioStreamBasicDescription fmt={0};
    if(!get(d,kAudioDevicePropertyStreamFormat,input?kAudioDevicePropertyScopeInput:kAudioDevicePropertyScopeOutput,&fmt,sizeof fmt))return false;
    return fmt.mFormatID==kAudioFormatLinearPCM && fmt.mBitsPerChannel==32 && (fmt.mFormatFlags&kAudioFormatFlagIsFloat) && fmt.mSampleRate==(d==bus?outRate:48000) && fmt.mChannelsPerFrame==2;
}
static bool alive(AudioDeviceID d){
    UInt32 v=0;return get(d,kAudioDevicePropertyDeviceIsAlive,GLOBAL,&v,4)&&v;
}
static bool isSpeakerRoute(AudioDeviceID d) {
    AudioDeviceID output=0,system=0;
    get(1,kAudioHardwarePropertyDefaultOutputDevice,GLOBAL,&output,4);
    get(1,kAudioHardwarePropertyDefaultSystemOutputDevice,GLOBAL,&system,4);
    return output==d||system==d;
}
static void closePipe(void) {
    if(outProc){AudioDeviceStop(bus,outProc);AudioDeviceDestroyIOProcID(bus,outProc);outProc=NULL;}
    if(inProc){AudioDeviceStop(mic,inProc);AudioDeviceDestroyIOProcID(mic,inProc);inProc=NULL;}
}
static NSString *locate(void) {
    mic=findDevice(@[@"wireless go rx",@"rode wireless go rx",@"wireless go iii rx"]);
    bus=findDevice(@[normalized(routeName())]);
    if(!mic)return @"Connect Wireless GO RX to your Mac and turn it on.";
    if(!bus)return @"BlackHole 2ch unavailable. Check installation and restart the Mac.";
    double sr=0;
    if(!get(bus,kAudioDevicePropertyNominalSampleRate,GLOBAL,&sr,sizeof sr) || (sr!=48000 && sr!=44100))
        return @"Set BlackHole 2ch to 48,000 Hz in Audio MIDI Setup.";
    outRate=sr;
    if(isSpeakerRoute(bus))return @"Set Mac sound output to headphones or speakers first.";
    if(!formatOK(mic,true)||!formatOK(bus,false)||!formatOK(bus,true))return @"Use 48 kHz stereo for both devices in Audio MIDI Setup.";
    return nil;
}
static NSString *openPipe(float gain) {
    NSString *msg=locate();if(msg)return msg;
    UInt32 a=512,b=512;
    get(mic,kAudioDevicePropertyBufferFrameSize,GLOBAL,&a,4);
    get(bus,kAudioDevicePropertyBufferFrameSize,GLOBAL,&b,4);
    prepare(&dsp,gain,MIN(8192,MAX(768,MAX(a,b)*2)));
    badStream=false;callbacks=0;
    OSStatus st=AudioDeviceCreateIOProcID(mic,receiveAudio,NULL,&inProc);
    if(!st)st=AudioDeviceCreateIOProcID(bus,sendAudio,NULL,&outProc);
    if(!st)st=AudioDeviceStart(mic,inProc);
    if(!st)st=AudioDeviceStart(bus,outProc);
    if(st){closePipe();return [NSString stringWithFormat:@"Audio error %d. Check mic access and reconnect the receiver.",(int)st];}
    return nil;
}
static float decibel(float f){return 20*log10f(fmaxf(f,.00001f));}
static NSColor *mint(void){return [NSColor colorWithSRGBRed:.38 green:.87 blue:.74 alpha:1];}
@interface Bar : NSView
@property float value;
@end
@implementation Bar
-(void)drawRect:(NSRect)dirty {
    CGFloat w=self.bounds.size.width;
    for(int i=0;i<54;i++){
        NSColor *c=i>=50?NSColor.systemOrangeColor:mint();
        if(i>=(self.value+60)*.9)c=[NSColor colorWithWhite:1 alpha:.12];
        [c setFill];[[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(i*w/54,0,w/54-2,12) xRadius:1 yRadius:1] fill];
    }
}
@end
@interface App : NSObject<NSApplicationDelegate>
@property(strong) NSWindow *window;
@property(strong) NSTextField *value,*status,*input,*output,*limit;
@property(strong) NSButton *start;

@property(strong) NSTextField *hint1,*hint2;
@property(strong) NSSlider *slider;
@property(strong) Bar *before,*after;
@property BOOL running;
@property unsigned idle,previous,tick;
@end
@implementation App
-(NSTextField *)label:(NSString*)t x:(int)x y:(int)y width:(int)w size:(int)size bold:(BOOL)bold{
    NSTextField *f=[NSTextField labelWithString:t];f.frame=NSMakeRect(x,y,w,size+8);
    f.font=[NSFont systemFontOfSize:size weight:bold?NSFontWeightSemibold:NSFontWeightRegular];
    f.textColor=bold?NSColor.labelColor:NSColor.secondaryLabelColor;
    [self.window.contentView addSubview:f];return f;
}
-(Bar*)bar:(int)y {
    Bar*b=[[Bar alloc]initWithFrame:NSMakeRect(26,y,381,12)];b.value=-100;[self.window.contentView addSubview:b];return b;
}
-(void)applicationDidFinishLaunching:(NSNotification *)note{
    NSWindow *w=[[NSWindow alloc]initWithContentRect:NSMakeRect(0,0,532,486) styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskMiniaturizable backing:NSBackingStoreBuffered defer:NO];
    self.window=w;w.releasedWhenClosed=NO;w.title=@"Mic Lift";w.appearance=[NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    w.backgroundColor=[NSColor colorWithSRGBRed:.09 green:.10 blue:.125 alpha:1];
    [self label:@"Wireless GO RX    →    BlackHole 2ch" x:26 y:435 width:490 size:19 bold:YES];
    self.status=[self label:@"Stopped  ·  No audio captured" x:26 y:407 width:492 size:13 bold:NO];
    self.status.textColor=mint();
    [self label:@"Live gain" x:26 y:360 width:200 size:16 bold:YES];
    self.value=[self label:@"" x:320 y:354 width:186 size:23 bold:YES];self.value.alignment=NSTextAlignmentRight;
    self.slider=[NSSlider sliderWithValue:15.6 minValue:0 maxValue:24 target:self action:@selector(adjust:)];
    self.slider.frame=NSMakeRect(24,324,484,24);self.slider.continuous=YES;self.slider.trackFillColor=mint();self.slider.accessibilityLabel=@"Boost in decibels";
    [w.contentView addSubview:self.slider];[self adjust:nil];
    [self label:@"Receiver input" x:26 y:285 width:200 size:13 bold:YES];
    self.before=[self bar:267];self.input=[self label:@"—" x:410 y:262 width:96 size:13 bold:NO];self.input.alignment=NSTextAlignmentRight;
    [self label:@"Boosted output" x:26 y:224 width:200 size:13 bold:YES];
    self.after=[self bar:206];self.output=[self label:@"—" x:410 y:201 width:96 size:13 bold:NO];self.output.alignment=NSTextAlignmentRight;
    self.limit=[self label:@"Peak limiter   ·   −2 dBFS" x:26 y:172 width:480 size:13 bold:NO];
    self.hint1=[self label:@"" x:26 y:132 width:493 size:13 bold:NO];
    self.hint2=[self label:@"" x:26 y:111 width:493 size:13 bold:NO];
    self.start=[NSButton buttonWithTitle:@"Start" target:self action:@selector(toggle:)];
    self.start.frame=NSMakeRect(24,39,154,38);self.start.bezelStyle=NSBezelStyleRounded;self.start.controlSize=NSControlSizeLarge;
    self.start.bezelColor=[NSColor colorWithSRGBRed:.06 green:.49 blue:.42 alpha:1];
    [w.contentView addSubview:self.start];
    [self label:@"Local audio only. Nothing is recorded." x:185 y:47 width:325 size:13 bold:NO];
    self.hint1.stringValue=@"Select BlackHole 2ch as the microphone in your app.";
    self.hint2.stringValue=@"Keep Mac sound output on your headphones or speakers.";
    self.status.stringValue=locate()?:@"Ready   ·   Press Start to enable the microphone";
    [w center];[w makeKeyAndOrderFront:nil];[NSApp activateIgnoringOtherApps:YES];
    [NSTimer scheduledTimerWithTimeInterval:.06 target:self selector:@selector(refresh:) userInfo:nil repeats:YES];
}
-(void)adjust:(id)sender{
    float gain=roundf(self.slider.floatValue*10)/10;
    self.value.stringValue=[NSString stringWithFormat:@"+%.1f dB",gain];
    if(self.running)dsp.target=powf(10,gain/20);
}
-(void)halt:(NSString*)message{
    self.running=NO;closePipe();self.start.title=@"Start";self.status.stringValue=message;
    self.limit.stringValue=@"Peak limiter   ·   −2 dBFS";
    self.input.stringValue=@"—";self.output.stringValue=@"—";
    self.before.value=self.after.value=-100;[self.before setNeedsDisplay:YES];[self.after setNeedsDisplay:YES];
}
-(void)toggle:(id)sender{
    if(self.running){[self halt:@"Stopped  ·  No audio captured"];return;}
    NSString *issue=locate();if(issue){self.status.stringValue=issue;return;}
    self.start.enabled=NO;
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted){
        dispatch_async(dispatch_get_main_queue(),^{
            self.start.enabled=YES;
            if(!granted){self.status.stringValue=@"Allow Mic Lift in Privacy & Security → Microphone.";return;}
            NSString *err=openPipe(powf(10,roundf(self.slider.floatValue*10)/200));
            if(err){self.status.stringValue=err;return;}
            self.running=YES; self.start.title=@"Stop";self.status.stringValue=[NSString stringWithFormat:@"Live   ·   %g kHz   ·   BlackHole 2ch",outRate/1000];self.previous=self.idle=0;
        });
    }];
}
-(void)refresh:(id)t{
    if(!self.running)return;
    if(badStream || (++_tick%16==0 && (!alive(mic)||!alive(bus)||isSpeakerRoute(bus)||!formatOK(mic,true)||!formatOK(bus,false)))){
        [self halt:@"Audio device changed. Check routing, then press Start."];return;
    }
    unsigned n=callbacks;if(n==self.previous)self.idle++;else self.idle=0;self.previous=n;
    if(self.idle>45){[self halt:@"No input frames. Reconnect the RX and check microphone access."];return;}
    float a=decibel(atomic_exchange(&dsp.inputPeak,0)),b=decibel(atomic_exchange(&dsp.outputPeak,0)),lim=-decibel(1-atomic_exchange(&dsp.reduction,0));
    self.before.value=fmaxf(a,self.before.value-1.6f);self.after.value=fmaxf(b,self.after.value-1.6f);
    [self.before setNeedsDisplay:YES];[self.after setNeedsDisplay:YES];
    self.input.stringValue=self.before.value< -80?@"—":[NSString stringWithFormat:@"%.1f dBFS",self.before.value];
    self.output.stringValue=self.after.value< -80?@"—":[NSString stringWithFormat:@"%.1f dBFS",self.after.value];
    self.limit.stringValue=lim>.15?[NSString stringWithFormat:@"Peak limiter   ·   %.1f dB reduction",lim]:@"Peak limiter   ·   −2 dBFS";
}
-(BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)app{return YES;}
-(void)applicationWillTerminate:(NSNotification*)n{closePipe();}
@end
int main(int argc,char **argv){
    @autoreleasepool {
        if(argc>1 && strcmp(argv[1],"--check")==0){

            NSString *msg=locate();
            printf("%s: %s\n",routeName().UTF8String,msg?msg.UTF8String:"Wireless GO RX and BlackHole stereo audio formats ready.");
            return msg?1:0;
        }
        NSApplication *app=[NSApplication sharedApplication];[app setActivationPolicy:NSApplicationActivationPolicyRegular];
        NSMenu *bar=[NSMenu new];NSMenuItem *item=[NSMenuItem new];[bar addItem:item];NSMenu *m=[NSMenu new];
        [m addItemWithTitle:@"Quit Mic Lift" action:@selector(terminate:) keyEquivalent:@"q"];item.submenu=m;app.mainMenu=bar;
        App *delegate=[App new];app.delegate=delegate;[app run];
    }return 0;
}
