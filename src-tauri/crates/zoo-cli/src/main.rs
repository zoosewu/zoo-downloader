//! zoo-downloader-cli: controls the running Zoo Downloader (starting it when needed) over its
//! local socket. See docs/architecture/local-api.md.

mod client;
mod mcp;

use clap::{Parser, Subcommand};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use zoo_native_host::host::Bridge;
use zoo_native_host::{AddDownload, Download, Removal, Request, Response, Targets};

#[derive(Parser)]
#[command(name = "zoo-downloader-cli", version, about = "Control Zoo Downloader from the command line")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Download a URL: one file starts at once, a shared folder opens the add window
    Add {
        url: String,
        /// Folder to save in (the app's download folder otherwise)
        #[arg(long, conflicts_with = "ask")]
        dir: Option<PathBuf>,
        /// Save as this file name
        #[arg(long)]
        name: Option<String>,
        /// Open the add window to check it first
        #[arg(long)]
        ask: bool,
    },
    /// List the downloads
    List {
        /// Print JSON instead of a table
        #[arg(long)]
        json: bool,
    },
    /// Pause downloads (ids from `list`, or `all`)
    Pause {
        #[arg(required = true, value_name = "ID|all")]
        ids: Vec<String>,
    },
    /// Resume downloads (ids from `list`, or `all`)
    Resume {
        #[arg(required = true, value_name = "ID|all")]
        ids: Vec<String>,
    },
    /// Remove downloads from the list
    Remove {
        #[arg(required = true, value_name = "ID")]
        ids: Vec<String>,
        /// Delete the finished files too (to the recycle bin unless the app is set otherwise)
        #[arg(long)]
        delete_file: bool,
    },
    /// Print download events as JSON lines until the app quits
    Events,
    /// Run as an MCP server on stdin/stdout
    Mcp,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let bridge = match Bridge::next_to_this_exe() {
        Ok(bridge) => bridge,
        Err(e) => return fail(&e.to_string()),
    };
    match run(cli.command, &bridge) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => fail(&message),
    }
}

fn fail(message: &str) -> ExitCode {
    eprintln!("zoo-downloader-cli: {message}");
    ExitCode::FAILURE
}

fn run(command: Command, bridge: &Bridge) -> Result<(), String> {
    let send = |request: Request| -> Result<Response, String> {
        let answer = client::send(bridge, &request);
        if answer.ok { Ok(answer) } else { Err(answer.message.unwrap_or_else(|| "failed".into())) }
    };
    match command {
        Command::Add { url, dir, name, ask } => {
            // The app runs in its own folder: a relative path means this shell's.
            let dir = dir.map(|d| std::path::absolute(&d).map_err(|e| format!("{}: {e}", d.display()))).transpose()?;
            let dir = dir.map(|d| d.to_string_lossy().into_owned());
            let answer = send(Request::Add(AddDownload { url, filename: name, dir, ask, direct: !ask, ..Default::default() }))?;
            match (answer.id, answer.name) {
                (Some(id), Some(name)) => println!("{id}  {name}"),
                _ => println!("opened in the add window"),
            }
        }
        Command::List { json } => {
            let downloads = send(Request::List)?.downloads.unwrap_or_default();
            if json {
                println!("{}", serde_json::to_string_pretty(&downloads).expect("downloads always serialize"));
            } else {
                print!("{}", table(&downloads));
            }
        }
        Command::Pause { ids } => print_changed(send(Request::Pause(targets(ids)))?),
        Command::Resume { ids } => print_changed(send(Request::Resume(targets(ids)))?),
        Command::Remove { ids, delete_file } => {
            send(Request::Remove(Removal { ids, delete_file }))?;
        }
        Command::Events => {
            let mut out = io::stdout().lock();
            for line in client::events(bridge)? {
                let line = line.map_err(|e| e.to_string())?;
                // A closed pipe (`| head`) ends it quietly.
                if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
                    break;
                }
            }
        }
        Command::Mcp => {
            mcp::serve(io::stdin().lock(), io::stdout().lock(), |request| client::send(bridge, &request)).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// `all` alone means every download.
fn targets(ids: Vec<String>) -> Targets {
    if ids.iter().any(|id| id.eq_ignore_ascii_case("all")) {
        Targets { ids: Vec::new(), all: true }
    } else {
        Targets { ids, all: false }
    }
}

fn print_changed(answer: Response) {
    print!("{}", table(&answer.downloads.unwrap_or_default()));
}

/// One line per download: id, state, progress, name.
fn table(downloads: &[Download]) -> String {
    downloads
        .iter()
        .map(|d| {
            let progress = match d.total {
                Some(total) if total > 0 => format!("{:>3}% of {}", d.downloaded * 100 / total, size(total)),
                _ => size(d.downloaded),
            };
            format!("{}  {:<9}  {:<16}  {}\n", d.id, d.state, progress, d.name)
        })
        .collect()
}

fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{bytes} B") } else { format!("{value:.1} {}", UNITS[unit]) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn all_means_every_download() {
        assert_eq!(targets(vec!["all".into()]), Targets { ids: vec![], all: true });
        assert_eq!(targets(vec!["a".into(), "b".into()]), Targets { ids: vec!["a".into(), "b".into()], all: false });
    }

    #[test]
    fn the_table_shows_progress_or_bytes() {
        let mut d = Download {
            id: "1".into(),
            name: "a.zip".into(),
            url: "https://a/".into(),
            state: "running".into(),
            downloaded: 512 * 1024,
            total: Some(1024 * 1024),
            speed: 0,
            path: String::new(),
            error: None,
        };
        assert_eq!(table(std::slice::from_ref(&d)), "1  running     50% of 1.0 MB    a.zip\n");
        d.total = None;
        assert!(table(&[d]).contains("512.0 KB"));
        assert_eq!(size(999), "999 B");
    }

    #[test]
    fn the_command_line_parses() {
        Cli::command().debug_assert();
        let cli = Cli::try_parse_from(["zoo-downloader-cli", "remove", "a", "b", "--delete-file"]).unwrap();
        assert!(matches!(cli.command, Command::Remove { ids, delete_file: true } if ids == ["a", "b"]));
        assert!(Cli::try_parse_from(["zoo-downloader-cli", "add", "https://a/", "--ask", "--dir", "x"]).is_err());
        assert!(Cli::try_parse_from(["zoo-downloader-cli", "pause"]).is_err());
    }
}
