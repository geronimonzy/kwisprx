//! The volume of the default output, for turning other sounds down.

use windows::{
    Win32::{
        Media::Audio::{
            Endpoints::{IAudioEndpointVolume, IAudioMeterInformation},
            IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender,
        },
        System::Com::{
            CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        },
    },
    core::{HSTRING, Result},
};

use super::{Mixer, Volumes};

/// What `Volumes` counts as 100 %.
const FULL: f32 = 65536.;

pub struct Windows;

fn devices() -> Result<IMMDeviceEnumerator> {
    // SAFETY: plain COM calls; a second initialization of a thread only counts.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
    }
}

fn volume(device: &IMMDevice) -> Result<IAudioEndpointVolume> {
    // SAFETY: a COM call on a live object.
    unsafe { device.Activate(CLSCTX_ALL, None) }
}

fn find(output: &str) -> Result<IAudioEndpointVolume> {
    // SAFETY: as above; the string lives through the call.
    volume(&unsafe { devices()?.GetDevice(&HSTRING::from(output)) }?)
}

fn level(volume: &IAudioEndpointVolume) -> Result<Volumes> {
    // SAFETY: a COM call on a live object.
    Ok(vec![
        (unsafe { volume.GetMasterVolumeLevelScalar() }? * FULL) as u32,
    ])
}

impl Mixer for Windows {
    fn playing(&self) -> Option<(String, Volumes)> {
        let read = || -> Result<Option<(String, Volumes)>> {
            // SAFETY: COM calls on live objects; the id is freed once after it is copied.
            unsafe {
                let device = devices()?.GetDefaultAudioEndpoint(eRender, eConsole)?;
                let meter: IAudioMeterInformation = device.Activate(CLSCTX_ALL, None)?;
                let volume = volume(&device)?;
                if volume.GetMute()?.as_bool() || meter.GetPeakValue()? <= 0. {
                    return Ok(None);
                }
                let id = device.GetId()?;
                let name = id.to_string().unwrap_or_default();
                CoTaskMemFree(Some(id.0.cast()));
                Ok(Some((name, level(&volume)?)))
            }
        };
        read().ok().flatten()
    }

    fn volumes(&self, output: &str) -> Option<Volumes> {
        find(output).and_then(|v| level(&v)).ok()
    }

    fn set(&self, output: &str, volumes: &Volumes) {
        let Some(&wanted) = volumes.first() else {
            return;
        };
        let scalar = (wanted as f32 / FULL).clamp(0., 1.);
        // SAFETY: a COM call on a live object; no event context.
        let done = find(output)
            .and_then(|v| unsafe { v.SetMasterVolumeLevelScalar(scalar, std::ptr::null()) });
        if let Err(error) = done {
            log::warn!("the volume could not be set: {}", error.message());
        }
    }
}
