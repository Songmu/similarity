use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::tempdir;

#[test]
fn test_go_duplicate_detection() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("test.go");

    let content = r#"package main

func processItems(items []int) []int {
    result := make([]int, 0)
    for _, item := range items {
        if item > 0 {
            result = append(result, item*2)
        }
    }
    return result
}

func handleItems(data []int) []int {
    output := make([]int, 0)
    for _, d := range data {
        if d > 0 {
            output = append(output, d*2)
        }
    }
    return output
}
"#;

    fs::write(&file_path, content).unwrap();

    Command::cargo_bin("similarity-go")
        .unwrap()
        .arg(&file_path)
        .arg("--threshold")
        .arg("0.8")
        .assert()
        .success()
        .stdout(predicate::str::contains("processItems"))
        .stdout(predicate::str::contains("handleItems"))
        .stdout(predicate::str::contains("Similarity:"));
}

#[test]
fn test_no_duplicates() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("unique.go");

    let content = r#"package main

import "errors"

func calculateSum(numbers []int) int {
    sum := 0
    for _, n := range numbers {
        sum += n
    }
    return sum
}

func findMaximum(values []int) (int, error) {
    if len(values) == 0 {
        return 0, errors.New("empty")
    }
    max := values[0]
    for _, v := range values[1:] {
        if v > max {
            max = v
        }
    }
    return max, nil
}

func validateEmail(email string) error {
    for _, ch := range email {
        if ch == '@' {
            return nil
        }
    }
    return errors.New("invalid email")
}
"#;

    fs::write(&file_path, content).unwrap();

    Command::cargo_bin("similarity-go")
        .unwrap()
        .arg(&file_path)
        .arg("--threshold")
        .arg("0.95")
        .assert()
        .success()
        .stdout(predicate::str::contains("No duplicate functions found!"));
}

#[test]
fn test_test_files_included_by_default() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("foo_test.go");

    let content = r#"package main

import "testing"

func TestThingA(t *testing.T) {
    result := 0
    for i := 0; i < 10; i++ {
        result += i
    }
    if result != 45 {
        t.Errorf("expected 45, got %d", result)
    }
}

func TestThingB(t *testing.T) {
    result := 0
    for i := 0; i < 10; i++ {
        result += i
    }
    if result != 45 {
        t.Errorf("expected 45, got %d", result)
    }
}
"#;

    fs::write(&file_path, content).unwrap();

    // By default, tests are INCLUDED, so duplicates should be reported.
    Command::cargo_bin("similarity-go")
        .unwrap()
        .arg(&file_path)
        .arg("--threshold")
        .arg("0.8")
        .assert()
        .success()
        .stdout(predicate::str::contains("TestThingA"))
        .stdout(predicate::str::contains("TestThingB"));

    // With --skip-test, _test.go files are skipped entirely.
    Command::cargo_bin("similarity-go")
        .unwrap()
        .arg(&file_path)
        .arg("--threshold")
        .arg("0.8")
        .arg("--skip-test")
        .assert()
        .success()
        .stdout(
            predicate::str::contains("No Go files found in the specified paths.")
                .or(predicate::str::contains("No duplicate functions found!")),
        );
}
