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
const INPUT: u32 = kAudioObjectPropertyScopeInput;
const OUTPUT: u32 = kAudioObjectPropertyScopeOutput;

const ENHANCED_UID: &str = "MicLiftEnhanced_UID";
const BUS_UID: &str = "MicLiftEnhanced_2_UID";
const SIRI_BUNDLE_ID: &str = "com.apple.CoreSpeech";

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
    system_objects(kAudioHardwarePropertyDevices)
}

fn system_objects(key: u32) -> Vec<u32> {
    let mut bytes = size(SYSTEM, key, GLOBAL);
    if bytes == 0 {
        return vec![];
    }
    let mut ids = vec![0u32; bytes.div_ceil(4) as usize];
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM,
            NonNull::from(&mut address(key, GLOBAL)),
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

fn text(id: u32, key: u32) -> Option<String> {
    // HAL returns a retained CFString, toll-free bridged to NSString.
    let raw = unsafe { property::<*mut NSString>(id, key, GLOBAL)? };
    let value = unsafe { Retained::from_raw(raw)? };
    Some(value.to_string().trim().to_owned())
}

pub fn title(id: u32) -> Option<String> {
    text(id, kAudioObjectPropertyName)
}

pub fn uid(id: u32) -> Option<String> {
    text(id, kAudioDevicePropertyDeviceUID)
}

fn device_with_uid(uid: &str) -> Option<u32> {
    let uid = NSString::from_str(uid);
    let qualifier: *const NSString = &*uid;
    let mut id = kAudioObjectUnknown;
    let mut bytes = size_of::<u32>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM,
            NonNull::from(&mut address(
                kAudioHardwarePropertyTranslateUIDToDevice,
                GLOBAL,
            )),
            size_of_val(&qualifier) as u32,
            (&raw const qualifier).cast(),
            NonNull::from(&mut bytes),
            NonNull::from(&mut id).cast(),
        )
    };
    (status == 0 && id != kAudioObjectUnknown).then_some(id)
}

fn is_enhanced(id: u32) -> bool {
    uid(id).as_deref() == Some(ENHANCED_UID)
}

fn transport(id: u32) -> Option<u32> {
    unsafe { property::<u32>(id, kAudioDevicePropertyTransportType, GLOBAL) }
}

fn is_external(id: u32) -> bool {
    let not_external = [
        kAudioDeviceTransportTypeBuiltIn,
        kAudioDeviceTransportTypeVirtual,
        kAudioDeviceTransportTypeAggregate,
    ];
    !transport(id).is_some_and(|transport| not_external.contains(&transport))
}

pub fn is_built_in(id: u32) -> bool {
    transport(id) == Some(kAudioDeviceTransportTypeBuiltIn)
}

pub fn built_in_speakers_playing() -> bool {
    devices().into_iter().any(|id| {
        is_built_in(id)
            && size(id, kAudioDevicePropertyStreams, OUTPUT) > 0
            && unsafe { property::<u32>(id, kAudioDevicePropertyDeviceIsRunningSomewhere, GLOBAL) }
                == Some(1)
    })
}

pub fn siri_listening() -> bool {
    system_objects(kAudioHardwarePropertyProcessObjectList)
        .into_iter()
        .any(|process| {
            text(process, kAudioProcessPropertyBundleID).as_deref() == Some(SIRI_BUNDLE_ID)
                && unsafe { property::<u32>(process, kAudioProcessPropertyIsRunningInput, GLOBAL) }
                    == Some(1)
        })
}

pub struct Microphone {
    pub id: u32,
    pub title: String,
}

pub fn microphones() -> Vec<Microphone> {
    let mut list: Vec<_> = devices()
        .into_iter()
        .filter(|&id| size(id, kAudioDevicePropertyStreams, INPUT) > 0)
        .filter(|&id| {
            unsafe { property::<u32>(id, kAudioDevicePropertyDeviceCanBeDefaultDevice, INPUT) }
                .is_some_and(|allowed| allowed != 0)
        })
        .filter_map(|id| Some(Microphone { id, title: title(id)? }))
        .collect();
    list.sort_by_cached_key(|mic| mic.title.to_lowercase());
    list
}

