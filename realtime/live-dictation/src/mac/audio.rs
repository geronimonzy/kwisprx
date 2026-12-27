//! The microphone through an audio queue, open only while dictating. macOS converts to 16 kHz
//! mono.

use std::{
    ffi::c_void,
    io,
    ptr::NonNull,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread::JoinHandle,
    time::Duration,
};

use objc2_audio_toolbox::{
    AudioQueueAllocateBuffer, AudioQueueBufferRef, AudioQueueDispose, AudioQueueEnqueueBuffer,
    AudioQueueNewInput, AudioQueueRef, AudioQueueSetProperty, AudioQueueStart, AudioQueueStop,
    kAudioQueueProperty_CurrentDevice,
};
use objc2_core_audio::{
    AudioObjectID, kAudioDevicePropertyDeviceIsAlive, kAudioHardwarePropertyDefaultInputDevice,
    kAudioObjectPropertyScopeGlobal,
};
use objc2_core_audio_types::{
    AudioStreamBasicDescription, AudioStreamPacketDescription, AudioTimeStamp,
    kAudioFormatFlagIsFloat, kAudioFormatFlagIsPacked, kAudioFormatLinearPCM,
};
use objc2_core_foundation::CFString;

use crate::{
    coreaudio, devices,
    lang::tr,
    permissions::{self, Microphone},
};

/// 20 ms, so that the text and the bars follow the voice closely.
const BUFFER: u32 = 320 * 4;
/// Enough for a device that delivers in larger pieces.
const BUFFERS: usize = 12;
/// How often a silent device is asked whether it is still there.
const CHECK: Duration = Duration::from_millis(200);

enum Message {
    Samples(Vec<f32>),
    Stop,
}

pub struct Capture {
    messages: Sender<Message>,
    thread: Option<JoinHandle<()>>,
}

struct Stream {
    queue: AudioQueueRef,
    device: AudioObjectID,
    /// What `filled` gets; freed after the queue.
    sender: *mut Sender<Message>,
}

unsafe extern "C-unwind" fn filled(
    sender: *mut c_void,
    queue: AudioQueueRef,
    buffer: AudioQueueBufferRef,
    _: NonNull<AudioTimeStamp>,
    _: u32,
    _: *const AudioStreamPacketDescription,
) {
    // SAFETY: the sender outlives the queue. The buffer holds packed floats in the format asked
    // for, and is ours until it is given back.
    unsafe {
        let data = &*buffer;
        let count = data.mAudioDataByteSize as usize / size_of::<f32>();
        if count > 0 {
            let samples =
                std::slice::from_raw_parts(data.mAudioData.as_ptr().cast::<f32>(), count).to_vec();
            let _ = (*sender.cast::<Sender<Message>>()).send(Message::Samples(samples));
        }
        // Refused once the queue stops.
        AudioQueueEnqueueBuffer(queue, buffer, 0, std::ptr::null());
    }
}

fn check(status: i32) -> io::Result<()> {
    if status == 0 {
        return Ok(());
    }
    Err(io::Error::other(format!("audio error {status}")))
}

impl Stream {
    fn open(name: &str, device: AudioObjectID, sender: Sender<Message>) -> io::Result<Self> {
        let format = AudioStreamBasicDescription {
            mSampleRate: 16_000.,
            mFormatID: kAudioFormatLinearPCM,
            mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
            mBytesPerPacket: 4,
            mFramesPerPacket: 1,
            mBytesPerFrame: 4,
            mChannelsPerFrame: 1,
            mBitsPerChannel: 32,
            mReserved: 0,
        };
        let sender = Box::into_raw(Box::new(sender));
        let mut queue: AudioQueueRef = std::ptr::null_mut();
        // SAFETY: the format and the name live through the calls; without a run loop the queue
        // calls `filled` on a thread of its own until `drop` disposes of it.
        unsafe {
            let made = check(AudioQueueNewInput(
                NonNull::from(&format),
                Some(filled),
                sender.cast(),
                None,
                None,
                0,
                NonNull::from(&mut queue),
            ));
            if let Err(error) = made {
                drop(Box::from_raw(sender));
                return Err(error);
            }
            let stream = Self {
                queue,
                device,
                sender,
            };
            // Without a name the queue follows the default input.
            if !name.is_empty() {
                let uid = CFString::from_str(name);
                let mut uid: *const CFString = &*uid;
                check(AudioQueueSetProperty(
                    queue,
                    kAudioQueueProperty_CurrentDevice,
                    NonNull::from(&mut uid).cast(),
                    size_of::<*const CFString>() as u32,
                ))?;
            }
            for _ in 0..BUFFERS {
                let mut buffer: AudioQueueBufferRef = std::ptr::null_mut();
                check(AudioQueueAllocateBuffer(
                    queue,
                    BUFFER,
                    NonNull::from(&mut buffer),
                ))?;
                check(AudioQueueEnqueueBuffer(queue, buffer, 0, std::ptr::null()))?;
            }
            check(AudioQueueStart(queue, std::ptr::null()))?;
            Ok(stream)
        }
    }

