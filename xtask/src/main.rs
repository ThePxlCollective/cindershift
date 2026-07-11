//! Cindershift project automation.
//!
//! Run with `cargo xtask <command>`. Available commands:
//!   doctor          check for required toolchain components
//!   test-all        run all tests across the workspace
//!   build-all       build the release binary
//!   ci-check        fmt + clippy + test + build (full quality gate)
//!   platform-matrix print current platform support status
//!   resource-check  binary size + reminder for manual CPU/memory checks
//!   doc-check       verify release docs are internally consistent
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
        "doc-check" => doc_check(),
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
            eprintln!("  doc-check       verify release docs are consistent");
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

    println!("\n[4/5] cargo build --release");
    if cargo(&["build", "--release"]) != ExitCode::SUCCESS {
        eprintln!("  FAIL — fix build errors before committing");
        all_ok = false;
    } else {
        println!("  PASS");
        print_binary_size();
    }

    println!("\n[5/5] release doc consistency");
    if doc_check() != ExitCode::SUCCESS {
        eprintln!("  FAIL — reconcile the release docs (see above)");
        all_ok = false;
    } else {
        println!("  PASS");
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
    println!("=== Platform Matrix (v0.3.4) ===");
    println!("                        Windows     macOS         Linux");
    println!("Warmth/brightness       verified    experimental  experimental");
    println!("Red modes               verified    not-impl      not-impl");
    println!("Red cursor              verified    not-impl      not-impl");
    println!("Tray / menu bar         verified    experimental  experimental");
    println!("Settings window         verified    not-impl      not-impl");
    println!("Keyboard hotkeys        verified    experimental  experimental");
    println!("Mouse bindings          verified    not-impl      not-impl");
    println!("Location scheduling     verified    experimental  experimental");
    println!("Autostart               verified    experimental  experimental");
    println!("Quit / reset            verified    experimental  experimental");
    println!("================================");
    println!("Windows is the only supported release platform. macOS and Linux are");
    println!("experimental and unverified (never run on real hardware).");
    println!("See docs/PLATFORM_MATRIX.md for the canonical, detailed matrix.");
    ExitCode::SUCCESS
}

/// Verify the release documentation is internally consistent: version, privacy /
/// networking claims, a single canonical platform matrix, and a test count that
/// matches the source. Pure per-check logic lives in the helpers below so it can
/// be unit-tested without touching the filesystem.
fn doc_check() -> ExitCode {
    println!("=== Release Doc Consistency ===");
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();

    let cargo = read("Cargo.toml");
    let version = parse_cargo_version(&cargo).unwrap_or_default();
    println!("Package version: {version}");

    let mut problems = Vec::new();
    problems.extend(version_problems(
        &version,
        &read("CHANGELOG.md"),
        &read("docs/PROJECT_STATE.md"),
    ));
    problems.extend(privacy_problems(&cargo, &read("docs/PRIVACY.md")));
    problems.extend(platform_problems(
        &read("docs/PLATFORM_MATRIX.md"),
        std::path::Path::new("PLATFORM_MATRIX.md").exists(),
        &read("PLATFORM_MATRIX.md"),
    ));

    let actual_tests = count_tests_in_src("src");
    problems.extend(test_count_problems(
        &read("docs/PROJECT_STATE.md"),
        actual_tests,
    ));
    println!("Automated tests counted in src: {actual_tests}");

    println!("===============================");
    if problems.is_empty() {
        println!("Doc consistency: PASS");
        ExitCode::SUCCESS
    } else {
        for p in &problems {
            eprintln!("  FAIL: {p}");
        }
        println!("Doc consistency: FAIL ({} issue(s))", problems.len());
        ExitCode::FAILURE
    }
}

/// The `version = "x.y.z"` from the `[package]` section of a Cargo.toml.
fn parse_cargo_version(cargo_toml: &str) -> Option<String> {
    cargo_toml
        .lines()
        .find_map(|l| l.trim().strip_prefix("version = \""))
        .and_then(|rest| rest.split('"').next())
        .map(str::to_string)
}

