# similarity-go

`similarity-go` is a CLI tool for detecting code duplication in Go projects. It uses tree-sitter
(`tree-sitter-go`) to parse Go source files and the TSED (Tree Similarity of Edit Distance)
algorithm to compute structural similarity between functions, methods, struct types, and
interface types.

This crate is part of the [mizchi/similarity](https://github.com/mizchi/similarity)
workspace and complements `similarity-ts`, `similarity-py`, and `similarity-rs`.

## Installation

```bash
# From crates.io (when published)
cargo install similarity-go

# From source
cargo install --path crates/similarity-go
```

## Quick Start

```bash
# Scan the current directory
similarity-go .

# Scan a specific file or directory
similarity-go ./internal

# Show actual source for each duplicate pair
similarity-go . --print

# Detect similar struct / interface definitions (experimental)
similarity-go . --experimental-types

# Skip `_test.go` files and `Test*` / `Benchmark*` / `Example*` / `Fuzz*` functions
similarity-go . --skip-test
```

By default, `_test.go` files and Go test/benchmark/example/fuzz functions are *included* in the
analysis. Pass `--skip-test` to skip them.

## How it Works

1. Each file is parsed with `tree-sitter-go` into a syntax tree.
2. `function_declaration` and `method_declaration` nodes are extracted into a language-agnostic
   `GenericFunctionDef`. For methods, the receiver type name is normalized (`*Foo` → `Foo`,
   `Box[T]` → `Box`) and stored in `class_name`.
3. Each function body is re-parsed into a `TreeNode` and compared with
   `similarity_core::tsed::calculate_tsed`. This applies the configured `size_penalty`,
   `min_tokens`, and APTED `rename_cost` so that small functions and signature-only matches
   are not over-counted.
4. Optionally (`--experimental-types`), struct and interface definitions are also extracted
   and compared.

## Go-specific Behavior

- **Method receivers** are normalized to a bare type name:
  - `func (f *Foo) Bar()` → method `Bar` on receiver type `Foo`
  - `func (b Box[T]) Get()` → method `Get` on receiver type `Box`
- **Struct fields** are extracted from `field_declaration` nodes, including embedded fields
  (in which case the embedded type's name is used as the field name).
- **Interface methods** are extracted from `method_elem` / `method_spec` nodes. Interface
  methods are *not* treated as function definitions — only as fields of the interface type.
- **Test detection** uses both filename suffix (`_test.go`) and Go's standard naming
  conventions (`Test*`, `Benchmark*`, `Example*`, `Fuzz*`). Tests are included by default;
  pass `--skip-test` to skip them.
- **Generics**: type parameters do not contribute to function names or receivers (but their
  use in function bodies is reflected in the AST that is compared).
- **`go func() {...}`**: anonymous function literals are not extracted as named functions
  (only top-level `function_declaration` and `method_declaration` nodes are).

## CLI Options

```text
similarity-go [OPTIONS] [PATHS]...

Arguments:
  [PATHS]...  Paths to analyze (files or directories) [default: .]

Options:
  -p, --print
          Print code in output
  -t, --threshold <THRESHOLD>
          Similarity threshold (0.0-1.0) [default: 0.85]
  -e, --extensions <EXTENSIONS>
          File extensions to check [default: go]
  -m, --min-lines <MIN_LINES>
          Minimum lines for functions to be considered [default: 3]
      --min-tokens <MIN_TOKENS>
          Minimum tokens (AST nodes) for functions to be considered
  -r, --rename-cost <RENAME_COST>
          Rename cost for APTED algorithm [default: 0.3]
      --no-size-penalty
          Disable size penalty for very different sized functions
      --filter-function <NAME>
          Filter functions by name (substring match)
      --filter-function-body <TEXT>
          Filter functions by body content (substring match)
      --no-fast
          Disable fast mode with bloom filter pre-filtering
      --exclude <PATTERN>
          Exclude paths matching the given pattern (repeatable)
      --skip-test
          Skip `_test.go` files and Test*/Benchmark*/Example*/Fuzz* functions
      --experimental-overlap
          Enable experimental overlap detection mode
      --overlap-min-window <N>      [default: 8]
      --overlap-max-window <N>      [default: 25]
      --overlap-size-tolerance <F>  [default: 0.25]
      --experimental-types
          Enable type similarity checking for structs and interfaces (experimental)
      --no-functions
          Disable function similarity checking
      --fail-on-duplicates
          Exit with code 1 if duplicates are found
  -h, --help     Print help
  -V, --version  Print version
```

## Example

```bash
$ similarity-go ./examples
Analyzing Go code similarity...

=== Function Similarity ===
Checking 1 files for duplicates...

Duplicates in examples/duplicates.go:
------------------------------------------------------------
  examples/duplicates.go:3-11 function processItems <-> examples/duplicates.go:13-21 function handleItems
  Similarity: 92.50%

Total duplicate pairs found: 1
```

## Relationship to `similarity-generic`

`similarity-generic` also supports Go via a tree-sitter config file. For new projects you
should prefer `similarity-go`, which provides:

- Proper handling of method receivers (including pointer and generic receivers) so methods
  on different types are not falsely grouped together.
- First-class support for `_test.go` files and Go test/benchmark/example/fuzz naming.
- A dedicated `--experimental-types` mode for struct/interface comparison.
- Use of `similarity_core::tsed::calculate_tsed` (including `size_penalty`) for stable
  similarity scoring.

`similarity-generic` still works for backward compatibility.

## License

MIT
