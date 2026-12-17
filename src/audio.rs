use crate::{
    devices::Route,
    dsp::Settings,
    stream::{self, Input, Output, Shared},
};
use objc2_core_audio::*;
use objc2_core_audio_types::*;
use std::{
    ffi::c_void,
    ptr::NonNull,
    slice,
    sync::{Arc, atomic::Ordering::Relaxed},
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
    fn shared(&self) -> &Shared;
    // The buffers must point to valid HAL memory for this callback, with
    // exclusive write access for each output plane.
    unsafe fn process(&mut self, buffers: &[AudioBuffer]) -> Option<()>;
}

impl Callback for Input {
    const INPUT: bool = true;
    fn shared(&self) -> &Shared {
        &self.shared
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
    fn shared(&self) -> &Shared {
        &self.shared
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
            state.shared().bad_stream.store(true, Relaxed);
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

#[cfg(test)]
mod tests;
