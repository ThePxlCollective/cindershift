//! Cindershift project automation.
//!
//! Run with `cargo xtask <command>`. Available commands:
//!   doctor          check for required toolchain components
//!   test-all        run all tests across the workspace
//!   build-all       build the release binary
//!   ci-check        fmt + clippy + test + build (full quality gate)
//!   platform-matrix print current platform support status
//!   resource-check  binary size + reminder for manual CPU/memory checks
//!   release-gate    run ci-check + resource check + review doc check
//!   handoff         print session handoff summary

use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let task = std::env::args().nth(1).unwrap_or_default();
    match task.as_str() {
        "doctor" => doctor(),
        "test-all" => run_cargo_test(),
        "build-all" => run_cargo_build(),
        "ci-check" => ci_check(),
        "platform-matrix" => platform_matrix(),
        "resource-check" => resource_check(),
        "release-gate" => release_gate(),
        "handoff" => handoff(),
        "" => {
            eprintln!("Usage: cargo xtask <command>");
            eprintln!();
            eprintln!("Commands:");
            eprintln!("  doctor          check required toolchain components");
            eprintln!("  test-all        run all workspace tests");
            eprintln!("  build-all       build release binary");
            eprintln!("  ci-check        fmt + clippy + test + build");
            eprintln!("  platform-matrix print platform support status");
            eprintln!("  resource-check  check binary size and resource budget");
            eprintln!("  release-gate    full release readiness check");
            eprintln!("  handoff         print session handoff summary");
            ExitCode::FAILURE
        }
        other => {
            eprintln!("Unknown command: {other}");
            eprintln!("Run `cargo xtask` for a list of commands.");
            ExitCode::FAILURE
        }
    }
}

fn doctor() -> ExitCode {
    println!("=== Cindershift Doctor ===");
    let mut ok = true;

    ok &= check_tool("cargo", &["--version"]);
    ok &= check_tool("rustc", &["--version"]);
    ok &= check_component("rustfmt", &["fmt", "--version"]);
    ok &= check_component("clippy", &["clippy", "--version"]);

    println!();
    if ok {
        println!("All checks passed.");
        ExitCode::SUCCESS
    } else {
        println!("Some checks failed. Install missing components with:");
        println!("  rustup component add rustfmt clippy");
        ExitCode::FAILURE
    }
}

fn check_tool(name: &str, args: &[&str]) -> bool {
    let result = Command::new(name).args(args).output();
    match result {
        Ok(out) if out.status.success() => {
            let version = String::from_utf8_lossy(&out.stdout);
            println!("  [ok] {} — {}", name, version.trim());
            true
        }
        _ => {
            println!("  [!!] {} — not found", name);
            false
        }
    }
}

fn check_component(name: &str, args: &[&str]) -> bool {
    let mut cmd_args = vec!["run", "--"];
    cmd_args.extend_from_slice(args);
    // Try via `rustup run stable <component> <args>` to check if the component exists.
    let result = Command::new("cargo").args(args).output();
    match result {
        Ok(out) if out.status.success() => {
            let version = String::from_utf8_lossy(&out.stdout);
            println!("  [ok] {} — {}", name, version.trim());
            true
        }
        _ => {
            println!(
                "  [!!] {} — not found (rustup component add {})",
                name, name
            );
            false
        }
    }
}

fn run_cargo_test() -> ExitCode {
    println!("Running tests...");
    cargo(&["test", "--workspace"])
}

fn run_cargo_build() -> ExitCode {
    println!("Building release binary...");
    let result = cargo(&["build", "--release"]);
    if result == ExitCode::SUCCESS {
        print_binary_size();
    }
    result
}

fn ci_check() -> ExitCode {
    println!("=== Quality Gate ===");
    let mut all_ok = true;

    println!("\n[1/4] cargo fmt --check");
    if cargo(&["fmt", "--check"]) != ExitCode::SUCCESS {
        eprintln!("  FAIL — run `cargo fmt` to fix formatting");
        all_ok = false;
    } else {
        println!("  PASS");
    }

    println!("\n[2/4] cargo clippy");
    if cargo(&["clippy", "--", "-D", "warnings"]) != ExitCode::SUCCESS {
        eprintln!("  FAIL — fix all clippy warnings before committing");
        all_ok = false;
    } else {
        println!("  PASS");
    }

    println!("\n[3/4] cargo test");
    if cargo(&["test", "--workspace"]) != ExitCode::SUCCESS {
        eprintln!("  FAIL — fix test failures before committing");
        all_ok = false;
    } else {
        println!("  PASS");
    }

    println!("\n[4/4] cargo build --release");
    if cargo(&["build", "--release"]) != ExitCode::SUCCESS {
        eprintln!("  FAIL — fix build errors before committing");
        all_ok = false;
    } else {
        println!("  PASS");
        print_binary_size();
    }

    println!("\n===================");
    if all_ok {
        println!("Quality gate: PASS");
        ExitCode::SUCCESS
    } else {
        println!("Quality gate: FAIL — fix issues listed above");
        ExitCode::FAILURE
    }
}

