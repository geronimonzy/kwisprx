//! The microphones macOS knows, with their names.

use objc2_core_audio::{
    AudioObjectID, kAudioDevicePropertyStreams, kAudioObjectPropertyName,
    kAudioObjectPropertyScopeInput,
};

use crate::coreaudio;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// The device's UID, which stays the same between restarts.
    pub name: String,
    pub description: String,
}

pub fn records(device: AudioObjectID) -> bool {
    coreaudio::length(
        device,
        kAudioDevicePropertyStreams,
        kAudioObjectPropertyScopeInput,
    ) > 0
}

pub fn list() -> Result<Vec<Device>, String> {
    let microphones = coreaudio::devices().into_iter().filter(|&id| records(id));
    Ok(microphones
        .filter_map(|id| {
            let name = coreaudio::uid(id)?;
            let description = coreaudio::text(id, kAudioObjectPropertyName);
            Some(Device {
                description: description.unwrap_or_else(|| name.clone()),
                name,
            })
        })
        .collect())
}
