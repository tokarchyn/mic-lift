use crate::{
    devices::Route,
    dsp::Settings,
    stream::{self, Input, Output, Shared},
};
use rtrb::Consumer;
use objc2_core_audio::*;
use objc2_core_audio_types::*;
use std::{
    ffi::c_void,
    ptr::NonNull,
    slice,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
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
struct Playback {
    clip: AtomicUsize,
    position: AtomicUsize,
    seek_after: AtomicUsize,
    finished: AtomicBool,
    bad_stream: AtomicBool,
}

struct Speaker {
    state: Arc<Playback>,
    clips: Arc<Vec<Vec<f32>>>,
    position: usize,
}

impl Callback for Speaker {
    const INPUT: bool = false;
    fn bad_stream(&self) -> &AtomicBool {
        &self.state.bad_stream
    }
    unsafe fn process(&mut self, buffers: &[AudioBuffer]) -> Option<()> {
        if let Some(target) = self.state.seek_after.swap(0, Relaxed).checked_sub(1) {
            self.position = target;
        }
        let chosen = self.state.clip.load(Relaxed);
        let clip = self.clips.get(chosen).or(self.clips.last())?;
        let mut played = 0;
        for b in buffers {
            let channels = b.mNumberChannels as usize;
            if channels == 0 || b.mData.is_null() {
                continue;
            }
            let n = frames(b, b.mNumberChannels)?;
            let out = unsafe { slice::from_raw_parts_mut(b.mData.cast::<f32>(), n * channels) };
            for (i, frame) in out.chunks_exact_mut(channels).enumerate() {
                frame.fill(clip.get(self.position + i).copied().unwrap_or(0.0));
            }
            played = n;
        }
        self.position += played;
        self.state.position.store(self.position, Relaxed);
        if self.position >= clip.len() {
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
            return Err("Audio format changed. Check routing, then press Start.");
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
            return Err("The source microphone’s format changed. Record the step again.");
        }
        if self.shared.received.swap(false, Relaxed) {
            self.idle = 0;
        } else {
            self.idle += 1;
        }
        if self.idle > 45 {
            return Err("No input from the source microphone. Check that it’s connected and on.");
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

pub struct Player {
    _output: Registration<Speaker>,
    state: Arc<Playback>,
}

impl Player {
    pub fn start(
        device: u32,
        clips: Arc<Vec<Vec<f32>>>,
        clip: usize,
        position: usize,
    ) -> Result<Self, i32> {
        let state = Arc::new(Playback::default());
        state.clip.store(clip, Relaxed);
        state.position.store(position, Relaxed);
        let speaker = Speaker {
            state: state.clone(),
            clips,
            position,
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

#[cfg(test)]
mod tests;
