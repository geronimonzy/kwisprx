//! The microphone through WASAPI, open only while dictating. Windows converts to 16 kHz mono.

use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::JoinHandle,
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
        Media::Audio::{
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
            AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient,
            IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eCapture, eConsole,
        },
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            Threading::{CreateEventW, WaitForSingleObject},
        },
    },
    core::HSTRING,
};

const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
/// In units of 100 ns.
const BUFFER: i64 = 200 * 10_000;

pub struct Capture {
    stopped: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

struct Stream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    ready: HANDLE,
}

impl Stream {
    fn open(device: &str) -> windows::core::Result<Self> {
        // SAFETY: COM is initialized on this thread by the caller; the format lives through
        // the call, and the event handle until the stream is dropped.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = if device.is_empty() {
                devices.GetDefaultAudioEndpoint(eCapture, eConsole)?
            } else {
                devices.GetDevice(&HSTRING::from(device))?
            };
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
                nChannels: 1,
                nSamplesPerSec: 16_000,
                nAvgBytesPerSec: 64_000,
                nBlockAlign: 4,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                BUFFER,
                0,
                &format,
                None,
            )?;
            let capture = client.GetService()?;
            let ready = CreateEventW(None, false, false, None)?;
            let stream = Self {
                client,
                capture,
                ready,
            };
            stream.client.SetEventHandle(ready)?;
            stream.client.Start()?;
            Ok(stream)
        }
    }

    /// Everything recorded so far.
    fn drain(&self, on_samples: &mut impl FnMut(Vec<f32>)) -> windows::core::Result<()> {
        // SAFETY: the buffer is valid from `GetBuffer` to `ReleaseBuffer`, and holds
        // `frames` mono floats in the format asked for.
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                let samples = if silent || data.is_null() {
                    vec![0.; frames as usize]
                } else {
                    std::slice::from_raw_parts(data.cast::<f32>(), frames as usize).to_vec()
                };
                self.capture.ReleaseBuffer(frames)?;
                on_samples(samples);
            }
        }
        Ok(())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: both were made by `open` and are used by nobody else.
        unsafe {
            let _ = self.client.Stop();
            let _ = CloseHandle(self.ready);
        }
    }
}

impl Capture {
    /// Starts recording 16 kHz mono. `on_samples` runs on a reader thread; after
    /// the last sample `on_end` gets `true` if the source ended by itself.
    pub fn start(
        device: &str,
        mut on_samples: impl FnMut(Vec<f32>) + Send + 'static,
        on_end: impl FnOnce(bool) + Send + 'static,
    ) -> io::Result<Self> {
        let device = device.to_owned();
        let stopped = Arc::new(AtomicBool::new(false));
        let flag = stopped.clone();
        let (opened, result) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                // SAFETY: the thread's own COM apartment; it ends with the thread.
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                let stream = match Stream::open(&device) {
                    Ok(stream) => stream,
                    Err(error) => {
                        let _ = opened.send(Err(error));
                        return;
                    }
                };
                let _ = opened.send(Ok(()));
                let mut failed = false;
                while !flag.load(Ordering::SeqCst) && !failed {
                    // SAFETY: the event lives as long as the stream.
                    let woken = unsafe { WaitForSingleObject(stream.ready, 200) };
                    if woken == WAIT_OBJECT_0 {
                        failed = stream
                            .drain(&mut on_samples)
                            .inspect_err(|e| log::error!("microphone: {e}"))
                            .is_err();
                    }
                }
                if !failed {
                    let _ = stream.drain(&mut on_samples);
                }
                drop(stream);
                on_end(failed);
            })?;
        match result.recv() {
            Ok(Ok(())) => Ok(Self {
                stopped,
                thread: Some(thread),
            }),
            Ok(Err(error)) => Err(io::Error::other(error.message())),
            Err(_) => Err(io::Error::other("the audio thread ended")),
        }
    }

    pub fn stop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Peak of a block of samples on a scale a person can read: -60 dB is empty.
pub fn level(samples: &[f32]) -> f32 {
    let peak = samples.iter().fold(0f32, |peak, s| peak.max(s.abs()));
    (1. + 20. * peak.max(1e-6).log10() / 60.).clamp(0., 1.)
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
    }
}
