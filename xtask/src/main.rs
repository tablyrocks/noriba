use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask qa lint
       cargo xtask qa run [--record <ver>] [--timeout-test <min>] [--timeout-build <min>] [--gates <a,b,...>]
       cargo xtask qa bless
       cargo xtask qa merge <ver> [--since <ref>] [--allow-mixed]
       cargo xtask qa status <ver> [--allow-mixed]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("qa") => qa(&args[1..]),
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::from(2)
        }
    }
}

fn qa(args: &[String]) -> Result<u8, String> {
    let _ = args;
    Err(USAGE.to_string())
}
