//! Direct Windows HID rumble output for DualShock 4 / generic PS4 Bluetooth controllers
//! (`054c:09cc`, `054c:05c4`).
//!
//! Windows' `Windows.Gaming.Input` exposes Bluetooth DS4 controllers only as generic
//! `RawGameController` devices with `ForceFeedbackMotors().Size() == 0`, so `gilrs` cannot
//! drive their rumble motors. Opening the HID interface **write-only** (`GENERIC_WRITE` with
//! `FILE_SHARE_READ | FILE_SHARE_WRITE`) and sending standard DS4 output reports (`0x11` over
//! Bluetooth with CRC-32 seed `0xA2`, or `0x05` over USB) drives both motors without changing
//! the controller's input report mode (`0x01`) or disturbing `gilrs` button/stick input.

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::{Arc, Condvar, Mutex};
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
        SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList,
        SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
    };
    use windows_sys::Win32::Devices::HumanInterfaceDevice::{
        HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData,
        HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData, HidP_GetCaps,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_IO_PENDING, GENERIC_WRITE, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
        WAIT_OBJECT_0,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        WriteFile,
    };
    use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

    const SONY_VID: u16 = 0x054C;
    const DS4_V1_PID: u16 = 0x05C4;
    const DS4_V2_PID: u16 = 0x09CC;

    pub fn is_ds4(vid: Option<u16>, pid: Option<u16>) -> bool {
        matches!((vid, pid), (Some(SONY_VID), Some(DS4_V1_PID | DS4_V2_PID)))
    }

    #[derive(Clone, Debug)]
    struct HidTarget {
        path: Vec<u16>, // null-terminated UTF-16
        out_len: usize,
        vid: u16,
        pid: u16,
    }

    struct WorkerState {
        desired: u8,
        shutdown: bool,
    }

    struct DeviceWorker {
        last_req: AtomicU8,
        state: Arc<(Mutex<WorkerState>, Condvar)>,
        thread: Option<JoinHandle<()>>,
    }

    impl DeviceWorker {
        fn spawn(vid: u16, pid: u16, initial: HidTarget) -> Self {
            let state = Arc::new((
                Mutex::new(WorkerState {
                    desired: 0,
                    shutdown: false,
                }),
                Condvar::new(),
            ));
            let st = state.clone();
            let thread = thread::Builder::new()
                .name("tdug-n64-ds4-rumble".into())
                .spawn(move || worker_loop(vid, pid, initial, st))
                .ok();
            DeviceWorker {
                last_req: AtomicU8::new(0),
                state,
                thread,
            }
        }

        fn set(&self, strength: f32) {
            let level = if strength <= 0.0 {
                0
            } else {
                ((strength.clamp(0.0, 1.0) * 255.0).round() as u8).max(1)
            };
            if self.last_req.swap(level, Ordering::Relaxed) == level {
                return;
            }
            let (lock, cvar) = &*self.state;
            if let Ok(mut guard) = lock.lock() {
                guard.desired = level;
                cvar.notify_one();
            }
        }

        fn stop(&mut self) {
            self.last_req.store(0, Ordering::Relaxed);
            let (lock, cvar) = &*self.state;
            if let Ok(mut guard) = lock.lock() {
                guard.desired = 0;
                guard.shutdown = true;
                cvar.notify_one();
            }
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    impl Drop for DeviceWorker {
        fn drop(&mut self) {
            self.stop();
        }
    }

    pub struct Ds4Rumble {
        workers: std::collections::HashMap<(u16, u16), DeviceWorker>,
        failed_probes: std::collections::HashMap<(u16, u16), Instant>,
    }

    impl Default for Ds4Rumble {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Ds4Rumble {
        pub fn new() -> Self {
            Ds4Rumble {
                workers: std::collections::HashMap::new(),
                failed_probes: std::collections::HashMap::new(),
            }
        }

        /// Returns true if `(vid, pid)` is a supported DS4 controller whose HID interface is
        /// currently openable for write-only rumble reports.
        pub fn supports(&mut self, vid: Option<u16>, pid: Option<u16>) -> bool {
            if !is_ds4(vid, pid) {
                return false;
            }
            let key = (vid.unwrap(), pid.unwrap());
            if self.workers.contains_key(&key) {
                return true;
            }
            if let Some(last) = self.failed_probes.get(&key) {
                if last.elapsed() < Duration::from_secs(2) {
                    return false;
                }
            }
            if let Some(target) = find_hid_target(key.0, key.1) {
                self.failed_probes.remove(&key);
                crate::platform::log(&format!(
                    "DS4 HID rumble ready: {:04x}:{:04x} ({}, out_len={})",
                    target.vid,
                    target.pid,
                    if target.out_len >= 78 { "bt" } else { "usb" },
                    target.out_len
                ));
                self.workers
                    .insert(key, DeviceWorker::spawn(key.0, key.1, target));
                true
            } else {
                self.failed_probes.insert(key, Instant::now());
                false
            }
        }

        pub fn set_rumble(&mut self, vid: Option<u16>, pid: Option<u16>, strength: f32) -> bool {
            if !is_ds4(vid, pid) {
                return false;
            }
            let key = (vid.unwrap(), pid.unwrap());
            if !self.workers.contains_key(&key) && !self.supports(vid, pid) {
                return false;
            }
            if let Some(w) = self.workers.get(&key) {
                w.set(strength);
                true
            } else {
                false
            }
        }

        pub fn stop_all(&mut self) {
            for w in self.workers.values() {
                w.set(0.0);
            }
        }
    }

    struct OpenHid {
        handle: HANDLE,
        event: HANDLE,
        out_len: usize,
    }

    impl OpenHid {
        fn open(target: &HidTarget) -> Option<Self> {
            // SAFETY: Win32 CreateFileW + CreateEventW with valid null-terminated UTF-16 path.
            unsafe {
                let handle = CreateFileW(
                    target.path.as_ptr(),
                    GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED,
                    null_mut(),
                );
                if handle == INVALID_HANDLE_VALUE || handle.is_null() {
                    return None;
                }
                let event = CreateEventW(null(), 0, 0, null());
                if event.is_null() {
                    CloseHandle(handle);
                    return None;
                }
                Some(OpenHid {
                    handle,
                    event,
                    out_len: target.out_len,
                })
            }
        }

        fn send(&self, level: u8) -> Result<(), u32> {
            let pkt = super::build_report(self.out_len, level, level);
            // SAFETY: valid overlapped Win32 WriteFile with event wait and CancelIoEx on timeout.
            unsafe {
                let mut ov: OVERLAPPED = std::mem::zeroed();
                ov.hEvent = self.event;
                let mut written: u32 = 0;
                let ok = WriteFile(
                    self.handle,
                    pkt.as_ptr(),
                    pkt.len() as u32,
                    &mut written,
                    &mut ov,
                );
                if ok != 0 {
                    return Ok(());
                }
                let err = GetLastError();
                if err != ERROR_IO_PENDING {
                    return Err(err);
                }
                if WaitForSingleObject(self.event, 500) == WAIT_OBJECT_0 {
                    if GetOverlappedResult(self.handle, &ov, &mut written, 0) != 0 {
                        Ok(())
                    } else {
                        Err(GetLastError())
                    }
                } else {
                    CancelIoEx(self.handle, &ov);
                    // Wait for cancellation to finish before `ov` leaves the stack.
                    let _ = GetOverlappedResult(self.handle, &ov, &mut written, 1);
                    Err(1460) // ERROR_TIMEOUT
                }
            }
        }
    }

    impl Drop for OpenHid {
        fn drop(&mut self) {
            // SAFETY: valid handles owned by OpenHid.
            unsafe {
                CloseHandle(self.event);
                CloseHandle(self.handle);
            }
        }
    }

    fn worker_loop(
        vid: u16,
        pid: u16,
        initial: HidTarget,
        state: Arc<(Mutex<WorkerState>, Condvar)>,
    ) {
        let mut dev = OpenHid::open(&initial);
        let mut sent: u8 = 0;
        let mut logged_first_on = false;
        let mut logged_first_off = false;
        let mut retry_backoff = false;
        let (lock, cvar) = &*state;

        loop {
            let (desired, shutdown) = {
                let mut guard = match lock.lock() {
                    Ok(g) => g,
                    Err(e) => e.into_inner(),
                };
                if !guard.shutdown {
                    if retry_backoff {
                        retry_backoff = false;
                        let (g, _) = cvar
                            .wait_timeout(guard, Duration::from_millis(250))
                            .unwrap_or_else(|e| e.into_inner());
                        guard = g;
                    } else if guard.desired == sent {
                        if sent > 0 {
                            // Keepalive every 450 ms while vibrating so Bluetooth doesn't auto-timeout.
                            let (g, _) = cvar
                                .wait_timeout(guard, Duration::from_millis(450))
                                .unwrap_or_else(|e| e.into_inner());
                            guard = g;
                        } else {
                            guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                        }
                    }
                }
                (guard.desired, guard.shutdown)
            };

            let target_level = if shutdown { 0 } else { desired };
            let should_send = target_level != sent || (target_level > 0 && !shutdown);

            if should_send {
                if dev.is_none() {
                    if let Some(t) = find_hid_target(vid, pid) {
                        dev = OpenHid::open(&t);
                    }
                }
                let mut write_res = match &dev {
                    Some(h) => h.send(target_level),
                    None => Err(2), // ERROR_FILE_NOT_FOUND
                };
                // If handle went stale after sleep/reconnect, re-enumerate once immediately.
                if write_res.is_err() && dev.is_some() {
                    dev = find_hid_target(vid, pid).and_then(|t| OpenHid::open(&t));
                    if let Some(h) = &dev {
                        write_res = h.send(target_level);
                    }
                }
                match write_res {
                    Ok(()) => {
                        if target_level > 0 && !logged_first_on {
                            logged_first_on = true;
                            crate::platform::log(&format!(
                                "DS4 HID rumble active: {:04x}:{:04x} level={target_level}",
                                vid, pid
                            ));
                        } else if target_level == 0 && sent > 0 && !logged_first_off {
                            logged_first_off = true;
                            crate::platform::log(&format!(
                                "DS4 HID rumble stopped: {:04x}:{:04x}",
                                vid, pid
                            ));
                        }
                        sent = target_level;
                    }
                    Err(e) => {
                        crate::platform::log(&format!(
                            "DS4 HID rumble write failed ({:04x}:{:04x}): win32 err={e}",
                            vid, pid
                        ));
                        dev = None;
                        sent = 0;
                        retry_backoff = !shutdown;
                    }
                }
            }

            if shutdown {
                break;
            }
        }
    }

    fn find_hid_target(target_vid: u16, target_pid: u16) -> Option<HidTarget> {
        // SAFETY: Standard SetupDi + HidD enumeration with proper cleanup on every path.
        unsafe {
            let mut hid_guid = std::mem::zeroed();
            HidD_GetHidGuid(&mut hid_guid);
            let info = SetupDiGetClassDevsW(
                &hid_guid,
                null(),
                null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            );
            if info == -1 || info == 0 {
                return None;
            }

            let mut found = None;
            let mut idx: u32 = 0;
            loop {
                let mut did: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
                did.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
                if SetupDiEnumDeviceInterfaces(info, null(), &hid_guid, idx, &mut did) == 0 {
                    break;
                }
                idx += 1;

                let mut req_size: u32 = 0;
                SetupDiGetDeviceInterfaceDetailW(
                    info,
                    &did,
                    null_mut(),
                    0,
                    &mut req_size,
                    null_mut(),
                );
                if req_size == 0 {
                    continue;
                }
                let mut buf = vec![0u8; req_size as usize];
                let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                #[cfg(target_pointer_width = "64")]
                const DETAIL_CB_SIZE: u32 = 8;
                #[cfg(target_pointer_width = "32")]
                const DETAIL_CB_SIZE: u32 = 6;
                (*detail).cbSize = DETAIL_CB_SIZE;
                if SetupDiGetDeviceInterfaceDetailW(
                    info,
                    &did,
                    detail,
                    req_size,
                    null_mut(),
                    null_mut(),
                ) == 0
                {
                    continue;
                }

                // Extract null-terminated UTF-16 path starting at DevicePath[0].
                let path_ptr = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
                let max_u16 = (req_size as usize - 4) / 2;
                let slice = std::slice::from_raw_parts(path_ptr, max_u16);
                let nul = slice.iter().position(|&c| c == 0).unwrap_or(max_u16);
                let mut path = slice[..nul].to_vec();
                path.push(0);

                // Query attributes & caps with access=0 first (no I/O or lock).
                let qh = CreateFileW(
                    path.as_ptr(),
                    0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    0,
                    null_mut(),
                );
                if qh == INVALID_HANDLE_VALUE || qh.is_null() {
                    continue;
                }

                let mut attr: HIDD_ATTRIBUTES = std::mem::zeroed();
                attr.Size = std::mem::size_of::<HIDD_ATTRIBUTES>() as u32;
                let matches_id = HidD_GetAttributes(qh, &mut attr)
                    && attr.VendorID == target_vid
                    && attr.ProductID == target_pid;

                let mut out_len = 0usize;
                if matches_id {
                    let mut pp: isize = 0;
                    if HidD_GetPreparsedData(qh, &mut pp) {
                        let mut caps: HIDP_CAPS = std::mem::zeroed();
                        if HidP_GetCaps(pp, &mut caps) == HIDP_STATUS_SUCCESS {
                            out_len = caps.OutputReportByteLength as usize;
                        }
                        HidD_FreePreparsedData(pp);
                    }
                }
                CloseHandle(qh);

                if matches_id && out_len >= 32 {
                    // Verify GENERIC_WRITE access works without sending any packet.
                    let wh = CreateFileW(
                        path.as_ptr(),
                        GENERIC_WRITE,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        null(),
                        OPEN_EXISTING,
                        FILE_FLAG_OVERLAPPED,
                        null_mut(),
                    );
                    if wh != INVALID_HANDLE_VALUE && !wh.is_null() {
                        CloseHandle(wh);
                        found = Some(HidTarget {
                            path,
                            out_len,
                            vid: target_vid,
                            pid: target_pid,
                        });
                        break;
                    }
                }
            }

            SetupDiDestroyDeviceInfoList(info);
            found
        }
    }

    #[allow(dead_code)]
    fn _ensure_c_void(_: *mut c_void) {}
}

#[cfg(not(windows))]
mod imp {
    #[derive(Default)]
    pub struct Ds4Rumble;

    impl Ds4Rumble {
        pub fn new() -> Self {
            Ds4Rumble
        }
        pub fn supports(&mut self, _vid: Option<u16>, _pid: Option<u16>) -> bool {
            false
        }
        pub fn set_rumble(&mut self, _vid: Option<u16>, _pid: Option<u16>, _strength: f32) -> bool {
            false
        }
        pub fn stop_all(&mut self) {}
    }
}

pub use imp::Ds4Rumble;

/// IEEE 802.3 CRC-32 for DualShock 4 Bluetooth output reports (prefixed with HIDP header `0xA2`).
pub fn crc32_ds4_bt(report_without_crc: &[u8]) -> u32 {
    fn update(mut crc: u32, byte: u8) -> u32 {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if (crc & 1) != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
        crc
    }
    let mut crc = update(0xFFFF_FFFF, 0xA2);
    for &b in report_without_crc {
        crc = update(crc, b);
    }
    !crc
}

/// Build a DS4 output report buffer padded to `out_len` bytes.
///
/// - When `out_len >= 78` (Bluetooth, typically 547 bytes on Windows): builds the 78-byte
///   Report `0x11` matching Chromium's `Dualshock4Controller::SetVibrationBluetooth` (motors only,
///   lightbar untouched, CRC-32 with `0xA2` header in bytes `74..78`).
/// - Otherwise (USB, 32 bytes): builds Report `0x05` (motors only).
pub fn build_report(out_len: usize, strong_left: u8, weak_right: u8) -> Vec<u8> {
    if out_len >= 78 {
        let mut buf = vec![0u8; out_len];
        buf[0] = 0x11;
        buf[1] = 0xC0;
        buf[2] = 0x20;
        buf[3] = 0xF1; // motors only, do not touch LEDs
        buf[4] = 0x04;
        buf[6] = weak_right;
        buf[7] = strong_left;
        buf[21] = 0x43;
        buf[22] = 0x43;
        buf[24] = 0x4D;
        buf[25] = 0x85;
        let crc = crc32_ds4_bt(&buf[..74]);
        buf[74..78].copy_from_slice(&crc.to_le_bytes());
        buf
    } else {
        let mut buf = vec![0u8; out_len.max(32)];
        buf[0] = 0x05;
        buf[1] = 0x01; // motors only
        buf[4] = weak_right;
        buf[5] = strong_left;
        buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bt_report_layout_and_crc() {
        let pkt = build_report(547, 0xFF, 0x80);
        assert_eq!(pkt.len(), 547);
        assert_eq!(pkt[0], 0x11);
        assert_eq!(pkt[1], 0xC0);
        assert_eq!(pkt[3], 0xF1);
        assert_eq!(pkt[6], 0x80);
        assert_eq!(pkt[7], 0xFF);
        let expected_crc = crc32_ds4_bt(&pkt[..74]);
        assert_eq!(&pkt[74..78], &expected_crc.to_le_bytes());
        assert!(pkt[78..].iter().all(|&b| b == 0));
    }

    #[test]
    fn usb_report_layout() {
        let pkt = build_report(32, 0xAA, 0x55);
        assert_eq!(pkt.len(), 32);
        assert_eq!(pkt[0], 0x05);
        assert_eq!(pkt[1], 0x01);
        assert_eq!(pkt[4], 0x55);
        assert_eq!(pkt[5], 0xAA);
    }
}
