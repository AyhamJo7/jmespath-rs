//! Glue from the front door to `jmespath-rs`: `jp.py` is one command whose argparse parsing is
//! part of the port, so the glue hands it the raw arguments and standard input.

use std::io::Write;
use std::process::ExitCode;

use clap::ArgMatches;

pub fn run(_command: &str, _matches: &ArgMatches) -> ExitCode {
    let argv = jp_tools::cli::args();
    let out = jp_tools::cli::run(&argv, &mut std::io::stdin().lock());
    let _ = std::io::stdout().write_all(&out.stdout);
    let _ = std::io::stderr().write_all(&out.stderr);
    ExitCode::from(u8::try_from(out.code).unwrap_or(1))
}