/// Count `#[test]` attributes across all `.rs` files under `dir` (recursively).
fn count_tests_in_src(dir: &str) -> usize {
    fn walk(path: &std::path::Path, count: &mut usize) {
        let Ok(entries) = std::fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, count);
            } else if p.extension().is_some_and(|e| e == "rs") {
                if let Ok(text) = std::fs::read_to_string(&p) {
                    *count += count_test_attrs(&text);
                }
            }
        }
    }
    let mut count = 0;
    walk(std::path::Path::new(dir), &mut count);
    count
}

/// Count `#[test]` attribute lines in one source string.
fn count_test_attrs(source: &str) -> usize {
    source.lines().filter(|l| l.trim() == "#[test]").count()
}

/// The changelog must have an entry for this version, and PROJECT_STATE must name
/// it, so the docs never lag the package version.
fn version_problems(version: &str, changelog: &str, project_state: &str) -> Vec<String> {
    let mut out = Vec::new();
    if version.is_empty() {
        out.push("could not parse the package version from Cargo.toml".into());
        return out;
    }
    if !changelog.contains(version) {
        out.push(format!("CHANGELOG.md has no entry for version {version}"));
    }
    if !project_state.contains(version) {
        out.push(format!(
            "docs/PROJECT_STATE.md does not mention version {version}"
        ));
    }
    out
}

/// If the crate has the networking dependency, the privacy doc must not make the
/// old absolute "never touches the internet" claim, and must disclose the
/// OpenStreetMap / Nominatim lookup and the offline manual-coordinate path.
fn privacy_problems(cargo_toml: &str, privacy: &str) -> Vec<String> {
    let mut out = Vec::new();
    let has_network = cargo_toml.contains("ureq");
    let lower = privacy.to_lowercase();
    let false_absolutes = [
        "does not communicate with the internet",
        "no network calls of any kind",
        "it does not communicate with the internet",
    ];
    if has_network {
        for phrase in false_absolutes {
            if lower.contains(phrase) {
                out.push(format!(
                    "docs/PRIVACY.md still claims \"{phrase}\" but the app makes network requests"
                ));
            }
        }
        if !lower.contains("openstreetmap") && !lower.contains("nominatim") {
            out.push("docs/PRIVACY.md does not disclose the OpenStreetMap/Nominatim lookup".into());
        }
        if !lower.contains("coordinates") {
            out.push("docs/PRIVACY.md does not mention the offline manual-coordinate path".into());
        }
    }
    out
}

/// There must be exactly one canonical platform matrix (docs/PLATFORM_MATRIX.md),
/// it must describe macOS/Linux as experimental/unsupported, and any root-level
/// duplicate must be clearly marked historical rather than presenting rival claims.
fn platform_problems(canonical: &str, root_exists: bool, root: &str) -> Vec<String> {
    let mut out = Vec::new();
    if canonical.trim().is_empty() {
        out.push("docs/PLATFORM_MATRIX.md is missing or empty".into());
    } else {
        let lower = canonical.to_lowercase();
        if !lower.contains("experimental") && !lower.contains("unsupported") {
            out.push(
                "docs/PLATFORM_MATRIX.md does not describe macOS/Linux as experimental/unsupported"
                    .into(),
            );
        }
    }
    if root_exists && !root.to_lowercase().contains("historical") {
        out.push(
            "a second PLATFORM_MATRIX.md exists at the repo root and is not marked historical"
                .into(),
        );
    }
    out
}

