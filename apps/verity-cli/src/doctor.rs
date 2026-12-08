//! `verity doctor` (docs/04-doctor.md): static rules, plus session rules with
//! `--session`. The per-user facts are read here, in the user's own session.

use anyhow::{bail, Context};
use serde_json::{json, Value};
use verity_ipc::agent;

use crate::call;

const USAGE: &str = "usage: verity doctor [--session <id>] [--json]";

pub fn doctor(args: &[&str]) -> anyhow::Result<()> {
    let mut session: Option<i64> = None;
    let mut as_json = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--json" => as_json = true,
            "--session" => {
                let v = it.next().context(USAGE)?;
                session = Some(v.parse().context("session id must be a number")?);
            }
            _ => bail!(USAGE),
        }
    }
    let games = call("games.list", json!({}))?;
    let facts = agent::doctor_facts(&agent::game_exes(&games));
    let report = call(
        "doctor.run",
        json!({ "session_id": session, "agent": facts }),
    )?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print(&report);
    }
    Ok(())
}

fn value(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

fn print(r: &Value) {
    let findings = r["findings"].as_array().cloned().unwrap_or_default();
    let checked = r["rules_checked"].as_array().map_or(0, Vec::len);
    if findings.is_empty() {
        println!("No problems found ({checked} checks).");
        return;
    }
    println!("{} finding(s) from {checked} checks:\n", findings.len());
    for f in &findings {
        println!(
            "[{}] {}  ({}, {} confidence)",
            f["rule_id"].as_str().unwrap_or("?"),
            f["title"].as_str().unwrap_or(""),
            f["severity"].as_str().unwrap_or("?"),
            f["confidence"].as_str().unwrap_or("?")
        );
        for e in f["evidence"].as_array().into_iter().flatten() {
            let unit = e["unit"].as_str().unwrap_or("");
            println!(
                "    {}: {}{}{}",
                e["name"].as_str().unwrap_or(""),
                value(&e["value"]),
                if unit.is_empty() || unit.starts_with('%') {
                    ""
                } else {
                    " "
                },
                unit
            );
        }
        println!("    {}", f["explanation"].as_str().unwrap_or(""));
        for a in f["remedy"]["actions"].as_array().into_iter().flatten() {
            println!(
                "    fix: verity actions plan {}",
                a["id"].as_str().unwrap_or("")
            );
        }
        for s in f["remedy"]["steps"].as_array().into_iter().flatten() {
            println!("    - {}", s.as_str().unwrap_or(""));
        }
        println!();
    }
}
