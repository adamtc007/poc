# Derived Rules gRPC Engine (Rust)

Features:
- JSON/YAML-serializable rule DSL (serde)
- Typed values: DateTime (RFC3339), Currency (Decimal + ISO code), String, Number, Bool, Null
- Extended ops: if/eq/gt/ge/and/or/not/add/concat/coalesce/lower/upper/regex_replace/match/round/to_number/to_string
- gRPC service with `Compute` (tonic/prost)
- Examples: `examples/rules.yaml`, `examples/rules.json`

## Build & Run
```bash
cargo build
cargo run
# -> RuleEngine gRPC listening on 0.0.0.0:50051
```

## Test with grpcurl
```bash
grpcurl -plaintext -d @ localhost:50051 engine.v1.RuleEngine/Compute <<'JSON'
{
  "inputs": { "items": {
    "country": { "s": "UK" },
    "nino":    { "s": "QQ123456A" },
    "pep":     { "b": true },
    "txn_count_30d": { "n": 120 }
  }},
  "targets": { "keys": ["national_id_norm","risk_score","kyc_level"] },
  "rules_yaml": "---
# paste examples/rules.yaml here if you want inline rules"
}
JSON
```
