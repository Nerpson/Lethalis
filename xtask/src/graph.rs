// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Workspace dependency direction.
//!
//! The audio crates must not grow a dependency on the editor, and the editor
//! must not grow a dependency on the engine. This module reads each member's
//! `[dependencies]` table (including target-specific ones) and compares the
//! internal edges to the map below. Dev-dependencies are ignored: they do
//! not ship in the plugin.
//!
//! The reader understands `name.workspace = true` and `name = "…"`. A
//! `[dependencies.name]` table is rejected, because this parser would miss
//! the edge and a missed edge is worse than a loud failure.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// Internal edges that are allowed. The dependency sets are compared, so the
/// order here is only for the reader.
const EXPECTED: &[(&str, &[&str])] = &[
    ("lethalis-assets", &["lethalis-patch"]),
    ("lethalis-dsp", &["lethalis-simd"]),
    (
        "lethalis-engine",
        &["lethalis-dsp", "lethalis-host", "lethalis-patch"],
    ),
    (
        "lethalis-gui",
        &["lethalis-host", "lethalis-patch", "lethalis-widgets"],
    ),
    ("lethalis-host", &[]),
    ("lethalis-patch", &[]),
    (
        "lethalis-plugin",
        &[
            "lethalis-assets",
            "lethalis-engine",
            "lethalis-gui",
            "lethalis-host",
        ],
    ),
    ("lethalis-simd", &[]),
    ("lethalis-widgets", &[]),
    ("xtask", &["lethalis-plugin"]),
];

