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
    let inventory = scan(&ScanOptions {
        codex_home,
        claude_home,
        no_git: cli.no_git,
        provider,
    });
    match cli.command.unwrap_or(Commands::List { json: false }) {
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
