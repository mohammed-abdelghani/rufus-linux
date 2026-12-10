//! Report generation: report.json (machine), report.md (human),
//! junit.xml (CI), GitHub step summary and ::error:: annotations.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    Fail,
    Skip,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckResult {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioResult {
    pub id: String,
    pub status: Status,
    /// why a scenario was skipped (required when status == Skip)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip_reason: Option<String>,
    pub duration_secs: f64,
    /// "Emulated (QEMU)" or "Real hardware" — every row is labeled
    pub environment: String,
    pub checks: Vec<CheckResult>,
    /// first failing check name, for quick triage
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failing_check: Option<String>,
    /// tail of the serial/rufus log for failures
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_tail: Option<String>,
    /// reproduction command
    #[serde(default)]
    pub repro: String,
    /// artifact paths (serial log, dumps, ...) relative to report dir
    #[serde(default)]
    pub artifacts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvInfo {
    pub accel: String, // "KVM" or "TCG"
    pub qemu_version: String,
    pub ovmf_version: String,
    pub seabios_version: String,
    pub rufus_version: String,
    pub commit: String,
    pub kernel: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub generated_at: String,
    pub mode: String,
    pub env: EnvInfo,
    pub totals: Totals,
    pub results: Vec<ScenarioResult>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Totals {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
}

impl Report {
    pub fn new(mode: &str, env: EnvInfo) -> Self {
        Report {
            generated_at: chrono_like_now(),
            mode: mode.into(),
            env,
            totals: Totals::default(),
            results: Vec::new(),
        }
    }

    pub fn push(&mut self, r: ScenarioResult) {
        match r.status {
            Status::Pass => self.totals.passed += 1,
            Status::Fail => self.totals.failed += 1,
            Status::Skip => self.totals.skipped += 1,
        }
        self.totals.total += 1;
        self.results.push(r);
    }

    pub fn has_failures(&self) -> bool {
        self.totals.failed > 0
    }
}

fn chrono_like_now() -> String {
    // no chrono dep: seconds since epoch is fine for reports; CI adds its own timestamp
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("unix:{secs}")
}

pub fn write_json(rep: &Report, dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join("report.json"), serde_json::to_string_pretty(rep)?)?;
    Ok(())
}

pub fn write_junit(rep: &Report, dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    let mut x = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites>\n");
    let mut cases = String::new();
    for r in &rep.results {
        let name = xml_escape(&r.id);
        match r.status {
            Status::Pass => cases.push_str(&format!(
                "  <testcase name=\"{name}\" classname=\"e2e\" time=\"{:.1}\"/>\n",
                r.duration_secs
            )),
            Status::Fail => {
                let msg = r
                    .failing_check
                    .clone()
                    .unwrap_or_else(|| "scenario failed".into());
                cases.push_str(&format!(
                    "  <testcase name=\"{name}\" classname=\"e2e\" time=\"{:.1}\">\n    <failure message=\"{}\">{}</failure>\n  </testcase>\n",
                    r.duration_secs,
                    xml_escape(&msg),
                    xml_escape(r.log_tail.as_deref().unwrap_or(""))
                ));
            }
            Status::Skip => cases.push_str(&format!(
                "  <testcase name=\"{name}\" classname=\"e2e\" time=\"{:.1}\">\n    <skipped message=\"{}\"/>\n  </testcase>\n",
                r.duration_secs,
                xml_escape(r.skip_reason.as_deref().unwrap_or("skipped"))
            )),
        }
    }
    x.push_str(&format!(
        " <testsuite name=\"rufus-linux-e2e\" tests=\"{}\" failures=\"{}\" skipped=\"{}\" time=\"0\">\n",
        rep.totals.total, rep.totals.failed, rep.totals.skipped
    ));
    x.push_str(&cases);
    x.push_str(" </testsuite>\n</testsuites>\n");
    fs::write(dir.join("junit.xml"), x)?;
    Ok(())
}

/// Human-readable Markdown report.
pub fn render_md(rep: &Report) -> String {
    let mut s = String::new();
    s.push_str("# rufus-linux e2e test report\n\n");
    s.push_str(&format!(
        "- generated: {}\n- mode: {}\n- environment: {} (accel: {})\n- QEMU: {} / OVMF: {} / SeaBIOS: {}\n- rufus-linux: {} @ {}\n\n",
        rep.generated_at,
        rep.mode,
        "Emulated (QEMU)",
        rep.env.accel,
        rep.env.qemu_version,
        rep.env.ovmf_version,
        rep.env.seabios_version,
        rep.env.rufus_version,
        rep.env.commit,
    ));
    s.push_str(&format!(
        "**Total: {} — passed: {} — failed: {} — skipped: {}**\n\n",
        rep.totals.total, rep.totals.passed, rep.totals.failed, rep.totals.skipped
    ));
    s.push_str("| scenario | result | duration | environment | notes |\n");
    s.push_str("|---|---|---|---|---|\n");
    for r in &rep.results {
        let mark = match r.status {
            Status::Pass => "PASS",
            Status::Fail => "**FAIL**",
            Status::Skip => "skip",
        };
        let note = r
            .skip_reason
            .clone()
            .or_else(|| r.failing_check.clone())
            .unwrap_or_default();
        s.push_str(&format!(
            "| `{}` | {} | {:.0}s | {} | {} |\n",
            r.id, mark, r.duration_secs, r.environment, note
        ));
    }
    s.push('\n');
    for r in rep.results.iter().filter(|r| r.status == Status::Fail) {
        s.push_str(&format!("## Failure: `{}`\n\n", r.id));
        if let Some(fc) = &r.failing_check {
            s.push_str(&format!("- failing check: `{fc}`\n"));
        }
        for c in r.checks.iter().filter(|c| !c.ok) {
            s.push_str(&format!("- check `{}`: {}\n", c.name, c.detail));
        }
        if !r.repro.is_empty() {
            s.push_str(&format!("- reproduce: `{}`\n", r.repro));
        }
        if let Some(tail) = &r.log_tail {
            s.push_str("\n```\n");
            s.push_str(tail);
            s.push_str("\n```\n");
        }
        s.push('\n');
    }
    s
}

/// Write report.md and mirror it to $GITHUB_STEP_SUMMARY when running in CI.
pub fn write_md(rep: &Report, dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    let md = render_md(rep);
    fs::write(dir.join("report.md"), &md)?;
    if let Ok(summary) = std::env::var("GITHUB_STEP_SUMMARY") {
        use std::io::Write;
        if let Ok(mut f) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(summary)
        {
            let _ = f.write_all(md.as_bytes());
        }
    }
    Ok(())
}

/// Emit GitHub ::error:: annotations for every failed scenario.
pub fn github_annotations(rep: &Report) {
    if std::env::var("GITHUB_ACTIONS").is_err() {
        return;
    }
    for r in rep.results.iter().filter(|r| r.status == Status::Fail) {
        let msg = format!(
            "e2e {} failed: {}",
            r.id,
            r.failing_check.clone().unwrap_or_default()
        );
        println!("::error title=e2e::{msg}");
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> EnvInfo {
        EnvInfo {
            accel: "KVM".into(),
            qemu_version: "qemu".into(),
            ovmf_version: "ovmf".into(),
            seabios_version: "seabios".into(),
            rufus_version: "0.0.0-test".into(),
            commit: "abc".into(),
            kernel: "test".into(),
        }
    }

    #[test]
    fn report_counts_and_renders() {
        let mut rep = Report::new("quick", env());
        rep.push(ScenarioResult {
            id: "a".into(),
            status: Status::Pass,
            skip_reason: None,
            duration_secs: 1.0,
            environment: "Emulated (QEMU)".into(),
            checks: vec![],
            failing_check: None,
            log_tail: None,
            repro: String::new(),
            artifacts: vec![],
        });
        rep.push(ScenarioResult {
            id: "b".into(),
            status: Status::Fail,
            skip_reason: None,
            duration_secs: 2.0,
            environment: "Emulated (QEMU)".into(),
            checks: vec![CheckResult {
                name: "write".into(),
                ok: false,
                detail: "exit 1".into(),
            }],
            failing_check: Some("write".into()),
            log_tail: Some("tail".into()),
            repro: "cargo xtask e2e --filter b".into(),
            artifacts: vec![],
        });
        rep.push(ScenarioResult {
            id: "c".into(),
            status: Status::Skip,
            skip_reason: Some("needs root".into()),
            duration_secs: 0.0,
            environment: "Emulated (QEMU)".into(),
            checks: vec![],
            failing_check: None,
            log_tail: None,
            repro: String::new(),
            artifacts: vec![],
        });
        assert_eq!(rep.totals.total, 3);
        assert_eq!(rep.totals.failed, 1);
        assert!(rep.has_failures());
        let md = render_md(&rep);
        assert!(md.contains("**FAIL**"));
        assert!(md.contains("skipped: 1"));
    }
}
