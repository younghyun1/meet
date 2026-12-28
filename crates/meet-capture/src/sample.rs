//! Reads audio out of Core Media sample buffers.

use std::ptr::{self, NonNull};

use objc2_core_audio_types::{
    AudioBuffer, AudioBufferList, kAudioFormatFlagIsFloat, kAudioFormatLinearPCM,
};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{CMAudioFormatDescriptionGetStreamBasicDescription, CMSampleBuffer};

use crate::CaptureError;
use crate::convert::{Encoding, mix_to_mono};

/// Most buffers accepted per sample: planar audio of up to eight channels.
const MAX_BUFFERS: usize = 8;

/// `AudioBufferList` ends in a variable-length array; this reserves room for its tail.
#[repr(C)]
struct BufferList {
    head: AudioBufferList,
    tail: [AudioBuffer; MAX_BUFFERS - 1],
}

/// Start time in seconds and rate of a decoded buffer.
pub struct Decoded {
    /// Presentation time on the host clock.
    pub time: f64,
    /// Samples per second.
    pub rate: u32,
}

/// Decodes `sample` into `out` as mono. Returns `None` for a buffer without audio, and an
/// error for audio that cannot be read, which must not pass for silence.
pub fn decode(
    sample: &CMSampleBuffer,
    out: &mut Vec<i16>,
) -> Result<Option<Decoded>, CaptureError> {
    // SAFETY: `sample` is a valid buffer for the duration of this call, and the returned
    // description pointer lives as long as `description`, which is held below.
    let Some(description) = (unsafe { sample.format_description() }) else {
        return Ok(None);
    };
    let Some(format) =
        (unsafe { CMAudioFormatDescriptionGetStreamBasicDescription(&description).as_ref() })
    else {
        return Ok(None);
    };
    if format.mFormatID != kAudioFormatLinearPCM || !(1.0..=768_000.0).contains(&format.mSampleRate)
    {
        return Err(CaptureError::UnsupportedFormat);
    }
    let is_float = format.mFormatFlags & kAudioFormatFlagIsFloat != 0;
    let encoding = match (is_float, format.mBitsPerChannel) {
        (true, 32) => Encoding::Float32,
        (false, 16) => Encoding::Int16,
        (false, 32) => Encoding::Int32,
        _ => return Err(CaptureError::UnsupportedFormat),
    };

    let empty = AudioBuffer {
        mNumberChannels: 0,
        mDataByteSize: 0,
        mData: ptr::null_mut(),
    };
    let mut list = BufferList {
        head: AudioBufferList {
            mNumberBuffers: 0,
            mBuffers: [empty],
        },
        tail: [empty; MAX_BUFFERS - 1],
    };
    // Core Media rejects any size but the exact one, even a larger one, so ask for it first.
    let mut size = 0;
    // SAFETY: with a null list, this only writes the required size.
    let status = unsafe {
        sample.audio_buffer_list_with_retained_block_buffer(
            &mut size,
            ptr::null_mut(),
            0,
            None,
            None,
            0,
            ptr::null_mut(),
        )
    };
    if status != 0 {
        return Err(CaptureError::Unreadable(status));
    }
    if size > size_of::<BufferList>() {
        return Err(CaptureError::UnsupportedFormat);
    }
    let mut block = ptr::null_mut();
    // SAFETY: `list` has room for `size` bytes, checked above, and is laid out like a buffer
    // list of `MAX_BUFFERS` entries. On success `block` receives a +1 reference.
    let status = unsafe {
        sample.audio_buffer_list_with_retained_block_buffer(
            ptr::null_mut(),
            (&raw mut list).cast(),
            size,
            None,
            None,
            0,
            &mut block,
        )
    };
    // SAFETY: Core Media returned this reference retained; it keeps the audio data alive
    // until the end of this function.
    let _block = NonNull::new(block).map(|block| unsafe { CFRetained::from_raw(block) });
    if status != 0 {
        return Err(CaptureError::Unreadable(status));
    }

    let count = (list.head.mNumberBuffers as usize).min(MAX_BUFFERS);
    let mut buffers: [(&[u8], usize); MAX_BUFFERS] = [(&[], 1); MAX_BUFFERS];
    let entries = list.head.mBuffers.iter().chain(&list.tail).take(count);
    for (slot, buffer) in buffers.iter_mut().zip(entries) {
        if !buffer.mData.is_null() {
            // SAFETY: Core Media guarantees `mDataByteSize` readable bytes at `mData`.
            let data = unsafe {
                std::slice::from_raw_parts(buffer.mData.cast::<u8>(), buffer.mDataByteSize as usize)
            };
            *slot = (data, buffer.mNumberChannels as usize);
        }
    }
    mix_to_mono(encoding, &buffers[..count], out);
    // SAFETY: `sample` is valid; a missing timestamp converts to NaN, rejected here.
    let time = unsafe { sample.presentation_time_stamp().seconds() };
    if out.is_empty() || !time.is_finite() {
        return Ok(None);
    }
    Ok(Some(Decoded {
        time,
        rate: format.mSampleRate as u32,
    }))
}
