//! The ScreenCaptureKit stream and its delegate.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_core_graphics::CGMainDisplayID;
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_foundation::{NSArray, NSError};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCShareableContent, SCStream, SCStreamConfiguration,
    SCStreamDelegate, SCStreamOutput, SCStreamOutputType,
};

use crate::CaptureError;
use crate::sample::decode;
use crate::track::Track;

/// Longest wait for ScreenCaptureKit to answer a request.
const TIMEOUT: Duration = Duration::from_secs(15);
/// Rate requested for system audio. Core Audio mixes at this rate on Macs, so nothing is
/// resampled while recording.
const SYSTEM_RATE: isize = 48_000;
/// `SCStreamErrorUserStopped`: the user pressed "Stop" in the menu bar.
const USER_STOPPED: isize = -3817;

/// Something that ends a stream.
pub enum Event {
    /// The user ended capture from the menu bar.
    UserStopped,
    /// The stream broke; a new one may work.
    Interrupted(String),
    /// Audio cannot be read or saved; continuing is pointless.
    Failed(CaptureError),
}

/// Where the delegate sends audio.
#[derive(Clone)]
pub struct Tracks {
    /// Everything the Mac plays.
    pub system: Arc<Track>,
    /// The microphone, unless disabled.
    pub mic: Option<Arc<Track>>,
}

struct Ivars {
    tracks: Tracks,
    events: Sender<Event>,
}

thread_local! {
    /// Decode buffer, reused so that callbacks do not allocate.
    static SCRATCH: RefCell<Vec<i16>> = const { RefCell::new(Vec::new()) };
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and Delegate does not implement Drop.
    #[unsafe(super(NSObject))]
    #[name = "MeetCaptureDelegate"]
    #[ivars = Ivars]
    struct Delegate;

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the signature matches the protocol's.
    unsafe impl SCStreamOutput for Delegate {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn did_output(
            &self,
            _stream: &SCStream,
            sample: &CMSampleBuffer,
            kind: SCStreamOutputType,
        ) {
            self.receive(sample, kind);
        }
    }

    // SAFETY: the signature matches the protocol's.
    unsafe impl SCStreamDelegate for Delegate {
        #[unsafe(method(stream:didStopWithError:))]
        fn did_stop(&self, _stream: &SCStream, error: &NSError) {
            let event = if error.code() == USER_STOPPED {
                Event::UserStopped
            } else {
                Event::Interrupted(error.localizedDescription().to_string())
            };
            // Fails only once the recorder is gone, when nobody needs the event.
            let _ = self.ivars().events.send(event);
        }
    }
);

impl Delegate {
    fn new(ivars: Ivars) -> Retained<Self> {
        let this = Self::alloc().set_ivars(ivars);
        // SAFETY: NSObject's init takes no arguments and returns the object.
        unsafe { msg_send![super(this), init] }
    }

    fn receive(&self, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
        let tracks = &self.ivars().tracks;
        let track = match kind {
            SCStreamOutputType::Audio => &tracks.system,
            SCStreamOutputType::Microphone => match &tracks.mic {
                Some(mic) => mic,
                None => return,
            },
            _ => return,
        };
        let result = SCRATCH.with_borrow_mut(|samples| match decode(sample, samples) {
            Ok(Some(decoded)) => match track.push(decoded.time, decoded.rate, samples) {
                Ok(()) => Ok(()),
                Err(error) => Err(CaptureError::Audio(error)),
            },
            Ok(None) => Ok(()),
            Err(error) => Err(error),
        });
        if let Err(error) = result {
            let _ = self.ivars().events.send(Event::Failed(error));
        }
    }
}

/// A running stream. Capture ends when it is dropped.
pub struct Stream {
    stream: Retained<SCStream>,
    /// ScreenCaptureKit keeps only weak references to its delegate and outputs.
    _delegate: Retained<Delegate>,
}

