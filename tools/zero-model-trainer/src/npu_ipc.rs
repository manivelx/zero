//! Versioned, bounded Unix-domain IPC between ZERO's portable command loop
//! and the isolated Phoenix NPU worker. Only final NPU-selected class IDs cross
//! back to the assistant process.

use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use zero_iree_runtime::{unix_current_uid, unix_parent_pid, unix_peer_credentials};
use zero_npu_contract::{ClassId, NpuModelRunner};

const MAGIC: [u8; 4] = *b"ZNPU";
const VERSION: u16 = 1;
const MSG_HELLO: u16 = 1;
const MSG_HELLO_ACK: u16 = 2;
const MSG_INFER: u16 = 3;
const MSG_INFER_RESULT: u16 = 4;
const HEADER_SIZE: usize = 12;
pub const MAX_FEATURES: usize = 4_096;
const MAX_PAYLOAD: usize = 12 + MAX_FEATURES * 4;
const STARTUP_TIMEOUT: Duration = Duration::from_secs(30);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const PEER_TIMEOUT: Duration = Duration::from_secs(5);

fn set_peer_timeouts(stream: &UnixStream, timeout: Duration) -> Result<(), String> {
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|error| format!("cannot set NPU worker read timeout: {error}"))?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|error| format!("cannot set NPU worker write timeout: {error}"))?;
    Ok(())
}

fn verify_peer(stream: &UnixStream, expected_pid: i32) -> Result<(), String> {
    let credentials = unix_peer_credentials(stream)
        .map_err(|error| format!("cannot verify IPC peer: {error}"))?;
    let expected_uid = unix_current_uid();
    if credentials.uid != expected_uid || credentials.pid != expected_pid {
        return Err(format!(
            "IPC peer rejected: expected pid/uid {expected_pid}/{expected_uid}, received {}/{}",
            credentials.pid, credentials.uid
        ));
    }
    Ok(())
}

fn write_frame(stream: &mut UnixStream, kind: u16, payload: &[u8]) -> io::Result<()> {
    if payload.len() > MAX_PAYLOAD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "IPC payload exceeds the protocol limit",
        ));
    }
    let mut header = [0_u8; HEADER_SIZE];
    header[..4].copy_from_slice(&MAGIC);
    header[4..6].copy_from_slice(&VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&kind.to_le_bytes());
    header[8..12].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    stream.write_all(&header)?;
    stream.write_all(payload)?;
    stream.flush()
}

fn read_frame(stream: &mut UnixStream) -> io::Result<(u16, Vec<u8>)> {
    read_frame_or_eof(stream)?.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "IPC peer closed before sending a frame",
        )
    })
}

fn read_frame_or_eof(stream: &mut UnixStream) -> io::Result<Option<(u16, Vec<u8>)>> {
    let mut header = [0_u8; HEADER_SIZE];
    loop {
        match stream.read(&mut header[..1]) {
            Ok(0) => return Ok(None),
            Ok(1) => break,
            Ok(_) => unreachable!("one-byte read cannot return more than one byte"),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            // The worker is persistent while the assistant waits for the next
            // push-to-talk trigger. An idle timeout is not a protocol failure;
            // once a frame starts, the remaining header and payload stay
            // bounded by the peer timeout.
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                continue
            }
            Err(error) => return Err(error),
        }
    }
    stream.read_exact(&mut header[1..])?;
    if header[..4] != MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "IPC message magic is invalid",
        ));
    }
    let version = u16::from_le_bytes([header[4], header[5]]);
    if version != VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported IPC protocol version {version}"),
        ));
    }
    let kind = u16::from_le_bytes([header[6], header[7]]);
    let length = u32::from_le_bytes([header[8], header[9], header[10], header[11]]) as usize;
    if length > MAX_PAYLOAD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "IPC payload length exceeds the protocol limit",
        ));
    }
    let mut payload = vec![0_u8; length];
    stream.read_exact(&mut payload)?;
    Ok(Some((kind, payload)))
}

