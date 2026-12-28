use crate::{
    devices::Route,
    dsp::{LOOK, Processor, Settings, db},
    stream::{self, Input, Output, Shared},
};
use crossbeam_utils::atomic::AtomicCell;
use rtrb::Consumer;
use objc2_core_audio::*;
use objc2_core_audio_types::*;
use std::{
    ffi::c_void,
    ptr::NonNull,
    slice,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed},
    },
};

fn frames(buffer: &AudioBuffer, channels: u32) -> Option<usize> {
    let size = buffer.mDataByteSize as usize;
    let stride = channels as usize * size_of::<f32>();
    (buffer.mNumberChannels == channels
        && !buffer.mData.is_null()
        && buffer.mData.cast::<f32>().is_aligned()
        && size.is_multiple_of(stride))
    .then_some(size / stride)
}

trait Callback: Send {
    const INPUT: bool;
    fn bad_stream(&self) -> &AtomicBool;
    // The buffers must point to valid HAL memory for this callback, with
    // exclusive write access for each output plane.
    unsafe fn process(&mut self, buffers: &[AudioBuffer]) -> Option<()>;
}

impl Callback for Input {
    const INPUT: bool = true;
    fn bad_stream(&self) -> &AtomicBool {
        &self.shared.bad_stream
    }
    unsafe fn process(&mut self, buffers: &[AudioBuffer]) -> Option<()> {
        match buffers {
            [b] if b.mNumberChannels == 1 => {
                let samples =
                    unsafe { slice::from_raw_parts(b.mData.cast::<f32>(), frames(b, 1)?) };
                for &x in samples {
                    self.push(x);
                }
            }
            [b] => {
                let samples =
                    unsafe { slice::from_raw_parts(b.mData.cast::<f32>(), frames(b, 2)? * 2) };
                for pair in samples.chunks_exact(2) {
                    self.push((pair[0] + pair[1]) * 0.5);
                }
            }
            [l, r] => {
                let n = frames(l, 1)?;
                if frames(r, 1)? != n {
                    return None;
                }
                let left = unsafe { slice::from_raw_parts(l.mData.cast::<f32>(), n) };
                let right = unsafe { slice::from_raw_parts(r.mData.cast::<f32>(), n) };
                for (&a, &b) in left.iter().zip(right) {
                    self.push((a + b) * 0.5);
                }
            }
            _ => return None,
        }
        if buffers[0].mDataByteSize > 0 {
            self.shared.received.store(true, Relaxed);
        }
        Some(())
    }
}

impl Callback for Output {
    const INPUT: bool = false;
    fn bad_stream(&self) -> &AtomicBool {
        &self.shared.bad_stream
    }
    unsafe fn process(&mut self, buffers: &[AudioBuffer]) -> Option<()> {
        for b in buffers {
            if !b.mData.is_null() {
                unsafe {
                    b.mData
                        .cast::<u8>()
                        .write_bytes(0, b.mDataByteSize as usize)
                };
            }
        }
        match buffers {
            [b] => {
                let n = frames(b, 2)?;
                let stereo = unsafe { slice::from_raw_parts_mut(b.mData.cast::<f32>(), n * 2) };
                self.render(n, |i, x| {
                    stereo[i * 2] = x;
                    stereo[i * 2 + 1] = x;
                });
            }
            [l, r] => {
                let n = frames(l, 1)?;
                if frames(r, 1)? != n {
                    return None;
                }
                let left = unsafe { slice::from_raw_parts_mut(l.mData.cast::<f32>(), n) };
                let right = unsafe { slice::from_raw_parts_mut(r.mData.cast::<f32>(), n) };
                self.render(n, |i, x| {
                    left[i] = x;
                    right[i] = x;
                });
            }
            _ => return None,
        }
        Some(())
    }
}

#[derive(Default)]
struct Peak {
    loudest: AtomicU32,
    bad_stream: AtomicBool,
}

impl Peak {
    fn take(&self) -> f32 {
        db(f32::from_bits(self.loudest.swap(0, Relaxed)))
    }
}

struct Tap(Arc<Peak>);

