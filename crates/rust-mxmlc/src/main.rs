//! `rust-mxmlc` 命令行入口：离线生成并检查提交到仓库的 typed_ui 源码。

use std::path::PathBuf;
use std::process::ExitCode;
use rust_mxmlc::{generate_with_warnings, GenerateOptions, LayoutStrategy};

fn usage() -> &'static str {
    "rust-mxmlc - MXML to rustflash-flex typed_ui source generator\n\n\
Usage:\n  \
  rust-mxmlc gen <input.mxml> [-o <output.rs>] [--layout pixel|flow] [--check]\n  \
  rust-mxmlc <input.mxml> [-o <output.rs>]\n\n\
Options:\n  \
  -o, --output <file>   Write generated Rust to a file (default: stdout)\n      \
  --layout <mode>   pixel (default, preserve absolute geometry) or flow (container layout priority)\n      \
  --check           Exit 1 when the output file differs from freshly generated code\n      \
  --no-warnings     Omit warning comments from the generated header\n  \
  -h, --help        Show this help\n"
}

struct Args {
    input: Option<PathBuf>,
    output: Option<PathBuf>,
    layout: LayoutStrategy,
    check: bool,
    include_warnings: bool,
    component_state: Option<String>,
    component_message: Option<String>,
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut args = std::env::args().skip(1).peekable();
    let mut input = None;
    let mut output = None;
    let mut layout = LayoutStrategy::Pixel;
    let mut check = false;
    let mut include_warnings = true;
    let mut component_state = None;
    let mut component_message = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "gen" => {}
            "-o" | "--output" => {
                let Some(v) = args.next() else {
                    return Err("missing value for --output".into());
                };
                output = Some(PathBuf::from(v));
            }
            "--layout" => {
                let Some(v) = args.next() else {
                    return Err("missing value for --layout".into());
                };
                layout = LayoutStrategy::parse(&v)
                    .ok_or_else(|| format!("unknown layout mode \"{v}\" (expected pixel or flow)"))?;
            }
            "--component-state" => {
                let Some(v) = args.next() else {
                    return Err("missing value for --component-state".into());
                };
                component_state = Some(v);
            }
            "--component-message" => {
                let Some(v) = args.next() else {
                    return Err("missing value for --component-message".into());
                };
                component_message = Some(v);
            }
            "--check" => check = true,
            "--no-warnings" => include_warnings = false,
            other if other.starts_with('-') => {
                return Err(format!("unknown option \"{other}\""));
            }
            other => {
                if input.is_some() {
                    return Err(format!("unexpected extra argument \"{other}\""));
                }
                input = Some(PathBuf::from(other));
            }
        }
    }
    let Some(input) = input else {
        return Err("missing input .mxml file".into());
    };
    Ok(Some(Args {
        input: Some(input),
        output,
        layout,
        check,
        include_warnings,
        component_state,
        component_message,
    }))
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(Some(a)) => a,
        Ok(None) => {
            print!("{}", usage());
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("error: {e}\n\n{}", usage());
            return ExitCode::FAILURE;
        }
    };
    let input = args.input.unwrap();
    let src = match std::fs::read_to_string(&input) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: failed to read {}: {e}", input.display());
            return ExitCode::FAILURE;
        }
    };
    let options = GenerateOptions {
        layout: args.layout,
        source_name: Some(
            input
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("input.mxml")
                .to_string(),
        ),
        include_warnings: args.include_warnings,
        component_state: args.component_state,
        component_message: args.component_message,
    };
    let (code, warnings) = match generate_with_warnings(&src, &options) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {}: {e}", input.display());
            return ExitCode::FAILURE;
        }
    };
    for w in &warnings {
        eprintln!("warning: {w}");
    }
    if args.check {
        let Some(out_path) = args.output else {
            eprintln!("error: --check requires --output");
            return ExitCode::FAILURE;
        };
        match std::fs::read_to_string(&out_path) {
            Ok(existing) if existing == code => {
                println!("up to date: {}", out_path.display());
                return ExitCode::SUCCESS;
            }
            Ok(_) => {
                eprintln!(
                    "error: {} is out of date; regenerate with `cargo run -p rust-mxmlc -- gen {} -o {}`",
                    out_path.display(),
                    input.display(),
                    out_path.display()
                );
                return ExitCode::FAILURE;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                eprintln!("error: {} does not exist", out_path.display());
                return ExitCode::FAILURE;
            }
            Err(e) => {
                eprintln!("error: failed to read {}: {e}", out_path.display());
                return ExitCode::FAILURE;
            }
        }
    }
    match args.output {
        Some(path) => {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    if let Err(e) = std::fs::create_dir_all(parent) {
                        eprintln!("error: failed to create {}: {e}", parent.display());
                        return ExitCode::FAILURE;
                    }
                }
            }
            if let Err(e) = std::fs::write(&path, code) {
                eprintln!("error: failed to write {}: {e}", path.display());
                return ExitCode::FAILURE;
            }
            println!("generated {}", path.display());
        }
        None => print!("{code}"),
    }
    ExitCode::SUCCESS
}
