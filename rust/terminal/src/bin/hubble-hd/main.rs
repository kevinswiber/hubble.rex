//! Compare ways of presenting one Hubble flight on a Kitty terminal.
mod camera;
mod config;
#[cfg(test)]
mod cost;
mod galaxy;
mod paint;
mod present;
mod raster;
mod scene;

use config::{Config, HELP};
use std::{env, process::ExitCode};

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
    let result = saver_terminal::run(config.trust, |out| present::run(config, out));
    match result {
        Ok(stats) => {
            if config.stats {
                stats.report()
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("hubble-hd: {e}");
            ExitCode::FAILURE
        }
    }
}