impl Callback for Tap {
    const INPUT: bool = true;
    fn bad_stream(&self) -> &AtomicBool {
        &self.0.bad_stream
    }
    unsafe fn process(&mut self, buffers: &[AudioBuffer]) -> Option<()> {
        let mut loudest = 0f32;
        for b in buffers {
            if b.mNumberChannels == 0 || b.mData.is_null() {
                continue;
            }
            let n = frames(b, b.mNumberChannels)? * b.mNumberChannels as usize;
            let samples = unsafe { slice::from_raw_parts(b.mData.cast::<f32>(), n) };
            loudest = samples.iter().fold(loudest, |peak, x| peak.max(x.abs()));
        }
        self.0.loudest.fetch_max(loudest.to_bits(), Relaxed);
        Some(())
    }
}

#[derive(Default)]
struct Playback {
    clip: AtomicUsize,
    position: AtomicUsize,
    seek_after: AtomicUsize,
    finished: AtomicBool,
    bad_stream: AtomicBool,
}

struct Speaker {
    state: Arc<Playback>,
    clips: Vec<Arc<Vec<f32>>>,
    // Keep seeks, sample switches and section boundaries in clip frames,
    // even if the user moved to a different output after rendering.
    position: f64,
    step: f64,
    end: usize,
}

impl Callback for Speaker {
    const INPUT: bool = false;
    fn bad_stream(&self) -> &AtomicBool {
        &self.state.bad_stream
    }
    unsafe fn process(&mut self, buffers: &[AudioBuffer]) -> Option<()> {
        if let Some(target) = self.state.seek_after.swap(0, Relaxed).checked_sub(1) {
            self.position = target as f64;
        }
        let chosen = self.state.clip.load(Relaxed);
        let clip = self.clips.get(chosen)?.get(..self.end)?;
        let mut played = 0;
        for b in buffers {
            let channels = b.mNumberChannels as usize;
            if channels == 0 || b.mData.is_null() {
                continue;
            }
            let n = frames(b, b.mNumberChannels)?;
            let out = unsafe { slice::from_raw_parts_mut(b.mData.cast::<f32>(), n * channels) };
            for (i, frame) in out.chunks_exact_mut(channels).enumerate() {
                let position = self.position + i as f64 * self.step;
                let j = position as usize;
                let a = clip.get(j).copied().unwrap_or(0.);
                let b = clip.get(j + 1).copied().unwrap_or(a);
                frame.fill(a + (b - a) * (position - j as f64) as f32);
            }
            played = n;
        }
        self.position += played as f64 * self.step;
        self.state.position.store((self.position as usize).min(self.end), Relaxed);
        if self.position >= clip.len() as f64 {
            self.state.finished.store(true, Relaxed);
        }
        Some(())
    }
}

#[derive(Default)]
struct Rehearsal {
    settings: AtomicCell<Settings>,
    position: AtomicUsize,
    finished: AtomicBool,
    bad_stream: AtomicBool,
}

struct Booth {
    state: Arc<Rehearsal>,
    clip: Arc<Vec<f32>>,
    processor: Processor,
    position: usize,
    step: f64,
    phase: f64,
    last: f32,
    next: f32,
}

impl Booth {
    fn new(
        state: Arc<Rehearsal>,
        clip: Arc<Vec<f32>>,
        rate: f64,
        output_rate: f64,
        position: usize,
    ) -> Self {
        // Restore the envelope and limiter history before starting Core Audio.
        // A word just before the seek point can still be holding the gain down.
        let mut processor = Processor::new(rate, state.settings.load());
        let position = position.min(clip.len());
        let mut next = 0.;
        // The limiter delays by LOOK samples and interpolation holds one more.
        let start = if position == 0 {
            0
        } else {
            position + LOOK + 1
        };
        for i in 0..start {
            next = processor.process(clip.get(i).copied().unwrap_or(0.));
        }
        state.position.store(position, Relaxed);
        Self {
            state,
            clip,
            processor,
            position: start,
            step: rate / output_rate,
            phase: 1.,
            last: 0.,
            next,
        }
    }

    fn sample(&mut self) -> f32 {
        while self.phase >= 1. {
            self.phase -= 1.;
            self.last = self.next;
            let x = self.clip.get(self.position).copied().unwrap_or(0.);
            self.next = self.processor.process(x);
            self.position += 1;
        }
        let y = self.last + (self.next - self.last) * self.phase as f32;
        self.phase += self.step;
        y
    }
}

