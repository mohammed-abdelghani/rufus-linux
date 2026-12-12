//! cargo xtask — development tasks for rufus-linux.
//!
//!   cargo xtask e2e [--mode quick|full] [--filter SUBSTR] [--report-dir DIR]
//!                   [--update-golden] [--offline] [--keep] [--list]
//!   cargo xtask docs --report report.json [--out docs/TEST-RESULTS.md]
//!
//! The e2e harness runs rufus-linux inside QEMU guests (host kernel +
//! initramfs) against virtual USB/NVMe/virtio disks — no host root needed.

mod checks;
mod docs;
mod guest;
mod iso;
mod qemu;
mod report;
mod runner;
mod safety;
mod scenario;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

#[derive(Parser)]
#[command(name = "xtask")]
struct Cli {
    #[command(subcommand)]
    task: Task,
}

#[derive(Subcommand)]
enum Task {
    /// Run the end-to-end test matrix in QEMU
    E2e {
        /// quick = PR matrix, full = everything
        #[arg(long, default_value = "quick")]
        mode: String,
        /// only run scenarios whose id contains this substring
        #[arg(long)]
        filter: Option<String>,
        /// report output directory
        #[arg(long)]
        report_dir: Option<PathBuf>,
        /// (re)generate golden partition dumps instead of comparing
        #[arg(long)]
        update_golden: bool,
        /// never touch the network; missing images become skips
        #[arg(long)]
        offline: bool,
        /// keep per-scenario artifacts (target images, dumps)
        #[arg(long)]
        keep: bool,
        /// list scenarios and exit
        #[arg(long)]
        list: bool,
        /// scenarios to run in parallel (default 1 — deterministic)
        #[arg(long, default_value_t = 1)]
        jobs: usize,
    },
    /// Regenerate docs/TEST-RESULTS.md from a report.json
    Docs {
        /// report.json to base the doc on
        #[arg(long)]
        report: PathBuf,
        /// output file
        #[arg(long, default_value = "docs/TEST-RESULTS.md")]
        out: PathBuf,
    },
}

fn repo_root() -> PathBuf {
    // xtask lives in <repo>/test/xtask; manifest dir is the crate root,
    // so the repository root is two levels up
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .unwrap()
        .to_path_buf()
}

fn rufus_version(commit: &str) -> String {
    // version comes from the binary itself
    Command::new(repo_root().join("target/release/rufus-linux"))
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| format!("unknown ({commit})"))
}

fn git_commit() -> String {
    Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(repo_root())
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "unknown".into())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.task {
        Task::E2e {
            mode,
            filter,
            report_dir,
            update_golden,
            offline,
            keep,
            list,
            jobs,
        } => cmd_e2e(E2eOpts {
            quick: mode != "full",
            filter,
            report_dir,
            update_golden,
            offline,
            keep,
            list,
            jobs,
        }),
        Task::Docs { report, out } => {
            let text = std::fs::read_to_string(&report)?;
            let rep: report::Report = serde_json::from_str(&text)?;
            let root = repo_root();
            docs::generate(&rep, &root.join("test/hardware-reports"), &out)?;
            println!("wrote {}", out.display());
            Ok(())
        }
    }
}

struct E2eOpts {
    quick: bool,
    filter: Option<String>,
    report_dir: Option<PathBuf>,
    update_golden: bool,
    offline: bool,
    keep: bool,
    list: bool,
    jobs: usize,
}

