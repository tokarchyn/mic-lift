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
typedef struct {
    bool smart, lowCut;
    float boost, floor, goal, peak;
} Controls;

static void applyControls(Controls c) {
    Voice *v=&dsp.voice;
    v->maxDB=c.boost;
    v->floorDB=c.floor;
    v->goalDB=c.goal;
    v->lowCut=c.lowCut;
    v->ceiling=amplitude(c.peak);
    v->smart=c.smart;
}

static NSString *openPipe(Controls c) {
    NSString *msg=locate();if(msg)return msg;
    UInt32 a=512,b=512;
    get(mic,kAudioDevicePropertyBufferFrameSize,GLOBAL,&a,4);
    get(bus,kAudioDevicePropertyBufferFrameSize,GLOBAL,&b,4);
    prepare(&dsp,c.smart?0:c.boost,MIN(8192,MAX(768,MAX(a,b)*2)),outRate);
    applyControls(c);
    dsp.voice.wet=c.lowCut;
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
@property(strong) NSTextField *status,*input,*output,*limit,*activity,*gainLabel,*tip;
@property(strong) NSTextField *gainValue,*floorValue,*goalValue,*peakValue;
@property(strong) NSSegmentedControl *mode;
@property(strong) NSButton *start,*lowCut,*limiter;
@property(strong) NSSlider *slider,*floorSlider,*goalSlider,*peakSlider;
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
-(NSTextField *)readout:(int)y {
    NSTextField *f=[self label:@"—" x:425 y:y width:116 size:13 bold:YES];
    f.alignment=NSTextAlignmentRight;
    f.font=[NSFont monospacedDigitSystemFontOfSize:13 weight:NSFontWeightMedium];
    return f;
}
-(void)rule:(int)y {
    NSBox *box=[[NSBox alloc] initWithFrame:NSMakeRect(26,y,515,1)];
    box.boxType=NSBoxSeparator;
    [self.window.contentView addSubview:box];
}
-(Bar*)bar:(int)y {
    Bar*b=[[Bar alloc]initWithFrame:NSMakeRect(26,y,401,12)];b.value=-100;
    [self.window.contentView addSubview:b];return b;
}
-(NSSlider *)slider:(NSString *)name y:(int)y low:(double)lo high:(double)hi value:(double)value {
    NSSlider *s=[NSSlider sliderWithValue:value minValue:lo maxValue:hi target:self action:@selector(adjust:)];
    s.frame=NSMakeRect(160,y,263,24);s.continuous=YES;s.trackFillColor=mint();
    s.accessibilityLabel=name;
    [self.window.contentView addSubview:s];return s;
}
-(NSButton *)check:(NSString *)name y:(int)y {
    NSButton *b=[NSButton checkboxWithTitle:name target:self action:@selector(adjust:)];
    b.frame=NSMakeRect(24,y,139,24);
    [self.window.contentView addSubview:b];return b;
}
-(void)buildPanel {
    NSWindow *w=[[NSWindow alloc]initWithContentRect:NSMakeRect(0,0,568,652) styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskMiniaturizable backing:NSBackingStoreBuffered defer:NO];
    self.window=w;w.releasedWhenClosed=NO;w.title=@"Mic Lift";
    w.appearance=[NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    w.backgroundColor=[NSColor colorWithSRGBRed:.09 green:.10 blue:.125 alpha:1];
    [self label:@"Wireless GO RX    →    BlackHole 2ch" x:26 y:602 width:516 size:19 bold:YES];
    self.status=[self label:@"Stopped  ·  No audio captured" x:26 y:574 width:516 size:13 bold:NO];
    self.status.textColor=mint();
    [self label:@"Receiver input" x:26 y:537 width:200 size:13 bold:YES];
    self.before=[self bar:520];self.input=[self readout:515];
    [self label:@"Boosted output" x:26 y:482 width:200 size:13 bold:YES];
    self.after=[self bar:465];self.output=[self readout:460];
    [self rule:441];

    [self label:@"Voice gain" x:26 y:395 width:230 size:17 bold:YES];
    self.mode=[NSSegmentedControl segmentedControlWithLabels:@[@"Smart",@"Manual"] trackingMode:NSSegmentSwitchTrackingSelectOne target:self action:@selector(adjust:)];
    self.mode.frame=NSMakeRect(343,394,201,30);self.mode.selectedSegment=0;
    [w.contentView addSubview:self.mode];
    self.gainLabel=[self label:@"Max boost" x:26 y:353 width:131 size:14 bold:YES];
    self.slider=[self slider:@"Boost in decibels" y:353 low:0 high:60 value:15.6];
    self.gainValue=[self readout:353];self.gainValue.textColor=mint();
    [self label:@"Quiet floor" x:26 y:315 width:131 size:14 bold:NO];
    self.floorSlider=[self slider:@"Quiet floor in dBFS" y:315 low:-90 high:-30 value:-55];
    self.floorValue=[self readout:315];
    self.floorSlider.toolTip=@"Set just above the room level during a pause. Below this level, boost fades to zero.";
    [self label:@"Voice target" x:26 y:277 width:131 size:14 bold:NO];
    self.goalSlider=[self slider:@"Voice target in dBFS" y:277 low:-30 high:-12 value:-18];
    self.goalValue=[self readout:277];
    self.goalSlider.toolTip=@"Smart gain backs off as the average signal approaches this level.";
    self.tip=[self label:@"" x:26 y:243 width:518 size:13 bold:NO];
    self.activity=[self label:@"" x:26 y:219 width:518 size:13 bold:NO];
    self.activity.textColor=mint();
    [self rule:200];

    [self label:@"Filter & peaks" x:26 y:157 width:230 size:17 bold:YES];
    self.lowCut=[self check:@"75 Hz low cut" y:158];
    self.lowCut.frame=NSMakeRect(417,158,130,24);
    self.lowCut.toolTip=@"Reduces low rumble. Leave off if your transmitter already filters bass.";
    self.limiter=[self check:@"Peak limiter" y:119];
    self.limiter.state=NSControlStateValueOn;
    self.peakSlider=[self slider:@"Peak ceiling in dBFS" y:119 low:-12 high:-1 value:-2];
    self.peakValue=[self readout:119];
    self.limit=[self label:@"" x:26 y:87 width:518 size:13 bold:NO];
    [self rule:72];
    self.start=[NSButton buttonWithTitle:@"Start" target:self action:@selector(toggle:)];
    self.start.frame=NSMakeRect(22,16,146,40);self.start.bezelStyle=NSBezelStyleRounded;
    self.start.controlSize=NSControlSizeLarge;self.start.bezelColor=[NSColor colorWithSRGBRed:.06 green:.49 blue:.42 alpha:1];
    [w.contentView addSubview:self.start];
    [self label:@"Local audio only. Nothing is recorded." x:181 y:24 width:262 size:13 bold:NO];
    NSButton *reset=[NSButton buttonWithTitle:@"Reset" target:self action:@selector(reset:)];
    reset.frame=NSMakeRect(459,19,88,32);[w.contentView addSubview:reset];
    [self adjust:nil];
}
-(void)applicationDidFinishLaunching:(NSNotification *)note{
    [self buildPanel];
    self.status.stringValue=locate()?:@"Ready   ·   Press Start to enable the microphone";
    [self.window center];[self.window makeKeyAndOrderFront:nil];[NSApp activateIgnoringOtherApps:YES];
    [NSTimer scheduledTimerWithTimeInterval:.06 target:self selector:@selector(refresh:) userInfo:nil repeats:YES];
}
-(void)reset:(id)sender {
    self.mode.selectedSegment=0;self.slider.doubleValue=15.6;
    self.floorSlider.doubleValue=-55;self.goalSlider.doubleValue=-18;
    self.lowCut.state=NSControlStateValueOff;self.limiter.state=NSControlStateValueOn;
    self.peakSlider.doubleValue=-2;
    [self adjust:nil];
}
-(Controls)settings {
    return (Controls){
        .smart=self.mode.selectedSegment==0, .lowCut=self.lowCut.state==NSControlStateValueOn,
        .boost=roundf(self.slider.floatValue*10)/10, .floor=roundf(self.floorSlider.floatValue),
        .goal=roundf(self.goalSlider.floatValue),
        .peak=self.limiter.state==NSControlStateValueOn?roundf(self.peakSlider.floatValue):0
    };
}
-(void)adjust:(id)sender{
    // Do not carry a large automatic gain allowance into fixed-gain mode.
    if(sender==self.mode && self.mode.selectedSegment==1 && self.slider.floatValue>24)
        self.slider.doubleValue=15.6;
    Controls c=[self settings];
    self.gainLabel.stringValue=c.smart?@"Max boost":@"Fixed boost";
    self.gainValue.stringValue=[NSString stringWithFormat:@"+%.1f dB",c.boost];
    self.floorSlider.enabled=self.goalSlider.enabled=c.smart;
    self.floorValue.stringValue=c.smart?[NSString stringWithFormat:@"%.0f dBFS",c.floor]:@"—";
    self.goalValue.stringValue=c.smart?[NSString stringWithFormat:@"%.0f dBFS",c.goal]:@"—";
    self.peakSlider.enabled=c.peak<0;
    self.peakValue.stringValue=[NSString stringWithFormat:@"%.0f dBFS",c.peak];
    self.tip.stringValue=c.smart?@"Set the floor just above room noise. Loud voices get less boost.":
        (c.boost>24?@"High fixed gain also amplifies room noise and may cause heavy limiting.":@"Fixed gain boosts quiet sounds and loud voices equally.");
    self.tip.textColor=(!c.smart&&c.boost>24)?NSColor.systemOrangeColor:NSColor.secondaryLabelColor;
    if(self.running)applyControls(c);
    else {
        self.activity.stringValue=@"Choose BlackHole 2ch as the microphone in your app.";
        self.limit.stringValue=c.peak<0?@"Limits sudden peaks. Keep Mac output on speakers or headphones.":@"Only the 0 dBFS overload guard is active.";
    }
}
-(void)halt:(NSString*)message{
    self.running=NO;closePipe();self.start.title=@"Start";self.status.stringValue=message;
    [self adjust:nil];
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
            NSString *err=openPipe([self settings]);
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
    Voice *v=&dsp.voice;
    float rms=v->rmsDB;
    NSString *level=rms < -95?@"< −95":[NSString stringWithFormat:@"%.0f",rms];
    self.activity.stringValue=[NSString stringWithFormat:@"Input RMS  %@ dBFS     ·     Applied boost  +%.1f dB",level,(double)v->appliedDB];
    NSString *kind=self.peakSlider.enabled?@"Peak limiter":@"0 dBFS overload guard";
    self.limit.stringValue=[NSString stringWithFormat:@"%@   ·   %.1f dB reduction",kind,lim];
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
