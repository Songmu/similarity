use similarity_core::language_parser::{
    GenericFunctionDef, GenericTypeDef, Language, LanguageParser,
};
use similarity_core::tree::TreeNode;
use std::error::Error;
use std::rc::Rc;
use tree_sitter::{Node, Parser};

pub struct GoParser {
    parser: Parser,
    node_id_counter: usize,
}

impl GoParser {
    pub fn new() -> Result<Self, Box<dyn Error + Send + Sync>> {
        let mut parser = Parser::new();
        parser.set_language(&tree_sitter_go::LANGUAGE.into()).map_err(|e| {
            Box::new(std::io::Error::other(format!("Failed to set Go language: {e:?}")))
                as Box<dyn Error + Send + Sync>
        })?;
        Ok(GoParser { parser, node_id_counter: 0 })
    }

    fn extract_functions_from_node<'a>(
        &self,
        node: Node<'a>,
        source: &'a str,
        functions: &mut Vec<GenericFunctionDef>,
    ) {
        match node.kind() {
            "function_declaration" => {
                if let Some(func_def) = self.extract_function_definition(node, source, false) {
                    functions.push(func_def);
                }
            }
            "method_declaration" => {
                if let Some(func_def) = self.extract_function_definition(node, source, true) {
                    functions.push(func_def);
                }
            }
            _ => {
                for child in node.children(&mut node.walk()) {
                    self.extract_functions_from_node(child, source, functions);
                }
            }
        }
    }

    fn extract_function_definition(
        &self,
        node: Node,
        source: &str,
        is_method: bool,
    ) -> Option<GenericFunctionDef> {
        let name_node = node.child_by_field_name("name")?;
        let name = source[name_node.byte_range()].to_string();

        let mut parameters = Vec::new();
        // For methods, include the receiver identifier (analogous to `self` in other languages)
        if is_method {
            if let Some(receiver) = node.child_by_field_name("receiver") {
                parameters.extend(extract_parameter_identifiers(receiver, source));
            }
        }
        if let Some(params) = node.child_by_field_name("parameters") {
            parameters.extend(extract_parameter_identifiers(params, source));
        }

        let class_name = if is_method {
            node.child_by_field_name("receiver")
                .and_then(|receiver| extract_receiver_type_name(receiver, source))
        } else {
            None
        };

        let (body_start_line, body_end_line) = match node.child_by_field_name("body") {
            Some(body) => {
                ((body.start_position().row + 1) as u32, (body.end_position().row + 1) as u32)
            }
            None => ((node.start_position().row + 1) as u32, (node.end_position().row + 1) as u32),
        };

        Some(GenericFunctionDef {
            name,
            start_line: (node.start_position().row + 1) as u32,
            end_line: (node.end_position().row + 1) as u32,
            body_start_line,
            body_end_line,
            parameters,
            is_method,
            class_name,
            is_async: false,
            is_generator: false,
            decorators: Vec::new(),
        })
    }

    #[allow(clippy::only_used_in_recursion)]
    fn convert_node_to_tree(&mut self, node: Node, source: &str) -> Rc<TreeNode> {
        let label = node.kind().to_string();

        let value = match node.kind() {
            // Identifiers
            "identifier"
            | "field_identifier"
            | "type_identifier"
            | "package_identifier"
            // Literals
            | "interpreted_string_literal"
            | "raw_string_literal"
            | "int_literal"
            | "float_literal"
            | "imaginary_literal"
            | "rune_literal"
            // Boolean / nil / iota tokens (anonymous literal-ish nodes in tree-sitter-go)
            | "true"
            | "false"
            | "nil"
            | "iota"
            // Operators / punctuation that influence behavior
            | "+"
            | "-"
            | "*"
            | "/"
            | "%"
            | "=="
            | "!="
            | "<"
            | ">"
            | "<="
            | ">="
            | "&&"
            | "||"
            | "!"
            | "&"
            | "|"
            | "^"
            | "<<"
            | ">>"
            | "&^"
            | "+="
            | "-="
            | "*="
            | "/="
            | "%="
            | "&="
            | "|="
            | "^="
            | "<<="
            | ">>="
            | "&^="
            | ":="
            | "="
            | "<-"
            | "++"
            | "--" => source[node.byte_range()].to_string(),
            // Control flow / declaration keywords
            "for" | "if" | "else" | "switch" | "case" | "default" | "select" | "return"
            | "break" | "continue" | "defer" | "go" | "range" | "func" | "type" | "struct"
            | "interface" | "map" | "chan" | "var" | "const" | "goto" | "fallthrough"
            | "package" | "import" => node.kind().to_string(),
            _ => String::new(),
        };

        let node_id = self.node_id_counter;
        self.node_id_counter += 1;
        let mut tree_node = TreeNode::new(label, value, node_id);

        for child in node.children(&mut node.walk()) {
            if !child.is_extra() {
                tree_node.add_child(self.convert_node_to_tree(child, source));
            }
        }

        Rc::new(tree_node)
    }

    fn extract_types_from_node<'a>(
        &self,
        node: Node<'a>,
        source: &'a str,
        types: &mut Vec<GenericTypeDef>,
    ) {
        match node.kind() {
            "type_declaration" => {
                for child in node.children(&mut node.walk()) {
                    match child.kind() {
                        "type_spec" => {
                            if let Some(type_def) = self.extract_type_spec(child, source) {
                                types.push(type_def);
                            }
                        }
                        "type_alias" => {
                            if let Some(type_def) = self.extract_type_alias(child, source) {
                                types.push(type_def);
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {
                for child in node.children(&mut node.walk()) {
                    self.extract_types_from_node(child, source, types);
                }
            }
        }
    }

    fn extract_type_spec(&self, node: Node, source: &str) -> Option<GenericTypeDef> {
        let name_node = node.child_by_field_name("name")?;
        let name = source[name_node.byte_range()].to_string();

        let type_node = node.child_by_field_name("type")?;

        let (kind, fields) = match type_node.kind() {
            "struct_type" => ("struct".to_string(), extract_struct_fields(type_node, source)),
            "interface_type" => {
                ("interface".to_string(), extract_interface_methods(type_node, source))
            }
            _ => ("type_alias".to_string(), Vec::new()),
        };

        Some(GenericTypeDef {
            name,
            kind,
            start_line: (node.start_position().row + 1) as u32,
            end_line: (node.end_position().row + 1) as u32,
            fields,
        })
    }

    fn extract_type_alias(&self, node: Node, source: &str) -> Option<GenericTypeDef> {
        let name_node = node.child_by_field_name("name")?;
        let name = source[name_node.byte_range()].to_string();

        Some(GenericTypeDef {
            name,
            kind: "type_alias".to_string(),
            start_line: (node.start_position().row + 1) as u32,
            end_line: (node.end_position().row + 1) as u32,
            fields: Vec::new(),
        })
    }
}

/// Extract identifier names from a `parameter_list` (parameters or receiver).
fn extract_parameter_identifiers(params: Node, source: &str) -> Vec<String> {
    let mut result = Vec::new();
    for child in params.children(&mut params.walk()) {
        match child.kind() {
            "parameter_declaration" => {
                // `name` field is multiple (e.g. `a, b int`)
                let mut cursor = child.walk();
                let mut had_name = false;
                for name_node in child.children_by_field_name("name", &mut cursor) {
                    had_name = true;
                    result.push(source[name_node.byte_range()].to_string());
                }
                // Unnamed parameter (just the type) - skip
                if !had_name {
                    continue;
                }
            }
            "variadic_parameter_declaration" => {
                if let Some(name_node) = child.child_by_field_name("name") {
                    result.push(source[name_node.byte_range()].to_string());
                }
            }
            _ => {}
        }
    }
    result
}

/// Extract the receiver type name from a method's `receiver` parameter_list.
/// Strips leading `*` (pointer receiver) and generic `[T]` arguments.
fn extract_receiver_type_name(receiver: Node, source: &str) -> Option<String> {
    for child in receiver.children(&mut receiver.walk()) {
        if child.kind() == "parameter_declaration" {
            if let Some(type_node) = child.child_by_field_name("type") {
                return Some(normalize_receiver_type(type_node, source));
            }
        }
    }
    None
}

fn normalize_receiver_type(node: Node, source: &str) -> String {
    match node.kind() {
        "pointer_type" => {
            // First non-extra child should be the underlying type
            for child in node.children(&mut node.walk()) {
                if child.is_extra() {
                    continue;
                }
                if child.kind() == "*" {
                    continue;
                }
                return normalize_receiver_type(child, source);
            }
            source[node.byte_range()].trim_start_matches('*').to_string()
        }
        "generic_type" => {
            // Strip type arguments: only return the base type name
            if let Some(type_field) = node.child_by_field_name("type") {
                return normalize_receiver_type(type_field, source);
            }
            source[node.byte_range()].to_string()
        }
        "qualified_type" => {
            if let Some(name) = node.child_by_field_name("name") {
                return source[name.byte_range()].to_string();
            }
            source[node.byte_range()].to_string()
        }
        "type_identifier" => source[node.byte_range()].to_string(),
        _ => source[node.byte_range()].trim_start_matches('*').to_string(),
    }
}

fn extract_struct_fields(struct_node: Node, source: &str) -> Vec<String> {
    let mut fields = Vec::new();
    for child in struct_node.children(&mut struct_node.walk()) {
        if child.kind() == "field_declaration_list" {
            for field in child.children(&mut child.walk()) {
                if field.kind() == "field_declaration" {
                    let mut cursor = field.walk();
                    let mut had_name = false;
                    for name_node in field.children_by_field_name("name", &mut cursor) {
                        had_name = true;
                        fields.push(source[name_node.byte_range()].to_string());
                    }
                    // Embedded fields (no `name` field) - use the type identifier as field name
                    if !had_name {
                        if let Some(type_node) = field.child_by_field_name("type") {
                            let embedded = embedded_field_name(type_node, source);
                            if !embedded.is_empty() {
                                fields.push(embedded);
                            }
                        }
                    }
                }
            }
        }
    }
    fields
}

fn embedded_field_name(node: Node, source: &str) -> String {
    match node.kind() {
        "pointer_type" => {
            for child in node.children(&mut node.walk()) {
                if child.kind() != "*" && !child.is_extra() {
                    return embedded_field_name(child, source);
                }
            }
            String::new()
        }
        "qualified_type" => {
            if let Some(name) = node.child_by_field_name("name") {
                return source[name.byte_range()].to_string();
            }
            String::new()
        }
        "type_identifier" => source[node.byte_range()].to_string(),
        "generic_type" => {
            if let Some(type_field) = node.child_by_field_name("type") {
                return embedded_field_name(type_field, source);
            }
            String::new()
        }
        _ => String::new(),
    }
}

fn extract_interface_methods(interface_node: Node, source: &str) -> Vec<String> {
    let mut methods = Vec::new();
    for child in interface_node.children(&mut interface_node.walk()) {
        match child.kind() {
            "method_elem" | "method_spec" => {
                if let Some(name) = child.child_by_field_name("name") {
                    methods.push(source[name.byte_range()].to_string());
                }
            }
            _ => {}
        }
    }
    methods
}

/// Whether the source already looks like top-level Go (has a `package` clause or a top-level
/// function declaration). If not, we wrap the snippet in a dummy function so tree-sitter can
/// parse it as a body fragment.
fn looks_like_top_level_go(source: &str) -> bool {
    for line in source.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        return trimmed.starts_with("package ")
            || trimmed.starts_with("func ")
            || trimmed.starts_with("type ")
            || trimmed.starts_with("import ")
            || trimmed.starts_with("var ")
            || trimmed.starts_with("const ");
    }
    false
}

fn find_first_function(node: Node) -> Option<Node> {
    if node.kind() == "function_declaration" || node.kind() == "method_declaration" {
        return Some(node);
    }
    for child in node.children(&mut node.walk()) {
        if let Some(func) = find_first_function(child) {
            return Some(func);
        }
    }
    None
}

impl LanguageParser for GoParser {
    fn parse(
        &mut self,
        source: &str,
        filename: &str,
    ) -> Result<Rc<TreeNode>, Box<dyn Error + Send + Sync>> {
        self.node_id_counter = 0;

        let wrapped_source = if looks_like_top_level_go(source) {
            source.to_string()
        } else {
            format!("package p\nfunc __dummy() {{\n{source}\n}}\n")
        };

        let tree = self.parser.parse(&wrapped_source, None).ok_or_else(|| {
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Failed to parse {filename}"),
            )) as Box<dyn Error + Send + Sync>
        })?;

        let root_node = tree.root_node();

        if wrapped_source != source {
            if let Some(func_node) = find_first_function(root_node) {
                if let Some(body) = func_node.child_by_field_name("body") {
                    let mut block_children = Vec::new();
                    for block_child in body.children(&mut body.walk()) {
                        if block_child.kind() != "{" && block_child.kind() != "}" {
                            block_children
                                .push(self.convert_node_to_tree(block_child, &wrapped_source));
                        }
                    }
                    let root_id = self.node_id_counter;
                    self.node_id_counter += 1;
                    let mut root =
                        TreeNode::new("block_content".to_string(), String::new(), root_id);
                    for child in block_children {
                        root.add_child(child);
                    }
                    return Ok(Rc::new(root));
                }
            }
        }

        Ok(self.convert_node_to_tree(root_node, &wrapped_source))
    }

    fn extract_functions(
        &mut self,
        source: &str,
        _filename: &str,
    ) -> Result<Vec<GenericFunctionDef>, Box<dyn Error + Send + Sync>> {
        let tree = self.parser.parse(source, None).ok_or_else(|| {
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Failed to parse Go source",
            )) as Box<dyn Error + Send + Sync>
        })?;

        let root_node = tree.root_node();
        let mut functions = Vec::new();
        self.extract_functions_from_node(root_node, source, &mut functions);
        Ok(functions)
    }

    fn extract_types(
        &mut self,
        source: &str,
        _filename: &str,
    ) -> Result<Vec<GenericTypeDef>, Box<dyn Error + Send + Sync>> {
        let tree = self.parser.parse(source, None).ok_or_else(|| {
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Failed to parse Go source",
            )) as Box<dyn Error + Send + Sync>
        })?;

        let root_node = tree.root_node();
        let mut types = Vec::new();
        self.extract_types_from_node(root_node, source, &mut types);
        Ok(types)
    }

    fn language(&self) -> Language {
        Language::Go
    }
}

