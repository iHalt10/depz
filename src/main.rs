use clap::Parser;
use depz::app::App;
use depz::app::ExitStatus;
use depz::cli::Cli;
use depz::error::AppError;
use depz::logging;
use std::io::stderr;
use std::io::stdout;
use std::io::IsTerminal;
use std::process::exit;

fn main() {
    let cli = Cli::parse();
    logging::init_logging(cli.log_level, cli.log_json, stdout().is_terminal() && stderr().is_terminal());

    match run(cli) {
        Ok(status) => exit(status.code()),
        Err(err) => {
            logging::chain_error("depz failed", &err);
            exit(err.exit_code());
        }
    }
}

#[allow(clippy::result_large_err)]
fn run(cli: Cli) -> Result<ExitStatus, AppError> {
    let app = App::new(&cli.directory)?;
    app.execute(cli.command)
}
