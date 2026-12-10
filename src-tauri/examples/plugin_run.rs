//! Runs a streaming plugin against the app's real plugin runtime from the command line.
//! A thin wrapper: the code is `anix_lib::cli::dev::plugin_run`, shared with `anix --cli dev ext`.
//! See its usage text, or run this without arguments.

use anix_lib::cli::dev::plugin_run::{self, Stop};

fn main() {
    // TypeScript extensions are converted in a helper process, which is this program (see plugins/transpile.rs).
    if std::env::args_os().nth(1).is_some_and(|arg| arg == anix_lib::plugins::transpile::CHILD_ARG) {
        std::process::exit(anix_lib::plugins::transpile::run_child());
    }
    let all: Vec<String> = std::env::args().collect();
    let args = all.get(1..).unwrap_or_default();
    let options = match plugin_run::parse(args) {
        Ok(options) => options,
        Err(Stop::Usage(reason)) => {
            if let Some(reason) = reason {
                eprintln!("{}", reason);
            }
            eprintln!("{}", plugin_run::USAGE);
            std::process::exit(plugin_run::EXIT_USAGE);
        }
        Err(Stop::Fail(reason)) => {
            eprintln!("error: {}", reason);
            std::process::exit(plugin_run::EXIT_FAILED);
        }
    };
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap_or_else(|e| {
        eprintln!("error: {}", e);
        std::process::exit(plugin_run::EXIT_FAILED)
    });
    let code = runtime.block_on(plugin_run::run(options));
    // Plugin threads and pending requests are not waited for.
    std::process::exit(code);
}
