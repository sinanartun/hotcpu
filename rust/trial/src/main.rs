//! Trials for moving HotCPU to Rust (stage 0 of the plan). See ../README.md.

#[cfg(windows)]
mod package;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    // Started from the Start menu, as the updated package.
    match package::check() {
        Ok(true) => std::process::ExitCode::SUCCESS,
        Ok(false) => std::process::ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("These trials only run on Windows.");
}