fn read_exact_until(
    stream: &mut UnixStream,
    mut buffer: &mut [u8],
    deadline: Instant,
) -> io::Result<()> {
    while !buffer.is_empty() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "IPC request deadline expired",
            ));
        }
        stream.set_read_timeout(Some(remaining))?;
        match stream.read(buffer) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "IPC peer closed during a frame",
                ));
            }
            Ok(count) => buffer = &mut buffer[count..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn write_all_until(
    stream: &mut UnixStream,
    mut buffer: &[u8],
    deadline: Instant,
) -> io::Result<()> {
    while !buffer.is_empty() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "IPC request deadline expired",
            ));
        }
        stream.set_write_timeout(Some(remaining))?;
        match stream.write(buffer) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "IPC peer accepted no frame bytes",
                ));
            }
            Ok(count) => buffer = &buffer[count..],
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn write_frame_until(
    stream: &mut UnixStream,
    kind: u16,
    payload: &[u8],
    deadline: Instant,
) -> io::Result<()> {
    if payload.len() > MAX_PAYLOAD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "IPC payload exceeds the protocol limit",
        ));
    }
    let mut header = [0_u8; HEADER_SIZE];
    header[..4].copy_from_slice(&MAGIC);
    header[4..6].copy_from_slice(&VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&kind.to_le_bytes());
    header[8..12].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    write_all_until(stream, &header, deadline)?;
    write_all_until(stream, payload, deadline)?;
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "IPC request deadline expired",
        ));
    }
    stream.set_write_timeout(Some(remaining))?;
    stream.flush()
}

fn read_frame_until(stream: &mut UnixStream, deadline: Instant) -> io::Result<(u16, Vec<u8>)> {
    let mut header = [0_u8; HEADER_SIZE];
    read_exact_until(stream, &mut header, deadline)?;
    if header[..4] != MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "IPC message magic is invalid",
        ));
    }
    let version = u16::from_le_bytes([header[4], header[5]]);
    if version != VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported IPC protocol version {version}"),
        ));
    }
    let kind = u16::from_le_bytes([header[6], header[7]]);
    let length = u32::from_le_bytes([header[8], header[9], header[10], header[11]]) as usize;
    if length > MAX_PAYLOAD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "IPC payload length exceeds the protocol limit",
        ));
    }
    let mut payload = vec![0_u8; length];
    read_exact_until(stream, &mut payload, deadline)?;
    Ok((kind, payload))
}

pub struct NpuWorkerClient {
    child: Child,
    stream: UnixStream,
    socket_dir: PathBuf,
    request_id: u64,
    input_features: usize,
    class_count: u16,
}

impl NpuWorkerClient {
    pub fn spawn(
        worker_executable: &Path,
        vmfb: &Path,
        normalization: &Path,
        entry_point: &str,
        input_features: usize,
        class_count: u16,
        expected_artifact_hashes: Option<(&str, &str)>,
    ) -> Result<Self, String> {
        if input_features == 0 || input_features > MAX_FEATURES || class_count == 0 {
            return Err("invalid NPU worker model dimensions".into());
        }
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| format!("system clock error: {error}"))?
            .as_nanos();
        let socket_dir =
            std::env::temp_dir().join(format!("zero-npu-{}-{nonce}", std::process::id()));
        let mut socket_dir_builder = fs::DirBuilder::new();
        socket_dir_builder
            .mode(0o700)
            .create(&socket_dir)
            .map_err(|error| format!("cannot create private NPU socket directory: {error}"))?;
        let socket_path = socket_dir.join("worker.sock");