impl Callback for Booth {
    const INPUT: bool = false;
    fn bad_stream(&self) -> &AtomicBool {
        &self.state.bad_stream
    }
    unsafe fn process(&mut self, buffers: &[AudioBuffer]) -> Option<()> {
        self.processor.configure(self.state.settings.load());
        let usable = |b: &&AudioBuffer| b.mNumberChannels > 0 && !b.mData.is_null();
        let mut length = usize::MAX;
        for b in buffers.iter().filter(usable) {
            length = length.min(frames(b, b.mNumberChannels)?);
        }
        if length == usize::MAX {
            return Some(());
        }
        for i in 0..length {
            let y = self.sample();
            for b in buffers.iter().filter(usable) {
                let channels = b.mNumberChannels as usize;
                unsafe {
                    slice::from_raw_parts_mut(b.mData.cast::<f32>().add(i * channels), channels)
                        .fill(y)
                };
            }
        }
        let end = self.clip.len();
        self.state
            .position
            .store(self.position.saturating_sub(LOOK + 1).min(end), Relaxed);
        if self.position > end + LOOK {
            self.state.finished.store(true, Relaxed);
        }
        Some(())
    }
}

unsafe extern "C-unwind" fn callback<T: Callback>(
    _: u32,
    _: NonNull<AudioTimeStamp>,
    input: NonNull<AudioBufferList>,
    _: NonNull<AudioTimeStamp>,
    output: NonNull<AudioBufferList>,
    _: NonNull<AudioTimeStamp>,
    context: *mut c_void,
) -> i32 {
    let list = if T::INPUT { input } else { output }.as_ptr();
    // Core Audio serializes calls per registration. mBuffers is a variable
    // length array despite the single element in the framework declaration.
    unsafe {
        let state = &mut *context.cast::<T>();
        let buffers = slice::from_raw_parts(
            (&raw const (*list).mBuffers).cast(),
            (*list).mNumberBuffers as usize,
        );
        if state.process(buffers).is_none() {
            state.bad_stream().store(true, Relaxed);
        }
    }
    0
}

struct Registration<T> {
    device: u32,
    id: AudioDeviceIOProcID,
    context: *mut T,
}

impl<T: Callback> Registration<T> {
    fn start(device: u32, state: T) -> Result<Self, i32> {
        let context = Box::into_raw(Box::new(state));
        let mut id = None;
        let error = unsafe {
            AudioDeviceCreateIOProcID(
                device,
                Some(callback::<T>),
                context.cast(),
                NonNull::from(&mut id),
            )
        };
        if error != 0 {
            unsafe { drop(Box::from_raw(context)) };
            return Err(error);
        }
        let registration = Self {
            device,
            id,
            context,
        };
        let error = unsafe { AudioDeviceStart(device, id) };
        if error != 0 {
            return Err(error);
        }
        Ok(registration)
    }
}

impl<T> Drop for Registration<T> {
    fn drop(&mut self) {
        unsafe {
            let stopped = AudioDeviceStop(self.device, self.id) == 0;
            let destroyed = AudioDeviceDestroyIOProcID(self.device, self.id) == 0;
            // Keep the allocation alive if HAL couldn't stop or unregister the callback.
            if stopped || destroyed {
                drop(Box::from_raw(self.context));
            }
        }
    }
}

pub struct Pipe {
    _output: Registration<Output>,
    _input: Registration<Input>,
    pub shared: Arc<Shared>,
    pub route: Route,
    idle: u32,
    ticks: u32,
}

impl Pipe {
    pub fn start(route: Route, settings: Settings) -> Result<Self, i32> {
        let (input, output) = stream::stream(settings, route.mic_rate, route.rate, route.fill());
        let shared = input.shared.clone();
        let receiver = Registration::start(route.mic, input)?;
        let sender = Registration::start(route.bus, output)?;
        Ok(Self {
            _output: sender,
            _input: receiver,
            shared,
            route,
            idle: 0,
            ticks: 0,
        })
    }

