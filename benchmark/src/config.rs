use std::env;
use std::path::PathBuf;

/// Runtime configuration from CLI args / environment.
/// HotCPU launches the binary with these flags when the tray "Benchmark" item is used.
#[derive(Debug, Clone)]
pub struct Config {
    pub headless: bool,
    pub auto_start: bool,
    pub auto_upload: bool,
    pub auto_close: bool,
    pub upload_url: String,
    pub display_name: String,
    pub machine_id: Option<String>,
    pub output_path: PathBuf,
    /// Peak temperature and power of the last run, written by HotCPU when a race finishes.
    pub thermals_path: Option<PathBuf>,
    /// Hardware details written by HotCPU, see [`crate::hardware`].
    pub hardware_path: Option<PathBuf>,
    pub app_version: String,
    /// Color palette, see [`crate::theme::Theme::parse`].
    pub theme: Option<String>,
    /// Language of the window, e.g. `de-DE`. English when missing or unknown.
    pub lang: Option<String>,
}

pub const DEFAULT_UPLOAD_URL: &str = "https://hotcpu.github.rocks/api/benchmarks";

impl Default for Config {
    fn default() -> Self {
        Self {
            headless: false,
            auto_start: false,
            auto_upload: false,
            auto_close: false,
            upload_url: DEFAULT_UPLOAD_URL.to_string(),
            display_name: String::new(),
            machine_id: None,
            output_path: crate::result::default_results_path(),
            thermals_path: None,
            hardware_path: None,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            theme: None,
            lang: None,
        }
    }
}

impl Config {
    pub fn from_args() -> Self {
        let mut cfg = Config::default();
        // Env overrides (useful for packaged HotCPU).
        if let Ok(v) = env::var("HOTCPU_BENCHMARK_UPLOAD_URL") {
            cfg.upload_url = v;
        }
        if let Ok(v) = env::var("HOTCPU_BENCHMARK_DISPLAY_NAME") {
            cfg.display_name = v;
        }
        if let Ok(v) = env::var("HOTCPU_BENCHMARK_OUTPUT") {
            cfg.output_path = PathBuf::from(v);
        }
        if let Ok(v) = env::var("HOTCPU_APP_VERSION") {
            cfg.app_version = v;
        }

        let mut args = env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--headless" => cfg.headless = true,
                "--auto-start" => cfg.auto_start = true,
                "--auto-upload" => cfg.auto_upload = true,
                "--auto-close" => cfg.auto_close = true,
                "--upload-url" => {
                    if let Some(v) = args.next() {
                        cfg.upload_url = v;
                    }
                }
                "--display-name" => {
                    if let Some(v) = args.next() {
                        cfg.display_name = v;
                    }
                }
                "--machine-id" => {
                    if let Some(v) = args.next() {
                        let t = v.trim();
                        if !t.is_empty() {
                            cfg.machine_id = Some(t.to_string());
                        }
                    }
                }
                "--output" | "-o" => {
                    if let Some(v) = args.next() {
                        cfg.output_path = PathBuf::from(v);
                    }
                }
                "--thermals" => cfg.thermals_path = args.next().map(PathBuf::from),
                "--hardware" => cfg.hardware_path = args.next().map(PathBuf::from),
                "--app-version" => {
                    if let Some(v) = args.next() {
                        cfg.app_version = v;
                    }
                }
                "--theme" => cfg.theme = args.next(),
                "--lang" => cfg.lang = args.next(),
                "--help" | "-h" => {
                    print_help();
                    std::process::exit(0);
                }
                other if other.starts_with("--upload-url=") => {
                    cfg.upload_url = other.trim_start_matches("--upload-url=").to_string();
                }
                other if other.starts_with("--display-name=") => {
                    cfg.display_name = other.trim_start_matches("--display-name=").to_string();
                }
                other if other.starts_with("--machine-id=") => {
                    let t = other.trim_start_matches("--machine-id=").trim();
                    if !t.is_empty() {
                        cfg.machine_id = Some(t.to_string());
                    }
                }
                other if other.starts_with("--output=") => {
                    cfg.output_path = PathBuf::from(other.trim_start_matches("--output="));
                }
                _ => {}
            }
        }

        // Headless always auto-starts.
        if cfg.headless {
            cfg.auto_start = true;
        }

        cfg
    }
}

fn print_help() {
    println!(
        "HotCPU Benchmark (Rust)

USAGE:
  hotcpu-benchmark [OPTIONS]

OPTIONS:
  --headless              Run without UI; print JSON to stdout and exit
  --auto-start            Start the race immediately (GUI)
  --auto-upload           Upload when finished if --upload-url is set
  --auto-close            Close the window after a successful run (GUI)
  --upload-url <URL>      Remote leaderboard endpoint (POST JSON)
  --display-name <NAME>   Optional public name on the leaderboard
  --output <PATH>         Where to write benchmark-last-result.json
  --thermals <PATH>       Peak temperature and power of the last run, written by HotCPU
  --app-version <VER>     HotCPU app version string embedded in the payload
  --theme <PALETTE>       Window colors, e.g. dark=1,background=202020,accent=FFA500
  --lang <CODE>           Window language, e.g. de-DE (default: English)
  -h, --help              Show this help

ENV:
  HOTCPU_BENCHMARK_UPLOAD_URL
  HOTCPU_BENCHMARK_DISPLAY_NAME
  HOTCPU_BENCHMARK_OUTPUT
  HOTCPU_APP_VERSION
"
    );
}
