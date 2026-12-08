//! Entry point of `satop`.

use std::process::ExitCode;

use satoshitop::app;
use satoshitop::config::{self, Cli, Config};

fn main() -> ExitCode {
    // Clap handles `--help` and invalid options itself (exit code 2).
    let cli = Cli::parse_with_sources();

    if cli.version {
        println!("{}", config::cli::HEADER);
        return ExitCode::SUCCESS;
    }

    // Before reading the configuration, which the script does not need.
    if cli.completion {
        print!("{}", config::completion::bash());
        return ExitCode::SUCCESS;
    }

    // Before reading the configuration, which the colors do not need.
    if let Some(device) = &cli.dev_colors {
        return match dev_colors(device.as_deref()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("satop: {e}");
                ExitCode::FAILURE
            }
        };
    }

    // Before reading the configuration, which may be the file to write again.
    if let Some(file) = &cli.confgen {
        let path = match file {
            // Relative to the current directory, unlike `--conf`.
            Some(file) => file.clone(),
            None => match config::home_dir() {
                Ok(home) => config::conf_path(&cli, &home),
                Err(e) => {
                    eprintln!("satop: {e}");
                    return ExitCode::from(2);
                }
            },
        };
        let (stdin, stdout, stderr) = (std::io::stdin(), std::io::stdout(), std::io::stderr());
        return match config::confgen(
            &path,
            &mut stdin.lock(),
            &mut stdout.lock(),
            &mut stderr.lock(),
        ) {
            Ok(_) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }

    let config = match config::home_dir().and_then(|home| Config::load(&cli, &home)) {
        Ok(config) => config,
        Err(e) => {
            eprintln!("satop: {e}");
            return ExitCode::from(2);
        }
    };

    if config.verbose {
        eprintln!("{}", config.verbose_json());
    }

    if let Err(e) = app::run(config) {
        eprintln!("satop: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// `--dev-colors`: the colors table on `device`, or on the current terminal.
fn dev_colors(device: Option<&std::path::Path>) -> std::io::Result<()> {
    use std::io::Write;

    use satoshitop::ui::{colors, console, device};

    let env = colors::Env::from_process();
    let linux_console = console::is_linux_console(env.term.as_deref());
    let (mut out, (cols, rows)): (Box<dyn Write>, _) = match device {
        Some(path) => {
            let tty = device::open_tty(path)?;
            let size = device::tty_size(&tty.file);
            (Box::new(tty.file), size)
        }
        None => {
            let size = match crossterm::terminal::size() {
                Ok((cols, rows)) if cols > 0 && rows > 0 => (cols, rows),
                _ => device::FALLBACK_SIZE,
            };
            (Box::new(std::io::stdout().lock()), size)
        }
    };
    out.write_all(colors::screen(cols, rows, &env, linux_console).as_bytes())?;
    out.flush()
}
