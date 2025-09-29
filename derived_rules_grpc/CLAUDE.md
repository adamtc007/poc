# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Build Commands

```bash
# Build the project
cargo build

# Run the gRPC server (listens on 0.0.0.0:50051)
cargo run

# Check code without building
cargo check

# Run tests (if any exist)
cargo test

# Format code
cargo fmt

# Lint code
cargo clippy
```

## Architecture Overview

This is a **Rust-based gRPC rules engine** that evaluates derived attributes from input data using a domain-specific language (DSL). The core components are:

### Core Value System
- **Value type (`V`)**: Supports Null, String, Number (Decimal), Bool, DateTime (RFC3339), Currency (amount + ISO code), Object, Array
- **Expression DSL (`Expr`)**: JSON/YAML-serializable with operations like if/eq/gt/and/or/add/concat/coalesce/regex_replace/match/round/to_number/to_string

### Engine Architecture
- **`Engine`** (`src/lib.rs:100-226`): Core evaluation engine with cycle detection, caching, and trace generation
- **Evaluation flow**: inputs → derived rules → computed outputs with full execution traces
- **Dependency resolution**: Automatically resolves attribute dependencies with cycle detection

### gRPC Service
- **Proto definition**: `proto/engine.proto` defines the service interface
- **Service implementation**: `RuleEngineSvc` handles compute requests with YAML/JSON rule parsing
- **Value conversion**: Bidirectional conversion between internal `V` types and protobuf `Value` types

### Rule Definition
Rules can be provided as:
- **YAML format**: `examples/rules.yaml` shows structured rule definitions
- **JSON format**: `examples/rules.json` (alternative format)
- **Inline**: Rules can be passed directly in gRPC requests

## Testing the Service

Use grpcurl to test the running service:

```bash
grpcurl -plaintext -d @ localhost:50051 engine.v1.RuleEngine/Compute <<'JSON'
{
  "inputs": { "items": {
    "country": { "s": "UK" },
    "nino": { "s": "QQ123456A" },
    "pep": { "b": true },
    "txn_count_30d": { "n": 120 }
  }},
  "targets": { "keys": ["national_id_norm","risk_score","kyc_level"] },
  "rules_yaml": "---\n# paste examples/rules.yaml here if you want inline rules"
}
JSON
```

## Key Design Patterns

- **Immutable evaluation**: Each evaluation produces both a result value and a complete execution trace
- **Lazy computation**: Attributes are only computed when requested, with caching
- **Error handling**: Missing attributes and cycles are handled gracefully with descriptive errors
- **Type coercion**: Flexible conversion between value types (e.g., string to number, boolean to number)