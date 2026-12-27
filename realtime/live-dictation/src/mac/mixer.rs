//! The volume of the default output, for turning other sounds down.

use std::{cell::RefCell, collections::HashMap};

use objc2_audio_toolbox::kAudioHardwareServiceDeviceProperty_VirtualMainVolume as VOLUME;
use objc2_core_audio::{
    AudioObjectID, AudioObjectIsPropertySettable, kAudioDevicePropertyDeviceIsRunningSomewhere,
    kAudioDevicePropertyMute, kAudioHardwarePropertyDefaultOutputDevice,
    kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeOutput as OUTPUT,
};

use super::{Mixer, Volumes};
use crate::coreaudio;

/// What `Volumes` counts as 100 %.
const FULL: f32 = 65536.;

pub struct CoreAudio;

thread_local! {
    /// For each output the volume that was asked for and the one the hardware made of it: some
    /// have few steps, and the difference is no change by the user.
    static ROUNDED: RefCell<HashMap<String, (u32, u32)>> = RefCell::default();
}

fn level(device: AudioObjectID) -> Option<u32> {
    coreaudio::get::<f32>(device, VOLUME, OUTPUT).map(|scalar| (scalar * FULL) as u32)
}

/// An HDMI screen, for one, has a volume of its own that no program can set.
fn adjustable(device: AudioObjectID) -> bool {
    let mut settable = 0;
    let address = coreaudio::address(VOLUME, OUTPUT);
    // SAFETY: both pointers live through the call.
    let status =
        unsafe { AudioObjectIsPropertySettable(device, (&address).into(), (&mut settable).into()) };
    status == 0 && settable != 0
}

impl Mixer for CoreAudio {
    fn playing(&self) -> Option<(String, Volumes)> {
        let device = coreaudio::default(kAudioHardwarePropertyDefaultOutputDevice)?;
        let runs = coreaudio::get::<u32>(
            device,
            kAudioDevicePropertyDeviceIsRunningSomewhere,
            kAudioObjectPropertyScopeGlobal,
        );
        let muted = coreaudio::get::<u32>(device, kAudioDevicePropertyMute, OUTPUT);
        if runs == Some(0) || muted == Some(1) || !adjustable(device) {
            return None;
        }
        let output = coreaudio::uid(device)?;
        let volumes = self.volumes(&output)?;
        Some((output, volumes))
    }

    fn volumes(&self, output: &str) -> Option<Volumes> {
        let now = level(coreaudio::find(output)?)?;
        let volume = ROUNDED.with_borrow(|rounded| match rounded.get(output) {
            Some(&(asked, made)) if made == now => asked,
            _ => now,
        });
        Some(vec![volume])
    }

    fn set(&self, output: &str, volumes: &Volumes) {
        let Some(&wanted) = volumes.first() else {
            return;
        };
        let Some(device) = coreaudio::find(output) else {
            return;
        };
        let scalar = (wanted as f32 / FULL).clamp(0., 1.);
        if !coreaudio::set(device, VOLUME, OUTPUT, scalar) {
            log::warn!("the volume could not be set");
        } else if let Some(made) = level(device) {
            ROUNDED.with_borrow_mut(|rounded| rounded.insert(output.to_owned(), (wanted, made)));
        }
    }
}