    fn alive(&self) -> bool {
        coreaudio::get::<u32>(
            self.device,
            kAudioDevicePropertyDeviceIsAlive,
            kAudioObjectPropertyScopeGlobal,
        ) == Some(1)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: made by `open`. Both calls return only when `filled` runs no more, so its
        // sender can go.
        unsafe {
            AudioQueueStop(self.queue, true);
            AudioQueueDispose(self.queue, true);
            drop(Box::from_raw(self.sender));
        }
    }
}

/// The device to record from, before anybody is asked for permission to.
fn device(name: &str) -> io::Result<AudioObjectID> {
    let found = if name.is_empty() {
        coreaudio::default(kAudioHardwarePropertyDefaultInputDevice)
    } else {
        coreaudio::find(name)
    };
    (found.filter(|&id| devices::records(id)))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no microphone {name:?}")))
}

fn allowed() -> io::Result<()> {
    let why = match permissions::microphone() {
        Microphone::Allowed => return Ok(()),
        Microphone::NotAsked => {
            permissions::ask_for_microphone();
            tr(
                "Allow the microphone in the window that macOS shows, then dictate again",
                "Разрешите микрофон в окне macOS и повторите диктовку",
            )
        }
        Microphone::Refused => tr(
            "macOS does not let kwisprx use the microphone. Allow it in System Settings → Privacy & Security → Microphone",
            "macOS не даёт kwisprx микрофон. Разрешите: Системные настройки → Конфиденциальность и безопасность → Микрофон",
        ),
    };
    Err(io::Error::new(io::ErrorKind::PermissionDenied, why))
}

impl Capture {
    /// Starts recording 16 kHz mono. `on_samples` runs on a reader thread; after
    /// the last sample `on_end` gets `true` if the source ended by itself.
    pub fn start(
        name: &str,
        mut on_samples: impl FnMut(Vec<f32>) + Send + 'static,
        on_end: impl FnOnce(bool) + Send + 'static,
    ) -> io::Result<Self> {
        let device = device(name)?;
        allowed()?;
        let name = name.to_owned();
        let (messages, inbox) = mpsc::channel();
        let sender = messages.clone();
        let (opened, result) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || {
                let stream = match Stream::open(&name, device, sender) {
                    Ok(stream) => stream,
                    Err(error) => {
                        let _ = opened.send(Err(error));
                        return;
                    }
                };
                let _ = opened.send(Ok(()));
                let failed = loop {
                    match inbox.recv_timeout(CHECK) {
                        Ok(Message::Samples(samples)) => on_samples(samples),
                        Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break false,
                        Err(RecvTimeoutError::Timeout) if stream.alive() => {}
                        Err(RecvTimeoutError::Timeout) => {
                            log::error!("the microphone is gone");
                            break true;
                        }
                    }
                };
                drop(stream);
                for message in inbox.try_iter() {
                    if let Message::Samples(samples) = message {
                        on_samples(samples);
                    }
                }
                on_end(failed);
            })?;
        match result.recv() {
            Ok(Ok(())) => Ok(Self {
                messages,
                thread: Some(thread),
            }),
            Ok(Err(error)) => Err(error),
            Err(_) => Err(io::Error::other("the audio thread ended")),
        }
    }

    pub fn stop(&mut self) {
        let _ = self.messages.send(Message::Stop);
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