pub fn sources() -> Vec<Microphone> {
    let mut list = microphones();
    list.retain(|mic| !is_enhanced(mic.id));
    list
}

pub fn source(chosen: Option<&str>) -> Option<u32> {
    match chosen {
        Some(chosen) => devices()
            .into_iter()
            .filter(|&id| !is_enhanced(id))
            .find(|&id| uid(id).as_deref() == Some(chosen)),
        None => sources()
            .into_iter()
            .map(|mic| mic.id)
            .find(|&id| is_external(id)),
    }
}

pub fn enhanced() -> Option<u32> {
    device_with_uid(ENHANCED_UID)
}

fn bus() -> Option<u32> {
    device_with_uid(BUS_UID)
}

pub fn enhanced_present() -> bool {
    enhanced().is_some() && bus().is_some()
}

pub fn system_microphone() -> Option<u32> {
    unsafe { property::<u32>(SYSTEM, kAudioHardwarePropertyDefaultInputDevice, GLOBAL) }
        .filter(|&id| id != kAudioObjectUnknown)
}

fn set_u32(id: u32, key: u32, scope: u32, mut value: u32) -> Result<(), i32> {
    let status = unsafe {
        AudioObjectSetPropertyData(
            id,
            NonNull::from(&mut address(key, scope)),
            0,
            ptr::null(),
            size_of::<u32>() as u32,
            NonNull::from(&mut value).cast(),
        )
    };
    if status == 0 { Ok(()) } else { Err(status) }
}

pub fn set_system_microphone(id: u32) -> Result<(), i32> {
    set_u32(SYSTEM, kAudioHardwarePropertyDefaultInputDevice, GLOBAL, id)
}

pub fn can_mute(id: u32) -> bool {
    let mut mute = address(kAudioDevicePropertyMute, INPUT);
    let mut settable = 0;
    unsafe {
        AudioObjectHasProperty(id, NonNull::from(&mut mute))
            && AudioObjectIsPropertySettable(
                id,
                NonNull::from(&mut mute),
                NonNull::from(&mut settable),
            ) == 0
            && settable != 0
    }
}

pub fn is_muted(id: u32) -> Option<bool> {
    unsafe { property::<u32>(id, kAudioDevicePropertyMute, INPUT) }.map(|value| value != 0)
}

pub fn set_muted(id: u32, muted: bool) -> Result<(), i32> {
    set_u32(id, kAudioDevicePropertyMute, INPUT, muted.into())
}

/// Stops listening when dropped.
pub struct Listener {
    id: u32,
    keys: Vec<(u32, u32)>,
    block: RcBlock<dyn Fn(u32, NonNull<AudioObjectPropertyAddress>)>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        // After Core Audio restarts, the old registrations may already be gone.
        for &(key, scope) in &self.keys {
            unsafe {
                AudioObjectRemovePropertyListenerBlock(
                    self.id,
                    NonNull::from(&mut address(key, scope)),
                    Some(DispatchQueue::main()),
                    RcBlock::as_ptr(&self.block),
                );
            }
        }
    }
}

fn listen(id: u32, keys: &[(u32, u32)], changed: impl Fn() + 'static) -> Listener {
    let block = RcBlock::new(move |_: u32, _: NonNull<AudioObjectPropertyAddress>| changed());
    for &(key, scope) in keys {
        unsafe {
            AudioObjectAddPropertyListenerBlock(
                id,
                NonNull::from(&mut address(key, scope)),
                Some(DispatchQueue::main()),
                RcBlock::as_ptr(&block),
            );
        }
    }
    Listener {
        id,
        keys: keys.to_vec(),
        block,
    }
}

pub fn watch_microphones(changed: impl Fn() + 'static) -> Listener {
    let keys = [
        (kAudioHardwarePropertyDevices, GLOBAL),
        (kAudioHardwarePropertyDefaultInputDevice, GLOBAL),
    ];
    listen(SYSTEM, &keys, changed)
}

