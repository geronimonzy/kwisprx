//! The microphones Windows knows, with their names.

use windows::Win32::{
    Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
    Media::Audio::{DEVICE_STATE_ACTIVE, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture},
    System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        STGM_READ,
    },
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// The endpoint id, which stays the same between restarts.
    pub name: String,
    pub description: String,
}

pub fn list() -> Result<Vec<Device>, String> {
    let read = || -> windows::core::Result<Vec<Device>> {
        // SAFETY: plain COM calls; the id is freed once after it is copied.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let found = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
            let mut list = Vec::new();
            for index in 0..found.GetCount()? {
                let device = found.Item(index)?;
                let id = device.GetId()?;
                let name = id.to_string().unwrap_or_default();
                CoTaskMemFree(Some(id.0.cast()));
                let description = device
                    .OpenPropertyStore(STGM_READ)
                    .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
                    .map(|value| value.to_string())
                    .unwrap_or_else(|_| name.clone());
                list.push(Device { name, description });
            }
            Ok(list)
        }
    };
    read().map_err(|e| format!("microphones: {}", e.message()))
}
