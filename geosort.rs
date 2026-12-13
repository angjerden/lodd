//! The `sort` action: reads the input files, sorts the points by geographic index
//! and writes them to Parquet. So far it finds the input files, reads the first
//! point of each and looks up the H3 cell it falls in.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use h3o::{CellIndex, LatLng, Resolution};
use regex::RegexBuilder;

use crate::runconfig::RunConfig;

/// One point: latitude and longitude in degrees, and depth.
#[derive(Debug, Clone, Copy)]
pub struct Point {
    pub lat: f64,
    pub lon: f64,
    pub depth: f32,
}

/// Which of the first three columns in a line holds Y (latitude), X (longitude) and Z (depth).
#[derive(Debug, Clone, Copy)]
pub struct ColumnOrder {
    y: usize,
    x: usize,
    z: usize,
}

impl ColumnOrder {
    /// Parses a column order such as "yxz": each of x, y and z exactly once, in any order.
    pub fn parse(order: &str) -> Result<Self, String> {
        let letters: Vec<char> = order.trim().to_lowercase().chars().collect();
        let position = |axis: char| {
            let found: Vec<usize> = (0..letters.len()).filter(|&i| letters[i] == axis).collect();
            match found[..] {
                [i] => Some(i),
                _ => None,
            }
        };
        match (letters.len(), position('x'), position('y'), position('z')) {
            (3, Some(x), Some(y), Some(z)) => Ok(Self { y, x, z }),
            _ => Err(format!(
                "invalid column order {order:?}: use x, y and z once each, e.g. \"yxz\""
            )),
        }
    }

    /// Reads a point from the first three values of a line; any further values are ignored.
    pub fn point(&self, line: &str, separator: char) -> Result<Point, String> {
        let values: Vec<&str> = if separator.is_whitespace() {
            line.split_whitespace().take(3).collect()
        } else {
            line.split(separator).map(str::trim).take(3).collect()
        };
        if values.len() < 3 {
            return Err(format!(
                "expected at least 3 values separated by {separator:?}, found {}",
                values.len()
            ));
        }
        let point = Point {
            lat: parse_number(values[self.y])?,
            lon: parse_number(values[self.x])?,
            depth: parse_number(values[self.z])?,
        };
        if !(-90.0..=90.0).contains(&point.lat) || !(-180.0..=180.0).contains(&point.lon) {
            return Err(format!(
                "latitude {} / longitude {} is out of range; check the column order",
                point.lat, point.lon
            ));
        }
        Ok(point)
    }
}

fn parse_number<T: std::str::FromStr>(value: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("{value:?} is not a number"))
}

pub fn run(input_dir: &Path, config: &RunConfig) -> Result<(), String> {
    let column_order = ColumnOrder::parse(&config.column_order)?;
    let resolution = Resolution::try_from(config.h3_resolution)
        .map_err(|_| format!("invalid H3 resolution {}: use 0-15", config.h3_resolution))?;

    let files = find_input_files(input_dir, &config.input_pattern)?;
    if files.is_empty() {
        println!(
            "No files in {} match the pattern {}",
            input_dir.display(),
            config.input_pattern
        );
        return Ok(());
    }

    println!(
        "Found {} file(s) in {} matching {}:",
        files.len(),
        input_dir.display(),
        config.input_pattern
    );
    for file in &files {
        println!("    {}", file.display());
    }

    let mut first_points: Vec<(&Path, Point, CellIndex)> = Vec::new();
    for file in &files {
        let point = first_point(file, config, &column_order)?;
        first_points.push((file, point, to_cell(point, resolution)?));
    }

    println!("\nFirst point of each file and its H3 cell (resolution {}):", config.h3_resolution);
    println!(
        "    {:>14} {:>14} {:>10}  {:<16}  file",
        "latitude", "longitude", "depth", "h3 cell"
    );
    for (file, point, cell) in &first_points {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        println!(
            "    {:>14.8} {:>14.8} {:>10.2}  {:<16}  {name}",
            point.lat, point.lon, point.depth, cell
        );
    }
    Ok(())
}

/// H3's latLngToCell.
pub fn to_cell(point: Point, resolution: Resolution) -> Result<CellIndex, String> {
    LatLng::new(point.lat, point.lon)
        .map(|ll| ll.to_cell(resolution))
        .map_err(|e| format!("invalid coordinate {} {}: {e}", point.lat, point.lon))
}

/// Reads the first point of `file`: the first non-empty line after the header rows.
fn first_point(file: &Path, config: &RunConfig, order: &ColumnOrder) -> Result<Point, String> {
    let reader = BufReader::new(
        File::open(file).map_err(|e| format!("could not open {}: {e}", file.display()))?,
    );
    for (index, line) in reader.lines().enumerate().skip(config.header_rows) {
        let line = line.map_err(|e| format!("could not read {}: {e}", file.display()))?;
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() {
            continue;
        }
        return order
            .point(line, config.value_separator)
            .map_err(|e| format!("{} line {}: {e}", file.display(), index + 1));
    }
    Err(format!("{} has no data lines", file.display()))
}

/// Returns the files directly in `dir` (not in subdirectories) whose file name
/// matches the regex `pattern`, sorted by path. The match ignores case
/// (`(?-i)` in the pattern turns that off).
pub fn find_input_files(dir: &Path, pattern: &str) -> Result<Vec<PathBuf>, String> {
    let regex = RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .map_err(|e| format!("invalid input pattern {pattern:?}: {e}"))?;

    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("could not read input directory {}: {e}", dir.display()))?;

    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("could not read {}: {e}", dir.display()))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name();
        if regex.is_match(&name.to_string_lossy()) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}
