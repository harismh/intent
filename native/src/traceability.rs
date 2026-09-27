//! References to Allium reasoning, not a second obligation planner or test language.
use crate::{
    util::{a, digest, require, s},
    verification, Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

macro_rules! identity {
    ($name:ident) => {
        #[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);
        impl TryFrom<String> for $name {
            type Error = String;
            fn try_from(value: String) -> std::result::Result<Self, String> {
                if value.trim().is_empty() {
                    Err(concat!(stringify!($name), " must not be empty").into())
                } else {
                    Ok(Self(value))
                }
            }
        }
        impl From<$name> for String {
            fn from(value: $name) -> String {
                value.0
            }
        }
        impl $name {
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}
identity!(SubjectId);
identity!(TargetId);
identity!(ObligationId);
identity!(CaseId);

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(try_from = "String", into = "String")]
pub struct Revision(String);
impl TryFrom<String> for Revision {
    type Error = String;
    fn try_from(value: String) -> std::result::Result<Self, String> {
        if value.len() == 64
            && value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            Ok(Self(value))
        } else {
            Err("Expected a SHA-256 revision".into())
        }
    }
}
impl From<Revision> for String {
    fn from(value: Revision) -> String {
        value.0
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationRef {
    pub subject: SubjectId,
    pub obligation: ObligationId,
    pub definition: Revision,
    pub closure: Revision,
    pub derivation: Revision,
    pub source: Value,
    pub origin: String,
}

/// Optional host sidecar for the reconciliation performed by Allium propagate.
/// Native phase results remain untouched and separately validated by Allium schemas.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reconciliation {
    pub schema: String,
    pub target: TargetId,
    pub source: String,
    pub mappings: Vec<SupportMapping>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupportMapping {
    pub subject: SubjectId,
    pub against: Revision,
    pub obligation: ObligationId,
    pub case: CaseId,
}

pub fn obligations(graph: &Value) -> Result<Value> {
    let requirements = verification::requirements(graph)?;
    let nodes: BTreeMap<_, _> = a(&graph["nodes"])
        .iter()
        .map(|n| (s(&n["id"]), n))
        .collect();
    let mut refs = Vec::new();
    for (subject, items) in requirements.as_object().unwrap() {
        let node = nodes[subject.as_str()];
        for item in a(items) {
            let value = json!({"subject":subject,"obligation":item["id"],
                "definition":node["own_hash"],"closure":node["closure_hash"],"derivation":digest(item),"source":node["source"],
                "origin":if item["kind"] == "allium-plan" {"allium-plan"} else {"declaration-review"}});
            let reference: ObligationRef = serde_json::from_value(value)?;
            refs.push(serde_json::to_value(reference)?);
        }
    }
    Ok(json!(refs))
}

/// Validate scope and exact revisions before producing the existing target wire format.
/// No wildcard coverage and no obligation inferred from native case names.
pub fn mappings(
    graph: &Value,
    target: &Value,
    scope: &BTreeSet<&str>,
    cases: &[String],
    input: &Reconciliation,
) -> Result<Vec<Value>> {
    let check = |ok, message| require(ok, message, "invalid_reconciliation");
    check(
        input.schema == "intent-reconciliation/1",
        "Unsupported reconciliation schema",
    )?;
    check(
        input.target.as_str() == s(&target["id"]),
        "Reconciliation target differs from selected target",
    )?;
    check(
        !input.source.trim().is_empty(),
        "Name the propagation artifact or explicit mapping action",
    )?;
    check(
        !input.mappings.is_empty(),
        "Reconciliation requires explicit mappings",
    )?;
    let requirements = verification::requirements(graph)?;
    let nodes: BTreeMap<_, _> = a(&graph["nodes"])
        .iter()
        .map(|n| (s(&n["id"]), n))
        .collect();
    let protocol = target["runner"]["adapter"] == "intent_json";
    let mut grouped: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
    let mut case_subjects = BTreeMap::new();
    for m in &input.mappings {
        let subject = m.subject.as_str();
        check(
            scope.contains(subject),
            "Reconciliation names an out-of-scope subject",
        )?;
        let node = nodes
            .get(subject)
            .ok_or_else(|| crate::IntentError::new("invalid_reconciliation", "Unknown subject"))?;
        check(
            json!(m.against) == node["closure_hash"],
            "Reconciliation source revision is stale",
        )?;
        check(
            a(&requirements[subject])
                .iter()
                .any(|o| o["id"] == m.obligation.as_str()),
            "Unknown Allium obligation",
        )?;
        check(
            cases.iter().any(|c| c == m.case.as_str()),
            "Reconciliation names an undeclared native case",
        )?;
        if protocol {
            if let Some(old) = case_subjects.insert(m.case.as_str(), subject) {
                check(
                    old == subject,
                    "Protocol case identity cannot represent multiple subjects",
                )?;
            }
        }
        grouped
            .entry((subject.into(), m.case.as_str().into()))
            .or_default()
            .insert(m.obligation.as_str().into());
    }
    Ok(grouped.into_iter().map(|((subject, case), covers)| {
        let mut value = json!({"id":if protocol {case.clone()} else {format!("author.check:{}", digest(&json!([subject,case])))},
            "intent_id":subject,"against":nodes[subject.as_str()]["closure_hash"],"covers":covers});
        if !protocol { value["cases"] = json!([case]); }
        value
    }).collect())
}

/// One read projection for status and the explorer. Independent dimensions stay independent:
/// mapped is not reviewed, covered is not passing, current is not adopted.
pub fn assess(graph: &Value, targets: &Value, details: &Value) -> Result<Value> {
    let refs = obligations(graph)?;
    let mut rows = Vec::new();
    for reference in a(&refs) {
        let subject = s(&reference["subject"]);
        let node = a(&graph["nodes"])
            .iter()
            .find(|n| n["id"] == subject)
            .unwrap();
        let selector = format!(
            "{}#{}",
            s(&node["source"]["file"]),
            s(&node["source"]["selector"])
        );
        for target in a(targets) {
            let tid = s(&target["id"]);
            let mappings: Vec<_> = a(&target["checks"])
                .iter()
                .filter(|m| {
                    m["intent_id"] == subject && a(&m["covers"]).contains(&reference["obligation"])
                })
                .collect();
            let mapping_current = !mappings.is_empty()
                && mappings
                    .iter()
                    .all(|m| m["against"] == reference["closure"]);
            let review = a(&details["reviews"]).iter().find(|r| {
                (r["candidate"]["selector"] == selector
                    || a(&r["subjects"]).contains(&json!(subject)))
                    && r["target"] == tid
            });
            let observation = a(&details["observations"]).iter().find(|o| {
                (o["candidate"]["selector"] == selector
                    || a(&o["subjects"]).contains(&json!(subject)))
                    && o["target"] == tid
            });
            rows.push(json!({"reference":reference,"target":tid,"mappings":mappings,
                "applicability":if reference["origin"]=="allium-plan" {"applicable"} else {"requires-semantic-review"},
                "mapping":if mappings.is_empty(){"missing"}else if mapping_current{"proposed"}else{"stale"},
                "review":review.map(|r|r["state"].clone()).unwrap_or(json!("missing")),
                "observation":observation.cloned(),
                "passing":details["publication"] != "incomplete" && mapping_current && review.is_some_and(|r|r["state"]=="approved") && observation.is_some_and(|o|o["currentness"]=="current" && o["outcome"]=="passed"),
                "adoption":"see-accepted-basis"}));
        }
    }
    let mut result = json!({"schema":"intent-support-assessment/1","rows":rows,"accepted":details["accepted"],"snapshot":details["snapshot"],"relationships":details["relationships"],"publication":details["publication"],
        "limitations":["Declaration review is not a machine enumeration of prose obligations.","Passing mapped cases do not prove semantic adequacy."]});
    result["fingerprint"] = json!(digest(&result));
    Ok(result)
}
