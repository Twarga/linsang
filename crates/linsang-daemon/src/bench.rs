use super::*;
use linsang_daemon::sandbox;
use serde_json::Value;
use std::{
    collections::BTreeMap,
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

fn format_gauntlet_prompt(id: &str, v: &Value) -> Result<String> {
    if id == "docvault" {
        let doc_type = v["doc_type"]
            .as_str()
            .ok_or_else(|| err("missing doc_type"))?;
        let raw_text = v["raw_text"]
            .as_str()
            .ok_or_else(|| err("missing raw_text"))?;
        Ok(format!(
            "Extract this {doc_type} into strict JSON matching the schema:\n\n{raw_text}"
        ))
    } else {
        let prompt = v["prompt"]
            .as_str()
            .ok_or_else(|| err("missing siteforge prompt"))?;
        let req = serde_json::to_string(&v["required_blocks"])?;
        let theme = serde_json::to_string(&v["theme_target"])?;
        Ok(format!(
            "Prompt: {prompt}\nRequired blocks: {req}\nTheme target: {theme}\nReturn strict SiteDocument JSON only."
        ))
    }
}

fn load_selected(id: &str, path: &str, n: usize) -> Result<Vec<Value>> {
    let file = fs::File::open(path)?;
    if id == "docvault" {
        let mut buckets: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for line in BufReader::new(file).lines() {
            let v: Value = serde_json::from_str(&line?)?;
            let k = v["doc_type"].as_str().unwrap_or("other").to_owned();
            buckets.entry(k).or_default().push(v);
        }
        let order = ["invoice", "receipt", "contract_summary"];
        let mut out = Vec::new();
        let mut idx = 0usize;
        while out.len() < n {
            let mut progressed = false;
            for k in order {
                if out.len() >= n {
                    break;
                }
                if let Some(item) = buckets.get(k).and_then(|b| b.get(idx)) {
                    out.push(item.clone());
                    progressed = true;
                }
            }
            if !progressed {
                break;
            }
            idx += 1;
        }
        Ok(out)
    } else {
        let mut out = Vec::new();
        for line in BufReader::new(file).lines() {
            if out.len() >= n {
                break;
            }
            let v: Value = serde_json::from_str(&line?)?;
            if v["mode"] == "patch" {
                continue;
            }
            out.push(v);
        }
        Ok(out)
    }
}

fn workload(a: &Args, e: &mut Runtime, id: &str, default: &str) -> Result<Value> {
    let n: usize = a.get(&format!("n-{id}"), "1").parse().map_err(err)?;
    let selected = load_selected(id, a.get(&format!("{id}-gauntlet"), default), n)?;
    let mut rows = Vec::new();
    let mut passed = [0usize; 2];
    let mut elapsed = [0f64; 2];
    let mut equal_count = 0usize;
    let mut switches = Value::Null;
    let mut patch_cycle = Value::Null;
    for v in selected {
        let prompt = format_gauntlet_prompt(id, &v)?;
        if rows.is_empty() {
            e.freeze = true;
            e.tokenjump = false;
            e.force_cold = true;
            e.prepare(id, &prompt)?;
            let cold = e.switch_ms;
            e.force_cold = false;
            let warm = e.prepare(id, &prompt)?;
            switches =
                json!({"cold_ms":cold,"warm_ms":e.switch_ms,"hit":warm.prefix_freeze_hit});
        }
        e.freeze = false;
        let mut runs = Vec::new();
        let mut outputs = Vec::new();
        for i in 0..2 {
            e.tokenjump = i == 1;
            let start = Instant::now();
            let output = sample(e, id, &prompt);
            let ms = start.elapsed().as_secs_f64() * 1000.;
            elapsed[i] += ms;
            passed[i] += usize::from(output.is_ok());
            let eq_truth = if id == "docvault" {
                v.get("ground_truth")
                    .map(|truth| output.as_ref().ok() == Some(truth))
            } else {
                None
            };
            runs.push(json!({
                "tokenjump": e.tokenjump,
                "elapsed_ms": ms,
                "verifier_passed": output.is_ok(),
                "error": output.as_ref().err().map(ToString::to_string),
                "last_decode": e.last,
                "exact_match": eq_truth
            }));
            outputs.push(output.ok());
        }
        let eq = outputs[0].is_some() && outputs[0] == outputs[1];
        if eq {
            equal_count += 1;
        }
        if id == "siteforge" && patch_cycle.is_null() {
            if let Some(doc_val) = outputs[0].as_ref().and_then(|o| o.get("document")) {
                let rev = doc_val["revision"].as_u64().unwrap_or(0);
                let title = doc_val["page_title"].as_str().unwrap_or("Site");
                let patch_json = json!({
                    "base_revision": rev,
                    "ops": [{"op": "set_meta", "key": "page_title", "value": "Updated by DeltaLock"}]
                })
                .to_string();
                let p_res = e.patch(&patch_json);
                let u_res = if p_res.is_ok() { e.undo() } else { Err(err("patch skipped")) };
                let bumped_rev = p_res
                    .as_ref()
                    .ok()
                    .and_then(|o| o["document"]["revision"].as_u64());
                let restored_title = u_res
                    .as_ref()
                    .ok()
                    .and_then(|o| o["document"]["page_title"].as_str())
                    .map(str::to_owned);
                patch_cycle = json!({
                    "patch_ok": p_res.is_ok(),
                    "undo_ok": u_res.is_ok(),
                    "initial_revision": rev,
                    "patched_revision": bumped_rev,
                    "restored_title_match": restored_title.as_deref() == Some(title),
                });
            }
        }
        rows.push(json!({
            "id": v["id"],
            "doc_type": v.get("doc_type"),
            "outputs_equal": eq,
            "runs": runs
        }));
    }
    let count = rows.len();
    Ok(json!({
        "samples": count,
        "verifier_accuracy": passed.map(|p| (count > 0).then(|| p as f64 / count as f64)),
        "outputs_equal_count": equal_count,
        "prefix_freeze": switches,
        "tokenjump_speedup": (elapsed[1] > 0.).then(|| elapsed[0] / elapsed[1]),
        "deltalock_patch_undo": patch_cycle,
        "rows": rows
    }))
}

fn bench_route(e: &mut Runtime) -> Result<Value> {
    let cases = [
        ("siteforge_gen", "Prompt: Build a clean landing page for an offline CAD app\nRequired blocks: [\"nav_quiet\",\"hero_split\",\"footer_minimal\"]\nTheme target: {\"ramp\":\"warm\",\"mode\":\"dark\"}\nReturn strict SiteDocument JSON only."),
        ("siteforge_gen", "Create a quiet product landing page for an indie acoustic guitar workshop with pricing and FAQ."),
        ("siteforge_patch", "base_revision: 2\nstarting_live_ids: [\"blk_hero_01\",\"blk_cta_01\",\"blk_ftr_01\"]\ntarget_id: blk_hero_01\ninstruction: Shorten headline to 5 words\nReturn strict DeltaLock PatchBatch JSON only."),
        ("siteforge_patch", "Update the hero headline to five words and remove the pricing section from my current page."),
        ("docvault", "Extract this receipt into strict JSON matching the schema:\n\nCorner Cafe :: POS RECEIPT #901\nDT 2026-11-12 (USD)\n2x Espresso  7.50\nTAX 0.86  TIP 1.00  AMT 9.36"),
        ("docvault", "INVOICE #INV-8841\nDate: 2026-09-14\nVendor: Northwind Timber Co.\n2x Cedar Plank 18.00 = 36.00\nTax: 3.60\nTotal Due: $39.60 USD"),
        ("humanvoice", "Spark: running small local AI models on your laptop beats paying cloud API bills"),
        ("humanvoice", "Write a short tweet about why running small local AI models on your laptop beats paying cloud API bills."),
        ("general", "Explain why TCP uses a three-way handshake in plain English."),
        ("general", "What is the main difference between symmetric and asymmetric encryption?"),
    ];
    let mut hits = 0usize;
    let mut total_ms = 0.0f64;
    let mut rows = Vec::new();
    for (expected, text) in cases {
        let t0 = Instant::now();
        let pred = e.route(text)?;
        let ms = t0.elapsed().as_secs_f64() * 1000.;
        total_ms += ms;
        let got = pred["label"].as_str().unwrap_or("");
        let ok = got == expected;
        hits += usize::from(ok);
        rows.push(json!({"expected": expected, "predicted": got, "confidence": pred["confidence"], "ok": ok, "latency_ms": ms}));
    }
    Ok(json!({
        "samples": cases.len(),
        "accuracy": hits as f64 / cases.len() as f64,
        "mean_latency_ms": total_ms / cases.len() as f64,
        "rows": rows
    }))
}

fn bench_humanvoice(e: &mut Runtime) -> Result<Value> {
    let prompts = [
        "Write a short tweet about why running small local AI models on your own laptop beats paying cloud API bills.",
        "Share a quick thought on building focused tools instead of giant bloated platforms.",
        "Comment on why offline software still feels refreshingly fast in 2026.",
    ];
    e.freeze = false;
    e.tokenjump = false;
    let mut rows = Vec::new();
    let mut clean = 0usize;
    for prompt in prompts {
        let res = e.write(prompt)?;
        let txt = res["text"].as_str().unwrap_or("");
        let ok = !txt.is_empty() && !txt.contains("<think>") && txt.matches('#').count() < 2;
        clean += usize::from(ok);
        rows.push(json!({"text": txt, "clean": ok, "last_decode": e.last}));
    }
    Ok(json!({"samples": prompts.len(), "clean_count": clean, "rows": rows}))
}

fn bench_kb(e: &Runtime) -> Value {
    let queries = [
        "ZeroPack binary header BLAKE3 alignment",
        "PrefixFreeze disposable cache key",
        "DeltaLock sequential patch validation",
        "TokenJump llguidance fast forward",
        "AutoGear CPU SIMD reasoning off",
    ];
    let mut latencies_us = Vec::new();
    let mut max_tokens = 0u64;
    for q in queries {
        let t0 = Instant::now();
        match e.query(None, q, 450) {
            Ok(pkt) => {
                latencies_us.push(t0.elapsed().as_secs_f64() * 1_000_000.);
                let used = pkt["token_count"].as_u64().unwrap_or(0);
                max_tokens = max_tokens.max(used);
            }
            Err(err_val) => {
                return json!({"mounted": false, "error": err_val.to_string()});
            }
        }
    }
    latencies_us.sort_by(|a, b| a.total_cmp(b));
    let p95 = latencies_us
        .get(((latencies_us.len() as f64 * 0.95).ceil() as usize).saturating_sub(1))
        .copied()
        .unwrap_or(0.);
    json!({"mounted": true, "queries": queries.len(), "p95_us": p95, "max_token_count": max_tokens, "within_450_budget": max_tokens <= 450})
}

fn bench_sandbox() -> Value {
    let ok = sandbox::eval("return {sum=input.a+input.b}", &json!({"a": 19, "b": 23}))
        .is_ok_and(|v| v == json!({"sum": 42}));
    let loop_aborted = sandbox::eval("while true do end", &Value::Null).is_err();
    let mem_aborted = sandbox::eval("return string.rep('x', 20000000)", &Value::Null).is_err();
    json!({"transform_ok": ok, "infinite_loop_aborted": loop_aborted, "memory_bomb_aborted": mem_aborted})
}

pub(super) fn run(a: &Args, e: &mut Runtime) -> Result<()> {
    for lens in ["siteforge", "docvault", "humanvoice"] {
        if let Some(p) = a.values.get(&format!("{lens}-lora")) {
            e.adapter(lens, Path::new(p))?;
        }
    }
    let route = bench_route(e).unwrap_or_else(|err_v| json!({"error": err_v.to_string()}));
    let doc = workload(a, e, "docvault", "evals/docvault_gauntlet_200.jsonl")?;
    let site = workload(a, e, "siteforge", "evals/siteforge_gauntlet_50.jsonl")?;
    let humanvoice = bench_humanvoice(e)?;
    let kb = bench_kb(e);
    let sb = bench_sandbox();
    let report = serde_json::to_string_pretty(&json!({
        "device": "cpu",
        "route_probe": route,
        "docvault": doc,
        "siteforge": site,
        "humanvoice": humanvoice,
        "kb_query": kb,
        "sandbox": sb,
        "telemetry": e.telemetry()
    }))?;
    if let Some(p) = a.values.get("out") {
        fs::write(p, report)?
    } else {
        println!("{report}")
    }
    Ok(())
}
