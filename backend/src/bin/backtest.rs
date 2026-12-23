use std::collections::HashMap;
use std::process::ExitCode;

use kabtak_backend::Result;
use kabtak_backend::calib::backtest::{real, report, synthetic, true_rates};
use kabtak_backend::calib::service::{HALF_LIFE, K};
use kabtak_backend::db::{default_path, path_from_url};

const USAGE: &str = "usage: backtest --data real|synthetic [--seed N]";

fn parse(args: impl Iterator<Item = String>) -> Option<(String, u64)> {
    let mut args = args.flat_map(|a| match a.split_once('=') {
        Some((flag, value)) => vec![flag.to_owned(), value.to_owned()],
        None => vec![a],
    });
    let (mut data, mut seed) = (None, 7);
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--data" => data = Some(args.next()?),
            "--seed" => seed = args.next()?.parse().ok()?,
            _ => return None,
        }
    }
    Some((data.filter(|d| d == "real" || d == "synthetic")?, seed))
}

fn from_real() -> Result<String> {
    dotenvy::dotenv().ok();
    let path = match std::env::var("KABTAK_DB_URL") {
        Ok(url) if !url.is_empty() => path_from_url(&url)?,
        _ => default_path(),
    };
    real(&path)
}

fn main() -> ExitCode {
    let Some((data, seed)) = parse(std::env::args().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let out = if data == "real" {
        from_real()
    } else {
        let rows = synthetic(seed, 120, 0.25);
        let truth = true_rates();
        Ok(report(&rows, K, HALF_LIFE, &HashMap::new(), Some(&truth)))
    };
    match out {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
