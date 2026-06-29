#![allow(clippy::uninlined_format_args)]

use anyhow::Result;
use ignore::WalkBuilder;
use rayon::prelude::*;
use similarity_core::language_parser::{GenericTypeDef, LanguageParser};
use similarity_core::tsed::{calculate_tsed, TSEDOptions};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::go_parser::GoParser;

fn generate_type_fingerprint(type_def: &GenericTypeDef) -> String {
    let mut parts = Vec::new();
    parts.push(format!("kind:{}", type_def.kind));
    parts.push(format!("fields:{}", type_def.fields.len()));
    parts.join(",")
}

fn group_types_by_fingerprint(types: &[ExtractedType]) -> HashMap<String, Vec<usize>> {
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, extracted) in types.iter().enumerate() {
        let fp = generate_type_fingerprint(&extracted.type_def);
        groups.entry(fp).or_default().push(index);
    }
    groups
}

fn are_fingerprints_similar(fp1: &str, fp2: &str) -> bool {
    let parts1: HashMap<&str, &str> = fp1
        .split(',')
        .filter_map(|p| {
            let mut iter = p.split(':');
            Some((iter.next()?, iter.next()?))
        })
        .collect();

    let parts2: HashMap<&str, &str> = fp2
        .split(',')
        .filter_map(|p| {
            let mut iter = p.split(':');
            Some((iter.next()?, iter.next()?))
        })
        .collect();

    if let (Some(k1), Some(k2)) = (parts1.get("kind"), parts2.get("kind")) {
        if k1 != k2 {
            return false;
        }
    }

    if let (Some(f1), Some(f2)) = (parts1.get("fields"), parts2.get("fields")) {
        if let (Ok(c1), Ok(c2)) = (f1.parse::<usize>(), f2.parse::<usize>()) {
            if (c1 as isize - c2 as isize).abs() > 2 {
                return false;
            }
        }
    }

    true
}

struct ExtractedType {
    type_def: GenericTypeDef,
    file_path: String,
    content: String,
}

fn compare_types(
    type1: &ExtractedType,
    type2: &ExtractedType,
    parser: &mut GoParser,
    options: &TSEDOptions,
) -> Result<f64> {
    if type1.type_def.name == type2.type_def.name && type1.file_path == type2.file_path {
        return Ok(0.0);
    }

    let code1 = extract_type_code(&type1.content, &type1.type_def);
    let code2 = extract_type_code(&type2.content, &type2.type_def);

    let tree1 = parser
        .parse(&code1, &type1.file_path)
        .map_err(|e| anyhow::anyhow!("Failed to parse type1: {}", e))?;
    let tree2 = parser
        .parse(&code2, &type2.file_path)
        .map_err(|e| anyhow::anyhow!("Failed to parse type2: {}", e))?;

    // IMPORTANT: always use calculate_tsed
    let similarity = calculate_tsed(&tree1, &tree2, options);
    Ok(similarity)
}

fn extract_type_code(content: &str, type_def: &GenericTypeDef) -> String {
    let lines: Vec<&str> = content.lines().collect();
    let start = (type_def.start_line as usize).saturating_sub(1);
    let end = (type_def.end_line as usize).min(lines.len());

    if start < lines.len() && end > start {
        lines[start..end].join("\n")
    } else {
        String::new()
    }
}

fn get_relative_path(file_path: &str) -> String {
    if let Ok(current_dir) = std::env::current_dir() {
        Path::new(file_path)
            .strip_prefix(&current_dir)
            .unwrap_or(Path::new(file_path))
            .to_string_lossy()
            .to_string()
    } else {
        file_path.to_string()
    }
}

