//! Linux-only panel for the original OpticFilm 8200i which advertises no
//! SANE sensors. Keep the claim and the descriptor check on the same usbfs
//! file. The worker drops this file before SANE ever opens a scan handle.
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::fd::AsRawFd;

use crate::buttons::Sample;
use crate::event::ScanButton;

pub(crate) fn address(name: &str) -> Option<(u8, u8)> {
    let (bus, device) = name.strip_prefix("genesys:libusb:")?.split_once(':')?;
    let number = |s: &str| {
        if s.len() != 3 || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse::<u8>().ok().filter(|n| *n != 0)
    };
    Some((number(bus)?, number(device)?))
}

// USB device descriptors start with length, type and six other fields.
// Only VID 07b3, PID 130d, bcdDevice 6.05 has a verified key mapping.
fn known_panel(desc: &[u8; 18]) -> bool {
    desc[..2] == [18, 1] && desc[8..14] == [0xb3, 0x07, 0x0d, 0x13, 0x05, 0x06]
}

// linux/usbdevice_fs.h: struct usbdevfs_ctrltransfer
#[repr(C)]
struct Transfer {
    request_type: u8,
    request: u8,
    value: u16,
    index: u16,
    length: u16,
    timeout_ms: u32,
    data: *mut u8,
}

pub(crate) struct Panel(File);

impl Panel {
    pub fn open(name: &str) -> io::Result<Self> {
        let (bus, addr) = address(name).ok_or(io::ErrorKind::InvalidInput)?;
        if std::env::var("NV_SCANNER_BACKEND").as_deref() == Ok("portal") {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        // usbfs requires write access for a claim, even for an IN transfer.
        let mut file = OpenOptions::new().read(true).write(true).open(format!("/dev/bus/usb/{bus:03}/{addr:03}"))?;
        let mut desc = [0; 18];
        file.read_exact(&mut desc)?;
        if !known_panel(&desc) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        // USBDEVFS_CLAIMINTERFACE fails if another program owns the scanner.
        // SAFETY: a live usbfs fd and a pointer to a u32 for this synchronous
        // ioctl. Closing the file releases the claim, even on an error path.
        let mut interface = 0u32;
        if unsafe { libc::ioctl(file.as_raw_fd(), libc::_IOR::<u32>(b'U' as u32, 15), &mut interface) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(file))
    }

    pub fn sample(&self) -> io::Result<Sample> {
        // Read GPIO bank 0x6d only. No GPIO writes, resets or motor commands.
        let mut data = [0u8; 2];
        let mut transfer = Transfer { request_type: 0xc0, request: 4, value: 0x8e, index: 0x6d22, length: 2, timeout_ms: 200, data: data.as_mut_ptr() };
        // SAFETY: USBDEVFS_CONTROL uses the C layout above and finishes before
        // returning. The live output buffer has exactly the requested length.
        let count = unsafe { libc::ioctl(self.0.as_raw_fd(), libc::_IOWR::<Transfer>(b'U' as u32, 0), &mut transfer) };
        if count < 0 {
            return Err(io::Error::last_os_error());
        }
        if count != 2 || data[1] != 0x55 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(decode(data[0]))
    }
}

fn decode(gpio: u8) -> Sample {
    // Measured 5f -> 5b -> 5f (QuickScan) and 5f -> 57 -> 5f
    // (IntelliScan) twice each. Both inputs are active low.
    match !gpio & 0x0c {
        0 => Sample::Idle,
        4 => Sample::Down(ScanButton::Scan),
        8 => Sample::Down(ScanButton::IntelliScan),
        _ => Sample::Conflict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restrict_to_a_local_device_and_the_measured_revision() {
        assert_eq!(address("genesys:libusb:001:011"), Some((1, 11)));
        for other in ["net:localhost:genesys:libusb:001:011", "genesys:libusb:001:000", "genesys:libusb:../:043", "test:0", "genesys:libusb:001:011:0"] {
            assert_eq!(address(other), None);
        }
        let mut desc = [18, 1, 0, 2, 0, 0, 0, 64, 0xb3, 7, 0x0d, 0x13, 5, 6, 1, 2, 0, 1];
        assert!(known_panel(&desc));
        for i in [0, 1, 8, 9, 10, 11, 12, 13] {
            desc[i] ^= 1;
            assert!(!known_panel(&desc));
            desc[i] ^= 1;
        }
    }

    #[test]
    fn measured_levels_and_ambiguous_press() {
        assert_eq!(decode(0x5f), Sample::Idle);
        assert_eq!(decode(0x5b), Sample::Down(ScanButton::Scan));
        assert_eq!(decode(0x57), Sample::Down(ScanButton::IntelliScan));
        assert_eq!(decode(0x53), Sample::Conflict);
    }
}

#[test]
#[ignore = "Read-only 8200i panel check. Set NV_PANEL_DEVICE to its local SANE name and release both buttons."]
fn check_idle_panel() {
    let name = std::env::var("NV_PANEL_DEVICE").unwrap();
    // Opening twice also verifies that closing the first file released the claim.
    for _ in 0..2 {
        let panel = Panel::open(&name).unwrap();
        for _ in 0..5 {
            assert_eq!(panel.sample().unwrap(), Sample::Idle);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}
