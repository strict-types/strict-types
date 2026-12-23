// Strict encoding schema library, implementing validation and parsing of strict encoded data
// against a schema.
//
// SPDX-License-Identifier: Apache-2.0
//
// Designed in 2019-2025 by Dr Maxim Orlovsky <orlovsky@ubideco.org>
// Written in 2024-2025 by Dr Maxim Orlovsky <orlovsky@ubideco.org>
//
// Copyright (C) 2022-2025 Laboratories for Ubiquitous Deterministic Computing (UBIDECO),
//                         Institute for Distributed and Cognitive Systems (InDCS), Switzerland.
// Copyright (C) 2022-2025 Dr Maxim Orlovsky.
// All rights under the above copyrights are reserved.
//
// Licensed under the Apache License, Version 2.0 (the "License"); you may not use this file except
// in compliance with the License. You may obtain a copy of the License at
//
//        http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software distributed under the License
// is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express
// or implied. See the License for the specific language governing permissions and limitations under
// the License.

#![cfg(all(feature = "stl", not(target_arch = "wasm32")))]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{env, fs};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!(
            "strict-types-cli-{prefix}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path { &self.0 }
}

impl Drop for TempDir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[test]
fn std_stl_binary_all_formats_and_defaults() {
    let bin = env!("CARGO_BIN_EXE_std-stl");
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let expected_stl = fs::read(repo_root.join("stl/Std@0.1.0.stl")).unwrap();
    let expected_sta = fs::read_to_string(repo_root.join("stl/Std@0.1.0.sta")).unwrap();
    let expected_sty = fs::read_to_string(repo_root.join("stl/Std@0.1.0.sty")).unwrap();

    let out = TempDir::new("std-stl");
    for flag in ["--stl", "--sta", "--sty"] {
        let status = Command::new(bin)
            .arg(flag)
            .arg(out.path())
            .status()
            .expect("spawn std-stl");
        assert!(status.success(), "std-stl {flag} failed: {status}");
    }

    assert_eq!(
        fs::read(out.path().join("Std@0.1.0.stl")).unwrap(),
        expected_stl
    );
    assert_eq!(
        fs::read_to_string(out.path().join("Std@0.1.0.sta")).unwrap(),
        expected_sta
    );
    assert_eq!(
        fs::read_to_string(out.path().join("Std@0.1.0.sty")).unwrap(),
        expected_sty
    );

    // Default invocation (no args) writes `.sty` to stdout!
    let stdout_default = Command::new(bin)
        .output()
        .expect("spawn std-stl default stdout");
    assert!(stdout_default.status.success());
    assert_eq!(
        String::from_utf8(stdout_default.stdout).unwrap().trim_end(),
        expected_sty.trim_end()
    );

    // Format flag without directory argument defaults output directory to `./stl/`.
    let default_stl_dir = TempDir::new("std-stl-default-dir");
    fs::create_dir_all(default_stl_dir.path().join("stl")).unwrap();
    let status = Command::new(bin)
        .arg("--sty")
        .current_dir(default_stl_dir.path())
        .status()
        .expect("spawn std-stl --sty");
    assert!(status.success());
    assert_eq!(
        fs::read_to_string(default_stl_dir.path().join("stl/Std@0.1.0.sty")).unwrap(),
        expected_sty
    );

    // Too many arguments (>= 3 user args) exits with failure.
    let too_many = Command::new(bin)
        .args(["--sty", "a", "b"])
        .output()
        .expect("spawn std-stl too many args");
    assert!(!too_many.status.success());

    // Invalid flag exits with failure.
    let bad_flag = Command::new(bin)
        .arg("--unknown-format")
        .output()
        .expect("spawn std-stl bad flag");
    assert!(!bad_flag.status.success());

    // Non-existent output directory exits with failure.
    let missing_dir = out.path().join("does-not-exist/nested");
    let bad_dir = Command::new(bin)
        .arg("--stl")
        .arg(&missing_dir)
        .output()
        .expect("spawn std-stl missing dir");
    assert!(!bad_dir.status.success());
}

#[test]
fn strict_stl_binary_all_formats_and_errors() {
    let bin = env!("CARGO_BIN_EXE_strict-stl");
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let expected_stl = fs::read(repo_root.join("stl/StrictTypes@0.1.0.stl")).unwrap();
    let expected_sta = fs::read_to_string(repo_root.join("stl/StrictTypes@0.1.0.sta")).unwrap();
    let expected_sty = fs::read_to_string(repo_root.join("stl/StrictTypes@0.1.0.sty")).unwrap();

    let out = TempDir::new("strict-stl");
    for flag in ["--stl", "--sta", "--sty"] {
        let status = Command::new(bin)
            .arg(flag)
            .arg(out.path())
            .status()
            .expect("spawn strict-stl");
        assert!(status.success(), "strict-stl {flag} failed: {status}");
    }

    assert_eq!(
        fs::read(out.path().join("StrictTypes@0.1.0.stl")).unwrap(),
        expected_stl
    );
    assert_eq!(
        fs::read_to_string(out.path().join("StrictTypes@0.1.0.sta")).unwrap(),
        expected_sta
    );
    assert_eq!(
        fs::read_to_string(out.path().join("StrictTypes@0.1.0.sty")).unwrap(),
        expected_sty
    );

    // Default invocation (no args) writes StrictTypes `.sty` to stdout!
    let stdout_default = Command::new(bin)
        .output()
        .expect("spawn strict-stl default stdout");
    assert!(stdout_default.status.success());
    assert_eq!(
        String::from_utf8(stdout_default.stdout).unwrap().trim_end(),
        expected_sty.trim_end()
    );

    // Non-existent target directory exits with failure.
    let missing_dir = out.path().join("missing/subdir");
    let bad_dir = Command::new(bin)
        .arg("--stl")
        .arg(&missing_dir)
        .output()
        .expect("spawn strict-stl missing dir");
    assert!(!bad_dir.status.success());
}

#[test]
fn strict_vesper_binary_matches_golden_and_handles_missing_dir() {
    let bin = env!("CARGO_BIN_EXE_strict-vesper");
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let expected_vesper = fs::read_to_string(repo_root.join("stl/TypeLib.vesper")).unwrap();

    let work = TempDir::new("strict-vesper");
    fs::create_dir_all(work.path().join("stl")).unwrap();

    let status = Command::new(bin)
        .current_dir(work.path())
        .status()
        .expect("spawn strict-vesper");
    assert!(status.success(), "strict-vesper failed: {status}");

    let generated = fs::read_to_string(work.path().join("stl/TypeLib.vesper")).unwrap();
    assert_eq!(generated, expected_vesper);

    // Without `stl/` directory in cwd, `File::create("stl/TypeLib.vesper")` fails cleanly.
    let empty_work = TempDir::new("strict-vesper-no-stl");
    let failed = Command::new(bin)
        .current_dir(empty_work.path())
        .output()
        .expect("spawn strict-vesper without stl dir");
    assert!(!failed.status.success());
}
