use crate::test_plan::Obligation;
use intent_jcs::Digest;
use intent_model::{DeclarationKind, Result};
use serde_json::{Map, Value};

/// Recursively strips every `"span"` key from JSON objects so AST digests are
/// invariant to comments, blank lines, and byte-offset shifts.
pub fn normalize_ast(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                if k == "span" {
                    continue;
                }
                out.insert(k, normalize_ast(v));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.into_iter().map(normalize_ast).collect()),
        other => other,
    }
}

/// Computes the span-stripped RFC 8785 JCS digest (`own_hash`) for a declaration.
pub fn declaration_own_hash(
    allium_version: Option<u32>,
    kind: DeclarationKind,
    ast_value: Value,
) -> Result<Digest> {
    let normalized = normalize_ast(ast_value);
    let wrapped = serde_json::json!({
        "allium_version": allium_version,
        "kind": kind,
        "ast": normalized,
    });
    Ok(intent_jcs::digest_of(&wrapped)?)
}

/// Computes a span-free derivation hash for an Allium `test_plan` obligation.
pub fn obligation_derivation_hash(ob: &Obligation) -> Result<Digest> {
    let payload = serde_json::json!({
        "id": ob.id,
        "category": ob.category,
        "description": ob.description,
        "source_construct": ob.source_construct,
        "expression": ob.expression,
        "detail": ob.detail,
        "dependencies": ob.dependencies,
    });
    Ok(intent_jcs::digest_of(&payload)?)
}