pub fn watch_mute(id: u32, changed: impl Fn() + 'static) -> Listener {
    listen(id, &[(kAudioDevicePropertyMute, INPUT)], changed)
}

/// Core Audio forgets every listener and device ID when it restarts, for
/// example after Mic Lift Enhanced is installed.
pub fn watch_restart(restarted: impl Fn() + 'static) -> Listener {
    listen(
        SYSTEM,
        &[(kAudioHardwarePropertyServiceRestarted, GLOBAL)],
        restarted,
    )
}

fn float_format(id: u32, scope: u32) -> Option<AudioStreamBasicDescription> {
    #[allow(deprecated)]
    let format = unsafe {
        property::<AudioStreamBasicDescription>(id, kAudioDevicePropertyStreamFormat, scope)
    };
    format.filter(|f| {
        f.mFormatID == kAudioFormatLinearPCM
            && f.mBitsPerChannel == 32
            && f.mFormatFlags & kAudioFormatFlagIsFloat != 0
    })
}

fn stereo(id: u32, scope: u32, rate: f64) -> bool {
    float_format(id, scope).is_some_and(|f| f.mSampleRate == rate && f.mChannelsPerFrame == 2)
}

fn mono_or_stereo_input_rate(id: u32) -> Option<f64> {
    float_format(id, INPUT)
        .filter(|f| {
            matches!(f.mChannelsPerFrame, 1 | 2) && (8000.0..=192000.0).contains(&f.mSampleRate)
        })
        .map(|f| f.mSampleRate)
}

pub fn input_rate(id: u32) -> Option<f64> {
    mono_or_stereo_input_rate(id)
}

pub fn speakers() -> Result<(u32, f64), &'static str> {
    let id = unsafe { property::<u32>(SYSTEM, kAudioHardwarePropertyDefaultOutputDevice, GLOBAL) }
        .filter(|&id| id != kAudioObjectUnknown)
        .ok_or("Choose a sound output in System Settings to listen.")?;
    float_format(id, OUTPUT)
        .map(|f| (id, f.mSampleRate))
        .filter(|&(_, rate)| (8000.0..=192000.0).contains(&rate))
        .ok_or("Mic Lift can’t play through this sound output. Choose another in System Settings.")
}

pub struct Route {
    pub mic: u32,
    pub mic_rate: f64,
    pub bus: u32,
    pub rate: f64,
}

impl Route {
    pub fn locate(chosen: Option<&str>) -> Result<Self, &'static str> {
        let mic = source(chosen).ok_or(if chosen.is_some() {
            "Source microphone disconnected. Reconnect it or choose another."
        } else {
            "Choose a source microphone."
        })?;
        let bus = bus().ok_or("Mic Lift Enhanced is missing. Turn on Enhancement to install it.")?;
        let rate = unsafe { property::<f64>(bus, kAudioDevicePropertyNominalSampleRate, GLOBAL) }
            .filter(|&r| r == 48000.0 || r == 44100.0)
            .ok_or("Mic Lift Enhanced isn’t set up right.")?;
        let mic_rate = mono_or_stereo_input_rate(mic)
            .ok_or("Set the source microphone to mono or stereo in Audio MIDI Setup.")?;
        let route = Self {
            mic,
            mic_rate,
            bus,
            rate,
        };
        route.check()?;
        Ok(route)
    }

    pub fn check(&self) -> Result<(), &'static str> {
        let alive = |id| unsafe {
            property::<u32>(id, kAudioDevicePropertyDeviceIsAlive, GLOBAL) == Some(1)
        };
        if !alive(self.mic) || !alive(self.bus) {
            return Err("Audio device disconnected. Check routing, then restart Enhancement.");
        }
        if mono_or_stereo_input_rate(self.mic) != Some(self.mic_rate) {
            return Err("Source microphone format changed. Restart Enhancement to continue.");
        }
        if !stereo(self.bus, OUTPUT, self.rate) {
            return Err("Mic Lift Enhanced format changed. Restart Enhancement to continue.");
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
