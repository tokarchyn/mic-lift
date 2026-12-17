use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2_core_audio::*;
use objc2_core_audio_types::*;
use objc2_foundation::NSString;
use std::mem::MaybeUninit;
use std::ptr::{self, NonNull};

const SYSTEM: u32 = kAudioObjectSystemObject as u32;
const GLOBAL: u32 = kAudioObjectPropertyScopeGlobal;

fn address(selector: u32, scope: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: scope,
        mElement: kAudioObjectPropertyElementMain,
    }
}

// The type must match the HAL selector, including ownership for CF objects.
unsafe fn property<T>(device: u32, key: u32, scope: u32) -> Option<T> {
    let mut value = MaybeUninit::<T>::uninit();
    let mut size = size_of::<T>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            device,
            NonNull::from(&mut address(key, scope)),
            0,
            ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    if status == 0 && size as usize == size_of::<T>() {
        Some(unsafe { value.assume_init() })
    } else {
        None
    }
}

fn size(id: u32, key: u32, scope: u32) -> u32 {
    let mut bytes = 0;
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            id,
            NonNull::from(&mut address(key, scope)),
            0,
            ptr::null(),
            NonNull::from(&mut bytes),
        )
    };
    if status == 0 { bytes } else { 0 }
}

fn devices() -> Vec<u32> {
    let mut bytes = size(SYSTEM, kAudioHardwarePropertyDevices, GLOBAL);
    if bytes == 0 {
        return vec![];
    }
    let mut ids = vec![0u32; bytes.div_ceil(4) as usize];
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM,
            NonNull::from(&mut address(kAudioHardwarePropertyDevices, GLOBAL)),
            0,
            ptr::null(),
            NonNull::from(&mut bytes),
            NonNull::from(&mut ids[0]).cast(),
        )
    };
    if status != 0 {
        return vec![];
    }
    ids.truncate(bytes as usize / 4);
    ids
}

fn title(id: u32) -> Option<String> {
    // HAL returns a retained CFString, toll-free bridged to NSString.
    let raw = unsafe { property::<*mut NSString>(id, kAudioObjectPropertyName, GLOBAL)? };
    let value = unsafe { Retained::from_raw(raw)? };
    Some(value.to_string().trim().to_owned())
}

fn name(id: u32) -> Option<String> {
    Some(title(id)?.to_lowercase().replace('ø', "o"))
}

pub struct Microphone {
    pub id: u32,
    pub title: String,
}

pub fn microphones() -> Vec<Microphone> {
    let input = kAudioObjectPropertyScopeInput;
    let mut list: Vec<_> = devices()
        .into_iter()
        .filter(|&id| size(id, kAudioDevicePropertyStreams, input) > 0)
        .filter(|&id| {
            unsafe { property::<u32>(id, kAudioDevicePropertyDeviceCanBeDefaultDevice, input) }
                .is_some_and(|allowed| allowed != 0)
        })
        .filter_map(|id| Some(Microphone { id, title: title(id)? }))
        .collect();
    list.sort_by_cached_key(|mic| mic.title.to_lowercase());
    list
}

pub fn system_microphone() -> Option<u32> {
    unsafe { property::<u32>(SYSTEM, kAudioHardwarePropertyDefaultInputDevice, GLOBAL) }
        .filter(|&id| id != kAudioObjectUnknown)
}

pub fn set_system_microphone(mut id: u32) -> Result<(), i32> {
    let status = unsafe {
        AudioObjectSetPropertyData(
            SYSTEM,
            NonNull::from(&mut address(kAudioHardwarePropertyDefaultInputDevice, GLOBAL)),
            0,
            ptr::null(),
            size_of::<u32>() as u32,
            NonNull::from(&mut id).cast(),
        )
    };
    if status == 0 { Ok(()) } else { Err(status) }
}

pub fn watch_microphones(changed: impl Fn() + 'static) {
    let block = RcBlock::new(move |_: u32, _: NonNull<AudioObjectPropertyAddress>| changed());
    for key in [
        kAudioHardwarePropertyDevices,
        kAudioHardwarePropertyDefaultInputDevice,
    ] {
        unsafe {
            AudioObjectAddPropertyListenerBlock(
                SYSTEM,
                NonNull::from(&mut address(key, GLOBAL)),
                Some(DispatchQueue::main()),
                RcBlock::as_ptr(&block),
            );
        }
    }
}

fn stereo(id: u32, scope: u32, rate: f64) -> bool {
    #[allow(deprecated)]
    let format = unsafe {
        property::<AudioStreamBasicDescription>(id, kAudioDevicePropertyStreamFormat, scope)
    };
    format.is_some_and(|f| {
        f.mFormatID == kAudioFormatLinearPCM
            && f.mBitsPerChannel == 32
            && f.mFormatFlags & kAudioFormatFlagIsFloat != 0
            && f.mSampleRate == rate
            && f.mChannelsPerFrame == 2
    })
}

pub struct Route {
    pub mic: u32,
    pub bus: u32,
    pub rate: f64,
}

impl Route {
    pub fn locate() -> Result<Self, &'static str> {
        let (mut mic, mut bus) = (None, None);
        for id in devices() {
            match name(id).as_deref() {
                Some("wireless go rx" | "rode wireless go rx" | "wireless go iii rx") => {
                    mic.get_or_insert(id);
                }
                Some("blackhole 2ch") => {
                    bus.get_or_insert(id);
                }
                _ => {}
            }
        }
        let mic = mic.ok_or("Connect Wireless GO RX to your Mac and turn it on.")?;
        let bus =
            bus.ok_or("BlackHole 2ch unavailable. Check installation and restart the Mac.")?;
        let rate = unsafe { property::<f64>(bus, kAudioDevicePropertyNominalSampleRate, GLOBAL) }
            .filter(|&r| r == 48000.0 || r == 44100.0)
            .ok_or("Set BlackHole 2ch to 48 or 44.1 kHz in Audio MIDI Setup.")?;
        let route = Self { mic, bus, rate };
        route.check()?;
        Ok(route)
    }

    pub fn check(&self) -> Result<(), &'static str> {
        for key in [
            kAudioHardwarePropertyDefaultOutputDevice,
            kAudioHardwarePropertyDefaultSystemOutputDevice,
        ] {
            if unsafe { property::<u32>(SYSTEM, key, GLOBAL) }.is_none_or(|id| id == self.bus) {
                return Err("Set Mac sound output to headphones or speakers first.");
            }
        }
        let alive = |id| unsafe {
            property::<u32>(id, kAudioDevicePropertyDeviceIsAlive, GLOBAL) == Some(1)
        };
        if !alive(self.mic) || !alive(self.bus) {
            return Err("Audio device disconnected. Check routing, then press Start.");
        }
        if !stereo(self.mic, kAudioObjectPropertyScopeInput, 48000.0)
            || !stereo(self.bus, kAudioObjectPropertyScopeInput, self.rate)
            || !stereo(self.bus, kAudioObjectPropertyScopeOutput, self.rate)
        {
            return Err("Check stereo formats in Audio MIDI Setup. The RX needs 48 kHz.");
        }
        Ok(())
    }

    pub fn fill(&self) -> usize {
        let frames = |id| {
            unsafe { property::<u32>(id, kAudioDevicePropertyBufferFrameSize, GLOBAL) }
                .unwrap_or(512)
        };
        (2 * frames(self.mic).max(frames(self.bus)) as usize).clamp(768, 8192)
    }
}
