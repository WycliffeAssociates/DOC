#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The fault-injection hooks (`DOC_FAULT_POINT` aborts the process in the email step; `DOC_CORE_FAULT=crash|hang|slow:N` aborts, hangs or slows the core child) are for the fault tests
//! of doc-jobd, never for a product (R-08): they live behind the Cargo feature `fault-injection`, which only doc-jobd's dev-dependency turns on. A product image builds with no feature
//! (`CARGO_FEATURES` is empty), so a copied env file or a shared compose overlay that carries one of the variables cannot crash or stop a worker. These checks read the manifests, the
//! sources, the Dockerfile, the compose files and the workflows (the pattern of `no_python_parity.rs`); the product configuration compiles without the feature in CI
//! (`cargo clippy --workspace --lib --bins`, which has no dev-dependency).

use std::path::{Path, PathBuf};

fn platform() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}
fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}
fn read_rel(rel: &str) -> String {
    read(&platform().join(rel))
}

fn sections(manifest: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![(String::new(), String::new())];
    for line in manifest.lines() {
        if line.trim_start().starts_with('[') {
            out.push((line.trim().to_string(), String::new()));
        } else if let Some(last) = out.last_mut() {
            last.1.push_str(line);
            last.1.push('\n');
        }
    }
    out
}

/// No product manifest enables the feature: not in `[dependencies]`, not in a `default` feature, not in the workspace's dependency table; of the dev-dependencies only doc-jobd's does.
#[test]
fn no_product_manifest_enables_the_fault_injection_feature() {
    let mut manifests: Vec<PathBuf> = std::fs::read_dir(platform().join("crates")).unwrap().flatten().map(|e| e.path().join("Cargo.toml")).filter(|p| p.exists()).collect();
    manifests.push(platform().join("Cargo.toml"));
    assert!(manifests.len() > 20, "{manifests:?}");
    let mut dev_enablers = Vec::new();
    for path in manifests {
        let name = path.parent().unwrap().file_name().unwrap().to_string_lossy().to_string();
        for (header, body) in sections(&read(&path)) {
            if header.contains("dev-dependencies") {
                if body.lines().any(|l| l.contains("fault-injection") && !l.trim_start().starts_with('#')) {
                    dev_enablers.push(name.clone());
                }
            } else if header.contains("dependencies") {
                assert!(!body.contains("fault-injection"), "{name}: {header} enables `fault-injection` in a product dependency:\n{body}");
            }
            if header == "[features]" {
                for line in body.lines().filter(|l| l.contains("fault-injection")) {
                    let t = line.trim_start();
                    assert!(!t.starts_with("default"), "{name}: the feature is a default feature: {line}");
                    assert!(t.starts_with("fault-injection") || t.starts_with('#'), "{name}: another feature turns it on: {line}");
                }
            }
        }
    }
    assert_eq!(dev_enablers, vec!["doc-jobd".to_string()], "only doc-jobd's tests turn the hooks on");
    assert!(read_rel("crates/doc-jobs/Cargo.toml").contains("fault-injection = []"), "the feature is declared by doc-jobs and forwards to nothing");
}

/// The environment variables are read only in items behind the feature: the attribute is the line before the function, or the statement, that reads them.
#[test]
fn the_fault_variables_are_read_only_behind_the_feature() {
    let gate = "#[cfg(feature = \"fault-injection\")]";
    let email = read_rel("crates/doc-jobs/src/email.rs");
    let at = email.find("fn fault_point(name: &str) {").expect("the hook");
    assert!(email[..at].trim_end().ends_with(gate), "email.rs: the hook that aborts the process is not behind the feature");
    assert!(email.contains("#[cfg(not(feature = \"fault-injection\"))]\nfn fault_point(_name: &str) {}"), "email.rs: a build without the feature has a hook that does nothing");

    let core = read_rel("crates/doc-jobs/src/core_stage.rs");
    let at = core.find("fn fault_due() -> Option<String> {").expect("the reader of the core fault");
    assert!(core[..at].trim_end().ends_with(gate), "core_stage.rs: the reader of DOC_CORE_FAULT is not behind the feature");
    let at = core.find("if let Some(f) = fault_due() {").expect("the use of the core fault");
    assert!(core[..at].trim_end().ends_with(gate), "core_stage.rs: the crash, hang and slow branches are not behind the feature");

    let config = read_rel("crates/doc-jobs/src/config.rs");
    let at = config.find("k.starts_with(\"DOC_CORE_FAULT\")").expect("the copy of the fault variables");
    assert!(config[..at].contains(&format!("{gate}\n        {{")), "config.rs: the copy of DOC_CORE_FAULT* into the child's environment is not behind the feature");

    // and nowhere else in the product sources
    let mut files = Vec::new();
    for entry in std::fs::read_dir(platform().join("crates")).unwrap().flatten() {
        let src = entry.path().join("src");
        if src.is_dir() {
            collect(&src, &mut files);
        }
    }
    assert!(files.len() > 100, "{}", files.len());
    for f in files {
        let rel = f.strip_prefix(platform()).unwrap().to_string_lossy().to_string();
        if matches!(rel.as_str(), "crates/doc-jobs/src/email.rs" | "crates/doc-jobs/src/core_stage.rs" | "crates/doc-jobs/src/config.rs") {
            continue;
        }
        let text = read(&f);
        for needle in ["DOC_FAULT_POINT", "DOC_CORE_FAULT", "process::abort"] {
            let code_lines: Vec<&str> = text.lines().filter(|l| l.contains(needle) && !l.trim_start().starts_with("//")).collect();
            assert!(code_lines.is_empty(), "{rel} reads or uses {needle}: {code_lines:?}");
        }
    }
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// No product file passes the feature or the variables: the Dockerfile builds with the features the argument gives (empty), and no compose file, workflow job or image sets a hook.
#[test]
fn no_product_build_or_deployment_file_sets_a_fault_hook() {
    let docker = read_rel("containers/core.Dockerfile");
    assert!(docker.contains("ARG CARGO_FEATURES=\"\""), "the product build has no feature");
    assert!(!docker.contains("fault-injection"), "the Dockerfile enables the fault hooks");
    for rel in ["docker-compose.yml", "docker-compose.e2e.yml", "docker-compose.ui-tests.yml", "docker-compose.python-parity.yml"] {
        let text = read_rel(rel);
        for needle in ["DOC_FAULT_POINT", "DOC_CORE_FAULT", "fault-injection"] {
            assert!(!text.contains(needle), "{rel} sets {needle}");
        }
    }
    for rel in [".github/workflows/ci.yml", ".github/workflows/docker-publish.yml"] {
        let text = read_rel(rel);
        assert!(!text.contains("fault-injection"), "{rel} builds with the fault hooks");
        assert!(!text.contains("DOC_FAULT_POINT") && !text.contains("DOC_CORE_FAULT"), "{rel} sets a fault variable");
    }
}