pub(crate) fn check_workspace(root: &Path) -> Result<(), String> {
    let root = root
        .canonicalize()
        .map_err(|error| format!("workspace root: {error}"))?;
    let manifest = read_to_string(&root.join("Cargo.toml"))?;
    let members = member_paths(&manifest)?;
    let mut actual = BTreeMap::new();
    for member in &members {
        let package_manifest = read_to_string(&root.join(member).join("Cargo.toml"))?;
        let name = package_name(&package_manifest).map_err(|error| format!("{member}: {error}"))?;
        let deps =
            internal_deps(&package_manifest).map_err(|error| format!("{member}: {error}"))?;
        let directory = member.rsplit('/').next().unwrap_or(member);
        if directory != name {
            return Err(format!(
                "{member}: directory `{directory}` and package name `{name}` differ"
            ));
        }
        if actual.insert(name.clone(), deps).is_some() {
            return Err(format!("duplicate package name {name}"));
        }
    }
    let mut problems = crate_directory_problems(&root, &members)?;
    if let Err(error) = validate(&actual) {
        problems.push(error);
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

fn read_to_string(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn member_paths(manifest: &str) -> Result<Vec<String>, String> {
    let mut members = Vec::new();
    let mut inside = false;
    let mut closed = false;
    for line in manifest.lines() {
        let code = code_part(line).trim();
        if !inside {
            if code.starts_with("members") && code.contains('[') {
                inside = true;
                members.extend(quoted_strings(code));
                if code.contains(']') {
                    closed = true;
                    break;
                }
            }
            continue;
        }
        members.extend(quoted_strings(code));
        if code.contains(']') {
            closed = true;
            break;
        }
    }
    if !closed || members.is_empty() {
        return Err("workspace members list is missing or empty".into());
    }
    Ok(members)
}

fn package_name(manifest: &str) -> Result<String, String> {
    let mut inside = false;
    for line in manifest.lines() {
        if let Some(header) = section_header(line) {
            inside = header == "[package]";
            continue;
        }
        if !inside {
            continue;
        }
        let code = code_part(line).trim();
        let Some(rest) = code.strip_prefix("name") else {
            continue;
        };
        let rest = rest.trim();
        if let Some(value) = rest.strip_prefix('=') {
            return unquote(value.trim());
        }
    }
    Err("package name is missing".into())
}

fn internal_deps(manifest: &str) -> Result<BTreeSet<String>, String> {
    let mut deps = BTreeSet::new();
    let mut inside = false;
    for line in manifest.lines() {
        if let Some(header) = section_header(line) {
            if header.starts_with("[dependencies.") {
                return Err(format!(
                    "unsupported dependency table {header}; write the edge as a key in [dependencies]"
                ));
            }
            inside = is_dependency_section(header);
            continue;
        }
        if inside && let Some(name) = internal_dep_key(line) {
            deps.insert(name);
        }
    }
    Ok(deps)
}

fn is_dependency_section(header: &str) -> bool {
    header == "[dependencies]" || header.ends_with(".dependencies]")
}

fn crate_directory_problems(root: &Path, members: &[String]) -> Result<Vec<String>, String> {
    let crates = root.join("crates");
    let mut found = BTreeSet::new();
    let entries = fs::read_dir(&crates).map_err(|error| format!("crates/: {error}"))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("crates/: {error}"))?;
        if entry.path().join("Cargo.toml").is_file() {
            let name = entry.file_name();
            found.insert(format!("crates/{}", name.to_string_lossy()));
        }
    }
    let declared: BTreeSet<_> = members
        .iter()
        .filter(|member| member.starts_with("crates/"))
        .cloned()
        .collect();
    let mut problems = Vec::new();
    for path in found.difference(&declared) {
        problems.push(format!(
            "{path} has a Cargo.toml but is not a workspace member"
        ));
    }
    for path in declared.difference(&found) {
        problems.push(format!(
            "{path} is a workspace member but crates/ has no such directory"
        ));
    }
    Ok(problems)
}

fn validate(actual: &BTreeMap<String, BTreeSet<String>>) -> Result<(), String> {
    let expected = expected_map();
    let mut problems = Vec::new();
    for (name, expected_deps) in &expected {
        match actual.get(name) {
            None => problems.push(format!("missing crate {name}")),
            Some(actual_deps) if actual_deps != expected_deps => problems.push(format!(
                "{name} depends on {actual_deps:?}, the plan allows {expected_deps:?}"
            )),
            Some(_) => {}
        }
    }
    for name in actual.keys() {
        if !expected.contains_key(name) {
            problems.push(format!("unexpected crate {name}"));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

fn expected_map() -> BTreeMap<String, BTreeSet<String>> {
    EXPECTED
        .iter()
        .map(|(name, deps)| {
            (
                (*name).to_owned(),
                deps.iter().map(|dep| (*dep).to_owned()).collect(),
            )
        })
        .collect()
}

fn section_header(line: &str) -> Option<&str> {
    let line = code_part(line).trim();
    if line.starts_with('[') && line.ends_with(']') {
        Some(line)
    } else {
        None
    }
}

fn internal_dep_key(line: &str) -> Option<String> {
    let line = code_part(line).trim();
    if line.is_empty() {
        return None;
    }
    let key = line.split_once('=')?.0.trim();
    let key = key.strip_suffix(".workspace").unwrap_or(key).trim();
    let key = key.trim_matches('"');
    if key.starts_with("lethalis-") || key == "xtask" {
        Some(key.to_owned())
    } else {
        None
    }
}

fn code_part(line: &str) -> &str {
    line.split_once('#').map_or(line, |(code, _)| code)
}

fn quoted_strings(line: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut rest = code_part(line);
    while let Some(start) = rest.find('"') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('"') else {
            break;
        };
        values.push(rest[..end].to_owned());
        rest = &rest[end + 1..];
    }
    values
}

fn unquote(value: &str) -> Result<String, String> {
    let value = value.trim().trim_end_matches(',').trim();
    value
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("expected a quoted string, found {value}"))
}

#[cfg(test)]
mod tests {
    use super::{
        check_workspace, expected_map, internal_deps, member_paths, package_name, validate,
    };

    #[test]
    fn members_ignore_commented_paths() {
        let manifest = r#"
            [workspace]
            members = [
                "crates/lethalis-dsp",
                # "crates/not-a-member"
                "xtask",
            ]
        "#;
        assert_eq!(
            member_paths(manifest).expect("members"),
            vec!["crates/lethalis-dsp".to_owned(), "xtask".to_owned()]
        );
    }

    #[test]
    fn package_name_is_read_from_its_section() {
        let manifest = "[workspace]\nname = \"nope\"\n\n[package]\nname = \"lethalis-dsp\"\n";
        assert_eq!(package_name(manifest).expect("name"), "lethalis-dsp");
    }

    #[test]
    fn dependencies_skip_dev_and_include_target_tables() {
        let manifest = r#"
            [dependencies]
            lethalis-simd.workspace = true
            serde = "1"

            [dev-dependencies]
            lethalis-gui.workspace = true

            [target.'cfg(windows)'.dependencies]
            lethalis-host.workspace = true
        "#;
        let deps = internal_deps(manifest).expect("deps");
        assert!(deps.contains("lethalis-simd"));
        assert!(deps.contains("lethalis-host"));
        assert!(!deps.contains("lethalis-gui"));
        assert!(!deps.contains("serde"));
    }

    #[test]
    fn a_dependency_table_is_rejected() {
        let manifest = "[dependencies.lethalis-gui]\npath = \"../lethalis-gui\"\n";
        let error = internal_deps(manifest).expect_err("table form");
        assert!(error.contains("unsupported dependency table"), "{error}");
    }

    #[test]
    fn the_planned_map_validates() {
        validate(&expected_map()).expect("planned graph");
    }

    #[test]
    fn a_reversed_edge_is_rejected() {
        let mut actual = expected_map();
        actual
            .get_mut("lethalis-dsp")
            .expect("dsp")
            .insert("lethalis-gui".to_owned());
        let error = validate(&actual).expect_err("reversed edge");
        assert!(error.contains("lethalis-dsp"), "{error}");
    }

    #[test]
    fn an_unknown_crate_is_rejected() {
        let mut actual = expected_map();
        actual.insert("lethalis-extra".to_owned(), super::BTreeSet::new());
        let error = validate(&actual).expect_err("unknown crate");
        assert!(error.contains("lethalis-extra"), "{error}");
    }

    #[test]
    fn this_workspace_matches_the_plan() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        check_workspace(&root).expect("workspace graph");
    }
}