impl Default for GoParser {
    fn default() -> Self {
        Self::new().expect("Failed to create Go parser")
    }
}

/// Returns true if a Go function name follows the standard test/benchmark/example/fuzz
/// naming convention (`Test*`, `Benchmark*`, `Example*`, `Fuzz*`).
pub fn is_test_function_name(name: &str) -> bool {
    fn has_prefix(name: &str, prefix: &str) -> bool {
        if let Some(rest) = name.strip_prefix(prefix) {
            // "Test" itself is also accepted; otherwise the next char should be uppercase or '_'
            rest.is_empty()
                || rest
                    .starts_with(|c: char| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit())
        } else {
            false
        }
    }
    has_prefix(name, "Test")
        || has_prefix(name, "Benchmark")
        || has_prefix(name, "Example")
        || has_prefix(name, "Fuzz")
}

/// Returns true if `path` ends with `_test.go`.
pub fn is_test_file(path: &str) -> bool {
    path.ends_with("_test.go")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_go_functions() {
        let mut parser = GoParser::new().unwrap();
        let source = r#"package main

import "fmt"

func Greet(name string) string {
    return fmt.Sprintf("hello %s", name)
}

func Add(a, b int) int {
    return a + b
}

type Calc struct {
    value int
}

func (c *Calc) Increment(by int) int {
    c.value += by
    return c.value
}

func (Calc) Zero() int {
    return 0
}
"#;
        let functions = parser.extract_functions(source, "test.go").unwrap();
        assert_eq!(functions.len(), 4);
        assert_eq!(functions[0].name, "Greet");
        assert!(!functions[0].is_method);
        assert_eq!(functions[0].parameters, vec!["name".to_string()]);

        assert_eq!(functions[1].name, "Add");
        assert_eq!(functions[1].parameters, vec!["a".to_string(), "b".to_string()]);

        assert_eq!(functions[2].name, "Increment");
        assert!(functions[2].is_method);
        assert_eq!(functions[2].class_name, Some("Calc".to_string()));
        assert_eq!(functions[2].parameters, vec!["c".to_string(), "by".to_string()]);

        assert_eq!(functions[3].name, "Zero");
        assert!(functions[3].is_method);
        assert_eq!(functions[3].class_name, Some("Calc".to_string()));
    }

    #[test]
    fn test_go_types() {
        let mut parser = GoParser::new().unwrap();
        let source = r#"package main

type Point struct {
    X float64
    Y float64
}

type Stringer interface {
    String() string
}

type ID = int

type Distance float64
"#;
        let types = parser.extract_types(source, "test.go").unwrap();
        assert_eq!(types.len(), 4);

        assert_eq!(types[0].name, "Point");
        assert_eq!(types[0].kind, "struct");
        assert_eq!(types[0].fields, vec!["X".to_string(), "Y".to_string()]);

        assert_eq!(types[1].name, "Stringer");
        assert_eq!(types[1].kind, "interface");
        assert_eq!(types[1].fields, vec!["String".to_string()]);

        assert_eq!(types[2].name, "ID");
        assert_eq!(types[2].kind, "type_alias");

        assert_eq!(types[3].name, "Distance");
        assert_eq!(types[3].kind, "type_alias");
    }

    #[test]
    fn test_is_test_function_name() {
        assert!(is_test_function_name("TestFoo"));
        assert!(is_test_function_name("Test_foo"));
        assert!(is_test_function_name("Test"));
        assert!(is_test_function_name("BenchmarkBar"));
        assert!(is_test_function_name("ExampleBaz"));
        assert!(is_test_function_name("FuzzQux"));
        assert!(!is_test_function_name("testFoo"));
        assert!(!is_test_function_name("Testing"));
        assert!(!is_test_function_name("Benchmarking"));
        assert!(!is_test_function_name("regularFunc"));
    }

    #[test]
    fn test_method_receiver_with_generics() {
        let mut parser = GoParser::new().unwrap();
        let source = r#"package main

type Box[T any] struct {
    value T
}

func (b *Box[T]) Get() T {
    return b.value
}
"#;
        let functions = parser.extract_functions(source, "test.go").unwrap();
        assert_eq!(functions.len(), 1);
        assert_eq!(functions[0].name, "Get");
        assert!(functions[0].is_method);
        assert_eq!(functions[0].class_name, Some("Box".to_string()));
    }
}
