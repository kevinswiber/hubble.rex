//! Hubble HD and its controlled flights for a Kitty graphics terminal.
mod camera;
mod catalog;
#[cfg(unix)]
mod closing;
mod config;
#[cfg(test)]
mod cost;
mod field;
mod galaxy;
#[cfg(feature = "gpu")]
mod gpu;
mod overlay;
mod paint;
mod palette;
mod pass;
mod pause;
#[cfg(unix)]
mod plugin;
mod power;
mod present;
#[cfg(test)]
mod quality;
mod raster;
mod scene;
mod trace;

use config::{Config, HELP};
use std::{
    env,
    io::{self, IsTerminal, Write},
    process::ExitCode,
};

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "rex-plugin") {
        #[cfg(unix)]
        return plugin::run(&args[1..]);
        #[cfg(not(unix))]
        {
            let _ = writeln!(
                io::stderr(),
                "hubble-hd: rex-plugin is not supported on this platform"
            );
            return ExitCode::from(2);
        }
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let config = match Config::parse(args.iter().map(String::as_str)) {
        Ok(c) => c,
        Err(err) => {
            let _ = writeln!(io::stderr(), "hubble-hd: {err}");
            return ExitCode::from(2);
        }
    };
    if config.trace && io::stderr().is_terminal() {
        let _ = writeln!(
            io::stderr(),
            "hubble-hd: redirect the trace to a file with --trace 2>flight.csv"
        );
        return ExitCode::from(2);
    }
    let mut trace = trace::Trace::default();
    let mut summary = config
        .stats
        .then(|| trace::Summary::start(config.mode == config::Mode::Filtered, config.fps));
    // Install before raw mode and the initial Kitty query.
    #[cfg(unix)]
    let closing = match closing::Closing::watch() {
        Ok(closing) => closing,
        Err(e) => {
            let _ = writeln!(io::stderr(), "hubble-hd: {e}");
            return ExitCode::FAILURE;
        }
    };
    let result = saver_terminal::run(config.trust, |out| {
        present::run(
            config,
            out,
            &mut trace,
            summary.as_mut(),
            #[cfg(unix)]
            closing,
        )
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
            // The terminal may be what failed, and eprintln would panic.
            let _ = writeln!(io::stderr(), "hubble-hd: {e}");
            ExitCode::FAILURE
        }
    }
}
