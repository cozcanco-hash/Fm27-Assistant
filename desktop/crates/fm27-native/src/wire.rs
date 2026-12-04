use serde::{Deserialize, Serialize};
use serde_json::Value;
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::{
    io::{self, Read, Write},
    path::PathBuf,
    time::{Duration, Instant},
};

pub const MAX_FRAME: usize = 4 * 1024 * 1024 + 16 * 1024;

pub fn read_bounded(path: &std::path::Path, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take((limit + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "File exceeds limit",
        ));
    }
    Ok(bytes)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Descriptor {
    pub protocol: u32,
    pub session_id: String,
    pub token: String,
    pub socket: PathBuf,
    pub expected_executable: PathBuf,
    pub expected_build: String,
}

#[cfg(unix)]
fn transfer(
    stream: &mut UnixStream,
    buffer: &mut [u8],
    writing: bool,
    timeout: Duration,
) -> io::Result<()> {
    let deadline = Instant::now() + timeout;
    transfer_before(stream, buffer, writing, deadline)
}

#[cfg(unix)]
fn transfer_before(
    stream: &mut UnixStream,
    buffer: &mut [u8],
    writing: bool,
    deadline: Instant,
) -> io::Result<()> {
    stream.set_nonblocking(true)?;
    let mut done = 0;
    while done < buffer.len() {
        if Instant::now() >= deadline {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "Frame timeout"));
        }
        let result = if writing {
            stream.write(&buffer[done..])
        } else {
            stream.read(&mut buffer[done..])
        };
        match result {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Connection closed",
                ))
            }
            Ok(n) => done += n,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "Frame timeout"));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => return Err(e),
        }
    }
    if Instant::now() >= deadline {
        return Err(io::Error::new(io::ErrorKind::TimedOut, "Frame timeout"));
    }
    Ok(())
}

#[cfg(unix)]
pub fn send(stream: &mut UnixStream, value: &Value) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(value)?;
    if bytes.len() > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Frame exceeds limit",
        ));
    }
    let mut header = (bytes.len() as u32).to_le_bytes();
    transfer(stream, &mut header, true, Duration::from_secs(10))?;
    transfer(stream, &mut bytes, true, Duration::from_secs(10))
}

#[cfg(unix)]
// The diagnostic host uses bounded replies; the native library uses idle reads.
#[allow(dead_code)]
pub fn receive(stream: &mut UnixStream, timeout: Duration) -> io::Result<Value> {
    let mut header = [0u8; 4];
    transfer(stream, &mut header, false, timeout)?;
    receive_body_before(stream, header, Instant::now() + Duration::from_secs(10))
}

/// A healthy idle peer has no frame deadline. After its first byte arrives,
/// bound the remaining header and body with one shared deadline. Blocking on
/// the idle byte avoids a polling loop and wakes immediately on peer EOF.
#[cfg(unix)]
#[allow(dead_code)] // This shared module is also compiled by the diagnostic host.
pub fn receive_idle(stream: &mut UnixStream) -> io::Result<Value> {
    receive_idle_frame(stream, Duration::from_secs(10))
}

#[cfg(unix)]
#[allow(dead_code)] // Used by the native-library entry point above and its tests.
fn receive_idle_frame(stream: &mut UnixStream, frame_timeout: Duration) -> io::Result<Value> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(None)?;
    let mut header = [0u8; 4];
    stream.read_exact(&mut header[..1])?;
    let deadline = Instant::now() + frame_timeout;
    transfer_before(stream, &mut header[1..], false, deadline)?;
    receive_body_before(stream, header, deadline)
}

#[cfg(unix)]
fn receive_body_before(
    stream: &mut UnixStream,
    header: [u8; 4],
    deadline: Instant,
) -> io::Result<Value> {
    let length = u32::from_le_bytes(header) as usize;
    if length == 0 || length > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid frame length",
        ));
    }
    let mut bytes = vec![0; length];
    transfer_before(stream, &mut bytes, false, deadline)?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub fn authorized(given: &str, expected: &str) -> bool {
    given.len() == expected.len()
        && given
            .bytes()
            .zip(expected.bytes())
            .fold(0u8, |d, (a, b)| d | (a ^ b))
            == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_wrong_credentials() {
        assert!(authorized("abcd", "abcd"));
        assert!(!authorized("abce", "abcd"));
        assert!(!authorized("abc", "abcd"));
    }

    #[cfg(unix)]
    #[test]
    fn bounded_receive_still_decodes_a_frame_and_rejects_a_stalled_peer() {
        let (mut reader, mut writer) = UnixStream::pair().unwrap();
        send(&mut writer, &serde_json::json!({"id":7})).unwrap();
        assert_eq!(
            receive(&mut reader, Duration::from_secs(1)).unwrap()["id"],
            7
        );
        assert_eq!(
            receive(&mut reader, Duration::from_millis(10))
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        );
    }

    #[cfg(unix)]
    #[test]
    fn idle_receive_waits_past_a_previous_timeout_then_accepts_one_frame() {
        let (mut reader, mut writer) = UnixStream::pair().unwrap();
        reader
            .set_read_timeout(Some(Duration::from_millis(5)))
            .unwrap();
        let worker = std::thread::spawn(move || receive_idle(&mut reader).unwrap());
        std::thread::sleep(Duration::from_millis(25));
        send(
            &mut writer,
            &serde_json::json!({"method":"capture","id":17}),
        )
        .unwrap();
        assert_eq!(worker.join().unwrap()["id"], 17);
    }

    #[cfg(unix)]
    #[test]
    fn idle_receive_wakes_on_peer_close_and_bounds_partial_headers_and_bodies() {
        let (mut reader, writer) = UnixStream::pair().unwrap();
        drop(writer);
        // A closed peer can fail during socket setup or the read; either
        // outcome must terminate the wait.
        assert!(receive_idle(&mut reader).is_err());
        for bytes in [vec![8], vec![8, 0, 0, 0, b'{']] {
            let (mut reader, mut writer) = UnixStream::pair().unwrap();
            writer.write_all(&bytes).unwrap();
            assert_eq!(
                receive_idle_frame(&mut reader, Duration::from_millis(15))
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::TimedOut
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn idle_receive_rejects_invalid_lengths_before_allocating_a_body() {
        for length in [0, MAX_FRAME as u32 + 1] {
            let (mut reader, mut writer) = UnixStream::pair().unwrap();
            writer.write_all(&length.to_le_bytes()).unwrap();
            assert_eq!(
                receive_idle(&mut reader).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
    }
}
