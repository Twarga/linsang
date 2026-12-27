use super::*;
use serde_json::Value;
use std::{
    io::{BufRead, BufReader},
    time::Instant,
};

type Runtime = Engine<LlamaFfiBackend>;
fn sample(e: &mut Runtime, id: &str, prompt: &str) -> Result<Value> {
    if id == "docvault" {
        e.extract(prompt, "json")
    } else {
        e.site_generate(prompt)
    }
}
fn workload(a: &Args, e: &mut Runtime, id: &str, default: &str) -> Result<Value> {
    let n: usize = a.get(&format!("n-{id}"), "1").parse().map_err(err)?;
    let file = fs::File::open(a.get(&format!("{id}-gauntlet"), default))?;
    let mut rows = Vec::new();
    let mut passed = [0usize; 2];
    let mut elapsed = [0f64; 2];
    let mut switches = Value::Null;
    for line in BufReader::new(file).lines() {
        if rows.len() >= n {
            break;
        }
        let v: Value = serde_json::from_str(&line?)?;
        // Edit-only rows have no starting SiteDocument and cannot be verified.
        if v["mode"] == "patch" {
            continue;
        }
        let prompt = v[if id == "docvault" {
            "raw_text"
        } else {
            "prompt"
        }]
        .as_str()
        .ok_or_else(|| err("missing gauntlet prompt"))?;
        if rows.is_empty() {
            e.freeze = true;
            e.tokenjump = false;
            e.force_cold = true;
            e.prepare(id, prompt)?;
            let cold = e.switch_ms;
            e.force_cold = false;
            let warm = e.prepare(id, prompt)?;
            switches = json!({"cold_ms":cold,"warm_ms":e.switch_ms,"hit":warm.prefix_freeze_hit});
        }
        e.freeze = false;
        let mut runs = Vec::new();
        let mut outputs = Vec::new();
        for i in 0..2 {
            e.tokenjump = i == 1;
            let start = Instant::now();
            let output = sample(e, id, prompt);
            let ms = start.elapsed().as_secs_f64() * 1000.;
            elapsed[i] += ms;
            passed[i] += usize::from(output.is_ok());
            runs.push(json!({"tokenjump":e.tokenjump,"elapsed_ms":ms,"verifier_passed":output.is_ok(),"error":output.as_ref().err().map(ToString::to_string),"last_decode":e.last,"exact_match":v.get("ground_truth").map(|truth|output.as_ref().ok()==Some(truth))}));
            outputs.push(output.ok());
        }
        rows.push(json!({"id":v["id"],"outputs_equal":outputs[0].is_some()&&outputs[0]==outputs[1],"runs":runs}));
    }
    let count = rows.len();
    Ok(
        json!({"samples":count,"verifier_accuracy":passed.map(|p|(count>0).then(||p as f64/count as f64)),"prefix_freeze":switches,"tokenjump_speedup":(elapsed[1]>0.).then(||elapsed[0]/elapsed[1]),"rows":rows}),
    )
}
pub(super) fn run(a: &Args, e: &mut Runtime) -> Result<()> {
    for lens in ["siteforge", "docvault", "humanvoice"] {
        e.adapter(lens, a.path(&format!("{lens}-lora"))?)?
    }
    let doc = workload(a, e, "docvault", "evals/docvault_gauntlet_200.jsonl")?;
    let site = workload(a, e, "siteforge", "evals/siteforge_gauntlet_50.jsonl")?;
    let report = serde_json::to_string_pretty(
        &json!({"device":"cpu","docvault":doc,"siteforge":site,"telemetry":e.telemetry()}),
    )?;
    if let Some(p) = a.values.get("out") {
        fs::write(p, report)?
    } else {
        println!("{report}")
    }
    Ok(())
}
