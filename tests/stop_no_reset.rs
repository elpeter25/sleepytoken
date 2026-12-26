//! The guard that keeps a quota reset from restarting the night, tested end to end with the
//! shipped script: once an agent hits a limit, the stop condition retires it instead of letting
//! it come back on the fresh window.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

const PICKS: &str = r#"[{"title":"Night demo one","kind":"build","why":"came up twice","brief":"make hello.txt","candidates":[1]},{"title":"Night demo two","kind":"research","why":"came up once","brief":"write a report","candidates":[2]}]"#;

fn script(dir: &Path, name: &str, build: &str) -> PathBuf {
    let path = dir.join(format!("{name}.sh"));
    let body = format!(
        r#"#!/bin/sh
p="$1"
case "$p" in
  *"choosing work"*) echo "Sure, here is tonight's plan:"; echo '{PICKS}' ;;
  *"grill this idea"*) sleep 1; printf '# Grill\n\n1. What? Answer.\n' > GRILL.md; printf '# Spec\n\nhello.txt\n' > SPEC.md; echo grilled ;;
  *) {build} ;;
esac
"#
    );
    std::fs::write(&path, body).unwrap();
    path
}

fn toml_str(path: &Path) -> String {
    serde_json::to_string(&path.to_string_lossy()).unwrap()
}

fn agent_cmd(script: &Path) -> String {
    format!(r#"["sh", {}, "{{prompt}}"]"#, toml_str(script))
}

fn sleepytoken(root: &Path, config: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_sleepytoken"));
    cmd.env("SLEEPYTOKEN_HOME", root.join("state"))
        .env("SLEEPYTOKEN_NO_NOTIFY", "1")
        .env("NO_COLOR", "1")
        .arg("--config")
        .arg(config);
    cmd
}

#[test]
fn the_no_reset_stop_retires_the_agent_instead_of_resuming_it() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let notes = root.join("notes");
    let out_dir = root.join("nights");
    std::fs::create_dir_all(&notes).unwrap();
    std::fs::create_dir_all(root.join("norepos")).unwrap();
    std::fs::write(
        notes.join("ideas.md"),
        "# Ideas\n- [ ] Make a tiny hello file generator for the demo\n- [ ] Research how agents report usage limits\n",
    )
    .unwrap();

    // One line per invocation, so a second run after the reset is visible even if it is killed.
    let runs = root.join("sleepy-runs");
    let sleepy = script(
        root,
        "sleepy",
        &format!(
            r#"echo run >> '{}'; echo "You've hit your limit · try again in 2 seconds"; exit 1"#,
            runs.display()
        ),
    );
    let steady = script(
        root,
        "steady",
        r#"sleep 1; echo hello > hello.txt; printf '# Done\n\nmade hello.txt\n' > DONE.md; echo finished"#,
    );
    let guard = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/stop-after-limit.sh");

    // `out` goes in the config because the guard reads it there to find the night's events.
    let config = root.join("config.toml");
    std::fs::write(
        &config,
        format!(
            r#"out = {out}
retry_minutes = 1
max_tasks = 3
[sources]
only = ["markdown"]
markdown = [{notes}]
repos = [{norepos}]
[stops.no-reset]
command = ["sh", {guard}]
[agents.sleepy]
command = {sleepy}
stop = "no-reset"
[agents.steady]
command = {steady}
"#,
            out = toml_str(&out_dir),
            notes = toml_str(&notes),
            norepos = toml_str(&root.join("norepos")),
            guard = toml_str(&guard),
            sleepy = agent_cmd(&sleepy),
            steady = agent_cmd(&steady),
        ),
    )
    .unwrap();

    let out = sleepytoken(root, &config)
        .args([
            "run",
            "--for",
            "90s",
            "--agents",
            "sleepy,steady",
            "--max-tasks",
            "3",
        ])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stdout}\n{stderr}");

    let night = std::fs::read_dir(&out_dir)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let events = std::fs::read_to_string(night.join("events.jsonl")).unwrap();

    let runs = std::fs::read_to_string(&runs).unwrap_or_default();
    assert_eq!(
        runs.lines().count(),
        1,
        "sleepy ran again after the reset, so the guard did not hold:\n{events}"
    );
    assert!(
        events.contains(r#""kind":"limit","agent":"sleepy""#),
        "{events}"
    );
    assert!(
        !events.contains(r#""kind":"back","agent":"sleepy""#),
        "sleepy was scheduled back after its limit:\n{events}"
    );
    assert!(
        events.contains(r#"stop condition \"no-reset\""#),
        "the night does not say why sleepy stopped:\n{events}"
    );
}

#[test]
fn the_guard_stays_quiet_without_a_limit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let out_dir = root.join("nights");
    let night = out_dir.join("2026-12-26");
    std::fs::create_dir_all(&night).unwrap();
    std::fs::write(
        night.join("events.jsonl"),
        "{\"kind\":\"agent\",\"agent\":\"codex\"}\n",
    )
    .unwrap();
    let config = root.join("config.toml");
    std::fs::write(&config, format!("out = {}\n", toml_str(&out_dir))).unwrap();
    let guard = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/stop-after-limit.sh");

    let out = Command::new("sh")
        .arg(&guard)
        .env("SLEEPYTOKEN_HOME", root)
        .env("HOME", root)
        .output()
        .unwrap();
    let reply = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(reply.trim(), r#"{"stop": false}"#);
}
