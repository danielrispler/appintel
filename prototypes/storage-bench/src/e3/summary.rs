//! `e3 summary`: tables built from `<out>` only (never from `results/`), written to
//! `<out>/summary.md`. Every table lists both candidates; a missing one is shown as missing.

use super::*;
use std::fmt::Write as _;

fn files(dir: &Path) -> Vec<(String, Value)> {
    let mut v: Vec<(String, Value)> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                .filter_map(|e| Some((e.file_name().to_string_lossy().to_string(), serde_json::from_str(&std::fs::read_to_string(e.path()).ok()?).ok()?)))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

fn ms(v: &Value) -> String {
    v.as_f64().map(|x| format!("{:.2}", x * 1e3)).unwrap_or_else(|| "—".into())
}

fn both(o: &mut String, fs: &[(String, Value)]) {
    for c in ["sqlite", "pg"] {
        if !fs.iter().any(|(n, _)| n.contains(&format!("-{c}-")) || n.starts_with(&format!("{c}-"))) {
            let _ = writeln!(o, "| {c} | missing |");
        }
    }
}

pub fn summary(out: &Path) -> Result<Value> {
    let mut o = String::new();
    writeln!(o, "# E3 summary (generated from `{}` only)\n", out.display())?;
    writeln!(o, "Times are milliseconds (p95 unless marked). Gate fields come from the raw files.\n")?;
    let raw = files(&out.join("raw"));
    writeln!(o, "## P1–P5\n\n| file | G1 | Q1 paths 6 | Q1 paths 12 | Q3 | Q4 | Q6 neighbourhood | Q5 p50 | Q7 | small commit | D2 reader |\n|---|---|---|---|---|---|---|---|---|---|---|")?;
    for (n, v) in &raw {
        let r = &v["p2_reads"];
        writeln!(o, "| {n} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |", v["g1_pass"], ms(&r["q1_paths_6"]["p95_s"]), ms(&r["q1_paths_12"]["p95_s"]), ms(&r["q3_requirement"]["p95_s"]), ms(&r["q4_affected"]["p95_s"]), ms(&r["q6_neighbourhood"]["p95_s"]), ms(&r["q5_any_leak"]["p50_s"]), ms(&r["q7_run_diff"]["p95_s"]), ms(&v["p1"]["history"]["by_files_changed"]["files<=2"]["p95_s"]), ms(&v["p5_d2"]["during_writes"]["p95_s"]))?;
    }
    both(&mut o, &raw);
    for (sub, title, gate) in [("cli", "P7 CLI-shaped", "g2_pass"), ("crash", "P8 crash", "g3_pass"), ("coldstart", "P9 cold start", "ok"), ("install", "P10 install", "ok"), ("migrate", "P11 migration", "verified")] {
        let fs = files(&out.join(sub));
        writeln!(o, "\n## {title}\n\n| file | pass | failures |\n|---|---|---|")?;
        for (n, v) in &fs {
            let f = v["failures"].as_array().map(|a| a.len()).or_else(|| v["problems"].as_array().map(|a| a.len())).unwrap_or(0);
            writeln!(o, "| {n} | {} | {f} |", v[gate])?;
        }
        if sub != "migrate" {
            both(&mut o, &fs);
        }
    }
    let path = out.join("summary.md");
    std::fs::write(&path, &o)?;
    Ok(json!({"summary": path, "raw_files": raw.len()}))
}
