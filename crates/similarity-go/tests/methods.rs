use assert_cmd::Command;
use predicates::prelude::*;
use similarity_core::language_parser::LanguageParser;
use similarity_go::go_parser::GoParser;
use std::fs;
use tempfile::tempdir;

#[test]
fn test_method_receivers_are_extracted() {
    let mut parser = GoParser::new().unwrap();
    let source = r#"package main

type Foo struct{ v int }
type Bar struct{ v int }

func (f *Foo) Process(x int) int {
    return f.v + x
}

func (b Bar) Process(y int) int {
    return b.v + y
}
"#;

    let functions = parser.extract_functions(source, "test.go").unwrap();
    let process_funcs: Vec<_> = functions.iter().filter(|f| f.name == "Process").collect();
    assert_eq!(process_funcs.len(), 2);

    let class_names: Vec<_> =
        process_funcs.iter().filter_map(|f| f.class_name.as_deref()).collect();
    assert!(class_names.contains(&"Foo"));
    assert!(class_names.contains(&"Bar"));

    for f in &process_funcs {
        assert!(f.is_method, "Process should be marked as a method");
    }
}

#[test]
fn test_go_struct_methods_similarity() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("methods.go");

    let content = r#"package main

type DataProcessor struct {
    data []int
}

func (d *DataProcessor) Process() []int {
    result := make([]int, 0)
    for _, item := range d.data {
        result = append(result, item*2)
    }
    return result
}

func (d *DataProcessor) Transform() []int {
    output := make([]int, 0)
    for _, i := range d.data {
        output = append(output, i*2)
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
        .stdout(predicate::str::contains("method Process"))
        .stdout(predicate::str::contains("method Transform"));
}
