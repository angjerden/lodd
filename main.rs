mod geosort;
mod runconfig;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::parser::ValueSource;
use clap::{ArgMatches, CommandFactory, FromArgMatches, Parser, ValueEnum};
use serde::{Deserialize, Serialize};

use runconfig::RunConfig;

#[derive(Debug, Clone, Copy, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    /// Read CSV, sort by geographic index and write Parquet
    Sort,
    /// Compute noise per cell and write GeoTIFF
    Noise,
}

#[derive(Debug, Parser)]
#[command(name = "lodd", version, about)]
struct Args {
    /// Action to perform (required unless taken from a runconfig)
    #[arg(long, value_enum)]
    action: Option<Action>,

    /// Column order in the input files, e.g. "yxz" (lat, lon, depth)
    #[arg(long, default_value = "yxz")]
    column_order: String,

    /// Number of header rows to skip
    #[arg(long, default_value_t = 0)]
    header_rows: usize,

    /// Separator between values
    #[arg(long, default_value_t = ' ')]
    value_separator: char,

    /// Directory to search for input files in; the runconfig is read from and written here
    #[arg(long, default_value = ".")]
    input_dir: PathBuf,

    /// Regex pattern for input file names (case-insensitive)
    #[arg(long, default_value = r".*\.(csv|txt|xyz)$")]
    input_pattern: String,

    /// Survey boundary (shp, gpkg or gml)
    #[arg(long)]
    boundary_file: Option<PathBuf>,

    /// H3 resolution (0-15) used to sort the points geographically
    #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u8).range(0..=15))]
    h3_resolution: u8,

    /// Geographic horizontal CRS for input (default: ETRS89 / EPSG:4937)
    #[arg(long, default_value = "EPSG:4937")]
    geographical_horizontal_crs: String,

    /// Use the runconfig in the input directory without asking
    #[arg(long, short = 'y', conflicts_with = "ignore_runconfig")]
    use_runconfig: bool,

    /// Ignore any runconfig in the input directory (it is still overwritten by this run)
    #[arg(long)]
    ignore_runconfig: bool,
}

fn main() -> ExitCode {
    let matches = Args::command().get_matches();
    let args = Args::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    let runconfig_path = args.input_dir.join(runconfig::FILE_NAME);

    let saved_config = if args.ignore_runconfig {
        None
    } else {
        match runconfig::load(&runconfig_path) {
            Ok(saved) => saved,
            Err(e) => {
                eprintln!("error: {e}");
                eprintln!("Fix or delete the file, or run with --ignore-runconfig.");
                return ExitCode::FAILURE;
            }
        }
    };

    let base = match saved_config {
        Some(cfg) if args.use_runconfig || runconfig::confirm(&runconfig_path, &cfg, &matches) => {
            Some(cfg)
        }
        _ => None,
    };

    let config = resolve(&args, &matches, base);

    if let Err(e) = runconfig::save(&runconfig_path, &config) {
        eprintln!("warning: could not write {}: {e}", runconfig_path.display());
    }

    println!("action:                      {:?}", config.action);
    println!("column_order:                {}", config.column_order);
    println!("header_rows:                 {}", config.header_rows);
    println!("value_separator:             {:?}", config.value_separator);
    println!("input_dir:                   {}", args.input_dir.display());
    println!("input_pattern:               {}", config.input_pattern);
    println!(
        "boundary_file:               {}",
        config
            .boundary_file
            .as_deref()
            .map_or("(none)".into(), |p| p.display().to_string())
    );
    println!("h3_resolution:               {}", config.h3_resolution);
    println!("geographical_horizontal_crs: {}", config.geographical_horizontal_crs);
    println!();

    let result = match config.action {
        Action::Sort => geosort::run(&args.input_dir, &config),
        Action::Noise => Err("the noise action is not implemented yet".into()),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Combines the settings for this run: the runconfig (if used) as the base,
/// with options given explicitly on the command line taking precedence.
/// Without a runconfig, the command line and clap's defaults decide everything.
fn resolve(args: &Args, matches: &ArgMatches, base: Option<RunConfig>) -> RunConfig {
    let Some(mut config) = base else {
        let Some(action) = args.action else {
            Args::command()
                .error(
                    ErrorKind::MissingRequiredArgument,
                    "--action is required when no runconfig is used",
                )
                .exit();
        };
        return RunConfig {
            action,
            column_order: args.column_order.clone(),
            header_rows: args.header_rows,
            value_separator: args.value_separator,
            input_pattern: args.input_pattern.clone(),
            boundary_file: args.boundary_file.clone(),
            h3_resolution: args.h3_resolution,
            geographical_horizontal_crs: args.geographical_horizontal_crs.clone(),
        };
    };

    let given = |id: &str| matches.value_source(id) == Some(ValueSource::CommandLine);
    if let Some(action) = args.action {
        config.action = action;
    }
    if given("column_order") {
        config.column_order = args.column_order.clone();
    }
    if given("header_rows") {
        config.header_rows = args.header_rows;
    }
    if given("value_separator") {
        config.value_separator = args.value_separator;
    }
    if given("input_pattern") {
        config.input_pattern = args.input_pattern.clone();
    }
    if given("boundary_file") {
        config.boundary_file = args.boundary_file.clone();
    }
    if given("h3_resolution") {
        config.h3_resolution = args.h3_resolution;
    }
    if given("geographical_horizontal_crs") {
        config.geographical_horizontal_crs = args.geographical_horizontal_crs.clone();
    }
    config
}
