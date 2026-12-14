use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use sessionary::{Provider, ScanOptions, report, scan};

#[derive(Parser)]
#[command(
    name = "sessionary",
    version,
    about = "Find local AI agent sessions and unfinished work",
    args_override_self = true
)]
struct Cli {
    /// Codex store root (default: `CODEX_HOME` or the user's .codex directory)
    #[arg(long, global = true)]
    codex_home: Option<PathBuf>,
    /// Claude store root (default: `CLAUDE_CONFIG_DIR` or .claude)
    #[arg(long, global = true)]
    claude_home: Option<PathBuf>,
    /// Skip repository inspection
    #[arg(long, global = true)]
    no_git: bool,
    /// Scan only one provider
    #[arg(long, global = true, value_parser = ["codex", "claude"])]
    provider: Option<String>,
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// List sessions, newest activity first
    List {
        /// Emit structured JSON, including partial-scan warnings
        #[arg(long)]
        json: bool,
    },
    /// Open a local Paths app with cached inventory and recoverable trash
    Serve {
        /// TCP port on 127.0.0.1 (0 chooses an available port)
        #[arg(long, default_value_t = 0)]
        port: u16,
        /// Private state directory (default: ~/.sessionary)
        #[arg(long)]
        state_dir: Option<PathBuf>,
        /// Print the URL without opening a browser
        #[arg(long)]
        no_open: bool,
    },
    /// Generate an offline searchable and sortable HTML snapshot
    Report {
        /// Destination file, or - for stdout
        #[arg(short, long, default_value = "sessions.html")]
        output: PathBuf,
        /// Allow replacement of an existing destination file
        #[arg(long)]
        force: bool,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("sessionary: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    let provider = cli.provider.as_deref().map(|p| {
        if p == "codex" {
            Provider::Codex
        } else {
            Provider::Claude
        }
    });
    let (primary, fallback) = if cfg!(windows) {
        ("USERPROFILE", "HOME")
    } else {
        ("HOME", "USERPROFILE")
    };
    let home = std::env::var_os(primary)
        .or_else(|| std::env::var_os(fallback))
        .map(PathBuf::from);
    let codex_home = cli
        .codex_home
        .or_else(|| std::env::var_os("CODEX_HOME").map(PathBuf::from))
        .or_else(|| home.as_ref().map(|p| p.join(".codex")))
        // The scanner never uses the disabled provider's root.
        .or_else(|| (provider == Some(Provider::Claude)).then(PathBuf::new))
        .ok_or_else(|| {
            anyhow::anyhow!("home directory unknown; supply --codex-home")
        })?;
    let claude_home = cli
        .claude_home
        .or_else(|| std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from))
        .or_else(|| home.as_ref().map(|p| p.join(".claude")))
        .or_else(|| (provider == Some(Provider::Codex)).then(PathBuf::new))
        .ok_or_else(|| {
            anyhow::anyhow!("home directory unknown; supply --claude-home")
        })?;
    let options = ScanOptions {
        codex_home,
        claude_home,
        no_git: cli.no_git,
        provider,
    };
    let command = cli.command.unwrap_or(Commands::List { json: false });
    if let Commands::Serve {
        port,
        state_dir,
        no_open,
    } = command
    {
        let state = state_dir
            .or_else(|| home.map(|p| p.join(".sessionary")))
            .ok_or_else(|| {
            anyhow::anyhow!("home unknown; supply --state-dir")
        })?;
        sessionary::web::serve(options, &state, port, !no_open)?;
        return Ok(ExitCode::SUCCESS);
    }
    let inventory = scan(&options);
    match command {
        Commands::Serve { .. } => unreachable!("handled above"),
        Commands::List { json: true } => {
            println!("{}", serde_json::to_string_pretty(&inventory)?);
        }
        Commands::List { json: false } => {
            print!("{}", report::text(&inventory));
        }
        Commands::Report { output, force } => {
            if output.as_os_str() == "-" {
                print!("{}", report::html(&inventory));
            } else {
                report::write(&output, &inventory, force)?;
                eprintln!(
                    "Wrote {} session(s) to {}",
                    inventory.sessions.len(),
                    output.display()
                );
            }
        }
    }
    if inventory.warnings.is_empty() {
        Ok(ExitCode::SUCCESS)
    } else {
        eprintln!("Scan incomplete: {} warning(s)", inventory.warnings.len());
        for warning in &inventory.warnings {
            let safe: String =
                warning.chars().filter(|c| !c.is_control()).collect();
            eprintln!("  {safe}");
        }
        Ok(ExitCode::from(2))
    }
}
