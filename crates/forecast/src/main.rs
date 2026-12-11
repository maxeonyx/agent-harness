//! `harness-forecast [--words] < inputs.json`: the forecast of the inputs
//! on stdin, as JSON, or with `--words` as he would read it.

use std::io::Read;
use std::process::ExitCode;

fn main() -> ExitCode {
    let words = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("--words") => true,
        Some(other) => {
            eprintln!(
                "harness-forecast: unknown argument {other:?}; usage: harness-forecast [--words] < inputs.json"
            );
            return ExitCode::FAILURE;
        }
    };
    let mut text = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut text) {
        eprintln!("harness-forecast: cannot read stdin: {e}");
        return ExitCode::FAILURE;
    }
    let inputs: harness_forecast::Inputs = match serde_json::from_str(&text) {
        Ok(inputs) => inputs,
        Err(e) => {
            eprintln!("harness-forecast: the inputs are not a forecast's inputs: {e}");
            return ExitCode::FAILURE;
        }
    };
    match harness_forecast::forecast(&inputs) {
        Ok(f) if words => print!("{}", f.words()),
        Ok(f) => println!(
            "{}",
            serde_json::to_string_pretty(&f).expect("the forecast is plain data")
        ),
        Err(errors) => {
            eprintln!(
                "harness-forecast: the inputs are malformed:\n  {}",
                errors.join("\n  ")
            );
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
