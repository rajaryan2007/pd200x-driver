//! The microphone's `/dev/hidraw*` node, driven by a reader and a writer thread.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use crate::protocol::{self, PACKET_LEN, PRODUCT_ID, Packet, Report, VENDOR_ID};
use crate::settings::Change;

/// MAONO Link leaves this much time between the two monitoring writes.
const MONITOR_DELAY: Duration = Duration::from_millis(100);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("PD200X not found, is it plugged in?")]
    NotFound,
    #[error("no access to {0}, install the udev rule 70-pd200x.rules")]
    PermissionDenied(PathBuf),
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// What the device threads send back.
#[derive(Debug)]
pub enum Event {
    Report(Report),
    /// The microphone went away or an I/O error ended the connection.
    Lost(io::Error),
}

enum Job {
    Send(Packet),
    Pause(Duration),
}

/// The hidraw node of the first PD200X, from the `HID_ID` in its uevent.
pub fn find() -> Option<PathBuf> {
    find_in(Path::new("/sys/class/hidraw"), Path::new("/dev"))
}

fn find_in(sys_class: &Path, dev: &Path) -> Option<PathBuf> {
    let wanted = format!("HID_ID=0003:{VENDOR_ID:08X}:{PRODUCT_ID:08X}");
    let mut nodes: Vec<_> = fs::read_dir(sys_class).ok()?.flatten().map(|e| e.file_name()).collect();
    nodes.sort();
    nodes.into_iter().find_map(|name| {
        let uevent = fs::read_to_string(sys_class.join(&name).join("device/uevent")).ok()?;
        uevent
            .lines()
            .any(|l| l.eq_ignore_ascii_case(&wanted))
            .then(|| dev.join(name))
    })
}

/// An open connection. Writes are queued; nothing here blocks on USB.
pub struct Device {
    path: PathBuf,
    jobs: Sender<Job>,
}

impl Device {
    /// Opens the microphone and starts its threads; reports arrive on the receiver.
    pub fn open() -> Result<(Self, Receiver<Event>), Error> {
        let path = find().ok_or(Error::NotFound)?;
        let file = match OpenOptions::new().read(true).write(true).open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                return Err(Error::PermissionDenied(path));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Error::NotFound),
            Err(e) => return Err(e.into()),
        };
        let reader = file.try_clone()?;
        let (events, received) = mpsc::channel();
        let (jobs, queued) = mpsc::channel();

        let reader_events = events.clone();
        thread::Builder::new()
            .name("pd200x-read".into())
            .spawn(move || read_loop(reader, reader_events))?;
        thread::Builder::new()
            .name("pd200x-write".into())
            .spawn(move || write_loop(file, queued, events))?;

        Ok((Self { path, jobs }, received))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn queue(&self, job: Job) {
        // A closed queue means the writer hit an error, which it already reported as `Lost`.
        let _ = self.jobs.send(job);
    }

    pub fn query(&self, register: u16) {
        self.queue(Job::Send(protocol::query(register)));
    }

    pub fn apply(&self, change: &Change) {
        if let Change::Band(index, band) = change {
            self.queue(Job::Send(protocol::write_band(&band.registers(*index))));
            return;
        }
        for (i, &(register, value)) in change.writes().iter().enumerate() {
            if i > 0 {
                self.queue(Job::Pause(MONITOR_DELAY));
            }
            self.queue(Job::Send(protocol::write(register, value)));
        }
    }
}

fn read_loop(mut file: File, events: Sender<Event>) {
    let mut buf = [0; PACKET_LEN];
    loop {
        match file.read(&mut buf) {
            Ok(n) => {
                if let Some(report) = protocol::parse(&buf[..n])
                    && events.send(Event::Report(report)).is_err()
                {
                    return;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => {
                let _ = events.send(Event::Lost(e));
                return;
            }
        }
    }
}

fn write_loop(mut file: File, jobs: Receiver<Job>, events: Sender<Event>) {
    for job in jobs {
        match job {
            Job::Send(packet) => {
                if let Err(e) = file.write_all(&packet) {
                    let _ = events.send(Event::Lost(e));
                    return;
                }
            }
            Job::Pause(d) => thread::sleep(d),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_node_by_hid_id() {
        let root = std::env::temp_dir().join(format!("pd200x-find-{}", std::process::id()));
        let node = |name: &str, hid_id: &str| {
            let dir = root.join(name).join("device");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("uevent"), format!("DRIVER=hid-generic\nHID_ID={hid_id}\n")).unwrap();
        };
        node("hidraw0", "0003:000030FA:00001440");
        node("hidraw2", "0003:0000352F:00000104");

        assert_eq!(find_in(&root, Path::new("/dev")), Some(PathBuf::from("/dev/hidraw2")));
        fs::remove_dir_all(root.join("hidraw2")).unwrap();
        assert_eq!(find_in(&root, Path::new("/dev")), None);
        fs::remove_dir_all(&root).unwrap();
    }
}
