//! Typed local evidence authority. Allium and existing Git/work controls retain
//! their independent behavioral and effect authority.
pub(crate) mod authority;
mod finding;
pub(crate) mod gate;
pub(crate) mod identity;
pub(crate) mod inputs;
mod phase;
mod query;
mod record;
pub(crate) mod recovery;
mod run;
pub(crate) mod store;
mod task;
mod types;
use crate::Result;
use base64::{engine::general_purpose::STANDARD, Engine as _};
pub use finding::{blocking_findings, blocking_findings_for_pairs};
pub use inputs::{compare_dependencies, inputs_current, same_dependencies};
pub use run::{capture_command, classify, AdapterResult, CommandCapture};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
pub use types::*;

pub fn execute(path: &Path, operation: &str, request: &Value) -> Result<Value> {
    if operation == "init" {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Init {
            root: PathBuf,
            project: Option<PathBuf>,
        }
        let input: Init = serde_json::from_value(request.clone())?;
        store::require(
            input.root.is_absolute(),
            "Initialization root must be absolute",
        )?;
        let store = store::Store::initialize(path, &input.root, input.project.as_deref())?;
        crate::review::import_projection(&store)?;
        let store = store::Store::load(path)?;
        return Ok(
            json!({"schema":store::RESULT_SCHEMA,"store_revision":store.revision,"record":null,"root":store.context()?.root}),
        );
    }
    let store = store::Store::load(path)?;
    match operation {
        "record" => record::execute(&store, request),
        "run" => run::execute(&store, request),
        "recover" => recovery::execute(&store, request),
        "finding" => finding::execute(&store, request),
        "task" => task::create(&store, request),
        "complete" => task::complete(&store, request),
        "task-cancel" => task::cancel(&store, request),
        "phase" => phase::execute(&store, request),
        "projection" => phase::projection(&store, request),
        "identity" => identity::execute(&store, request),
        "snapshot" => query::snapshot(&store, request),
        "query" => query::query(&store, request),
        "gate" | "status" => gate::execute(&store, request),
        "body" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Body {
                digest: String,
            }
            let request: Body = serde_json::from_value(request.clone())?;
            let bytes = store.body_by_digest(&request.digest)?;
            Ok(
                json!({"schema":store::RESULT_SCHEMA,"digest":request.digest,"byte_length":bytes.len(),"encoding":"base64","data":STANDARD.encode(bytes)}),
            )
        }
        _ => Err(store::invalid(format!(
            "Unknown core operation {operation}"
        ))),
    }
}

pub(crate) mod target;