    pub fn check(&mut self) -> Result<(), &'static str> {
        if self.shared.bad_stream.load(Relaxed) {
            return Err("Audio format changed. Check routing, then restart Enhancement.");
        }
        self.ticks = (self.ticks + 1) % 16;
        if self.ticks == 0 {
            self.route.check()?;
        }
        if self.shared.received.swap(false, Relaxed) {
            self.idle = 0;
        } else {
            self.idle += 1;
        }
        if self.idle > 45 {
            return Err("No input frames. Reconnect the source microphone and check microphone access.");
        }
        Ok(())
    }
}

pub struct Recorder {
    _input: Registration<Input>,
    shared: Arc<Shared>,
    samples: Consumer<f32>,
    idle: u32,
}

impl Recorder {
    pub fn start(mic: u32, rate: f64) -> Result<Self, i32> {
        let (input, samples) = stream::capture((rate * 4.0) as usize);
        let shared = input.shared.clone();
        Ok(Self {
            _input: Registration::start(mic, input)?,
            shared,
            samples,
            idle: 0,
        })
    }

    pub fn take(&mut self) -> Result<Vec<f32>, &'static str> {
        if self.shared.bad_stream.load(Relaxed) {
            return Err("The microphone’s format changed. Record again.");
        }
        if self.shared.received.swap(false, Relaxed) {
            self.idle = 0;
        } else {
            self.idle += 1;
        }
        if self.idle > 45 {
            return Err("No input from the microphone. Check that it’s connected and on.");
        }
        let Ok(chunk) = self.samples.read_chunk(self.samples.slots()) else {
            return Ok(vec![]);
        };
        let (first, second) = chunk.as_slices();
        let samples = [first, second].concat();
        chunk.commit_all();
        Ok(samples)
    }
}

pub struct Monitor {
    _input: Registration<Tap>,
    peak: Arc<Peak>,
    pub mic: u32,
}

impl Monitor {
    pub fn start(mic: u32) -> Result<Self, i32> {
        let peak = Arc::<Peak>::default();
        Ok(Self {
            _input: Registration::start(mic, Tap(peak.clone()))?,
            peak,
            mic,
        })
    }

    pub fn peak(&self) -> f32 {
        self.peak.take()
    }
}

pub struct Player {
    _output: Registration<Speaker>,
    state: Arc<Playback>,
}

impl Player {
    pub fn start(
        device: u32,
        clips: Vec<Arc<Vec<f32>>>,
        clip: usize,
        position: usize,
        end: usize,
        step: f64,
    ) -> Result<Self, i32> {
        let state = Arc::new(Playback::default());
        state.clip.store(clip, Relaxed);
        state.position.store(position, Relaxed);
        let speaker = Speaker {
            state: state.clone(),
            clips,
            position: position as f64,
            step,
            end,
        };
        Ok(Self {
            _output: Registration::start(device, speaker)?,
            state,
        })
    }

    pub fn select(&self, clip: usize) {
        self.state.clip.store(clip, Relaxed);
    }

    pub fn position(&self) -> usize {
        self.state.position.load(Relaxed)
    }

    pub fn seek(&self, position: usize) {
        self.state.seek_after.store(position + 1, Relaxed);
        self.state.position.store(position, Relaxed);
        self.state.finished.store(false, Relaxed);
    }

    pub fn finished(&self) -> bool {
        self.state.finished.load(Relaxed)
    }

    pub fn failed(&self) -> bool {
        self.state.bad_stream.load(Relaxed)
    }
}

pub struct Preview {
    _output: Registration<Booth>,
    state: Arc<Rehearsal>,
    pub output: (u32, f64),
}

impl Preview {
    pub fn start(
        output: (u32, f64),
        rate: f64,
        clip: Arc<Vec<f32>>,
        position: usize,
        settings: Settings,
    ) -> Result<Self, i32> {
        let state = Arc::<Rehearsal>::default();
        state.settings.store(settings);
        let (device, output_rate) = output;
        let booth = Booth::new(state.clone(), clip, rate, output_rate, position);
        Ok(Self {
            _output: Registration::start(device, booth)?,
            state,
            output,
        })
    }

    pub fn apply(&self, settings: Settings) {
        self.state.settings.store(settings);
    }

    pub fn position(&self) -> usize {
        self.state.position.load(Relaxed)
    }

    pub fn finished(&self) -> bool {
        self.state.finished.load(Relaxed)
    }

    pub fn failed(&self) -> bool {
        self.state.bad_stream.load(Relaxed)
    }
}

#[cfg(test)]
mod tests;