        let mut command = Command::new(worker_executable);
        command
            .arg("--socket")
            .arg(&socket_path)
            .arg("--vmfb")
            .arg(vmfb)
            .arg("--normalization")
            .arg(normalization)
            .arg("--entry-point")
            .arg(entry_point)
            .arg("--input-features")
            .arg(input_features.to_string())
            .arg("--class-count")
            .arg(class_count.to_string());
        if let Some((vmfb_sha256, normalization_sha256)) = expected_artifact_hashes {
            command
                .arg("--vmfb-sha256")
                .arg(vmfb_sha256)
                .arg("--normalization-sha256")
                .arg(normalization_sha256);
        }
        let mut child = match command
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                let _ = fs::remove_dir_all(&socket_dir);
                return Err(format!("cannot start Rust NPU worker: {error}"));
            }
        };

        let deadline = Instant::now() + STARTUP_TIMEOUT;
        let mut stream = loop {
            match UnixStream::connect(&socket_path) {
                Ok(stream) => break stream,
                Err(error) if Instant::now() < deadline => {
                    match child.try_wait() {
                        Ok(Some(status)) => {
                            let _ = fs::remove_dir_all(&socket_dir);
                            return Err(format!("NPU worker exited before connecting: {status}"));
                        }
                        Ok(None) => {}
                        Err(wait_error) => {
                            let _ = child.kill();
                            let _ = child.wait();
                            let _ = fs::remove_dir_all(&socket_dir);
                            return Err(format!("cannot inspect NPU worker: {wait_error}"));
                        }
                    }
                    let _ = error;
                    thread::sleep(Duration::from_millis(25));
                }
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = fs::remove_dir_all(&socket_dir);
                    return Err(format!("NPU worker did not create its socket: {error}"));
                }
            }
        };

        if let Err(error) = stream.set_read_timeout(Some(REQUEST_TIMEOUT)) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_dir_all(&socket_dir);
            return Err(format!("cannot set NPU IPC read timeout: {error}"));
        }
        if let Err(error) = stream.set_write_timeout(Some(REQUEST_TIMEOUT)) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_dir_all(&socket_dir);
            return Err(format!("cannot set NPU IPC write timeout: {error}"));
        }
        if let Err(error) = verify_peer(&stream, child.id() as i32) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_dir_all(&socket_dir);
            return Err(error);
        }

        let mut hello = Vec::with_capacity(8);
        hello.extend_from_slice(&(input_features as u32).to_le_bytes());
        hello.extend_from_slice(&class_count.to_le_bytes());
        hello.extend_from_slice(&0_u16.to_le_bytes());
        if let Err(error) = write_frame(&mut stream, MSG_HELLO, &hello) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_dir_all(&socket_dir);
            return Err(format!("NPU worker handshake write failed: {error}"));
        }
        let (kind, response) = match read_frame(&mut stream) {
            Ok(response) => response,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_dir_all(&socket_dir);
                return Err(format!("NPU worker handshake read failed: {error}"));
            }
        };
        if kind != MSG_HELLO_ACK
            || response.len() != 8
            || u16::from_le_bytes([response[0], response[1]]) != 0
            || u16::from_le_bytes([response[2], response[3]]) != 1
            || u16::from_le_bytes([response[4], response[5]]) as usize != input_features
            || u16::from_le_bytes([response[6], response[7]]) != class_count
        {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_dir_all(&socket_dir);
            return Err("NPU worker rejected the model contract handshake".into());
        }

        Ok(Self {
            child,
            stream,
            socket_dir,
            request_id: 0,
            input_features,
            class_count,
        })
    }

    pub fn infer(&mut self, features: &[f32]) -> Result<ClassId, String> {
        if features.len() != self.input_features || features.iter().any(|value| !value.is_finite())
        {
            return Err("NPU worker received an invalid feature vector".into());
        }
        self.request_id = self.request_id.wrapping_add(1);
        let mut payload = Vec::with_capacity(12 + features.len() * 4);
        payload.extend_from_slice(&self.request_id.to_le_bytes());
        payload.extend_from_slice(&(features.len() as u32).to_le_bytes());
        for value in features {
            payload.extend_from_slice(&value.to_le_bytes());
        }

        let deadline = Instant::now() + REQUEST_TIMEOUT;
        if let Err(error) = write_frame_until(&mut self.stream, MSG_INFER, &payload, deadline) {
            self.terminate();
            return Err(format!(
                "NPU worker request failed; worker stopped: {error}"
            ));
        }
        let (kind, response) = match read_frame_until(&mut self.stream, deadline) {
            Ok(response) => response,
            Err(error) => {
                self.terminate();
                return Err(format!("NPU inference timed out or worker failed: {error}"));
            }
        };
        if kind != MSG_INFER_RESULT || response.len() != 12 {
            self.terminate();
            return Err("NPU worker returned an invalid inference response".into());
        }
        let request_id = u64::from_le_bytes(response[0..8].try_into().unwrap());
        let status = u16::from_le_bytes([response[8], response[9]]);
        let class_id = u16::from_le_bytes([response[10], response[11]]);
        if request_id != self.request_id || status != 0 || class_id >= self.class_count {
            self.terminate();
            return Err("NPU worker inference failed or returned an invalid class ID".into());
        }
        Ok(ClassId(class_id))
    }

    fn terminate(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for NpuWorkerClient {
    fn drop(&mut self) {
        self.terminate();
        let _ = fs::remove_dir_all(&self.socket_dir);
    }
}

pub fn serve_worker<R: NpuModelRunner>(
    socket_path: &Path,
    runner: R,
    input_features: usize,
    class_count: u16,
) -> Result<(), String> {
    serve_worker_with_expected_parent(
        socket_path,
        runner,
        input_features,
        class_count,
        unix_parent_pid(),
    )
}

fn serve_worker_with_expected_parent<R: NpuModelRunner>(
    socket_path: &Path,
    mut runner: R,
    input_features: usize,
    class_count: u16,
    expected_parent: i32,
) -> Result<(), String> {
    if input_features == 0 || input_features > MAX_FEATURES || class_count == 0 {
        return Err("invalid NPU worker model dimensions".into());
    }
    let identity = runner
        .identity()
        .map_err(|error| format!("NPU worker identity query failed: {error}"))?;
    identity
        .validate_phoenix_xdna1()
        .map_err(|error| format!("NPU worker identity rejected: {error}"))?;

    let listener = UnixListener::bind(socket_path)
        .map_err(|error| format!("cannot bind NPU worker socket: {error}"))?;
    fs::set_permissions(socket_path, fs::Permissions::from_mode(0o600))
        .map_err(|error| format!("cannot secure NPU worker socket: {error}"))?;
    let (mut stream, _) = listener
        .accept()
        .map_err(|error| format!("NPU worker accept failed: {error}"))?;
    verify_peer(&stream, expected_parent)?;
    set_peer_timeouts(&stream, PEER_TIMEOUT)?;

    let (kind, hello) = read_frame(&mut stream)
        .map_err(|error| format!("invalid NPU worker handshake: {error}"))?;
    if kind != MSG_HELLO || hello.len() != 8 {
        return Err("invalid NPU worker handshake message".into());
    }
    let requested_features = u32::from_le_bytes([hello[0], hello[1], hello[2], hello[3]]) as usize;
    let requested_classes = u16::from_le_bytes([hello[4], hello[5]]);
    let status = if requested_features == input_features && requested_classes == class_count {
        0_u16
    } else {
        1_u16
    };
    let mut ack = Vec::with_capacity(8);
    ack.extend_from_slice(&status.to_le_bytes());
    ack.extend_from_slice(&1_u16.to_le_bytes()); // Phoenix XDNA1 target code
    ack.extend_from_slice(&(input_features as u16).to_le_bytes());
    ack.extend_from_slice(&class_count.to_le_bytes());
    write_frame(&mut stream, MSG_HELLO_ACK, &ack)
        .map_err(|error| format!("NPU worker handshake response failed: {error}"))?;
    if status != 0 {
        return Err("assistant and NPU worker model dimensions differ".into());
    }

    loop {
        let (kind, request) = match read_frame_or_eof(&mut stream) {
            Ok(Some(frame)) => frame,
            Ok(None) => return Ok(()),
            Err(error) => return Err(format!("NPU worker protocol read failed: {error}")),
        };
        if kind != MSG_INFER || request.len() != 12 + input_features * 4 {
            return Err("NPU worker received a malformed inference request".into());
        }
        let request_id = u64::from_le_bytes(request[0..8].try_into().unwrap());
        let feature_count =
            u32::from_le_bytes([request[8], request[9], request[10], request[11]]) as usize;
        if feature_count != input_features {
            return Err("NPU worker feature count mismatch".into());
        }
        let mut features = Vec::with_capacity(input_features);
        for bytes in request[12..].chunks_exact(4) {
            features.push(f32::from_le_bytes(bytes.try_into().unwrap()));
        }
        if features.iter().any(|value| !value.is_finite()) {
            return Err("NPU worker rejected non-finite features".into());
        }
        let result = runner.run_model(&features);
        let (status, class_id) = match result {
            Ok(class_id) if class_id.0 < class_count => (0_u16, class_id.0),
            Ok(_) => (1_u16, 0_u16),
            Err(error) => {
                let mut response = Vec::with_capacity(12);
                response.extend_from_slice(&request_id.to_le_bytes());
                response.extend_from_slice(&1_u16.to_le_bytes());
                response.extend_from_slice(&0_u16.to_le_bytes());
                let _ = write_frame(&mut stream, MSG_INFER_RESULT, &response);
                return Err(format!("Phoenix NPU inference failed: {error}"));
            }
        };
        let mut response = Vec::with_capacity(12);
        response.extend_from_slice(&request_id.to_le_bytes());
        response.extend_from_slice(&status.to_le_bytes());
        response.extend_from_slice(&class_id.to_le_bytes());
        write_frame(&mut stream, MSG_INFER_RESULT, &response)
            .map_err(|error| format!("NPU worker response write failed: {error}"))?;
        if status != 0 {
            return Err("Phoenix NPU returned a class ID outside the model contract".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        read_frame, read_frame_or_eof, read_frame_until, serve_worker_with_expected_parent,
        set_peer_timeouts, verify_peer, write_frame, MSG_HELLO, MSG_HELLO_ACK, MSG_INFER,
        MSG_INFER_RESULT, VERSION,
    };
    use std::io::{self, Write};
    use std::os::unix::net::UnixStream;
    use std::thread;
    use std::time::{Duration, Instant};
    use zero_npu_contract::{BackendError, ClassId, DeviceIdentity, NpuModelRunner};

    #[test]
    fn worker_peer_stream_has_bounded_read_and_write_timeouts() {
        let (mut left, _right) = UnixStream::pair().unwrap();
        set_peer_timeouts(&left, Duration::from_millis(20)).unwrap();
        assert_eq!(
            left.read_timeout().unwrap(),
            Some(Duration::from_millis(20))
        );
        assert_eq!(
            left.write_timeout().unwrap(),
            Some(Duration::from_millis(20))
        );
        let mut byte = [0_u8; 1];
        let started = Instant::now();
        let error = std::io::Read::read(&mut left, &mut byte).unwrap_err();
        assert!(
            matches!(
                error.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ),
            "unexpected timeout error: {error}"
        );
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn worker_remains_alive_when_idle_longer_than_peer_read_timeout() {
        let (mut writer, mut reader) = UnixStream::pair().unwrap();
        reader
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        let sender = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            write_frame(&mut writer, MSG_INFER, &[1, 2, 3, 4]).unwrap();
        });

        let (kind, payload) = read_frame_or_eof(&mut reader).unwrap().unwrap();
        sender.join().unwrap();
        assert_eq!(kind, MSG_INFER);
        assert_eq!(payload, [1, 2, 3, 4]);
    }

    #[test]
    fn versioned_frame_round_trips_with_bounded_payload() {
        let (mut left, mut right) = UnixStream::pair().unwrap();
        let writer =
            thread::spawn(move || write_frame(&mut left, MSG_INFER, &[1, 2, 3, 4]).unwrap());
        let (kind, payload) = read_frame(&mut right).unwrap();
        writer.join().unwrap();
        assert_eq!(kind, MSG_INFER);
        assert_eq!(payload, [1, 2, 3, 4]);
        assert_eq!(VERSION, 1);
    }

    #[test]
    fn validates_unix_peer_credentials() {
        let (left, _right) = UnixStream::pair().unwrap();
        verify_peer(&left, std::process::id() as i32).unwrap();
        assert!(verify_peer(&left, -1).is_err());
    }

    #[test]
    fn rejects_oversized_ipc_payloads() {
        let (mut left, _right) = UnixStream::pair().unwrap();
        let mut payload = Vec::new();
        payload.resize(super::MAX_PAYLOAD + 1, 0_u8);
        assert!(write_frame(&mut left, MSG_INFER, &payload).is_err());
    }

    struct FakeRunner;

    impl NpuModelRunner for FakeRunner {
        fn identity(&self) -> Result<DeviceIdentity, BackendError> {
            Ok(DeviceIdentity {
                vendor_id: 0x1022,
                device_id: 0x1502,
                device_node: "/dev/accel/accel0".into(),
                architecture: "Phoenix".into(),
                runtime_name: "test-runtime".into(),
                usable_rows: Some(4),
                usable_columns: Some(4),
            })
        }

        fn run_model(&mut self, input: &[f32]) -> Result<ClassId, BackendError> {
            if input.len() != 4 {
                return Err(BackendError {
                    code: "TEST_SHAPE".into(),
                    message: "expected four features".into(),
                });
            }
            Ok(ClassId(2))
        }
    }

    #[test]
    fn worker_protocol_round_trips_a_final_class_id() {
        let directory = std::env::temp_dir().join(format!(
            "zero-npu-ipc-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        let socket_path = directory.join("worker.sock");
        let server_path = socket_path.clone();
        let parent_pid = std::process::id() as i32;
        let server = thread::spawn(move || {
            serve_worker_with_expected_parent(&server_path, FakeRunner, 4, 9, parent_pid)
        });

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            match UnixStream::connect(&socket_path) {
                Ok(stream) => break stream,
                Err(_) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("worker socket did not appear: {error}"),
            }
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        verify_peer(&stream, parent_pid).unwrap();

        let mut hello = Vec::new();
        hello.extend_from_slice(&4_u32.to_le_bytes());
        hello.extend_from_slice(&9_u16.to_le_bytes());
        hello.extend_from_slice(&0_u16.to_le_bytes());
        write_frame(&mut stream, MSG_HELLO, &hello).unwrap();
        let (kind, ack) = read_frame(&mut stream).unwrap();
        assert_eq!(kind, MSG_HELLO_ACK);
        assert_eq!(u16::from_le_bytes([ack[0], ack[1]]), 0);

        let mut request = Vec::new();
        request.extend_from_slice(&42_u64.to_le_bytes());
        request.extend_from_slice(&4_u32.to_le_bytes());
        for feature in [0.1_f32, 0.2, 0.3, 0.4] {
            request.extend_from_slice(&feature.to_le_bytes());
        }
        write_frame(&mut stream, MSG_INFER, &request).unwrap();
        let (kind, response) = read_frame(&mut stream).unwrap();
        assert_eq!(kind, MSG_INFER_RESULT);
        assert_eq!(u64::from_le_bytes(response[0..8].try_into().unwrap()), 42);
        assert_eq!(u16::from_le_bytes([response[8], response[9]]), 0);
        assert_eq!(u16::from_le_bytes([response[10], response[11]]), 2);

        drop(stream);
        server.join().unwrap().unwrap();
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn inference_frame_deadline_is_absolute_across_partial_reads() {
        let (mut writer, mut reader) = UnixStream::pair().unwrap();
        let mut frame = Vec::new();
        frame.extend_from_slice(b"ZNPU");
        frame.extend_from_slice(&VERSION.to_le_bytes());
        frame.extend_from_slice(&MSG_INFER_RESULT.to_le_bytes());
        frame.extend_from_slice(&4_u32.to_le_bytes());
        frame.extend_from_slice(&[1, 2, 3, 4]);

        let sender = thread::spawn(move || {
            writer.write_all(&frame[..1]).unwrap();
            thread::sleep(Duration::from_millis(100));
            writer.write_all(&frame[1..]).unwrap();
        });
        let deadline = Instant::now() + Duration::from_millis(25);
        let error = read_frame_until(&mut reader, deadline).unwrap_err();
        assert!(matches!(
            error.kind(),
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
        ));
        sender.join().unwrap();
    }

    #[test]
    fn clean_peer_close_is_distinguished_from_a_truncated_frame() {
        let (writer, mut reader) = UnixStream::pair().unwrap();
        drop(writer);
        assert!(read_frame_or_eof(&mut reader).unwrap().is_none());

        let (mut writer, mut reader) = UnixStream::pair().unwrap();
        writer.write_all(b"Z").unwrap();
        writer.shutdown(std::net::Shutdown::Write).unwrap();
        let error = read_frame_or_eof(&mut reader).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn rejects_oversized_declared_frame_before_allocating_payload() {
        let (mut writer, mut reader) = UnixStream::pair().unwrap();
        let mut header = [0_u8; super::HEADER_SIZE];
        header[..4].copy_from_slice(b"ZNPU");
        header[4..6].copy_from_slice(&VERSION.to_le_bytes());
        header[6..8].copy_from_slice(&MSG_INFER.to_le_bytes());
        header[8..12].copy_from_slice(&((super::MAX_PAYLOAD as u32) + 1).to_le_bytes());
        writer.write_all(&header).unwrap();

        let error = read_frame(&mut reader).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
    }

    #[test]
    fn rejects_truncated_frame_header_and_payload() {
        use std::net::Shutdown;

        let (mut writer, mut reader) = UnixStream::pair().unwrap();
        writer.write_all(b"ZNPU\x01\x00").unwrap();
        writer.shutdown(Shutdown::Write).unwrap();
        assert_eq!(
            read_frame(&mut reader).unwrap_err().kind(),
            std::io::ErrorKind::UnexpectedEof
        );

        let (mut writer, mut reader) = UnixStream::pair().unwrap();
        let mut header = [0_u8; super::HEADER_SIZE];
        header[..4].copy_from_slice(b"ZNPU");
        header[4..6].copy_from_slice(&VERSION.to_le_bytes());
        header[6..8].copy_from_slice(&MSG_INFER.to_le_bytes());
        header[8..12].copy_from_slice(&4_u32.to_le_bytes());
        writer.write_all(&header).unwrap();
        writer.write_all(&[1, 2]).unwrap();
        writer.shutdown(Shutdown::Write).unwrap();
        assert_eq!(
            read_frame(&mut reader).unwrap_err().kind(),
            std::io::ErrorKind::UnexpectedEof
        );
    }

    #[test]
    fn rejects_invalid_dimensions_before_binding_worker_socket() {
        let directory = std::env::temp_dir().join(format!(
            "zero-npu-ipc-invalid-dimensions-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        let socket_path = directory.join("worker.sock");

        let result = serve_worker_with_expected_parent(
            &socket_path,
            FakeRunner,
            0,
            9,
            std::process::id() as i32,
        );

        assert!(result.is_err());
        assert!(!socket_path.exists());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn worker_rejects_non_finite_features_before_model_execution() {
        let directory = std::env::temp_dir().join(format!(
            "zero-npu-ipc-nonfinite-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        let socket_path = directory.join("worker.sock");
        let server_path = socket_path.clone();
        let parent_pid = std::process::id() as i32;
        let server = thread::spawn(move || {
            serve_worker_with_expected_parent(&server_path, FakeRunner, 4, 9, parent_pid)
        });

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut stream = loop {
            match UnixStream::connect(&socket_path) {
                Ok(stream) => break stream,
                Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
                Err(error) => panic!("worker socket did not appear: {error}"),
            }
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        verify_peer(&stream, parent_pid).unwrap();

        let mut hello = Vec::new();
        hello.extend_from_slice(&4_u32.to_le_bytes());
        hello.extend_from_slice(&9_u16.to_le_bytes());
        hello.extend_from_slice(&0_u16.to_le_bytes());
        write_frame(&mut stream, MSG_HELLO, &hello).unwrap();
        let (kind, ack) = read_frame(&mut stream).unwrap();
        assert_eq!(kind, MSG_HELLO_ACK);
        assert_eq!(u16::from_le_bytes([ack[0], ack[1]]), 0);

        let mut request = Vec::new();
        request.extend_from_slice(&7_u64.to_le_bytes());
        request.extend_from_slice(&4_u32.to_le_bytes());
        for feature in [0.1_f32, f32::NAN, 0.3, 0.4] {
            request.extend_from_slice(&feature.to_le_bytes());
        }
        write_frame(&mut stream, MSG_INFER, &request).unwrap();

        let error = server.join().unwrap().unwrap_err();
        assert!(error.contains("non-finite"));
        drop(stream);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn rejects_invalid_magic_and_unsupported_protocol_version() {
        let (mut left, mut right) = UnixStream::pair().unwrap();
        left.write_all(b"NOPE\x01\x00\x03\x00\x00\x00\x00\x00")
            .unwrap();
        assert!(read_frame(&mut right).is_err());

        let (mut left, mut right) = UnixStream::pair().unwrap();
        left.write_all(b"ZNPU\x02\x00\x03\x00\x00\x00\x00\x00")
            .unwrap();
        assert!(read_frame(&mut right).is_err());
    }
}
