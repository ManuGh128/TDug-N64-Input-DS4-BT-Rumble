# Building from Source

This fork builds as a standard Rust `cdylib` targeting 32-bit Windows (`x86`) for Project64 3.x.

## Option 1: MSVC Toolchain (Visual Studio Build Tools + Rust)

```powershell
rustup target add i686-pc-windows-msvc
cargo test --target i686-pc-windows-msvc --lib
cargo build --release --target i686-pc-windows-msvc --lib
```

The resulting DLL is at `target/i686-pc-windows-msvc/release/tdug_plugin.dll` (rename to `TDug_N64_Input_DS4.dll`).

## Option 2: Portable `i686-pc-windows-gnullvm` + `llvm-mingw` (No Visual Studio Required)

This is the toolchain used to produce the verified release binary (linked only against Windows UCRT and built-in system DLLs, with no external C++ runtime or MinGW DLL dependencies):

1. Install Rust (`stable-x86_64-pc-windows-gnullvm`) and add target `i686-pc-windows-gnullvm`:
   ```powershell
   rustup toolchain install stable-x86_64-pc-windows-gnullvm --target i686-pc-windows-gnullvm
   ```
2. Download a portable `ucrt-x86_64` release of [`llvm-mingw`](https://github.com/mstorsjo/llvm-mingw/releases) and add its `bin` folder to `PATH`.
3. Build with `i686-w64-mingw32-clang` as linker and `llvm-ar` as archiver:
   ```powershell
   $env:CARGO_TARGET_I686_PC_WINDOWS_GNULLVM_LINKER = "i686-w64-mingw32-clang"
   $env:CARGO_TARGET_I686_PC_WINDOWS_GNULLVM_AR = "llvm-ar"
   cargo test --target i686-pc-windows-gnullvm --lib
   cargo build --release --target i686-pc-windows-gnullvm --lib
   ```

## Stripping Local Paths for Public Releases

Rust embeds source file paths in panic metadata. Before publishing a compiled binary, remap your local project and Cargo paths via `RUSTFLAGS` (note: `rustc` evaluates `--remap-path-prefix` in reverse order, so put the most specific prefixes **last**):

```powershell
$env:RUSTFLAGS = @(
  "--remap-path-prefix=$env:USERPROFILE=/user",
  "--remap-path-prefix=$env:CARGO_HOME=/cargo",
  "--remap-path-prefix=$((Get-Location).Path)=/src"
) -join " "
cargo build --release --target i686-pc-windows-gnullvm --lib
```

## Verifying Exports

The compiled 32-bit DLL must export all 20 C ABI entry points required by Zilmar 1.1 / Mupen64Plus:
`CloseDLL`, `ConfigMain`, `ControllerCommand`, `DllAbout`, `DllConfig`, `DllTest`, `GetDllInfo`, `GetKeys`, `InitiateControllers`, `PluginGetVersion`, `PluginShutdown`, `PluginStartup`, `ReadController`, `RomClosed`, `RomOpen`, `RumbleCommand`, `SDL_KeyDown`, `SDL_KeyUp`, `WM_KeyDown`, `WM_KeyUp`.