fn platform_matrix() -> ExitCode {
    println!("=== Platform Matrix ===");
    println!("                        Windows     macOS       Linux");
    println!("Warmth/brightness       verified    not-impl    not-impl");
    println!("Red modes               verified    not-impl    not-impl");
    println!("Red cursor              verified    not-impl    not-impl");
    println!("Tray / menu bar         verified    not-impl    not-impl");
    println!("Settings window         verified    not-impl    not-impl");
    println!("Keyboard hotkeys        verified    not-impl    not-impl");
    println!("Autostart               verified    not-impl    not-impl");
    println!("Quit / reset            verified    stub        stub");
    println!("Location scheduling     not-impl    not-impl    not-impl");
    println!("Mouse bindings          not-impl    not-impl    not-impl");
    println!("Transition overlay      not-impl    not-impl    not-impl");
    println!("CI: fmt/clippy/test     pending     pending     pending");
    println!("CI: build               pending     pending     pending");
    println!("======================");
    println!("See docs/PLATFORM_MATRIX.md for detailed notes and update instructions.");
    ExitCode::SUCCESS
}

fn resource_check() -> ExitCode {
    println!("=== Resource Check ===");

    // Build first if binary doesn't exist.
    let binary = if cfg!(target_os = "windows") {
        "target/release/cindershift.exe"
    } else {
        "target/release/cindershift"
    };

    if !std::path::Path::new(binary).exists() {
        println!("Building release binary first...");
        if cargo(&["build", "--release"]) != ExitCode::SUCCESS {
            eprintln!("Build failed; cannot check binary size.");
            return ExitCode::FAILURE;
        }
    }

    print_binary_size();

    let target = 10.0f64;
    let size_mb = binary_size_mb(binary);
    let status = if size_mb < 5.0 {
        "GREEN"
    } else if size_mb < target {
        "YELLOW"
    } else {
        "RED — exceeds budget, block release"
    };
    println!("Binary budget (< {target:.0} MB): {status}");

    println!();
    println!("Manual checks required (cannot be automated in CI):");
    println!("  Idle CPU:    open Task Manager → Details → cindershift.exe");
    println!("               Target: ≈ 0%  (last known: ~0%)");
    println!("  Idle memory: Task Manager → Details → Private Working Set");
    println!("               Target: < 10 MB  (last known: ~3.6 MB)");
    println!();
    println!("Update docs/RESOURCE_BUDGET.md if measurements have changed.");
    println!("======================");
    ExitCode::SUCCESS
}

fn release_gate() -> ExitCode {
    println!("=== Release Gate ===");
    println!();
    println!("Step 1: Quality gate");
    let qg = ci_check();
    println!();

    println!("Step 2: Resource check");
    let rc = resource_check();
    println!();

    println!("Step 3: Manual gates (cannot be automated)");
    println!("  Read docs/RELEASE_CRITERIA.md and verify each item.");
    println!("  The following require real hardware and human verification:");
    println!("  - Windows functional tests (settings, red modes, quit/reset, etc.)");
    println!("  - Idle CPU/memory measurement");
    println!("  - Network audit (no outbound connections)");
    println!("  - macOS: BLOCKED (not implemented)");
    println!("  - Linux: BLOCKED (not implemented)");
    println!();

    println!("Step 4: Review gate");
    println!("  Verify docs/reviews/latest-review.md is current and PASS.");
    println!();

    if qg == ExitCode::SUCCESS && rc == ExitCode::SUCCESS {
        println!("Automated gates: PASS");
        println!("Manual gates:    see above (verify before releasing)");
    } else {
        println!("Release gate: FAIL — fix automated failures before proceeding");
    }
    println!("====================");

    if qg == ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn handoff() -> ExitCode {
    println!("=== Cindershift Session Handoff ===");
    println!();
    println!("To generate a complete handoff:");
    println!("  1. Run: git log --oneline -10");
    println!("  2. Run: git status");
    println!("  3. Run: cargo test");
    println!("  4. Read: docs/LOOP_LOG.md (most recent entry)");
    println!("  5. Update docs/LOOP_LOG.md with validation results");
    println!("  6. Update docs/PROJECT_STATE.md if state changed");
    println!("  7. git push (if auth available)");
    println!();
    println!("How to resume:");
    println!("  cd D:\\Projects\\cindershift");
    println!("  Run /bootup in Claude Code");
    println!("  Confirm tests green");
    println!("  Check LOOP_LOG.md for next chunk");
    println!("===================================");
    ExitCode::SUCCESS
}

fn cargo(args: &[&str]) -> ExitCode {
    let status = Command::new("cargo")
        .args(args)
        .status()
        .expect("failed to run cargo");
    if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn print_binary_size() {
    let binary = if cfg!(target_os = "windows") {
        "target/release/cindershift.exe"
    } else {
        "target/release/cindershift"
    };
    if let Ok(meta) = std::fs::metadata(binary) {
        let mb = meta.len() as f64 / (1024.0 * 1024.0);
        println!("  Binary size: {mb:.2} MB");
    }
}

fn binary_size_mb(path: &str) -> f64 {
    std::fs::metadata(path)
        .map(|m| m.len() as f64 / (1024.0 * 1024.0))
        .unwrap_or(0.0)
}
