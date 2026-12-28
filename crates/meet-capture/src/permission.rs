//! macOS privacy permissions, checked up front because ScreenCaptureKit's own failures are
//! vague and a missing microphone grant yields silence rather than an error.

use std::sync::mpsc;

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};

use crate::CaptureError;

/// Asks for whatever is missing. macOS attributes the grant to the terminal application.
pub fn ensure(mic: bool) -> Result<(), CaptureError> {
    if !CGPreflightScreenCaptureAccess() && !CGRequestScreenCaptureAccess() {
        return Err(CaptureError::ScreenPermission);
    }
    if !mic || microphone_granted() {
        Ok(())
    } else {
        Err(CaptureError::MicrophonePermission)
    }
}

fn microphone_granted() -> bool {
    // SAFETY: reading an immutable framework constant.
    let Some(audio) = (unsafe { AVMediaTypeAudio }) else {
        return false;
    };
    // SAFETY: `audio` is one of the two media types this method accepts.
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) } {
        AVAuthorizationStatus::Authorized => true,
        AVAuthorizationStatus::NotDetermined => {
            let (sender, receiver) = mpsc::channel();
            let answered = RcBlock::new(move |granted: Bool| {
                // The receiver waits below, so a failed send cannot happen in practice.
                let _ = sender.send(granted.as_bool());
            });
            // SAFETY: as above; the block only sends on a channel and may run on any thread.
            unsafe {
                AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &answered)
            };
            matches!(receiver.recv(), Ok(true))
        }
        _ => false,
    }
}
