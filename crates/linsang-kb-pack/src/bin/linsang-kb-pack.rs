use std::{env, fs, process};

use linsang_kb_pack::{pack_jsonl_to_lnsg_kb, query_kb_pack};

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        return Err("usage: linsang-kb-pack <pack|query> [options]".into());
    };
    match cmd.as_str() {
        "pack" => {
            let mut input = None;
            let mut name = None;
            let mut out = None;
            let mut desc = "Offline Linsang knowledge pack".to_string();
            let mut i = 1usize;
            while i < args.len() {
                match args[i].as_str() {
                    "--input" => {
                        input = Some(args.get(i + 1).ok_or("missing --input value")?.clone());
                        i += 2;
                    }
                    "--name" => {
                        name = Some(args.get(i + 1).ok_or("missing --name value")?.clone());
                        i += 2;
                    }
                    "--out" => {
                        out = Some(args.get(i + 1).ok_or("missing --out value")?.clone());
                        i += 2;
                    }
                    "--description" => {
                        desc = args
                            .get(i + 1)
                            .ok_or("missing --description value")?
                            .clone();
                        i += 2;
                    }
                    other => return Err(format!("unknown option: {other}").into()),
                }
            }
            let input_path = input.ok_or("missing --input")?;
            let pack_name = name.ok_or("missing --name")?;
            let out_path = out.ok_or("missing --out")?;
            let bytes = fs::read(&input_path)?;
            let manifest = pack_jsonl_to_lnsg_kb(&bytes, &pack_name, &desc, &out_path)?;
            println!("{}", serde_json::to_string_pretty(&manifest)?);
            Ok(())
        }
        "query" => {
            let mut pack = None;
            let mut query = None;
            let mut top_k = 5usize;
            let mut i = 1usize;
            while i < args.len() {
                match args[i].as_str() {
                    "--pack" => {
                        pack = Some(args.get(i + 1).ok_or("missing --pack value")?.clone());
                        i += 2;
                    }
                    "--query" => {
                        query = Some(args.get(i + 1).ok_or("missing --query value")?.clone());
                        i += 2;
                    }
                    "--top-k" => {
                        top_k = args
                            .get(i + 1)
                            .ok_or("missing --top-k value")?
                            .parse::<usize>()?;
                        i += 2;
                    }
                    other => return Err(format!("unknown option: {other}").into()),
                }
            }
            let pack_path = pack.ok_or("missing --pack")?;
            let q = query.ok_or("missing --query")?;
            let packet = query_kb_pack(&pack_path, &q, top_k, 450)?;
            println!("{}", packet.to_json()?);
            Ok(())
        }
        other => Err(format!("unknown command '{other}' (expected pack or query)").into()),
    }
}
