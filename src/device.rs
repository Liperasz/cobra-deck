// talks to the mouse through linux hidraw feature reports.
// no libusb and no kernel driver detach: the mouse keeps working while it is configured.

use std::fs::{self, File, OpenOptions};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use crate::Result;
use crate::protocol::{MEMORY_SIZE, RELOAD_ALL, Write};

const VENDOR: &str = "000004D9";
const PRODUCT: &str = "0000FC30";

// commands, second byte of every report
const CMD_RELOAD: u8 = 0xf1;
const CMD_READ: u8 = 0xf2;
const CMD_WRITE: u8 = 0xf3;
const CMD_SESSION: u8 = 0xf5;

// feature reports of the vendor interface: id -> total size (id byte included)
const REPORTS: [(u8, usize); 3] = [(2, 16), (3, 64), (4, 256)];
const HEADER: usize = 8;
const READ_CHUNK: usize = 0x20;

// _IOC(_IOC_READ | _IOC_WRITE, 'H', nr, len) from <linux/hidraw.h>
fn hid_ioctl(nr: u64, len: usize) -> u64 {
    (3 << 30) | ((len as u64) << 16) | ((b'H' as u64) << 8) | nr
}

pub struct Mouse {
    file: File,
    pub path: PathBuf,
}

// the mouse has 3 hidraw nodes; settings live on the one with feature reports
// (interface 2), the others are the pointer and the keyboard part
pub fn find() -> Result<PathBuf> {
    let mut candidates = Vec::new();

    for entry in fs::read_dir("/sys/class/hidraw")? {
        let entry = entry?;
        let uevent = fs::read_to_string(entry.path().join("device/uevent")).unwrap_or_default();
        let id = uevent
            .lines()
            .find_map(|l| l.strip_prefix("HID_ID="))
            .unwrap_or_default()
            .to_uppercase();
        if !id.ends_with(&format!("{VENDOR}:{PRODUCT}")) {
            continue;
        }

        let descriptor =
            fs::read(entry.path().join("device/report_descriptor")).unwrap_or_default();
        // feature report id 2 is declared as 0x85 0x02 ... 0xb1
        let has_feature =
            descriptor.windows(2).any(|w| w == [0x85, 0x02]) && descriptor.contains(&0xb1);
        candidates.push((has_feature, PathBuf::from("/dev").join(entry.file_name())));
    }

    candidates.sort();
    match candidates.pop() {
        Some((true, path)) => Ok(path),
        Some((false, _)) => Err("found the M711 but not its settings interface".into()),
        None => Err("Redragon M711 Cobra (04d9:fc30) not connected".into()),
    }
}

impl Mouse {
    pub fn open() -> Result<Mouse> {
        let path = find()?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    format!(
                        "no permission to open {} (install contrib/70-cobra-deck.rules)",
                        path.display()
                    )
                } else {
                    format!("cannot open {}: {e}", path.display())
                }
            })?;
        Ok(Mouse { file, path })
    }

    fn set_feature(&self, buf: &mut [u8]) -> Result<()> {
        let fd = self.file.as_raw_fd();
        // SAFETY: buf is a valid, writable buffer of the length encoded in the request
        let r = unsafe { libc::ioctl(fd, hid_ioctl(0x06, buf.len()) as _, buf.as_mut_ptr()) };
        if r < 0 {
            return Err(
                format!("write to mouse failed: {}", std::io::Error::last_os_error()).into(),
            );
        }
        Ok(())
    }

    fn get_feature(&self, id: u8, size: usize) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; size];
        buf[0] = id;
        let fd = self.file.as_raw_fd();
        // SAFETY: same as set_feature; the kernel fills at most size bytes
        let r = unsafe { libc::ioctl(fd, hid_ioctl(0x07, size) as _, buf.as_mut_ptr()) };
        if r < 0 {
            return Err(format!(
                "read from mouse failed: {}",
                std::io::Error::last_os_error()
            )
            .into());
        }
        Ok(buf)
    }

    fn command(&self, cmd: u8, address: u16, data: &[u8]) -> Result<u8> {
        let (id, size) = REPORTS
            .iter()
            .copied()
            .find(|(_, size)| data.len() <= size - HEADER)
            .ok_or("command data too long")?;

        let mut buf = vec![0u8; size];
        buf[0] = id;
        buf[1] = cmd;
        buf[2..4].copy_from_slice(&address.to_le_bytes());
        buf[4] = data.len() as u8;
        buf[HEADER..HEADER + data.len()].copy_from_slice(data);
        self.set_feature(&mut buf)?;
        Ok(id)
    }

    fn session(&self, open: bool) -> Result<()> {
        let mut buf = [0u8; 16];
        buf[0] = 2;
        buf[1] = CMD_SESSION;
        buf[2] = if open { 0 } else { 1 };
        self.set_feature(&mut buf)?;
        thread::sleep(Duration::from_millis(10));
        Ok(())
    }

    fn read_chunk(&self, address: u16, len: usize) -> Result<Vec<u8>> {
        // reads use report 3 (64 bytes), the answer comes back in the same report
        let mut buf = [0u8; 64];
        buf[0] = 3;
        buf[1] = CMD_READ;
        buf[2..4].copy_from_slice(&address.to_le_bytes());
        buf[4] = len as u8;
        self.set_feature(&mut buf)?;

        let answer = self.get_feature(3, 64)?;
        if answer[2] != address.to_le_bytes()[0] || answer[4] as usize != len {
            return Err(format!("unexpected answer while reading 0x{address:04x}").into());
        }
        Ok(answer[HEADER..HEADER + len].to_vec())
    }

    // the whole config memory, as read by the official app's layout
    pub fn read_memory(&self) -> Result<Vec<u8>> {
        self.session(true)?;
        let result = (|| {
            let mut mem = Vec::with_capacity(MEMORY_SIZE);
            for address in (0..MEMORY_SIZE).step_by(READ_CHUNK) {
                mem.extend(self.read_chunk(address as u16, READ_CHUNK)?);
            }
            mem.truncate(MEMORY_SIZE);
            Ok(mem)
        })();
        self.session(false)?;
        result
    }

    // writes the changed fields, then asks the mouse to reload every setting
    pub fn apply(&self, writes: &[Write]) -> Result<()> {
        if writes.is_empty() {
            return Ok(());
        }

        self.session(true)?;
        let result = (|| {
            for w in writes {
                self.command(CMD_WRITE, w.address, &w.data)?;
                thread::sleep(Duration::from_millis(10));
            }
            for flag in RELOAD_ALL {
                // reload is f1 02 <flag>: the flag goes where the address high byte is
                self.command(CMD_RELOAD, u16::from_le_bytes([0x02, flag]), &[])?;
                thread::sleep(Duration::from_millis(20));
            }
            Ok(())
        })();
        self.session(false)?;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioctl_numbers_match_linux_headers() {
        // HIDIOCSFEATURE(16) and HIDIOCGFEATURE(64)
        assert_eq!(hid_ioctl(0x06, 16), 0xc0104806);
        assert_eq!(hid_ioctl(0x07, 64), 0xc0404807);
    }
}
