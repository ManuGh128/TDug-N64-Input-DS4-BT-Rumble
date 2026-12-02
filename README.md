# TDug N64 Input Plugin 0.1.0 — DS4 Bluetooth HID & Xbox 360 WGI Rumble Mod (Windows x86)

An unofficial 32-bit Windows modification of **[TDug N64 Input Plugin 0.1.0](https://github.com/tdug/n64_controller_plugin)** that enables **Rumble Pak vibration** in **Project64 3.0.1** for both **DualShock 4-compatible Bluetooth controllers (`VID_054C&PID_09CC`)** and **Xbox 360-compatible USB controllers (`VID_045E&PID_028E`)** — keeping TDug's existing button and stick input unchanged, without installing virtual controller drivers or XInput wrappers.

> **Upstream project:** Based on [TDug N64 Input Plugin 0.1.0](https://github.com/tdug/n64_controller_plugin) by **Tom Dugovic** (MIT License). All original features (button/stick mapping, analog calibration, octagon gate, macros, presets, and `gilrs` input reading) are preserved intact.

---

## Download

Prebuilt self-contained Windows (32-bit x86) packages (`TDug-N64-Input-DS4-BT-Rumble-v0.1.0-win-x86.zip`) are distributed via **GitHub Releases**. Each release ZIP includes `TDug_N64_Input_DS4.dll`, `README.md`, `LICENSE`, `THIRD_PARTY_LICENSES.txt`, and `SHA256.txt` — no external files or instructions are required.

To compile from source yourself, see [`BUILDING.md`](BUILDING.md). For a summary of changes from upstream TDug 0.1.0, see [`CHANGELOG.md`](CHANGELOG.md).

---

## Tested vs. Untested Compatibility

### Tested and Verified
Both modes below were physically tested and verified using the **exact same clean DLL (`TDug_N64_Input_DS4.dll`, verified against [`SHA256.txt`](SHA256.txt))** on **Windows 11 Pro** (64-bit host running 32-bit **Project64 3.0.1**) with ***The Legend of Zelda: Ocarina of Time***:

- **Bluetooth mode — generic third-party DS4-compatible controller (`VID_054C&PID_09CC`):**
  - Recognized by Windows as `Wireless Controller` over the built-in Windows Bluetooth HID stack (no extra drivers or virtual controllers).
  - Verified: controller detection, buttons, analog sticks, **`Test rumble (hold)`** (with **`Rumble strength`** scaling and immediate stop), and in-game **Rumble Pak** vibration in *Ocarina of Time*.
  - Verified that the controller remains in standard HID input mode (`Report ID 0x01`) so `gilrs` / `Windows.Gaming.Input` input continues working normally.
- **USB mode — Xbox 360-compatible controller (`VID_045E&PID_028E`):**
  - Recognized by Windows as `Xbox 360 Controller for Windows` over USB (where Windows exposes `Windows.Gaming.Input.Gamepad` with `RawGameController.ForceFeedbackMotors().Size() == 0`).
  - Verified: controller detection, buttons, analog sticks, **`Test rumble (hold)`**, and in-game **Rumble Pak** vibration in *Ocarina of Time*.

### Expected to Work / Implemented in Code, Not Yet Physically Tested
- **Windows 10** (expected to work via the same built-in `Windows.Gaming.Input` and Windows Bluetooth HID APIs, but **not yet physically tested** — physical testing was performed on **Windows 11 Pro** only).
- **Official Sony DualShock 4** controllers (v1 `VID_054C&PID_05C4` or v2 `VID_054C&PID_09CC`) over Bluetooth (only a generic third-party DS4-compatible `054C:09CC` controller has been physically tested so far).
- **Wired USB DualShock 4 fallback** (`Report ID 0x05`, 32-byte report).
- **Other Xbox / XInput-class controllers** beyond `VID_045E&PID_028E` (e.g., Xbox One / Series controllers).
- **Tremor Pak** (passed automated unit tests; not yet tested in-game).
- **Other N64 games** besides *Ocarina of Time*, and **other 32-bit Zilmar-spec 1.1 emulators** besides Project64 3.0.1.

### Not Supported
- **64-bit emulators** (such as Project64 4.x 64-bit) — this DLL is **32-bit (x86)** only.
- Bluetooth HID controllers whose Windows Hardware ID is not `054C:09CC` or `054C:05C4` (unless exposed as a `Windows.Gaming.Input.Gamepad` or exposing `ForceFeedbackMotors`), or third-party clones that do not accept standard DualShock 4 Bluetooth `0x11` output reports with CRC-32 (`0xA2`).

---

## Limitations

- **32-bit x86 Windows binary only:** Built for 32-bit Zilmar-spec 1.1 emulators (such as Project64 3.0.1). It cannot load in 64-bit emulators.
- **Unsigned community binary:** Not Authenticode code-signed (same as upstream TDug 0.1.0), so Windows SmartScreen or antivirus tools may display a warning; always verify `TDug_N64_Input_DS4.dll` against [`SHA256.txt`](SHA256.txt).
- **Shared configuration file:** Shares `%APPDATA%\tdug-n64\config.json` with upstream TDug. If you switch the same physical controller between Bluetooth DS4 mode (`054C:09CC`) and USB Xbox 360 mode (`045E:028E`), some button/trigger mappings may differ and require running **Guided setup** again.
- **Single-protocol DS4 Bluetooth output:** Targets standard DualShock 4 Bluetooth Report `0x11` (`0xF1` motor-only flag + CRC-32 `0xA2`). Generic controllers using proprietary non-DS4 vibration protocols are not supported.

---

## Why This Mod Exists & Technical Summary

Unmodified TDug 0.1.0 displays `This gamepad reports no rumble support` in two common Windows scenarios:

1. **Bluetooth DS4-compatible controllers (`054C:09CC`):** Windows' `Windows.Gaming.Input` exposes them only as generic `RawGameController` devices with `ForceFeedbackMotors.Count == 0`, so `gilrs` cannot drive their motors.
2. **USB Xbox 360 controllers (`045E:028E`):** Unmodified TDug 0.1.0's vendored `gilrs-core` checks only `RawGameController.ForceFeedbackMotors().Size() > 0`, which returns `0` for Xbox 360 controllers even though `Windows.Gaming.Input.Gamepad.SetVibration` is available.

### What Changed
- **Direct write-only HID rumble (`src/ds4_rumble.rs`):** Opens the DS4 HID interface in **write-only shared mode (`GENERIC_WRITE`, `FILE_SHARE_READ | FILE_SHARE_WRITE`)** on a dedicated background thread and sends DualShock 4 Bluetooth output reports via **`WriteFile`** (`Report ID 0x11`, 78-byte payload with `0xF1` motor-only flag and IEEE CRC-32 with `0xA2` header, zero-padded to `OutputReportByteLength`, typically 547 bytes).
- **Preserves `Report ID 0x01` input mode:** Does **not** call `HidD_SetOutputReport` and does **not** switch the controller into Bluetooth enhanced input mode (`Report ID 0x11`), preventing input loss under `Windows.Gaming.Input`.
- **WGI `Gamepad` detection fix (`vendor/gilrs-core/src/platform/windows_wgi/gamepad.rs`):** Restores `self.wgi_gamepad.is_some() || ...` in `is_ff_supported()` so Xbox 360 (`045E:028E`) and other WGI `Gamepad`-class controllers use `Gamepad.SetVibration`.
- **Live intensity, reconnect recovery, and guaranteed stop:** Maps TDug's `Rumble strength` slider (`0.0–1.0`) to both motors (`0–255`), applies the slider live to **`Test rumble (hold)`** (`src/gui.rs`), sends periodic keepalive updates while active, automatically re-opens the HID handle after controller reconnect, and guarantees a stop packet (`0, 0`) on release, ROM close, or exit.
- **Side-by-side plugin name (`src/plugin.rs`):** Identifies itself as **`TDug N64 Input 0.1.0 (DS4 BT Rumble)`** so it coexists cleanly next to the original `TDug_N64_Input.dll`.

---

## Requirements

- **OS:** **Windows 11 Pro** (physically tested and verified). **Windows 10** is listed as an expected requirement (same `Windows.Gaming.Input` and Windows Bluetooth HID APIs), but has **not yet been physically tested**.
- **Emulator:** **Project64 3.0.1** (32-bit x86).
- **Controller (verified modes):**
  - Bluetooth controller recognized by Windows as `Wireless Controller` with Hardware ID `VID_054C&PID_09CC` (physically tested with a generic third-party DS4-compatible controller; official Sony DualShock 4 v1 `VID_054C&PID_05C4` and v2 `VID_054C&PID_09CC` are also targeted in code, not yet physically tested), **or**
  - USB controller recognized by Windows as `Xbox 360 Controller for Windows` with Hardware ID `VID_045E&PID_028E`.
- **Runtime dependencies:** None beyond standard built-in Windows system DLLs (UCRT, `hid.dll`, `setupapi.dll`, `opengl32.dll`, etc.).

---

## Installation

> **Safety tip:** Do **not** delete or overwrite your existing Project64 input plugins (`Project64-Input.dll`, `PJ64_NRage.dll`, or the original `TDug_N64_Input.dll`). Keeping this DLL alongside them lets you roll back in two clicks.

1. **Close Project64** completely.
2. *(Recommended)* Verify `TDug_N64_Input_DS4.dll` against [`SHA256.txt`](SHA256.txt) in PowerShell:
   ```powershell
   Get-FileHash .\TDug_N64_Input_DS4.dll -Algorithm SHA256
   ```
3. Copy **`TDug_N64_Input_DS4.dll`** into Project64's input plugins folder, typically:
   ```text
   C:\Program Files (x86)\Project64 3.0\Plugin\Input\
   ```
   *(Windows will ask for administrator approval when copying into `Program Files (x86)`.)*
4. Launch **Project64**.
5. Go to **Options → Configuration… → Plugins**.
6. Under **Input (controller) plugin**, select:
   ```text
   TDug N64 Input 0.1.0 (DS4 BT Rumble)
   ```
7. Click **OK** (and restart Project64 if prompted).

---

## Configuration

This plugin uses TDug's standard configuration folder (`%APPDATA%\tdug-n64\config.json`), so existing TDug mappings are preserved automatically.

1. Connect your controller (Bluetooth or USB) before opening the configuration window.
2. In Project64, open **Options → Configure Controller Plugin…**.
3. On the **Controller 1** tab, make sure **Plugged in** is checked and confirm buttons and analog sticks respond normally (or run **Guided setup** on first use or after switching between Bluetooth DS4 mode and USB Xbox 360 mode).
4. Open the **Controller Pak** tab:
   - Set **Pak** to **Rumble Pak**.
   - Confirm that the status displays:
     ```text
     Host gamepad supports rumble ✔
     ```
   - Adjust **Rumble strength** (`0.0` to `1.0`) to your preferred intensity.

---

## Testing Vibration

### 1. Inside TDug's Config UI
- On the **Controller Pak** tab, press and hold **`Test rumble (hold)`**.
- Both motors should vibrate while held and stop immediately on release.
- Adjust **Rumble strength** and hold **`Test rumble (hold)`** again to verify intensity scaling.

### 2. In-Game (*The Legend of Zelda: Ocarina of Time*)
1. Start the ROM **after** selecting **Rumble Pak**, so the game detects the pak at boot.
2. Trigger a rumble event available from the start of the game:
   - Roll into a wall or tree,
   - Strike a stone wall with your sword,
   - Take damage from an enemy, or
   - Detonate a bomb.
   *(Note: Proximity vibration near secret grottos and Skulltulas in Ocarina of Time only activates after obtaining the **Stone of Agony** in-game.)*

### 3. Diagnostic Log (Optional)
TDug writes runtime logs to `%APPDATA%\tdug-n64\log.txt`. In Bluetooth DS4 mode (`054C:09CC`), a working session logs lines similar to:
```text
TDug N64 Input 0.1.0 (DS4 BT Rumble) starting (m64p=false)
DS4 HID rumble ready: 054c:09cc (bt, out_len=547)
DS4 HID rumble active: 054c:09cc level=255
DS4 HID rumble stopped: 054c:09cc
```

---

## Troubleshooting

- **Plugin does not appear in Project64:**
  - Verify `TDug_N64_Input_DS4.dll` is inside `Plugin\Input\` (not `Plugin\`).
  - Confirm Project64 is a **32-bit (x86)** build (e.g., 3.0.1), not 64-bit 4.x.
  - Right-click `TDug_N64_Input_DS4.dll` → **Properties** → if an **Unblock** checkbox is shown, check it and click **Apply**.
- **Still displays `This gamepad reports no rumble support`:**
  - Check your controller's Hardware ID in *Device Manager → Human Interface Devices → HID-compliant game controller → Properties → Details → Hardware Ids* (`VID_054C&PID_09CC` / `VID_054C&PID_05C4` for Bluetooth DS4, or `VID_045E&PID_028E` for USB Xbox 360).
  - Close applications that may exclusively lock or hide the HID device (e.g., DS4Windows, HidHide, or Steam Input exclusive mode).
- **Buttons/sticks stop responding after using another tool or browser test (Bluetooth DS4 mode):**
  - Some tools switch Bluetooth DS4 controllers into enhanced HID input mode (`Report ID 0x11`), which stops `Windows.Gaming.Input` from reading inputs. **Power off the controller completely and turn it back on** to return to standard `Report ID 0x01` mode.
- **`Test rumble (hold)` works, but the game does not vibrate:**
  - Confirm **Rumble Pak** is selected on **Controller 1** and **restart the ROM** so the game runs boot-time Rumble Pak detection.
- **Windows SmartScreen / Antivirus warning:**
  - Because this community build is unsigned, Windows Defender or SmartScreen may show a warning. Always verify the file hash against [`SHA256.txt`](SHA256.txt).

---

## Uninstalling / Rolling Back

1. In Project64, open **Options → Configuration… → Plugins** and switch **Input (controller) plugin** back to your original plugin (e.g., `TDug N64 Input 0.1.0` or `Project64 input plugin`).
2. Close Project64 and optionally delete `TDug_N64_Input_DS4.dll` from `Plugin\Input\`.
3. Your `%APPDATA%\tdug-n64\config.json` and save files are unaffected.

---

## Credits and Acknowledgements

### Original Project Author
- **Tom Dugovic** — Original author of **[TDug N64 Input Plugin](https://github.com/tdug/n64_controller_plugin)** (`0.1.0`), licensed under the **MIT License** (`Copyright (c) 2026 Tom Dugovic`).

### Direct Library Authors & Maintainers
- **`gilrs` (`0.11.2`) & vendored `gilrs-core` (`0.6.8`)** — **Mateusz Sieczko (`Arvamer`)** and the **GilRs Developers** (`Apache-2.0 / MIT`, [gitlab.com/gilrs-project/gilrs](https://gitlab.com/gilrs-project/gilrs)).
- **`egui` & `eframe` (`0.37.0`)** — **Emil Ernerfeldt** and contributors (`MIT OR Apache-2.0`, [github.com/emilk/egui](https://github.com/emilk/egui)).
- **`egui_plot` (`0.38.0`)** — **Emil Ernerfeldt**, **Jan Haller**, and **Sven Niederberger** (`MIT OR Apache-2.0`, [github.com/emilk/egui_plot](https://github.com/emilk/egui_plot)).
- **`async-hid` (`0.5.3`)** — **`sidit77`** (`MIT`, [github.com/sidit77/async-hid](https://github.com/sidit77/async-hid)).
- **`async-io` (`2.6.0`) & `futures-lite` (`2.6.1`)** — **Stjepan Glavina** and `smol-rs` / `futures-rs` contributors (`Apache-2.0 OR MIT`).
- **`serde` (`1.0.229`) & `serde_json` (`1.0.154`)** — **Erick Tryzelaar**, **David Tolnay**, and `serde-rs` contributors (`MIT OR Apache-2.0`).
- **`serde_yaml_ng` (`0.10.0`)** — **Antoine Catton** (`MIT`, [github.com/acatton/serde-yaml-ng](https://github.com/acatton/serde-yaml-ng)).
- **`web-time` (`1.1.0`)** — **`daxpedda`** (`MIT OR Apache-2.0`, [github.com/daxpedda/web-time](https://github.com/daxpedda/web-time)).
- **`windows-sys` (`0.61.2` / `0.52.0`) & `windows` (`0.61.3`)** — **Microsoft** (`MIT OR Apache-2.0`, [github.com/microsoft/windows-rs](https://github.com/microsoft/windows-rs)).

### Notable Indirect Dependencies & Embedded UI Fonts
- **`winit` (`0.30.13`) & `dpi` (`0.1.2`)** — **Pierre Krieger** and the `winit` contributors (`Apache-2.0` for `winit`; `Apache-2.0 AND MIT` for `dpi`).
- **`glutin` (`0.32.3`) & `glutin-winit` (`0.5.0`)** — **Kirill Chibisov** and `rust-windowing` contributors (`Apache-2.0` / `MIT`).
- **`glow` (`0.17.0`)** — **Joshua Groves** and **Dzmitry Malyshau** (`MIT OR Apache-2.0 OR Zlib`).
- **`accesskit` (`0.25.2`)** — **The AccessKit contributors** (`MIT OR Apache-2.0`).
- **`image` (`0.25.10`)** — **The `image-rs` Developers** (`MIT OR Apache-2.0`).
- **`libloading` (`0.8.9`)** — **Simonas Kazlauskas** (`ISC`).
- **`self_cell` (`1.3.0`)** — **Lukas Bergdoll** (dual-licensed `Apache-2.0 OR GPL-2.0-only`; distributed here under `Apache-2.0`).
- **`foldhash` (`0.2.0`)** — **Orson Peters** (`Zlib`).
- **`unicode-properties` (`0.1.5`, runtime) & `unicode-ident` (`1.0.27`, compile-time proc-macro)** — **Charles Lew** and **Manish Goregaokar** (`unicode-properties`); **David Tolnay** (`unicode-ident`) (`(MIT OR Apache-2.0) AND Unicode-3.0`).
- **`unsafe-libyaml` (`0.2.11`)** — **David Tolnay** (`MIT`).
- **Embedded UI fonts (`epaint_default_fonts` `0.37.0`):**
  - *Hack* (`Copyright 2018 Source Foundry Authors`, MIT License; derived from DejaVu / Bitstream Vera Sans Mono, `Copyright 2003 Bitstream Inc.`).
  - *Ubuntu-Light* (`Ubuntu Font License 1.0`).
  - *Noto Emoji* (`SIL Open Font License 1.1`).
  - *emoji-icon-font* / *egui-icons* (`Copyright (c) 2014 John Slegers`, MIT License).

### Protocol References, Build Tools & Target Specifications
- **The Chromium Project** (`device/gamepad/dualshock4_controller.cc`, `hid_writer_win.cc`) and **Simple DirectMedia Layer (SDL2)** (`SDL_hidapi_ps4.c`, `SDL_windows_gaming_input.c`) — public reference implementations for the DualShock 4 Bluetooth HID Output Report `0x11` (`0xF1` motor flag, CRC-32 seed `0xA2`) and Windows HID `WriteFile` buffer padding.
- **Rust (`rustc` / `cargo`)** and **`llvm-mingw`** (LLVM Project & MinGW-w64; `Apache-2.0 WITH LLVM-exception`) — toolchain used to compile the self-contained 32-bit `i686-pc-windows-gnullvm` UCRT binary.
- **Project64** (Zilmar Controller Spec 1.1) and **Mupen64Plus** (Input Plugin API 2.x) — target N64 emulator plugin specifications.

### Mandatory Licenses & Attribution
- This modification is distributed under the **MIT License** — see [`LICENSE`](LICENSE).
- Complete attribution notices and required full license texts (`Apache-2.0`, `ISC`, `Zlib`, `Unicode-3.0`, `SIL OFL-1.1`, `Ubuntu Font License 1.0`) for all 122 statically linked runtime crates, 18 active compile-time dependencies (12 proc-macros and 6 build-script crates), and embedded UI fonts are included in [`THIRD_PARTY_LICENSES.txt`](THIRD_PARTY_LICENSES.txt).
