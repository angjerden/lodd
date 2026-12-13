//! The `sort` action: reads the input files, sorts the points by geographic index
//! and writes them to Parquet. So far it only finds the input files.

use std::path::{Path, PathBuf};

use regex::RegexBuilder;

use crate::runconfig::RunConfig;

pub fn run(input_dir: &Path, config: &RunConfig) -> Result<(), String> {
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
    Ok(())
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
