use linsang_zeropack::*;
use std::{env, error::Error, fs, process::ExitCode};

const USAGE: &str = "usage: linsang-pack inspect|verify FILE, or pack --kind KIND --out FILE --section TYPE:raw|zstd:FILE [...] [--level N] [--base-model-blake3 HEX]";

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let command = args.next().ok_or(USAGE)?;
    match command.as_str() {
        "inspect" | "verify" => {
            let pack = ZeroPackPack::open(args.next().ok_or(USAGE)?)?;
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            if command == "verify" {
                pack.verify_all_sections()?;
                println!("verified file_blake3={}", pack.file_blake3());
            } else {
                let h = pack.header();
                println!(
                    "{:?} version={} bytes={} sections={} header_dir_blake3={} base_model_blake3={}",
                    pack.kind(),h.version,h.total_size,h.section_count,
                    blake3::Hash::from(h.header_dir_blake3),
                    blake3::Hash::from(h.base_model_blake3)
                );
                for e in pack.sections() {
                    println!(
                        "{:?} {:?} offset={} stored={} logical={} blake3={}",
                        e.section_type,
                        e.compression,
                        e.offset,
                        e.stored_size,
                        e.logical_size,
                        blake3::Hash::from(e.section_blake3)
                    );
                }
            }
        }
        "pack" => {
            let (mut kind, mut out, mut sections) = (None, None, Vec::new());
            let mut level = zstd::DEFAULT_COMPRESSION_LEVEL;
            let mut base = [0; 32];
            while let Some(flag) = args.next() {
                let value = args.next().ok_or(USAGE)?;
                match flag.as_str() {
                    "--kind" => {
                        kind = Some(
                            (1..=8)
                                .filter_map(ModuleKind::from_u8)
                                .find(|k| format!("{k:?}").eq_ignore_ascii_case(&value))
                                .ok_or("unknown kind")?,
                        )
                    }
                    "--out" => out = Some(value),
                    "--level" => level = value.parse()?,
                    "--base-model-blake3" => base = *blake3::Hash::from_hex(value)?.as_bytes(),
                    "--section" => sections.push(value),
                    _ => return Err(USAGE.into()),
                }
            }
            let mut writer = ZeroPackWriter::new(kind.ok_or(USAGE)?);
            writer.level = level;
            writer.base_model_blake3 = base;
            for spec in sections {
                let mut fields = spec.splitn(3, ':');
                let name = fields.next().ok_or(USAGE)?.replace(['_', '-'], "");
                let t = SectionType::ALL
                    .into_iter()
                    .find(|t| format!("{t:?}").eq_ignore_ascii_case(&name))
                    .ok_or("unknown section type")?;
                let codec = match fields.next() {
                    Some("raw") => Compression::Raw,
                    Some("zstd") => Compression::Zstd,
                    _ => return Err(USAGE.into()),
                };
                writer.add_section(t, codec, fs::read(fields.next().ok_or(USAGE)?)?)?;
            }
            writer.write(out.ok_or(USAGE)?)?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
