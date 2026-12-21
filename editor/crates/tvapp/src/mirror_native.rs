//! Native mirror resources are scoped to one confirmed plan. Never kill an ADB server.
use crate::{mirror_decoder::hidden, native};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    net::{Shutdown, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tvadb::{
    Transport,
    mirror::{Directory, Forward, Plan, Resources},
};

pub fn dependencies() -> Result<(PathBuf, PathBuf), String> {
    let ffmpeg = native::ffmpeg_executable()
        .ok_or("Live video needs a locally installed FFmpeg.")?;
    let server = native::bundle().join("scrcpy-server-v3.3.4");
    verified_server(&server)?;
    Ok((ffmpeg, server))
}
fn verified_server(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|_| "Live video needs the verified scrcpy 3.3.4 server beside Remotif.")?;
    let mut bytes = Vec::new();
    file.take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read the local mirroring server.")?;
    if bytes.len() > 1024 * 1024
        || format!("{:x}", Sha256::digest(&bytes)) != tvadb::mirror::SERVER_SHA256
    {
        return Err("The local scrcpy server does not match the official 3.3.4 checksum.".into());
    }
    Ok(bytes)
}
pub struct SessionTransport {
    pub cancel: Arc<AtomicBool>,
    pub timeout: Duration,
    pub deadline: Option<Instant>,
}
impl SessionTransport {
    pub fn new(cancel: Arc<AtomicBool>) -> Self {
        Self {
            cancel,
            timeout: Duration::from_secs(8),
            deadline: None,
        }
    }
}
impl Transport for SessionTransport {
    fn run(&mut self, args: &[String]) -> Result<Vec<u8>, String> {
        if self.cancel.load(Ordering::SeqCst)
            || native::review_access() != native::DeviceAccess::Full
            || self
                .deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Err("Mirroring cancelled or device access blocked.".into());
        }
        let mut command = Command::new(native::NativeTransport::new().executable);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        hidden(&mut command);
        let mut child = command
            .spawn()
            .map_err(|_| "The TV connection helper could not start.")?;
        let stdout = child.stdout.take().unwrap();
        let output = std::thread::spawn(move || {
            let mut b = Vec::new();
            stdout.take(256 * 1024 + 1).read_to_end(&mut b).map(|_| b)
        });
        let start = Instant::now();
        let result = loop {
            // Preserve an already available ACK even when Stop arrived in the same
            // polling interval. Errors/cancellation still leave journaled intent.
            match child.try_wait() {
                Ok(Some(status)) => {
                    break if status.success() {
                        Ok(())
                    } else {
                        Err("The TV mirroring command failed.")
                    };
                }
                Ok(None) => {}
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err("TV connection ended.");
                }
            }
            if self.cancel.load(Ordering::SeqCst)
                || start.elapsed() > self.timeout
                || self
                    .deadline
                    .is_some_and(|deadline| Instant::now() >= deadline)
            {
                let _ = child.kill();
                let _ = child.wait();
                break Err("Mirroring command cancelled or timed out.");
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let bytes = output
            .join()
            .map_err(|_| "TV reply stopped.")?
            .map_err(|_| "TV reply failed.")?;
        result?;
        if bytes.len() > 256 * 1024 {
            return Err("TV reply exceeded its size limit.".into());
        }
        Ok(bytes)
    }
}
pub struct VideoStream {
    stream: TcpStream,
    cancel: Arc<AtomicBool>,
}
impl VideoStream {
    pub fn interruptor(&self) -> Result<TcpStream, String> {
        self.stream
            .try_clone()
            .map_err(|_| "Video socket setup failed.".into())
    }
}
impl Read for VideoStream {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.cancel.load(Ordering::SeqCst) {
                return Err(io::ErrorKind::ConnectionAborted.into());
            }
            match self.stream.read(bytes) {
                Ok(n) => {
                    return Ok(n);
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) => {} // A static scrcpy picture can legitimately be quiet.
                Err(e) => return Err(e),
            }
        }
    }
}
/// A failed cleanup remains an inspectable ticket and blocks new sessions until retried.
/// Its journal lives in the session's own snapshot folder; [`Cleanup::discard`] removes that
/// folder once the TV side is clean, and [`prune_device`] removes crashed sessions' folders after
/// [`tvadb::mirror::sweep_stale`] has cleared their TV leftovers.
#[derive(Clone)]
pub struct Cleanup {
    pub plan: Plan,
    pub resources: Resources,
    pub journal: PathBuf,
    pub complete: bool,
}
impl Cleanup {
    pub fn save(&self) -> Result<(), String> {
        native::durable_write(&self.journal, &serde_json::to_vec_pretty(&serde_json::json!({
            "version": 2, "target": self.plan.target, "identity": self.plan.snapshot.device_info,
            "stable_identity": tvadb::mirror::stable_identity(&self.plan.snapshot.device_info)?,
            "backup": self.plan.backup, "session": self.plan.session,
            "resources": self.resources,
            "owned_directory": self.resources.directory == Directory::Owned,
            "remote_directory": self.plan.remote_dir(),
            "owned_forward": match self.resources.forward { Forward::Owned(port) => Some(port), _ => None },
            "cleanup_complete": self.complete,
            "note": "Temporary video resources only. No persistent Undo or automatic restart."
        })).map_err(|e| e.to_string())?)
    }
    /// Removes this session's local folder (journal, snapshot, server copy). Only after cleanup.
    pub fn discard(&self) {
        if let Some(folder) = self.journal.parent() {
            discard_folder(folder);
        }
    }
    pub fn run(&mut self, transport: &mut impl Transport) -> Result<(), String> {
        let plan = self.plan.clone();
        let result = plan.cleanup_owned(transport, self.resources, |resources| {
            self.resources = resources;
            self.save()
        });
        self.complete = result.is_ok();
        self.save()?;
        result
    }
}
/// A mirror session folder holds only `mirror-*.json` and `verified-server.jar`.
fn mirror_only(folder: &std::path::Path) -> bool {
    let Ok(entries) = fs::read_dir(folder) else { return false };
    let mut any = false;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let mirror_file = (name.starts_with("mirror-") && name.ends_with(".json")) || name == "verified-server.jar";
        if !mirror_file || !entry.file_type().is_ok_and(|t| t.is_file()) {
            return false;
        }
        any = true;
    }
    any
}
pub(crate) fn discard_folder(folder: &std::path::Path) {
    if mirror_only(folder) {
        let _ = fs::remove_dir_all(folder);
    }
}
/// Removes every mirror-only session folder saved for `target`. Call it only after
/// `sweep_stale` succeeded for that TV, so no journal still describes live TV resources.
pub fn prune_device(target: &str) -> usize {
    let device = native::data().join("snapshots").join(native::safe_name(target));
    let Ok(entries) = fs::read_dir(&device) else { return 0 };
    let mut removed = 0;
    for entry in entries.flatten() {
        let folder = entry.path();
        if folder.is_dir() && mirror_only(&folder) && fs::remove_dir_all(&folder).is_ok() {
            removed += 1;
        }
    }
    removed
}
pub struct Session {
    pub cleanup: Cleanup,
    child: Option<Child>,
    socket: Option<TcpStream>,
}
/// Startup seam shared by the owned video socket and the existing fake journey.
/// The protocol loop itself lives in `tvadb::mirror` so the bridge uses it too.
pub(crate) use tvadb::mirror::connect_video;
impl Session {
    pub fn new(plan: Plan, journal: PathBuf) -> Self {
        Self {
            cleanup: Cleanup {
                plan,
                resources: Resources::default(),
                journal,
                complete: false,
            },
            child: None,
            socket: None,
        }
    }
    pub fn open(
        &mut self,
        server: &std::path::Path,
        level: usize,
        transport: &mut impl Transport,
        cancel: Arc<AtomicBool>,
    ) -> Result<VideoStream, String> {
        let plan = self.cleanup.plan.clone();
        let bytes = verified_server(server)?;
        let local = self.cleanup.journal.with_file_name("verified-server.jar");
        native::durable_write(&local, &bytes)?;
        let local_arg = local
            .to_str()
            .ok_or("The local server path is not supported.")?;
        if let Err(error) = tvadb::mirror::sweep_stale(transport, &plan.target) {
            eprintln!("Mirroring could not clear an earlier session's leftovers: {error}");
        }
        let port = plan.upload_and_forward(transport, local_arg, |resources| {
            self.cleanup.resources = resources;
            self.cleanup.save()
        })?;
        if cancel.load(Ordering::SeqCst) {
            return Err("Mirroring cancelled.".into());
        }
        let mut command = Command::new(native::NativeTransport::new().executable);
        command
            .args(plan.server_args(level))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        hidden(&mut command);
        self.child = Some(
            command
                .spawn()
                .map_err(|_| "The TV mirroring server could not start.")?,
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        let stream = connect_video(
            || {
                let stream = TcpStream::connect_timeout(
                    &([127, 0, 0, 1], port).into(),
                    Duration::from_millis(200),
                )?;
                stream.set_read_timeout(Some(Duration::from_millis(200)))?;
                Ok(stream)
            },
            || {
                if self
                    .child
                    .as_mut()
                    .unwrap()
                    .try_wait()
                    .map_err(|_| "TV video server stopped.")?
                    .is_some()
                {
                    Err("The TV could not start its video encoder.".into())
                } else {
                    Ok(())
                }
            },
            &cancel,
            deadline,
        )?;
        self.socket = Some(
            stream
                .try_clone()
                .map_err(|_| "Video socket setup failed.")?,
        );
        // Reinsert the consumed dummy in the common stream parser; no video queue.
        Ok(VideoStream {
            stream,
            cancel,
        })
    }
    pub fn close_local(&mut self) {
        if let Some(socket) = self.socket.take() {
            let _ = socket.shutdown(Shutdown::Both);
        }
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.close_local();
    }
}
