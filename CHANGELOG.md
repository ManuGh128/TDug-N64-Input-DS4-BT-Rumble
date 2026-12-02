# Changelog

## v0.1.0-ds4-bt-rumble (based on TDug N64 Input 0.1.0)

### Added
- **`src/ds4_rumble.rs`:** Direct write-only Windows HID rumble driver for DualShock 4-compatible Bluetooth controllers (`VID_054C&PID_09CC` and `VID_054C&PID_05C4`) using `WriteFile` with Report ID `0x11` (`0xF1` motor-only flag + IEEE CRC-32 with `0xA2` header, zero-padded to `OutputReportByteLength`, typically 547 bytes). Includes wired USB Report `0x05` fallback (untested).
- Dedicated background rumble worker thread with call deduplication, 450 ms keepalive while vibrating, automatic HID re-enumeration on reconnect, and guaranteed stop packet (`0, 0`) on release, ROM close, or plugin shutdown.
- `THIRD_PARTY_LICENSES.txt` containing full attribution notices and license texts for all 122 statically linked runtime crates, 18 active compile-time dependencies (12 proc-macros and 6 build-script crates), and embedded UI fonts.
- `BUILDING.md` documenting reproducible 32-bit Windows builds with `--remap-path-prefix`.

### Fixed
- **`vendor/gilrs-core/src/platform/windows_wgi/gamepad.rs`:** Restored `self.wgi_gamepad.is_some() || ...` in `is_ff_supported()` so Xbox 360 (`045E:028E`) and other WGI `Gamepad`-class controllers report rumble support even when `RawGameController.ForceFeedbackMotors()` returns `0` motors.
- **`src/gui.rs`:** **`Test rumble (hold)`** now uses the controller's live `Rumble strength` slider value instead of hardcoded `1.0`.

### Changed
- **`src/plugin.rs`:** Plugin display name changed to `TDug N64 Input 0.1.0 (DS4 BT Rumble)` so the DLL can coexist alongside upstream `TDug_N64_Input.dll` in Project64.
- **`Cargo.toml`:** Added Win32 HID/SetupAPI/FileSystem/IO features to the existing `windows-sys` dependency and set `debug = false` in `[profile.release]`.
