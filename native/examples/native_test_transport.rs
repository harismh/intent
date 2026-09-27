//! Host-side example of the existing Intent JSON protocol, not a harness adapter.
//! Replace the native case registry with calls to your test framework's case API.
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    io::{self, Read},
    panic::{catch_unwind, AssertUnwindSafe},
};

#[derive(Default)]
pub struct Counts {
    pub passed: u64,
    pub failed: u64,
    pub skipped: u64,
}

/// Each callback must run the actual named native case and report its real counters.
/// Loading/execution errors are failed case observations; they never become passes.
pub fn respond(
    input: &str,
    mut native_case: impl FnMut(&str) -> Result<Counts, String>,
) -> Result<Value, String> {
    let request: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let request_id = request["request_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("Missing request identity")?;
    if request["schema"] != "intent-test-request/1" {
        return Err("Unknown request schema".into());
    }
    let checks = request["checks"]
        .as_array()
        .filter(|c| !c.is_empty())
        .ok_or("No requested cases")?;
    let mut names = BTreeSet::new();
    let ids: Vec<_> = checks
        .iter()
        .map(|check| {
            let id = check["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("Missing case identity")?;
            if !names.insert(id) {
                return Err("Duplicate requested case identity");
            }
            Ok(id)
        })
        .collect::<Result<_, _>>()?;
    let results: Vec<_> = ids
        .into_iter()
        .map(|id| {
            let (outcome, details) = match catch_unwind(AssertUnwindSafe(|| native_case(id))) {
                Ok(Ok(c)) if c.failed > 0 => (
                    "failed",
                    format!(
                        "{} passed assertions, {} failed, {} skipped",
                        c.passed, c.failed, c.skipped
                    ),
                ),
                Ok(Ok(c)) if c.skipped > 0 => (
                    "skipped",
                    format!("{} passed assertions, {} skipped", c.passed, c.skipped),
                ),
                Ok(Ok(c)) if c.passed > 0 => ("passed", format!("{} passed assertions", c.passed)),
                Ok(Ok(_)) => (
                    "failed",
                    "No native assertions executed; no coverage claim".into(),
                ),
                Ok(Err(error)) => (
                    "failed",
                    format!("Native case unavailable or execution failed: {error}"),
                ),
                Err(_) => ("failed", "Native assertion panicked; inspect stderr".into()),
            };
            json!({"check_id":id,"outcome":outcome,"details":details})
        })
        .collect();
    Ok(json!({"schema":"intent-test-results/1","request_id":request_id,"results":results}))
}

// These examples exercise the standard library as their target. Replace them with
// your native test registry; never derive expected results from request.definitions.
fn native_case(id: &str) -> Result<Counts, String> {
    match id {
        "collection.empty" => {
            assert!(BTreeSet::<u32>::new().is_empty());
            Ok(Counts {
                passed: 1,
                ..Counts::default()
            })
        }
        "collection.duplicates" => {
            let values: BTreeSet<_> = [3, 3, 1].into_iter().collect();
            assert_eq!(values.len(), 2);
            assert_eq!(values.into_iter().collect::<Vec<_>>(), vec![1, 3]);
            Ok(Counts {
                passed: 2,
                ..Counts::default()
            })
        }
        _ => Err(format!("Unknown native case {id}")),
    }
}

fn main() {
    // Diagnostics/framework output belongs on stderr, never mixed into protocol stdout.
    eprintln!("Running requested native cases");
    let mut input = String::new();
    if let Err(error) = io::stdin().read_to_string(&mut input) {
        eprintln!("{error}");
        std::process::exit(2);
    }
    let smoke_failure = std::env::args().skip(1).any(|arg| arg == "--smoke-failure");
    match respond(&input, |id| {
        let counts = native_case(id)?;
        if smoke_failure && id == "collection.empty" {
            // Deliberate host-transport probe: exercise the actual assertion reporter.
            assert_eq!(1, 2, "transport smoke assertion");
        }
        Ok(counts)
    }) {
        Ok(value) => {
            let failed = value["results"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["outcome"] == "failed");
            println!("{}", serde_json::to_string(&value).unwrap());
            std::process::exit(i32::from(failed));
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    }
}
