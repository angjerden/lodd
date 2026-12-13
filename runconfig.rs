//! Reading, writing and confirming the runconfig: the settings of the last run,
//! stored in the input directory so they can be reused on the next run there.

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};

use clap::ArgMatches;
use clap::parser::ValueSource;
use serde::{Deserialize, Serialize};

use crate::Action;

/// Name of the file, stored in the input directory, that records the settings of the last run.
pub const FILE_NAME: &str = "lodd-runconfig.toml";

/// The fully resolved settings of one run, with every value written out explicitly.
/// The input directory is not stored, since it is the directory the file lives in.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunConfig {
    pub action: Action,
    pub column_order: String,
    pub header_rows: usize,
    pub value_separator: char,
    pub input_pattern: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boundary_file: Option<PathBuf>,
    /// Missing in runconfigs written before the option existed, so it falls back to the default.
    #[serde(default = "default_h3_resolution")]
    pub h3_resolution: u8,
    pub geographical_horizontal_crs: String,
}

fn default_h3_resolution() -> u8 {
    5
}

/// Reads the runconfig at `path`. Returns `Ok(None)` if there is no such file.
pub fn load(path: &Path) -> Result<Option<RunConfig>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("could not read {}: {e}", path.display())),
    };
    toml::from_str(&text)
        .map(Some)
        .map_err(|e| format!("invalid runconfig {}: {e}", path.display()))
}

pub fn save(path: &Path, config: &RunConfig) -> Result<(), String> {
    let body = toml::to_string(config).map_err(|e| e.to_string())?;
    let text = format!(
        "# Settings of the last lodd run in this directory (lodd {}).\n\
         # lodd offers to reuse them on the next run here, and overwrites this file afterwards.\n\n\
         {body}",
        env!("CARGO_PKG_VERSION")
    );
    std::fs::write(path, text).map_err(|e| e.to_string())
}

/// Lists the saved settings and asks whether to reuse them.
/// Without an interactive terminal there is no one to ask, so the runconfig is not used.
pub fn confirm(path: &Path, config: &RunConfig, matches: &ArgMatches) -> bool {
    println!("Found runconfig {}:\n", path.display());
    for line in toml::to_string(config).unwrap_or_default().lines() {
        println!("    {line}");
    }
    println!();

    if !io::stdin().is_terminal() {
        println!("Not an interactive terminal, so the runconfig is not used (pass --use-runconfig to use it).\n");
        return false;
    }

    if explicit_on_command_line(matches) {
        println!("Options given on the command line override these settings.");
    }
    print!("Use these settings for this run? [Y/n] ");
    let _ = io::stdout().flush();

    let mut answer = String::new();
    if io::stdin().lock().read_line(&mut answer).is_err() {
        return false;
    }
    println!();
    matches!(
        answer.trim().to_lowercase().as_str(),
        "" | "y" | "yes" | "j" | "ja"
    )
}

/// Ids of the arguments that are stored in a runconfig.
const ARGS: [&str; 8] = [
    "action",
    "column_order",
    "header_rows",
    "value_separator",
    "input_pattern",
    "boundary_file",
    "h3_resolution",
    "geographical_horizontal_crs",
];

fn explicit_on_command_line(matches: &ArgMatches) -> bool {
    ARGS.iter()
        .any(|id| matches.value_source(id) == Some(ValueSource::CommandLine))
}
