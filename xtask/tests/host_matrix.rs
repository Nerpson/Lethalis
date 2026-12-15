// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Phase 1 host-matrix file is the template. A smoke run copies it
//! and records results in that copy.

use std::path::PathBuf;

const WINDOWS_HOSTS: [&str; 5] = ["FL Studio", "Ableton Live", "Bitwig", "REAPER", "Cubase"];

const WINDOWS_CHECKS: [&str; 7] = [
    "Load",
    "Play a note",
    "Move the gain",
    "Save the session",
    "Reopen it",
    "Resize the editor",
    "200% scale",
];

fn checklist_text() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../docs/qa/host-matrix.md");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()))
}

fn cells(line: &str) -> Vec<&str> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}

/// Rows of the first markdown table whose header cell is `header`.
fn table_rows<'a>(markdown: &'a str, header: &str) -> Vec<Vec<&'a str>> {
    let mut rows = Vec::new();
    let mut in_table = false;
    for line in markdown.lines() {
        if !in_table {
            let parsed = cells(line);
            if parsed.first() == Some(&header) {
                in_table = true;
                rows.push(parsed);
            }
            continue;
        }
        if !line.trim_start().starts_with('|') {
            break;
        }
        let parsed = cells(line);
        if parsed.iter().any(|cell| cell.starts_with("---")) {
            continue;
        }
        rows.push(parsed);
    }
    rows
}

#[test]
fn windows_x64_table_lists_every_host_and_check() {
    let markdown = checklist_text();
    let rows = table_rows(&markdown, "Host");
    assert!(
        !rows.is_empty(),
        "docs/qa/host-matrix.md has no Windows x64 results table"
    );
    let header = &rows[0];
    assert_eq!(header[0], "Host");
    assert_eq!(
        header[1..],
        WINDOWS_CHECKS,
        "Windows x64 columns should be the Phase 1 checks"
    );

    let hosts: Vec<&str> = rows.iter().skip(1).map(|row| row[0]).collect();
    assert_eq!(hosts, WINDOWS_HOSTS, "Windows x64 host rows");

    for row in rows.iter().skip(1) {
        assert_eq!(row.len(), WINDOWS_CHECKS.len() + 1, "{}", row[0]);
    }
}

#[test]
fn a_smoke_run_is_a_copy_beside_the_template() {
    let markdown = checklist_text();
    let prose = markdown.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        prose.contains("docs/qa/runs/YYYY-MM-DD-windows-x64.md"),
        "the template should name the run file"
    );
    assert!(
        prose.contains("Do not write results in it."),
        "the template should say it does not hold results"
    );
}

#[test]
fn macos_and_windows_arm64_point_at_ci() {
    let markdown = checklist_text();
    let rows = table_rows(&markdown, "Target");
    let evidence: Vec<(&str, &str)> = rows
        .iter()
        .skip(1)
        .map(|row| {
            assert!(row.len() >= 2, "evidence row is missing its cell: {row:?}");
            (row[0], row[1])
        })
        .collect();

    let macos = evidence
        .iter()
        .find(|(target, _)| *target == "macOS")
        .map(|(_, cell)| *cell);
    let macos = macos.expect("macOS evidence row");
    assert!(
        macos.contains("CI validators"),
        "macOS row should name the CI validators, found {macos:?}"
    );
    assert!(
        macos.contains("auval -v aumu Lths Nrpn"),
        "macOS row should name auval, found {macos:?}"
    );

    let arm64 = evidence
        .iter()
        .find(|(target, _)| *target == "Windows ARM64")
        .map(|(_, cell)| *cell);
    let arm64 = arm64.expect("Windows ARM64 evidence row");
    assert!(
        arm64.contains("CI validators"),
        "Windows ARM64 row should name the CI validators, found {arm64:?}"
    );
    assert!(
        arm64.contains("native ARM64 load check"),
        "Windows ARM64 row should name the native ARM64 load check, found {arm64:?}"
    );
}

#[test]
fn logic_is_phase_3_and_arm64ec_is_not_a_row() {
    let markdown = checklist_text();
    assert!(
        markdown.contains("Logic is a Phase 3 beta test."),
        "Logic should be named as a Phase 3 beta test"
    );
    assert!(
        markdown.contains("native ARM64 plus x64"),
        "the Windows on ARM package should be named native ARM64 plus x64"
    );
    assert!(
        markdown.contains("ARM64EC is not a row."),
        "the checklist should say ARM64EC is not a row"
    );

    for line in markdown.lines() {
        if !line.trim_start().starts_with('|') {
            continue;
        }
        let parsed = cells(line);
        assert_ne!(
            parsed.first().copied(),
            Some("ARM64EC"),
            "ARM64EC must not be a table row"
        );
    }
}
