//! The framing of the channel between OTTY and the plugin process: each
//! message is a 4-byte length, big-endian, then that many bytes of JSON.

use std::io::{self, Read, Write};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// The largest message either side reads: a `.wasm` of 20 MiB in base64
/// and the rest of its load, with room to spare. A longer length means
/// the stream is broken, and nothing that long is read into memory.
pub const MAX_FRAME: u32 = 64 * 1024 * 1024;

/// Why a message could not be written or read.
#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    /// The pipe failed or closed in the middle of a message.
    #[error("the channel failed: {0}")]
    Io(#[from] io::Error),
    /// A length past [`MAX_FRAME`].
    #[error("a message of {0} bytes is longer than any OTTY sends")]
    TooLong(u32),
    /// The bytes are not the JSON of the message.
    #[error("a message is not one OTTY knows: {0}")]
    Json(#[from] serde_json::Error),
}

/// Writes `message` as one frame and flushes it.
///
/// ```
/// use otty_plugin_process::frame::{read_frame, write_frame};
///
/// let mut channel = Vec::new();
/// write_frame(&mut channel, &"hello").expect("written");
///
/// assert_eq!(&channel[..4], &[0, 0, 0, 7]);
/// let read: Option<String> =
///     read_frame(&mut channel.as_slice()).expect("read");
/// assert_eq!(read.as_deref(), Some("hello"));
/// ```
pub fn write_frame<T: Serialize>(
    writer: &mut impl Write,
    message: &T,
) -> Result<(), FrameError> {
    let json = serde_json::to_vec(message)?;
    let length = u32::try_from(json.len())
        .ok()
        .filter(|length| *length <= MAX_FRAME)
        .ok_or(FrameError::TooLong(u32::MAX))?;

    writer.write_all(&length.to_be_bytes())?;
    writer.write_all(&json)?;
    writer.flush()?;

    Ok(())
}

/// Reads the next frame as a `T`; `None` when the channel closed before
/// a new frame began, as when the other side ended.
pub fn read_frame<T: DeserializeOwned>(
    reader: &mut impl Read,
) -> Result<Option<T>, FrameError> {
    let mut length = [0_u8; 4];
    if !read_start(reader, &mut length)? {
        return Ok(None);
    }

    let length = u32::from_be_bytes(length);
    if length > MAX_FRAME {
        return Err(FrameError::TooLong(length));
    }

    let mut json = vec![0_u8; length as usize];
    reader.read_exact(&mut json)?;

    Ok(Some(serde_json::from_slice(&json)?))
}

/// Fills `length` from `reader`: false when the channel closed before its
/// first byte, an error when it closed after it.
fn read_start(
    reader: &mut impl Read,
    length: &mut [u8; 4],
) -> Result<bool, FrameError> {
    let mut filled = 0;

    while filled < length.len() {
        match reader.read(&mut length[filled..]) {
            Ok(0) if filled == 0 => return Ok(false),
            Ok(0) => {
                return Err(FrameError::Io(
                    io::ErrorKind::UnexpectedEof.into(),
                ));
            },
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {},
            Err(error) => return Err(error.into()),
        }
    }

    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_follow_each_other_and_the_end_is_none() {
        let mut channel = Vec::new();
        write_frame(&mut channel, &vec![1_u8, 2, 3]).expect("written");
        write_frame(&mut channel, &String::from("two")).expect("written");
        let mut reader = channel.as_slice();

        let first: Option<Vec<u8>> = read_frame(&mut reader).expect("first");
        let second: Option<String> = read_frame(&mut reader).expect("second");
        let end: Option<String> = read_frame(&mut reader).expect("the end");

        assert_eq!(first, Some(vec![1, 2, 3]));
        assert_eq!(second.as_deref(), Some("two"));
        assert_eq!(end, None);
    }

    #[test]
    fn the_length_is_four_bytes_big_endian() {
        let mut channel = Vec::new();

        write_frame(&mut channel, &"x".repeat(300)).expect("written");

        assert_eq!(&channel[..4], &302_u32.to_be_bytes());
        assert_eq!(channel.len(), 4 + 302);
    }

    #[test]
    fn a_frame_cut_in_its_middle_is_an_error() {
        let mut channel = Vec::new();
        write_frame(&mut channel, &"hello").expect("written");
        let cut = &channel[..6];

        let read: Result<Option<String>, FrameError> =
            read_frame(&mut &cut[..]);
        let cut_length: Result<Option<String>, FrameError> =
            read_frame(&mut &channel[..2]);

        assert!(matches!(read, Err(FrameError::Io(_))), "{read:?}");
        assert!(matches!(cut_length, Err(FrameError::Io(_))));
    }

    /// A broken stream never makes the reader take gigabytes.
    #[test]
    fn a_length_past_the_limit_is_refused_before_it_is_read() {
        let channel = (MAX_FRAME + 1).to_be_bytes();

        let read: Result<Option<String>, FrameError> =
            read_frame(&mut channel.as_slice());

        assert!(
            matches!(read, Err(FrameError::TooLong(length)) if length == MAX_FRAME + 1)
        );
    }

    #[test]
    fn bytes_that_are_not_the_message_are_an_error() {
        let mut channel = 5_u32.to_be_bytes().to_vec();
        channel.extend(b"nope!");

        let read: Result<Option<String>, FrameError> =
            read_frame(&mut channel.as_slice());

        assert!(matches!(read, Err(FrameError::Json(_))));
    }
}
