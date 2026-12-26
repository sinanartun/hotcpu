//! Trials for moving HotCPU to Rust (stage 0 of the plan). See ../README.md.

#[cfg(windows)]
mod draw;
#[cfg(windows)]
mod package;
#[cfg(windows)]
mod ram_widget;
mod strings;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["widgets", file] => ram_widget::contact_sheet(file.as_ref()),
        ["glyphs"] => ram_widget::check_glyphs(),
        [] => package::check(), // Started from the Start menu, as the updated package.
        _ => {
            eprintln!("hotcpu-trial widgets <file.png> | glyphs");
            return std::process::ExitCode::FAILURE;
        }
    };
    match result {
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