impl Stream {
    /// Starts capturing into `tracks`.
    pub fn start(tracks: Tracks, events: Sender<Event>) -> Result<Self, CaptureError> {
        let display = match first_display() {
            Ok(display) => display,
            Err(error) => return Err(error),
        };
        let with_mic = tracks.mic.is_some();
        let delegate = Delegate::new(Ivars { tracks, events });
        // SAFETY: every argument below is valid for the call, and the delegate's methods may
        // run on any thread: they touch only atomics, mutexes and a channel.
        let stream = unsafe {
            let filter = SCContentFilter::initWithDisplay_excludingWindows(
                SCContentFilter::alloc(),
                &display,
                &NSArray::new(),
            );
            let stream = SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filter,
                &configuration(with_mic),
                Some(ProtocolObject::from_ref(&*delegate)),
            );
            let mut outputs = vec![(SCStreamOutputType::Audio, "meet.system")];
            if with_mic {
                outputs.push((SCStreamOutputType::Microphone, "meet.microphone"));
            }
            for (kind, label) in outputs {
                // One serial queue per track, so a slow write on one cannot delay the other.
                let queue = DispatchQueue::new(label, None);
                let output = ProtocolObject::from_ref(&*delegate);
                match stream.addStreamOutput_type_sampleHandlerQueue_error(
                    output,
                    kind,
                    Some(&queue),
                ) {
                    Ok(()) => {}
                    Err(error) => return Err(framework(&error)),
                }
            }
            stream
        };
        match wait(|done| unsafe { stream.startCaptureWithCompletionHandler(Some(done)) }) {
            Ok(()) => Ok(Self {
                stream,
                _delegate: delegate,
            }),
            Err(error) => Err(error),
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // Fails when the stream already stopped by itself, which is the goal anyway.
        if let Err(error) =
            wait(|done| unsafe { self.stream.stopCaptureWithCompletionHandler(Some(done)) })
        {
            tracing::debug!(%error, "Stopping the stream failed");
        }
    }
}

fn configuration(with_mic: bool) -> Retained<SCStreamConfiguration> {
    // SAFETY: plain property setters with values in their documented ranges.
    unsafe {
        let config = SCStreamConfiguration::new();
        config.setCapturesAudio(true);
        config.setSampleRate(SYSTEM_RATE);
        config.setChannelCount(1);
        config.setExcludesCurrentProcessAudio(true);
        config.setCaptureMicrophone(with_mic);
        // Video cannot be turned off, so make it as cheap as possible: tiny and rare.
        config.setWidth(2);
        config.setHeight(2);
        config.setMinimumFrameInterval(CMTime::new(60, 1));
        config.setShowsCursor(false);
        config
    }
}

fn first_display() -> Result<Retained<SCDisplay>, CaptureError> {
    // Connects this process to the window server. ScreenCaptureKit assumes that has
    // happened, and aborts a command-line program where it has not.
    let _ = CGMainDisplayID();
    let (sender, receiver) = mpsc::channel();
    let answered = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            // SAFETY: ScreenCaptureKit passes valid objects or null.
            let displays = match unsafe { (content.as_ref(), error.as_ref()) } {
                (Some(content), _) => Ok(unsafe { content.displays() }),
                (None, Some(error)) => Err(framework(error)),
                (None, None) => Err(CaptureError::NoDisplay),
            };
            let _ = sender.send(displays);
        },
    );
    // SAFETY: the block matches the expected signature and may run on any thread.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            true, true, &answered,
        );
    }
    match receive(&receiver) {
        Ok(displays) => match displays.firstObject() {
            Some(display) => Ok(display),
            None => Err(CaptureError::NoDisplay),
        },
        Err(error) => Err(error),
    }
}

/// Calls an asynchronous method and waits for its completion handler.
fn wait(call: impl FnOnce(&block2::DynBlock<dyn Fn(*mut NSError)>)) -> Result<(), CaptureError> {
    let (sender, receiver) = mpsc::channel();
    let done = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: ScreenCaptureKit passes a valid error or null.
        let result = match unsafe { error.as_ref() } {
            Some(error) => Err(framework(error)),
            None => Ok(()),
        };
        let _ = sender.send(result);
    });
    call(&done);
    receive(&receiver)
}

fn receive<T>(receiver: &Receiver<Result<T, CaptureError>>) -> Result<T, CaptureError> {
    match receiver.recv_timeout(TIMEOUT) {
        Ok(result) => result,
        Err(_) => Err(CaptureError::Timeout(TIMEOUT.as_secs())),
    }
}

fn framework(error: &NSError) -> CaptureError {
    CaptureError::Framework(format!(
        "{} ({})",
        error.localizedDescription(),
        error.code()
    ))
}