pub fn check_types(
    paths: Vec<String>,
    threshold: f64,
    extensions: Option<&Vec<String>>,
    print: bool,
    exclude_patterns: &[String],
) -> Result<usize> {
    let default_extensions = vec!["go".to_string()];
    let exts = extensions.unwrap_or(&default_extensions);

    let mut files = Vec::new();
    let mut visited = HashSet::new();

    for path_str in &paths {
        let path = Path::new(path_str);

        if path.is_file() {
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                if exts.iter().any(|e| e == ext) {
                    if let Ok(canonical) = path.canonicalize() {
                        if visited.insert(canonical.clone()) {
                            files.push(path.to_path_buf());
                        }
                    }
                }
            }
        } else if path.is_dir() {
            let walker = WalkBuilder::new(path).follow_links(false).build();
            for entry in walker {
                let entry = entry?;
                let entry_path = entry.path();
                if !entry_path.is_file() {
                    continue;
                }

                let mut excluded = false;
                for pattern in exclude_patterns {
                    if entry_path.to_string_lossy().contains(pattern) {
                        excluded = true;
                        break;
                    }
                }
                if excluded {
                    continue;
                }

                if let Some(ext) = entry_path.extension().and_then(|e| e.to_str()) {
                    if exts.iter().any(|e| e == ext) {
                        if let Ok(canonical) = entry_path.canonicalize() {
                            if visited.insert(canonical.clone()) {
                                files.push(entry_path.to_path_buf());
                            }
                        }
                    }
                }
            }
        }
    }

    if files.is_empty() {
        println!("No Go files found in specified paths");
        return Ok(0);
    }

    println!("Checking {} files for similar types...\n", files.len());

    let extracted_types: Vec<ExtractedType> = files
        .par_iter()
        .flat_map(|file| {
            let content = fs::read_to_string(file).ok()?;
            let file_path = file.to_string_lossy().to_string();

            let mut parser = GoParser::new().ok()?;
            let types = parser.extract_types(&content, &file_path).ok()?;

            Some(
                types
                    .into_iter()
                    .map(move |type_def| ExtractedType {
                        type_def,
                        file_path: file_path.clone(),
                        content: content.clone(),
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .flatten()
        .collect();

    if extracted_types.is_empty() {
        println!("No types (structs/interfaces) found in the specified files");
        return Ok(0);
    }

    println!("Found {} types to analyze\n", extracted_types.len());

    let fingerprint_groups = group_types_by_fingerprint(&extracted_types);

    let mut options = TSEDOptions::default();
    options.apted_options.rename_cost = 0.8;
    options.apted_options.compare_values = true;
    // Disable size penalty for type comparison: struct/interface definitions are typically
    // small AST trees and the penalty would suppress legitimate matches.
    options.size_penalty = false;

    let mut similar_pairs = Vec::new();

    let mut parser =
        GoParser::new().map_err(|e| anyhow::anyhow!("Failed to create parser: {}", e))?;

    for indices in fingerprint_groups.values() {
        if indices.len() < 2 {
            continue;
        }

        for i in 0..indices.len() {
            for j in (i + 1)..indices.len() {
                let idx1 = indices[i];
                let idx2 = indices[j];
                let type1 = &extracted_types[idx1];
                let type2 = &extracted_types[idx2];

                if let Ok(sim) = compare_types(type1, type2, &mut parser, &options) {
                    if sim >= threshold {
                        similar_pairs.push((idx1, idx2, sim));
                    }
                }
            }
        }
    }

    let fingerprints: Vec<_> = fingerprint_groups.keys().collect();
    for i in 0..fingerprints.len() {
        for j in (i + 1)..fingerprints.len() {
            let fp1 = fingerprints[i];
            let fp2 = fingerprints[j];

            if are_fingerprints_similar(fp1, fp2) {
                for &idx1 in &fingerprint_groups[fp1] {
                    for &idx2 in &fingerprint_groups[fp2] {
                        let type1 = &extracted_types[idx1];
                        let type2 = &extracted_types[idx2];

                        if let Ok(sim) = compare_types(type1, type2, &mut parser, &options) {
                            if sim >= threshold {
                                similar_pairs.push((idx1, idx2, sim));
                            }
                        }
                    }
                }
            }
        }
    }

    similar_pairs.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap());

    if similar_pairs.is_empty() {
        println!("No similar types found with threshold {:.0}%", threshold * 100.0);
    } else {
        println!("Similar types found:");
        println!("{}", "-".repeat(60));

        for (idx1, idx2, sim) in &similar_pairs {
            let t1 = &extracted_types[*idx1];
            let t2 = &extracted_types[*idx2];

            println!("\nSimilarity: {:.2}%", sim * 100.0);
            println!(
                "  {} {} | {}:{}",
                t1.type_def.kind,
                t1.type_def.name,
                get_relative_path(&t1.file_path),
                t1.type_def.start_line
            );
            println!(
                "  {} {} | {}:{}",
                t2.type_def.kind,
                t2.type_def.name,
                get_relative_path(&t2.file_path),
                t2.type_def.start_line
            );

            if print {
                println!("\n\x1b[36m--- Type 1 ---\x1b[0m");
                println!("{}", extract_type_code(&t1.content, &t1.type_def));
                println!("\n\x1b[36m--- Type 2 ---\x1b[0m");
                println!("{}", extract_type_code(&t2.content, &t2.type_def));
            }
        }

        println!("\n{}", "-".repeat(60));
        println!("Total similar type pairs found: {}", similar_pairs.len());
    }

    Ok(similar_pairs.len())
}
