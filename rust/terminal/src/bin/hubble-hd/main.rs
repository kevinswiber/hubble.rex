//! Hubble HD and its controlled flights for a Kitty graphics terminal.
mod camera;
mod catalog;
mod config;
#[cfg(test)]
mod cost;
mod field;
mod galaxy;
mod overlay;
mod paint;
mod palette;
mod pass;
mod present;
#[cfg(test)]
mod quality;
mod raster;
mod scene;
mod trace;

use config::{Config, HELP};
use std::{
    env,
    io::{self, IsTerminal},
    process::ExitCode,
};

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let config = match Config::parse(args.iter().map(String::as_str)) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("hubble-hd: {err}");
            return ExitCode::from(2);
        }
    };
    if config.trace && io::stderr().is_terminal() {
        eprintln!("hubble-hd: redirect the trace to a file with --trace 2>flight.csv");
        return ExitCode::from(2);
    }
    let mut trace = trace::Trace::default();
    let mut summary = config
        .stats
        .then(|| trace::Summary::start(config.mode == config::Mode::Filtered, config.fps));
    let result = saver_terminal::run(config.trust, |out| {
        present::run(config, out, &mut trace, summary.as_mut())
    });
    match result {
        Ok((stats, format)) => {
            if let Some(summary) = summary {
                stats.report(format, &summary, &config)
            }
            // A diagnostic on the same failed stream could panic.
            if config.trace && trace.write(io::stderr().lock()).is_err() {
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("hubble-hd: {e}");
            ExitCode::FAILURE
        }
    }
}
