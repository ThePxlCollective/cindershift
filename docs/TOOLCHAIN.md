# Toolchain

## Required

| Tool | Version | Install |
|------|---------|---------|
| Rust (stable) | 1.70+ (tested 1.96.1) | https://rustup.rs |
| rustfmt | bundled with Rust | `rustup component add rustfmt` |
| clippy | bundled with Rust | `rustup component add clippy` |

No other tools are required to build or test Cindershift.

## Development environment

| Item | Value |
|------|-------|
| Dev OS | Windows 11 Home 10.0.26200 |
| Dev toolchain | stable-x86_64-pc-windows-gnu |
| Dev hardware | Lenovo Legion 5 16IRX9, i9-14900HX, RTX 4060 |
| Display | Alienware AW3423DWF (QD-OLED) |

The GNU toolchain is used on the dev machine. Both GNU and MSVC toolchains produce
valid Windows PE binaries. CI uses MSVC (the GitHub Actions default).

## CI environment

| Platform | Runner | Toolchain |
|----------|--------|-----------|
| Windows | windows-latest | stable (MSVC default) |
| macOS | macos-latest | stable |
| Linux | ubuntu-latest | stable |

## xtask commands

```
cargo xtask doctor           # check for required components
cargo xtask test-all         # cargo test --workspace
cargo xtask build-all        # cargo build --release (main crate only)
cargo xtask ci-check         # fmt + clippy + test + build
cargo xtask platform-matrix  # print platform support status
cargo xtask resource-check   # binary size + remind about manual checks
cargo xtask release-gate     # full release readiness check
cargo xtask handoff          # generate session handoff document
```

## Manual quality gate (PowerShell)

```powershell
$env:PATH += ";$env:USERPROFILE\.cargo\bin"
cargo fmt --check
cargo clippy -- -D warnings
cargo test
cargo build --release
```

Or: `.\scripts\quality-gate.ps1`

## Targets installed

Currently only the dev target is installed. For cross-compilation targets:

```
rustup target add aarch64-apple-darwin          # macOS Apple Silicon
rustup target add x86_64-apple-darwin           # macOS Intel
rustup target add x86_64-unknown-linux-gnu      # Linux x86_64
```

Note: cross-compiling Windows binaries that use Win32 APIs from Linux/macOS is
not supported without a Windows SDK. Use GitHub Actions Windows runners for CI.

## Build outputs

| Build | Command | Output |
|-------|---------|--------|
| Debug | `cargo build` | `target/debug/cindershift.exe` |
| Release | `cargo build --release` | `target/release/cindershift.exe` |

The release build is ~2 MB; the debug build is larger and includes debug symbols.
Always install the release build: `cindershift install` (run after `cargo build --release`).

## Recording tool changes

If any new tool is added to the build/test/CI process, record it here with:
- Tool name and version
- Why it was added (link to DECISION_LOG.md if it was a significant decision)
- Install command
- Where it is used (CI, local dev, both)
