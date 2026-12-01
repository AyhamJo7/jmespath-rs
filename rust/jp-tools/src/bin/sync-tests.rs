//! `scripts/sync-tests`: copy the compliance tests out of the `jmespath.test` submodule.

use std::process::ExitCode;

use jp_tools::cli::traceback_named;
use jp_tools::git::check_call;

fn main() -> ExitCode {
    for command in [
        "git submodule update",
        "cp -r jmespath.test/tests/* tests/compliance/",
    ] {
        if let Err(e) = check_call(command) {
            eprint!(
                "{}",
                traceback_named("sync-tests", "subprocess.CalledProcessError", &e)
            );
            return ExitCode::from(1);
        }
    }
    ExitCode::SUCCESS
}