/// PROJECT_STATE must carry a machine-checkable test count that matches the source,
/// so a stale "N tests pass" claim is caught. The marker is a line like
/// `Automated tests: 57`.
fn test_count_problems(project_state: &str, actual: usize) -> Vec<String> {
    match extract_marked_count(project_state, "Automated tests:") {
        None => vec!["docs/PROJECT_STATE.md is missing an `Automated tests: <n>` marker".into()],
        Some(claimed) if claimed != actual => vec![format!(
            "docs/PROJECT_STATE.md claims {claimed} automated tests but the source has {actual}"
        )],
        Some(_) => Vec::new(),
    }
}

/// Extract the integer following `marker` on the line that contains it.
fn extract_marked_count(text: &str, marker: &str) -> Option<usize> {
    let line = text.lines().find(|l| l.contains(marker))?;
    let after = line.split(marker).nth(1)?;
    let digits: String = after
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_version_from_cargo_toml() {
        let toml = "[package]\nname = \"cindershift\"\nversion = \"0.3.4\"\nedition = \"2021\"\n";
        assert_eq!(parse_cargo_version(toml).as_deref(), Some("0.3.4"));
    }

    #[test]
    fn counts_only_test_attributes() {
        let src = "#[test]\nfn a() {}\n    #[test]\n    fn b() {}\n#[cfg(test)]\nfn c() {}\n";
        assert_eq!(count_test_attrs(src), 2);
    }

    #[test]
    fn version_problems_flag_missing_changelog_and_state() {
        // Both present -> no problems.
        assert!(version_problems("0.3.4", "## v0.3.4", "Version 0.3.4").is_empty());
        // Missing from each -> one problem apiece.
        assert_eq!(
            version_problems("0.3.4", "nothing", "Version 0.3.4").len(),
            1
        );
        assert_eq!(version_problems("0.3.4", "## v0.3.4", "nothing").len(), 1);
    }

    #[test]
    fn privacy_problems_catch_false_absolute_claim() {
        let cargo = "ureq = { version = \"2\" }";
        let bad = "Cindershift does not communicate with the internet. Ever.";
        assert!(!privacy_problems(cargo, bad).is_empty());
    }

    #[test]
    fn privacy_problems_pass_a_truthful_doc() {
        let cargo = "ureq = { version = \"2\" }";
        let good = "A place lookup sends your query to OpenStreetMap Nominatim over HTTPS. \
                    Entering coordinates stays offline.";
        assert!(privacy_problems(cargo, good).is_empty());
    }

    #[test]
    fn privacy_problems_ignored_without_network_dep() {
        // No ureq -> the absolute claim would be fine (not our case, but exercised).
        let cargo = "serde = \"1\"";
        let doc = "It does not communicate with the internet.";
        assert!(privacy_problems(cargo, doc).is_empty());
    }

    #[test]
    fn platform_problems_flag_unmarked_duplicate_matrix() {
        let canonical = "macOS and Linux are experimental and unverified.";
        // No root duplicate -> clean.
        assert!(platform_problems(canonical, false, "").is_empty());
        // Root duplicate not marked historical -> one problem.
        assert_eq!(
            platform_problems(canonical, true, "rival claims here").len(),
            1
        );
        // Root duplicate marked historical -> clean.
        assert!(platform_problems(canonical, true, "HISTORICAL — superseded").is_empty());
    }

    #[test]
    fn platform_problems_flag_missing_experimental_wording() {
        let canonical = "macOS and Linux are done and ready.";
        assert!(!platform_problems(canonical, false, "").is_empty());
    }

    #[test]
    fn test_count_marker_matches() {
        let state = "Automated tests: 57 (run cargo test)";
        assert!(test_count_problems(state, 57).is_empty());
        assert_eq!(test_count_problems(state, 58).len(), 1);
        assert_eq!(test_count_problems("no marker here", 57).len(), 1);
    }

    #[test]
    fn extract_marked_count_reads_the_integer() {
        assert_eq!(
            extract_marked_count("Automated tests: 57 total", "Automated tests:"),
            Some(57)
        );
        assert_eq!(extract_marked_count("nothing", "Automated tests:"), None);
    }
}