fn cmd_e2e(o: E2eOpts) -> Result<()> {
    let root = repo_root();
    let cache = root.join("test/e2e/cache");
    let isos = cache.join("isos");
    std::fs::create_dir_all(&isos)?;

    // scenarios
    let mut scenarios = scenario::generate(o.quick);
    if let Some(f) = &o.filter {
        scenarios.retain(|s| s.id.contains(f.as_str()));
    }
    if o.list {
        for s in &scenarios {
            println!(
                "{:<42} {:?} {:?} dev={:?} img={:?}",
                s.id,
                s.mode,
                s.fs,
                s.device,
                s.image.as_ref().map(|i| i.id.clone())
            );
        }
        println!("{} scenarios", scenarios.len());
        return Ok(());
    }
    if scenarios.is_empty() {
        bail!("no scenarios matched");
    }

    // rufus binary under test
    let rufus_bin = root.join("target/release/rufus-linux");
    if !rufus_bin.exists() {
        println!("building rufus-linux (cargo build --release --locked)...");
        let st = Command::new("cargo")
            .args(["build", "--release", "--locked"])
            .current_dir(&root)
            .status()?;
        if !st.success() {
            bail!("cargo build failed");
        }
    }

    // manifest
    let manifest = iso::load_manifest(&root.join("test/e2e/manifest.json"))
        .context("test/e2e/manifest.json missing or invalid")?;

    // environment
    let accel = qemu::detect_accel();
    println!(
        "e2e accel: {} (qemu: {})",
        accel.name(),
        qemu::qemu_version()
    );
    let commit = git_commit();
    let env = qemu::env_info(accel, &rufus_version(&commit), &commit);

    // initramfs (built once, cached)
    let initramfs =
        guest::ensure_initramfs(&cache, &rufus_bin).context("building e2e initramfs")?;
    println!("initramfs: {}", initramfs.display());

    let kernel = guest::host_kernel()?;

    let guard = safety::SafetyGuard::new(vec![cache.clone(), root.join("test/e2e/reports")]);

    let write_timeout = if accel == qemu::Accel::Kvm {
        Duration::from_secs(600)
    } else {
        Duration::from_secs(1800)
    };
    let boot_timeout = if accel == qemu::Accel::Kvm {
        Duration::from_secs(120)
    } else {
        Duration::from_secs(300)
    };

    let ctx = runner::Ctx {
        repo: root.clone(),
        cache: cache.clone(),
        golden_dir: root.join("test/e2e/golden"),
        rufus_bin,
        initramfs,
        kernel,
        accel,
        manifest,
        guard,
        keep: o.keep,
        offline: o.offline,
        update_golden: o.update_golden,
        write_timeout,
        boot_timeout,
    };

    let report_dir = o.report_dir.unwrap_or_else(|| {
        cache
            .join("reports")
            .join(format!("run-{}", std::process::id()))
    });
    std::fs::create_dir_all(&report_dir)?;

    let mut rep = report::Report::new(if o.quick { "quick" } else { "full" }, env);

    // sequential by default; parallel only with explicit --jobs>1
    // (determinism: goldens and report order stay stable at jobs=1)
    if o.jobs <= 1 {
        for sc in &scenarios {
            print!("[{}] ... ", sc.id);
            std::io::Write::flush(&mut std::io::stdout())?;
            let r = runner::run_scenario(&ctx, sc);
            println!(
                "{} ({:.0}s)",
                match r.status {
                    report::Status::Pass => "PASS",
                    report::Status::Fail => "FAIL",
                    report::Status::Skip => "SKIP",
                },
                r.duration_secs
            );
            rep.push(r);
        }
    } else {
        // parallel: each scenario gets its own Ctx clone of shared state.
        // SafetyGuard uses interior mutability, so the Ctx can be shared.
        let ctx = std::sync::Arc::new(ctx);
        let results = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let counter = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let scenarios = std::sync::Arc::new(scenarios);
        let mut handles = Vec::new();
        for _ in 0..o.jobs.min(scenarios.len()) {
            let ctx = ctx.clone();
            let results = results.clone();
            let counter = counter.clone();
            let scenarios = scenarios.clone();
            handles.push(std::thread::spawn(move || loop {
                let i = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if i >= scenarios.len() {
                    break;
                }
                let sc = &scenarios[i];
                print!("[{}] ... ", sc.id);
                let _ = std::io::Write::flush(&mut std::io::stdout());
                let r = runner::run_scenario(&ctx, sc);
                println!(
                    "{} ({:.0}s)",
                    match r.status {
                        report::Status::Pass => "PASS",
                        report::Status::Fail => "FAIL",
                        report::Status::Skip => "SKIP",
                    },
                    r.duration_secs
                );
                results.lock().unwrap().push((i, r));
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let mut rs: Vec<_> = results.lock().unwrap().drain(..).collect();
        rs.sort_by_key(|(i, _)| *i);
        for (_, r) in rs {
            rep.push(r);
        }
    }

    report::write_json(&rep, &report_dir)?;
    report::write_junit(&rep, &report_dir)?;
    report::write_md(&rep, &report_dir)?;
    report::github_annotations(&rep);

    println!(
        "\ntotal={} pass={} fail={} skip={} report={}",
        rep.totals.total,
        rep.totals.passed,
        rep.totals.failed,
        rep.totals.skipped,
        report_dir.display()
    );
    if rep.has_failures() {
        bail!("e2e: {} scenario(s) failed", rep.totals.failed);
    }
    Ok(())
}
