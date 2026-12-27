//! Properties of the sound devices, for the microphone, the list of them and the volume.

use std::{ffi::c_void, ptr::NonNull};

use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID,
    AudioObjectPropertyAddress, AudioObjectSetPropertyData, kAudioDevicePropertyDeviceUID,
    kAudioHardwarePropertyDevices, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject,
};
use objc2_core_foundation::{CFRetained, CFString};

const SYSTEM: AudioObjectID = kAudioObjectSystemObject as AudioObjectID;

pub fn address(selector: u32, scope: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: scope,
        mElement: kAudioObjectPropertyElementMain,
    }
}

/// Values for which any bits are valid.
pub trait Plain: Copy + Default {}
impl Plain for u32 {}
impl Plain for f32 {}

pub fn get<T: Plain>(object: AudioObjectID, selector: u32, scope: u32) -> Option<T> {
    let mut value = T::default();
    let mut size = size_of::<T>() as u32;
    // SAFETY: the pointers live through the call and the size is that of the value.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&address(selector, scope)),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast(),
        )
    };
    (status == 0 && size as usize == size_of::<T>()).then_some(value)
}

/// `false` if the device refuses.
pub fn set<T: Plain>(object: AudioObjectID, selector: u32, scope: u32, mut value: T) -> bool {
    // SAFETY: as in `get`.
    unsafe {
        AudioObjectSetPropertyData(
            object,
            NonNull::from(&address(selector, scope)),
            0,
            std::ptr::null(),
            size_of::<T>() as u32,
            NonNull::from(&mut value).cast(),
        ) == 0
    }
}

/// How many bytes the property has now; 0 if there is no such property.
pub fn length(object: AudioObjectID, selector: u32, scope: u32) -> u32 {
    let mut size = 0;
    // SAFETY: as in `get`.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            object,
            NonNull::from(&address(selector, scope)),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
        )
    };
    if status == 0 { size } else { 0 }
}

pub fn text(object: AudioObjectID, selector: u32) -> Option<String> {
    let mut value: *const CFString = std::ptr::null();
    let mut size = size_of::<*const CFString>() as u32;
    // SAFETY: the property is a string, which is ours to release.
    unsafe {
        let status = AudioObjectGetPropertyData(
            object,
            NonNull::from(&address(selector, kAudioObjectPropertyScopeGlobal)),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast::<c_void>(),
        );
        let value = NonNull::new(value.cast_mut()).filter(|_| status == 0)?;
        Some(CFRetained::from_raw(value).to_string())
    }
}

pub fn devices() -> Vec<AudioObjectID> {
    let scope = kAudioObjectPropertyScopeGlobal;
    let mut size = length(SYSTEM, kAudioHardwarePropertyDevices, scope);
    let mut list = vec![0; size as usize / size_of::<AudioObjectID>()];
    let Some(start) = NonNull::new(list.as_mut_ptr()).filter(|_| !list.is_empty()) else {
        return list;
    };
    // SAFETY: the list has room for `size` bytes, and the call tells how many it filled.
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM,
            NonNull::from(&address(kAudioHardwarePropertyDevices, scope)),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            start.cast(),
        )
    };
    list.truncate(if status == 0 {
        size as usize / size_of::<AudioObjectID>()
    } else {
        0
    });
    list
}

/// The device of the system's own, such as the default output. `None` if there is none.
pub fn default(selector: u32) -> Option<AudioObjectID> {
    get(SYSTEM, selector, kAudioObjectPropertyScopeGlobal).filter(|&id| id != 0)
}

/// Its UID stays the same between restarts, its number does not.
pub fn uid(device: AudioObjectID) -> Option<String> {
    text(device, kAudioDevicePropertyDeviceUID)
}

pub fn find(wanted: &str) -> Option<AudioObjectID> {
    devices()
        .into_iter()
        .find(|&id| uid(id).as_deref() == Some(wanted))
}
