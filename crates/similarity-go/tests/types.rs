use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::tempdir;

#[test]
fn test_similar_structs() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("types.go");

    let content = r#"package main

type UserA struct {
    ID    int
    Name  string
    Email string
}

type UserB struct {
    ID    int
    Name  string
    Email string
}
"#;

    fs::write(&file_path, content).unwrap();

    Command::cargo_bin("similarity-go")
        .unwrap()
        .arg(&file_path)
        .arg("--experimental-types")
        .arg("--no-functions")
        .arg("--threshold")
        .arg("0.8")
        .assert()
        .success()
        .stdout(predicate::str::contains("UserA"))
        .stdout(predicate::str::contains("UserB"));
}

#[test]
fn test_similar_interfaces() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("ifaces.go");

    let content = r#"package main

type Reader1 interface {
    Read(p []byte) (int, error)
    Close() error
}

type Reader2 interface {
    Read(b []byte) (int, error)
    Close() error
}
"#;

    fs::write(&file_path, content).unwrap();

    Command::cargo_bin("similarity-go")
        .unwrap()
        .arg(&file_path)
        .arg("--experimental-types")
        .arg("--no-functions")
        .arg("--threshold")
        .arg("0.8")
        .assert()
        .success()
        .stdout(predicate::str::contains("Reader1"))
        .stdout(predicate::str::contains("Reader2"));
}
