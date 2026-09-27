//! Content-addressed graph construction and integrity, never adoption authority.
use crate::linked::{authored_body, semantic_hash};
use crate::service;
use crate::util::{
    a, argument, digest, exact_keys, hash_string, optional_usize, path_arg, require, s, strings,
    text, IntentError, Result,
};
use crate::verification;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const SCHEMA: &str = "intent-context-graph/2";
pub fn check(ok: bool, message: &str) -> Result<()> {
    require(ok, message, "invalid_context_graph")
}
pub fn provenance(kind: &str) -> Option<&'static str> {
    match kind {
        "definition" | "source" | "binding" | "attempt" | "workspace_file" => Some("authored"),
        "concept"
        | "candidate"
        | "resolution"
        | "target"
        | "assessment"
        | "choice"
        | "work"
        | "attempt_reference"
        | "review"
        | "workspace"
        | "obligation"
        | "support_mapping"
        | "support_assessment"
        | "intent_relationship" => Some("derived"),
        "evidence_run" | "observation" | "loop_run" => Some("observed"),
        "accepted_basis" | "adoption_decision" => Some("decided"),
        _ => None,
    }
}
pub fn semantic(relation: &str) -> bool {
    [
        "refines",
        "alternative",
        "specifies",
        "motivated-by",
        "calls",
        "typed-by",
        "property-of",
        "exercises",
        "derived-from",
        "depends-on",
        "constrains",
    ]
    .contains(&relation)
}
pub fn relation_endpoints(
    relation: &str,
) -> Option<(&'static [&'static str], &'static [&'static str])> {
    if semantic(relation) {
        return Some((&["definition"], &["definition"]));
    }
    Some(match relation {
        "contains" => (
            &["candidate", "accepted_basis"],
            &["definition", "target", "binding", "source"],
        ),
        "version-of" | "unresolved-reference" => (&["definition"], &["concept"]),
        "authored-at" => (&["definition"], &["source"]),
        "resolves" => (&["candidate", "accepted_basis"], &["resolution"]),
        "of-definition" | "closure-member" => (&["resolution"], &["definition"]),
        "on-target" => (&["binding", "assessment", "observation"], &["target"]),
        "implements" => (&["binding"], &["definition"]),
        "has-observation" => (&["evidence_run"], &["observation"]),
        "about-intent" => (&["observation", "source", "loop_run"], &["concept"]),
        "matches-resolution" => (&["observation"], &["resolution"]),
        "uses-evidence" => (&["candidate", "accepted_basis"], &["evidence_run"]),
        "assesses" => (&["assessment"], &["definition"]),
        "has-choice" => (&["candidate"], &["choice"]),
        "has-work" => (&["candidate"], &["work"]),
        "for-intent" => (&["choice", "work"], &["concept"]),
        "selects" => (&["definition"], &["definition"]),
        "authorized-by" => (&["accepted_basis"], &["adoption_decision"]),
        "supersedes" => (&["accepted_basis"], &["accepted_basis"]),
        "based-on" => (
            &["adoption_decision", "attempt", "attempt_reference"],
            &["accepted_basis"],
        ),
        "proposes" => (&["adoption_decision"], &["attempt", "attempt_reference"]),
        "reviews" => (&["review"], &["attempt"]),
        "has-workspace" => (&["candidate"], &["workspace"]),
        "contains-file" => (&["workspace"], &["workspace_file"]),
        "documents" | "explains" => (&["workspace_file"], &["definition"]),
        "retains-support" => (&["candidate"], &["support_assessment"]),
        "relates-behavior" | "toward-outcome" | "under-assumption" => {
            (&["intent_relationship"], &["definition"])
        }
        "explained-by" => (&["support_assessment"], &["intent_relationship"]),
        "requires-check" => (&["definition"], &["obligation"]),
        "supports-obligation" => (&["support_mapping"], &["obligation"]),
        "mapped-on-target" => (&["support_mapping"], &["target"]),
        "has-loop" => (&["candidate", "accepted_basis"], &["loop_run"]),
        "observes-definition" => (&["loop_run"], &["definition"]),
        _ => return None,
    })
}
pub fn node_id(kind: &str, data: &Value) -> String {
    format!(
        "{kind}:{}",
        digest(&json!({"kind":kind,"provenance":provenance(kind).unwrap_or(""),"data":data}))
    )
}
pub fn basis_reference(value: &Value) -> bool {
    value.as_str().is_some_and(|value| {
        [40, 64].contains(&value.len())
            && value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}
fn string_map(value: &Value, hashes: bool) -> bool {
    value.as_object().is_some_and(|map| {
        map.iter().all(|(key, value)| {
            !key.trim().is_empty()
                && if hashes {
                    hash_string(value)
                } else {
                    text(value)
                }
        })
    })
}
fn ids(value: &Value) -> BTreeSet<String> {
    a(value).iter().map(|item| s(item).to_owned()).collect()
}
type Edge = (String, String, String, String);
fn edge_tuple(edge: &Value) -> Edge {
    (
        s(&edge["from"]).into(),
        s(&edge["to"]).into(),
        s(&edge["relation"]).into(),
        s(&edge["context"]).into(),
    )
}
fn edge_value(edge: &Edge) -> Value {
    json!({"from":edge.0,"to":edge.1,"relation":edge.2,"context":edge.3})
}

pub struct Builder {
    pub nodes: BTreeMap<String, Value>,
    pub edges: BTreeSet<Edge>,
    pub definitions: BTreeMap<String, BTreeMap<String, String>>,
    pub resolutions: BTreeMap<String, BTreeMap<String, String>>,
}
impl Default for Builder {
    fn default() -> Self {
        Self::new()
    }
}
impl Builder {
    pub fn new() -> Self {
        Self {
            nodes: BTreeMap::new(),
            edges: BTreeSet::new(),
            definitions: BTreeMap::new(),
            resolutions: BTreeMap::new(),
        }
    }
    pub fn node(&mut self, kind: &str, data: Value) -> Result<String> {
        let origin = provenance(kind)
            .ok_or_else(|| IntentError::new("invalid_context_graph", "Unknown graph node kind"))?;
        let identity = node_id(kind, &data);
        self.nodes.insert(
            identity.clone(),
            json!({"id":identity,"kind":kind,"provenance":origin,"data":data}),
        );
        Ok(identity)
    }
    pub fn edge(&mut self, from: &str, to: &str, relation: &str, context: &str) {
        self.edges
            .insert((from.into(), to.into(), relation.into(), context.into()));
    }
    pub fn concept(&mut self, identity: &str) -> Result<String> {
        self.node("concept", json!({"intent_id":identity}))
    }
    pub fn target(&mut self, identity: &str, fingerprint: &str) -> Result<String> {
        self.node(
            "target",
            json!({"target_id":identity,"fingerprint":fingerprint}),
        )
    }
    pub fn definitions_for(&mut self, linked: &Value, context: &str) -> Result<()> {
        let nodes: BTreeMap<_, _> = a(&linked["nodes"])
            .iter()
            .map(|node| (s(&node["id"]), node))
            .collect();
        check(
            nodes.len() == a(&linked["nodes"]).len(),
            "Duplicate logical identities in linked graph",
        )?;
        let mut definitions = BTreeMap::new();
        let mut resolutions = BTreeMap::new();
        for (identity, node) in &nodes {
            let body = authored_body(node)?;
            let profile = node["semantic_profile"]
                .as_str()
                .unwrap_or("intent-catalog/1");
            check(
                semantic_hash(&body, profile) == node["own_hash"],
                &format!("Source body fingerprint mismatch: {identity}"),
            )?;
            let definition = self.node("definition",json!({"intent_id":identity,"own_hash":node["own_hash"],"profile":profile,"body":body}))?;
            definitions.insert((*identity).to_owned(), definition.clone());
            self.edge(context, &definition, "contains", context);
            let concept = self.concept(identity)?;
            self.edge(&definition, &concept, "version-of", context);
            let source = self.node(
                "source",
                json!({"intent_id":identity,"name":node["name"],"location":node["source"]}),
            )?;
            self.edge(&definition, &source, "authored-at", context);
            self.edge(context, &source, "contains", context);
        }
        for (identity, node) in &nodes {
            for reference in a(&node["unresolved_references"]) {
                let concept = self.concept(s(reference))?;
                self.edge(
                    &definitions[*identity],
                    &concept,
                    "unresolved-reference",
                    context,
                );
            }
            if node["kind"] == "refinement" {
                let references =
                    std::iter::once(&node["goal"]).chain(a(&node["obligations"]).iter());
                for reference in references {
                    if !definitions.contains_key(s(reference)) {
                        let concept = self.concept(s(reference))?;
                        self.edge(
                            &definitions[*identity],
                            &concept,
                            "unresolved-reference",
                            context,
                        );
                    }
                }
            }
            check(
                a(&node["closure"])
                    .iter()
                    .all(|identity| nodes.contains_key(s(identity))),
                &format!("Incomplete dependency closure: {identity}"),
            )?;
            let projection: Map<_, _> = a(&node["closure"])
                .iter()
                .map(|identity| {
                    (
                        s(identity).to_owned(),
                        nodes[s(identity)]["own_hash"].clone(),
                    )
                })
                .collect();
            check(
                node["closure_hash"] == digest(&json!(projection)),
                "Dependency closure hash mismatch",
            )?;
            let resolution = self.node("resolution",json!({"intent_id":identity,"definition":definitions[*identity],"closure_hash":node["closure_hash"],"meaning":node["meaning"],"diagnostics":node["diagnostics"],"closure":node["closure"]}))?;
            resolutions.insert((*identity).to_owned(), resolution.clone());
            self.edge(context, &resolution, "resolves", context);
            self.edge(
                &resolution,
                &definitions[*identity],
                "of-definition",
                context,
            );
            for dependency in a(&node["closure"]) {
                self.edge(
                    &resolution,
                    &definitions[s(dependency)],
                    "closure-member",
                    context,
                );
            }
            for dependency in a(&node["dependencies"]) {
                check(
                    definitions.contains_key(s(dependency)),
                    &format!("Missing dependency {}", s(dependency)),
                )?;
                self.edge(
                    &definitions[*identity],
                    &definitions[s(dependency)],
                    "depends-on",
                    context,
                );
            }
        }
        for edge in a(&linked["edges"]) {
            check(
                semantic(s(&edge["relation"]))
                    && definitions.contains_key(s(&edge["from"]))
                    && definitions.contains_key(s(&edge["to"])),
                "Unsupported or dangling semantic relation",
            )?;
            self.edge(
                &definitions[s(&edge["from"])],
                &definitions[s(&edge["to"])],
                s(&edge["relation"]),
                context,
            );
        }
        for occurrence in a(&linked["occurrences"]) {
            let source = self.node("source", json!({"occurrence":occurrence}))?;
            self.edge(context, &source, "contains", context);
            if text(&occurrence["target"]) {
                let concept = self.concept(s(&occurrence["target"]))?;
                self.edge(&source, &concept, "about-intent", context);
            }
        }
        self.definitions.insert(context.into(), definitions);
        self.resolutions.insert(context.into(), resolutions);
        Ok(())
    }
    pub fn evidence(&mut self, document: Option<&Value>, context: &str) -> Result<()> {
        let Some(document) = document else {
            return Ok(());
        };
        verification::validate_evidence(document)?;
        let run = self.node("evidence_run",json!({"fingerprint":digest(document),"created_at":document["created_at"],"graph_fingerprint":document["graph_fingerprint"],"verifier_fingerprint":document["verifier_fingerprint"],"targets":document["targets"],"assurance":"unsigned-local-target-tests"}))?;
        self.edge(context, &run, "uses-evidence", context);
        for record in a(&document["records"]) {
            let observation = self.node("observation", json!({"run":run,"record":record}))?;
            self.edge(&run, &observation, "has-observation", context);
            if text(&record["subject_id"]) {
                let concept = self.concept(s(&record["subject_id"]))?;
                self.edge(&observation, &concept, "about-intent", context);
            }
            let metadata = &document["targets"][s(&record["target_id"])];
            check(!metadata.is_null(), "Observation has no target fingerprint")?;
            let target = self.target(s(&record["target_id"]), s(&metadata["fingerprint"]))?;
            self.edge(&observation, &target, "on-target", context);
            let resolution = self.resolutions[context]
                .get(s(&record["subject_id"]))
                .cloned();
            let definition = self.definitions[context]
                .get(s(&record["subject_id"]))
                .cloned();
            if let (Some(resolution), Some(definition)) = (resolution, definition) {
                if self.nodes[&resolution]["data"]["closure_hash"] == record["obligation_hash"]
                    && self.nodes[&definition]["data"]["body"]["id"] == record["subject_id"]
                {
                    self.edge(&observation, &resolution, "matches-resolution", context);
                }
            }
        }
        Ok(())
    }
    pub fn finish(self, roots: Value) -> Result<Value> {
        let mut value = json!({"schema":SCHEMA,"roots":roots,"nodes":self.nodes.into_values().collect::<Vec<_>>(),"edges":self.edges.iter().map(edge_value).collect::<Vec<_>>()});
        value["fingerprint"] = json!(digest(&value));
        validate(&value)?;
        Ok(value)
    }
    pub fn attempt(
        &mut self,
        value: &Value,
        context: &str,
        bases: &BTreeMap<String, String>,
    ) -> Result<String> {
        crate::registry::validate_attempt(value)?;
        let attempt = self.node("attempt", value.clone())?;
        if let Some(basis) = bases.get(s(&value["basis_id"])) {
            self.edge(&attempt, basis, "based-on", context);
        }
        Ok(attempt)
    }
}

pub fn build(graph: &Value, targets: &Value, evidence: Option<&Value>) -> Result<Value> {
    build_with_workspace(graph, targets, evidence, None)
}
pub fn build_with_workspace(
    graph: &Value,
    targets: &Value,
    evidence: Option<&Value>,
    workspace: Option<(&Value, &Path)>,
) -> Result<Value> {
    build_full(graph, targets, evidence, None, &[], workspace, &[])
}
pub fn build_full(
    graph: &Value,
    targets: &Value,
    evidence: Option<&Value>,
    registry_path: Option<&Path>,
    attempts: &[Value],
    workspace: Option<(&Value, &Path)>,
    loops: &[Value],
) -> Result<Value> {
    check(
        graph["schema"] == "intent-graph/1",
        "Expected linked intent-graph/1",
    )?;
    check(
        evidence.is_none() || !a(targets).is_empty(),
        "Evidence requires current target metadata",
    )?;
    check(
        attempts.is_empty() || registry_path.is_some(),
        "Attempts require a registry for review",
    )?;
    let mut graph = graph.clone();
    graph["nodes"]
        .as_array_mut()
        .ok_or_else(|| IntentError::new("invalid_context_graph", "Expected linked node array"))?
        .sort_by(|left, right| s(&left["id"]).cmp(s(&right["id"])));
    let mut targets = a(targets).to_vec();
    targets.sort_by(|left, right| s(&left["id"]).cmp(s(&right["id"])));
    let mut builder = Builder::new();
    let mut candidate_data =
        json!({"graph_fingerprint":graph["fingerprint"],"diagnostics":graph["diagnostics"]});
    for key in ["frontend", "source_commit"] {
        if let Some(value) = graph.get(key) {
            candidate_data[key] = value.clone();
        }
    }
    let candidate = builder.node("candidate", candidate_data)?;
    builder.definitions_for(&graph, &candidate)?;
    let state = registry_path.map(crate::registry::load).transpose()?;
    let mut bases = BTreeMap::new();
    let mut history = Vec::new();
    if let (Some(path), Some(state)) = (registry_path, state.as_ref()) {
        let mut identity = state["basis_id"].clone();
        while !identity.is_null() {
            check(text(&identity), "Invalid accepted basis identity")?;
            let id = s(&identity).to_owned();
            check(!bases.contains_key(&id), "Cyclic accepted history")?;
            let body = crate::registry::revision(path, &id)?;
            check(
                body["scope"] == state["authority"]["scope"]
                    && body["authority_fingerprint"] == digest(&state["authority"]),
                "History authority mismatch",
            )?;
            let mut data = json!({"basis_id":id});
            for key in [
                "revision",
                "scope",
                "parent",
                "authority_fingerprint",
                "selections",
                "projection",
                "targets",
            ] {
                data[key] = body[key].clone();
            }
            let context = builder.node("accepted_basis", data)?;
            bases.insert(id.clone(), context.clone());
            identity = body["parent"].clone();
            history.push((context, body));
        }
        for (context, body) in &history {
            if !body["parent"].is_null() {
                let parent_context = bases.get(s(&body["parent"])).ok_or_else(|| {
                    IntentError::new("invalid_context_graph", "Missing accepted parent")
                })?;
                let parent = &builder.nodes[parent_context]["data"];
                check(
                    crate::util::increment_integer(&parent["revision"])? == body["revision"],
                    "Nonsequential accepted history",
                )?;
                builder.edge(context, parent_context, "supersedes", context);
            } else {
                check(
                    body["revision"] == 0
                        && body["projection"].as_object().is_some_and(Map::is_empty)
                        && body["decision"].is_null(),
                    "Invalid genesis",
                )?;
            }
            let empty = json!({"nodes":[],"edges":[]});
            let linked = if body["graph"].is_null() {
                &empty
            } else {
                &body["graph"]
            };
            let projection: Map<_, _> = a(&linked["nodes"])
                .iter()
                .map(|node| (s(&node["id"]).to_owned(), node["own_hash"].clone()))
                .collect();
            check(
                Value::Object(projection) == body["projection"],
                "Accepted graph differs from selected projection",
            )?;
            builder.definitions_for(linked, context)?;
            if body.get("workflow").is_some_and(|value| !value.is_null()) {
                crate::workflow::decorate(
                    &mut builder,
                    context,
                    &body["workflow"],
                    "accepted-snapshot",
                )?;
            }
            let selections = body["selections"].as_object().ok_or_else(|| {
                IntentError::new("invalid_context_graph", "Invalid accepted selections")
            })?;
            for (goal, refinement) in selections {
                let definitions = &builder.definitions[context];
                check(
                    definitions.contains_key(goal) && definitions.contains_key(s(refinement)),
                    "Accepted selection has missing definition",
                )?;
                let goal_node = definitions[goal].clone();
                let refinement_node = definitions[s(refinement)].clone();
                check(
                    builder.nodes[&goal_node]["data"]["body"]["kind"] == "goal"
                        && builder.nodes[&refinement_node]["data"]["body"]["goal"] == *goal,
                    "Invalid accepted refinement",
                )?;
                builder.edge(&goal_node, &refinement_node, "selects", context);
            }
            let accepted_targets = body["targets"].as_object().ok_or_else(|| {
                IntentError::new("invalid_context_graph", "Invalid accepted targets")
            })?;
            for (target_id, fingerprint) in accepted_targets {
                let target = builder.target(target_id, s(fingerprint))?;
                builder.edge(context, &target, "contains", context);
            }
            if !body["evidence"].is_null() {
                check(
                    digest(&body["evidence"]["document"]) == body["evidence"]["fingerprint"],
                    "Accepted evidence digest mismatch",
                )?;
                builder.evidence(Some(&body["evidence"]["document"]), context)?;
            }
            if !body["decision"].is_null() {
                let value = &body["decision"];
                check(
                    value["basis_id"] == body["parent"]
                        && value["scope"] == body["scope"]
                        && value["authority_fingerprint"] == body["authority_fingerprint"],
                    "Decision basis/scope mismatch",
                )?;
                let parent_context = bases.get(s(&body["parent"])).ok_or_else(|| {
                    IntentError::new("invalid_context_graph", "Missing decision basis")
                })?;
                let decision = builder.node("adoption_decision", value.clone())?;
                builder.edge(context, &decision, "authorized-by", context);
                builder.edge(&decision, parent_context, "based-on", context);
                let attempt = if body.get("attempt").is_some_and(|value| !value.is_null()) {
                    check(
                        body["attempt"]["id"] == value["attempt_id"],
                        "Decision attempt mismatch",
                    )?;
                    builder.attempt(&body["attempt"], context, &bases)?
                } else {
                    let attempt = builder.node(
                        "attempt_reference",
                        json!({"attempt_id":value["attempt_id"],"detail_available":false}),
                    )?;
                    builder.edge(&attempt, parent_context, "based-on", context);
                    attempt
                };
                builder.edge(&decision, &attempt, "proposes", context);
            }
        }
    }
    for target in &targets {
        let target_node = builder.target(s(&target["id"]), s(&target["fingerprint"]))?;
        builder.edge(&candidate, &target_node, "contains", &candidate);
        if let Some(bindings) = target["bindings"].as_object() {
            for (identity, symbol) in bindings {
                let mut data = json!({"intent_id":identity,"target_id":target["id"],"fingerprint":target["fingerprint"],"symbol":symbol,"command":target["command"],"artifacts":target["artifacts"]});
                if let Some(links) = target.get("artifact_links") {
                    data["artifact_links"] = json!(a(links)
                        .iter()
                        .filter(|link| link["intent_id"] == *identity)
                        .cloned()
                        .collect::<Vec<_>>());
                }
                let binding = builder.node("binding", data)?;
                builder.edge(&candidate, &binding, "contains", &candidate);
                builder.edge(&binding, &target_node, "on-target", &candidate);
                if let Some(definition) = builder.definitions[&candidate].get(identity).cloned() {
                    builder.edge(&binding, &definition, "implements", &candidate);
                }
            }
        }
    }
    // Index Allium obligations and explicit native mappings; these edges assert
    // traceability only. Assessment/review remains the evidence authority.
    for reference in a(&crate::traceability::obligations(&graph)?) {
        let subject = s(&reference["subject"]);
        let obligation = builder.node("obligation", reference.clone())?;
        let definition = builder.definitions[&candidate][subject].clone();
        builder.edge(&definition, &obligation, "requires-check", &candidate);
        for target in &targets {
            for mapping in a(&target["checks"]).iter().filter(|m| {
                m["intent_id"] == subject && a(&m["covers"]).contains(&reference["obligation"])
            }) {
                let support = builder.node(
                    "support_mapping",
                    json!({"target":target["id"],"mapping":mapping}),
                )?;
                let target_node = builder.target(s(&target["id"]), s(&target["fingerprint"]))?;
                builder.edge(&support, &obligation, "supports-obligation", &candidate);
                builder.edge(&support, &target_node, "mapped-on-target", &candidate);
            }
        }
    }
    builder.evidence(evidence, &candidate)?;
    let report = service::analyze(
        &graph,
        &json!(targets),
        evidence,
        state.as_ref().map(|state| &state["basis"]),
    )?;
    for row in a(&report["rows"]) {
        let assessment = builder.node("assessment", row.clone())?;
        let definition = builder.definitions[&candidate][s(&row["intent_id"])].clone();
        builder.edge(&assessment, &definition, "assesses", &candidate);
        let target = targets
            .iter()
            .find(|target| target["id"] == row["target_id"])
            .unwrap();
        let target_node = builder.target(s(&target["id"]), s(&target["fingerprint"]))?;
        builder.edge(&assessment, &target_node, "on-target", &candidate);
    }
    for choice in a(&report["choices"]) {
        let node = builder.node("choice", choice.clone())?;
        builder.edge(&candidate, &node, "has-choice", &candidate);
        let concept = builder.concept(s(&choice["goal_id"]))?;
        builder.edge(&node, &concept, "for-intent", &candidate);
    }
    let mut tasks = a(&service::plan(&report)?["tasks"]).to_vec();
    let clarified: BTreeSet<_> = tasks
        .iter()
        .filter(|task| task["kind"] == "clarify")
        .map(|task| s(&task["intent_id"]).to_owned())
        .collect();
    let linked_nodes: BTreeMap<_, _> = a(&graph["nodes"])
        .iter()
        .map(|node| (s(&node["id"]), node))
        .collect();
    for item in a(&graph["nodes"]) {
        if item["meaning"] != "resolved" && !clarified.contains(s(&item["id"])) {
            let blockers: Vec<_> = a(&item["closure"])
                .iter()
                .filter_map(|identity| linked_nodes.get(s(identity)))
                .flat_map(|node| a(&node["diagnostics"]).iter().cloned())
                .collect();
            tasks.push(json!({"id":format!("clarify:meaning:{}",s(&item["id"])),"kind":"clarify","intent_id":item["id"],"purpose":"intent","source":item["source"],"fingerprint":item["closure_hash"],"blockers":blockers,"acceptance":"Resolve the listed intent questions or conflicts in source and relink before implementation."}));
        }
    }
    for task in tasks {
        let node = builder.node("work", task.clone())?;
        builder.edge(&candidate, &node, "has-work", &candidate);
        let concept = builder.concept(s(&task["intent_id"]))?;
        builder.edge(&node, &concept, "for-intent", &candidate);
    }
    let mut attempt_nodes = BTreeSet::new();
    for value in attempts {
        let attempt = builder.attempt(value, &candidate, &bases)?;
        attempt_nodes.insert(attempt.clone());
        let state = state.as_ref().ok_or_else(|| {
            IntentError::new(
                "invalid_context_graph",
                "Attempts require a registry for review",
            )
        })?;
        let result = if state["backend"] == "git" {
            crate::git_registry::evaluated(
                registry_path.unwrap(),
                value,
                evidence,
                state,
                &graph,
                &json!(targets),
                None,
            )?
        } else {
            crate::registry::review(&graph, &json!(targets), evidence, state, value)?
        };
        let review = builder.node("review", result)?;
        builder.edge(&review, &attempt, "reviews", &candidate);
    }
    if let Some((workspace, root)) = workspace {
        crate::workspace::decorate(&mut builder, &candidate, workspace, &graph, root)?;
        let assessment = crate::authoring::assessment(root)?;
        if !assessment.is_null() {
            check(
                assessment["snapshot"]["graph_fingerprint"] == graph["fingerprint"],
                "Workspace changed while assessing graph support",
            )?;
            let retained = builder.node("support_assessment", assessment.clone())?;
            builder.edge(&candidate, &retained, "retains-support", &candidate);
            for record in a(&assessment["relationships"]) {
                for relation in a(&record["relationships"]) {
                    let explanation=builder.node("intent_relationship",json!({"record":record["record"],"rationale":record["rationale"],"current":record["current"],"relationship":relation}))?;
                    builder.edge(&retained, &explanation, "explained-by", &candidate);
                    for (key, edge) in [
                        ("behavior", "relates-behavior"),
                        ("outcome", "toward-outcome"),
                    ] {
                        if let Some(definition) = builder.definitions[&candidate]
                            .get(s(&relation[key]))
                            .cloned()
                        {
                            builder.edge(&explanation, &definition, edge, &candidate);
                        }
                    }
                    for assumption in a(&relation["assumptions"]) {
                        if let Some(definition) =
                            builder.definitions[&candidate].get(s(assumption)).cloned()
                        {
                            builder.edge(&explanation, &definition, "under-assumption", &candidate);
                        }
                    }
                }
            }
        }
    }
    for item in loops {
        check(
            a(item).len() == 2 && text(&item[1]),
            "Expected workflow receipt and freshness",
        )?;
        crate::workflow::decorate(&mut builder, &candidate, &item[0], s(&item[1]))?;
    }
    let accepted_head = state
        .as_ref()
        .and_then(|state| bases.get(s(&state["basis_id"])));
    builder.finish(
        json!({"candidate":candidate,"accepted_head":accepted_head,"attempts":attempt_nodes}),
    )
}

pub fn validate_attempt(value: &Value) -> Result<()> {
    crate::registry::validate_attempt(value)
}

pub fn validate_data(kind: &str, data: &Value) -> Result<()> {
    check(data.is_object(), "Malformed node data")?;
    let fields: Option<&[&str]> = match kind {
        "workspace" => Some(&["namespace", "fingerprint", "project", "manifest"]),
        "workspace_file" => Some(&["path", "sha256", "role", "context"]),
        "loop_run" => Some(&["receipt", "freshness"]),
        "concept" => Some(&["intent_id"]),
        "definition" => Some(&["intent_id", "own_hash", "profile", "body"]),
        "binding" => Some(if data.get("artifact_links").is_some() {
            &[
                "intent_id",
                "target_id",
                "fingerprint",
                "symbol",
                "command",
                "artifacts",
                "artifact_links",
            ]
        } else {
            &[
                "intent_id",
                "target_id",
                "fingerprint",
                "symbol",
                "command",
                "artifacts",
            ]
        }),
        "resolution" => Some(&[
            "intent_id",
            "definition",
            "closure_hash",
            "meaning",
            "diagnostics",
            "closure",
        ]),
        "target" => Some(&["target_id", "fingerprint"]),
        "evidence_run" => Some(&[
            "fingerprint",
            "created_at",
            "graph_fingerprint",
            "verifier_fingerprint",
            "targets",
            "assurance",
        ]),
        "observation" => Some(&["run", "record"]),
        "accepted_basis" => Some(&[
            "revision",
            "scope",
            "parent",
            "authority_fingerprint",
            "selections",
            "projection",
            "targets",
            "basis_id",
        ]),
        "adoption_decision" => Some(&[
            "kind",
            "actor",
            "scope",
            "permission",
            "attempt_id",
            "basis_id",
            "authority_fingerprint",
            "reason",
            "created_at",
        ]),
        "attempt_reference" => Some(&["attempt_id", "detail_available"]),
        _ => None,
    };
    if kind == "candidate" {
        check(
            data.get("graph_fingerprint").is_some()
                && data.get("diagnostics").is_some()
                && data.as_object().unwrap().keys().all(|key| {
                    [
                        "graph_fingerprint",
                        "diagnostics",
                        "frontend",
                        "source_commit",
                    ]
                    .contains(&key.as_str())
                }),
            "Invalid candidate fields",
        )?;
    } else if let Some(fields) = fields {
        check(exact_keys(data, fields), &format!("Invalid {kind} fields"))?;
    }
    if kind == "support_assessment" {
        let mut expected = data.clone();
        expected.as_object_mut().unwrap().remove("fingerprint");
        check(
            data["schema"] == "intent-support-assessment/1"
                && data["rows"].is_array()
                && data["fingerprint"] == digest(&expected),
            "Invalid retained support assessment",
        )?;
    }
    if kind == "intent_relationship" {
        let _: crate::core::IntentRelationship =
            serde_json::from_value(data["relationship"].clone())?;
        let _: crate::core::RecordReference = serde_json::from_value(data["record"].clone())?;
        check(
            exact_keys(data, &["record", "rationale", "current", "relationship"])
                && text(&data["rationale"])
                && data["current"].is_boolean(),
            "Invalid intent relationship",
        )?;
    }
    if kind == "obligation" {
        let _: crate::traceability::ObligationRef = serde_json::from_value(data.clone())?;
    }
    if kind == "support_mapping" {
        check(
            exact_keys(data, &["target", "mapping"])
                && text(&data["target"])
                && text(&data["mapping"]["id"])
                && text(&data["mapping"]["intent_id"])
                && hash_string(&data["mapping"]["against"])
                && strings(&data["mapping"]["covers"], true),
            "Invalid support mapping",
        )?;
    }
    if kind == "workspace" {
        check(
            text(&data["namespace"])
                && text(&data["project"])
                && (data["manifest"].is_null() || text(&data["manifest"])),
            "Invalid workspace",
        )?;
    }
    if kind == "workspace_file" {
        let path = Path::new(s(&data["path"]));
        check(
            text(&data["path"])
                && !path.is_absolute()
                && !path
                    .components()
                    .any(|part| part == std::path::Component::ParentDir)
                && hash_string(&data["sha256"])
                && ["spec", "guide", "decision", "configuration"].contains(&s(&data["role"]))
                && (data["context"].is_null() || text(&data["context"])),
            "Invalid workspace file",
        )?;
    }
    if kind == "loop_run" {
        crate::workflow::validate_receipt(&data["receipt"])?;
        check(
            ["current", "stale", "accepted-snapshot"].contains(&s(&data["freshness"])),
            "Invalid workflow freshness",
        )?;
    }
    for key in [
        "intent_id",
        "target_id",
        "definition",
        "scope",
        "actor",
        "reason",
        "symbol",
        "run",
    ] {
        if let Some(value) = data.get(key) {
            check(text(value), &format!("Invalid {key}"))?;
        }
    }
    for key in [
        "own_hash",
        "fingerprint",
        "graph_fingerprint",
        "closure_hash",
        "basis_id",
        "authority_fingerprint",
        "verifier_fingerprint",
        "attempt_id",
    ] {
        if let Some(value) = data.get(key) {
            check(
                if key == "basis_id" {
                    basis_reference(value)
                } else {
                    hash_string(value)
                },
                &format!("Invalid {key}"),
            )?;
        }
    }
    if let Some(diagnostics) = data.get("diagnostics") {
        check(
            diagnostics.is_array() && a(diagnostics).iter().all(Value::is_object),
            "Invalid diagnostics",
        )?;
    }
    match kind {
        "source" => check(
            (exact_keys(data, &["intent_id", "name", "location"])
                && text(&data["name"])
                && data["location"].is_object())
                || (exact_keys(data, &["occurrence"]) && data["occurrence"].is_object()),
            "Invalid source anchor",
        )?,
        "definition" => {
            let body = &data["body"];
            check(
                body.is_object()
                    && text(&body["kind"])
                    && crate::util::positive_integer(&body["revision"])
                    && body["questions"].is_array()
                    && a(&body["questions"]).iter().all(text),
                "Invalid authored body",
            )?;
        }
        "binding" => {
            check(
                data["command"].is_array()
                    && !a(&data["command"]).is_empty()
                    && a(&data["command"]).iter().all(text)
                    && strings(&data["artifacts"], false),
                "Invalid binding artifacts/command",
            )?;
            if let Some(links) = data.get("artifact_links") {
                check(links.is_array(), "Invalid binding artifact links")?;
                let artifacts: BTreeSet<_> = a(&data["artifacts"]).iter().map(s).collect();
                for link in a(links) {
                    let role = s(&link["role"]);
                    check(
                        matches!(role, "implementation" | "test")
                            && exact_keys(
                                link,
                                if role == "test" {
                                    &["role", "intent_id", "check_id", "path", "line"]
                                } else {
                                    &["role", "intent_id", "path", "line"]
                                },
                            )
                            && link["intent_id"] == data["intent_id"]
                            && artifacts.contains(s(&link["path"]))
                            && link["line"].as_u64().is_some_and(|line| line > 0)
                            && (role != "test" || text(&link["check_id"])),
                        "Invalid binding artifact link",
                    )?;
                }
            }
        }
        "resolution" => check(
            ["resolved", "unresolved", "conflicting"].contains(&s(&data["meaning"]))
                && strings(&data["closure"], false)
                && a(&data["closure"]).contains(&data["intent_id"]),
            "Invalid resolution state/closure",
        )?,
        "observation" => {
            verification::validate_record(&data["record"])?;
        }
        "evidence_run" => {
            check(
                data["assurance"] == "unsigned-local-target-tests" && data["targets"].is_object(),
                "Unsupported observation assurance or targets",
            )?;
            check(
                data["targets"]
                    .as_object()
                    .unwrap()
                    .iter()
                    .all(|(key, value)| {
                        !key.trim().is_empty()
                            && value.is_object()
                            && hash_string(&value["fingerprint"])
                    }),
                "Invalid observed target fingerprints",
            )?;
        }
        "assessment" => check(
            [
                "intent_id",
                "target_id",
                "meaning",
                "binding",
                "evidence",
                "freshness",
            ]
            .iter()
            .all(|key| text(&data[*key]))
                && strings(&data["check_ids"], false),
            "Invalid assessment",
        )?,
        "choice" => check(
            text(&data["goal_id"])
                && strings(&data["alternatives"], false)
                && ["accepted", "changed", "unselected"].contains(&s(&data["adoption"]))
                && (data["selected"].is_null() || text(&data["selected"])),
            "Invalid choice",
        )?,
        "work" => check(
            ["id", "intent_id", "kind", "purpose", "acceptance"]
                .iter()
                .all(|key| text(&data[*key])),
            "Invalid work item",
        )?,
        "accepted_basis" => {
            check(
                crate::util::nonnegative_integer(&data["revision"])
                    && (data["parent"].is_null() || basis_reference(&data["parent"])),
                "Invalid accepted revision",
            )?;
            check(
                string_map(&data["selections"], false)
                    && string_map(&data["projection"], true)
                    && string_map(&data["targets"], true),
                "Invalid accepted projection",
            )?;
        }
        "adoption_decision" => check(
            data["kind"] == "adoption_decision"
                && ["policy", "implementation"].contains(&s(&data["permission"]))
                && text(&data["created_at"]),
            "Invalid adoption decision",
        )?,
        "attempt_reference" => check(
            data["detail_available"] == false,
            "Reference cannot claim a complete attempt",
        )?,
        "attempt" => {
            validate_attempt(data)?;
            check(
                string_map(&data["selections"], false),
                "Invalid attempt selections",
            )?;
        }
        "review" => {
            check(
                exact_keys(
                    data,
                    &[
                        "schema",
                        "attempt_id",
                        "basis_id",
                        "scope",
                        "adoption",
                        "authorized",
                        "required_permission",
                        "policy_changed",
                        "blockers",
                        "selections",
                        "projection",
                        "rows",
                        "changes",
                    ],
                ),
                "Invalid review fields",
            )?;
            check(
                data["schema"] == "intent-review/1"
                    && data["authorized"] == false
                    && ["blocked", "ready-for-decision"].contains(&s(&data["adoption"])),
                "Review cannot authorize adoption",
            )?;
            check(
                data["blockers"].is_array() && string_map(&data["projection"], true),
                "Invalid review",
            )?;
        }
        _ => {}
    }
    Ok(())
}

pub fn validate_contexts(
    nodes: &BTreeMap<String, &Value>,
    edges: &[Value],
    roots: &Value,
) -> Result<()> {
    let contexts: BTreeSet<_> = nodes
        .iter()
        .filter(|(_, node)| ["candidate", "accepted_basis"].contains(&s(&node["kind"])))
        .map(|(identity, _)| identity.clone())
        .collect();
    let candidates: BTreeSet<_> = contexts
        .iter()
        .filter(|identity| nodes[*identity]["kind"] == "candidate")
        .cloned()
        .collect();
    check(
        candidates == BTreeSet::from([s(&roots["candidate"]).to_owned()]),
        "Expected one candidate context",
    )?;
    let mut memberships: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut resolutions: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for context in &contexts {
        let definitions: Vec<_> = edges
            .iter()
            .filter(|edge| {
                edge["from"] == context.as_str()
                    && edge["relation"] == "contains"
                    && nodes[s(&edge["to"])]["kind"] == "definition"
            })
            .map(|edge| s(&edge["to"]))
            .collect();
        let mapping: BTreeMap<_, _> = definitions
            .iter()
            .map(|identity| {
                (
                    s(&nodes[*identity]["data"]["intent_id"]).to_owned(),
                    (*identity).to_owned(),
                )
            })
            .collect();
        check(
            mapping.len() == definitions.len(),
            "Conflicting definitions in one context",
        )?;
        let contextual_resolutions: BTreeSet<_> = edges
            .iter()
            .filter(|edge| edge["from"] == context.as_str() && edge["relation"] == "resolves")
            .map(|edge| s(&edge["to"]).to_owned())
            .collect();
        let data = &nodes[context]["data"];
        let projection: Map<_, _> = mapping
            .iter()
            .map(|(logical, identity)| {
                (logical.clone(), nodes[identity]["data"]["own_hash"].clone())
            })
            .collect();
        if nodes[context]["kind"] == "candidate" {
            check(
                digest(&json!(projection)) == data["graph_fingerprint"],
                "Candidate semantic fingerprint mismatch",
            )?;
        } else {
            check(
                json!(projection) == data["projection"],
                "Accepted projection mismatch",
            )?;
            let actual: BTreeSet<_> = edges
                .iter()
                .filter(|edge| edge["context"] == context.as_str() && edge["relation"] == "selects")
                .map(|edge| {
                    (
                        s(&nodes[s(&edge["from"])]["data"]["intent_id"]).to_owned(),
                        s(&nodes[s(&edge["to"])]["data"]["intent_id"]).to_owned(),
                    )
                })
                .collect();
            let expected: BTreeSet<_> = data["selections"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(key, value)| (key.clone(), s(value).to_owned()))
                .collect();
            check(actual == expected, "Accepted selection edges mismatch")?;
        }
        let mut logical_resolutions = BTreeSet::new();
        for resolution in &contextual_resolutions {
            let data = &nodes[resolution]["data"];
            check(
                logical_resolutions.insert(s(&data["intent_id"]).to_owned()),
                "Missing or duplicate contextual resolution",
            )?;
            check(
                mapping.get(s(&data["intent_id"])).map(String::as_str)
                    == Some(s(&data["definition"])),
                "Resolution references wrong definition/context",
            )?;
            check(
                a(&data["closure"])
                    .iter()
                    .all(|identity| mapping.contains_key(s(identity))),
                "Resolution closure not in context",
            )?;
            let projection: Map<_, _> = a(&data["closure"])
                .iter()
                .map(|identity| {
                    (
                        s(identity).to_owned(),
                        nodes[&mapping[s(identity)]]["data"]["own_hash"].clone(),
                    )
                })
                .collect();
            check(
                digest(&json!(projection)) == data["closure_hash"],
                "Resolution closure fingerprint mismatch",
            )?;
            let closure: BTreeSet<_> = edges
                .iter()
                .filter(|edge| {
                    edge["context"] == context.as_str()
                        && edge["from"] == resolution.as_str()
                        && edge["relation"] == "closure-member"
                })
                .map(|edge| s(&edge["to"]).to_owned())
                .collect();
            let expected: BTreeSet<_> = a(&data["closure"])
                .iter()
                .map(|identity| mapping[s(identity)].clone())
                .collect();
            check(closure == expected, "Resolution closure edges mismatch")?;
            check(
                edges.iter().any(|edge| {
                    edge["context"] == context.as_str()
                        && edge["from"] == resolution.as_str()
                        && edge["to"] == data["definition"]
                        && edge["relation"] == "of-definition"
                }),
                "Resolution has no definition edge",
            )?;
        }
        check(
            logical_resolutions == mapping.keys().cloned().collect(),
            "Missing or duplicate contextual resolution",
        )?;
        memberships.insert(context.clone(), mapping);
        resolutions.insert(context.clone(), contextual_resolutions);
    }
    for edge in edges {
        let from = s(&edge["from"]);
        let to = s(&edge["to"]);
        let context = s(&edge["context"]);
        let relation = s(&edge["relation"]);
        for endpoint in [from, to] {
            if nodes[endpoint]["kind"] == "definition" {
                check(
                    memberships[context]
                        .values()
                        .any(|identity| identity == endpoint),
                    "Definition relation crosses contexts",
                )?;
            }
            if nodes[endpoint]["kind"] == "resolution" {
                check(
                    resolutions[context].contains(endpoint),
                    "Resolution relation crosses contexts",
                )?;
            }
        }
        if [
            "contains",
            "resolves",
            "uses-evidence",
            "has-choice",
            "has-work",
            "authorized-by",
            "supersedes",
            "has-workspace",
            "has-loop",
        ]
        .contains(&relation)
        {
            check(
                from == context,
                "Relation must belong to its source context",
            )?;
        }
        let source = &nodes[from]["data"];
        let target = &nodes[to]["data"];
        match relation {
            "version-of" => check(
                source["intent_id"] == target["intent_id"],
                "Logical identity mismatch",
            )?,
            "matches-resolution" => {
                let record = &source["record"];
                let body = &nodes[s(&target["definition"])]["data"]["body"];
                check(
                    record["subject_id"] == target["intent_id"]
                        && record["obligation_hash"] == target["closure_hash"]
                        && body["$obligation"] == true,
                    "Observation matches a different Allium resolution",
                )?;
            }
            "has-observation" => {
                check(target["run"] == from, "Observation belongs to another run")?
            }
            "on-target" => {
                let source = if nodes[from]["kind"] == "observation" {
                    let run = nodes.get(s(&source["run"])).ok_or_else(|| {
                        IntentError::new("invalid_context_graph", "Observation run missing")
                    })?;
                    check(run["kind"] == "evidence_run", "Observation run missing")?;
                    let metadata = &run["data"]["targets"][s(&source["record"]["target_id"])];
                    check(
                        !metadata.is_null() && metadata["fingerprint"] == target["fingerprint"],
                        "Observed target fingerprint mismatch",
                    )?;
                    &source["record"]
                } else {
                    source
                };
                check(
                    source["target_id"] == target["target_id"],
                    "Target identity mismatch",
                )?;
            }
            "implements" | "assesses" => check(
                source["intent_id"] == target["intent_id"],
                "Assessment/binding identity mismatch",
            )?,
            "observes-definition" => check(
                source["receipt"]["checkpoint"]["projection"][s(&target["intent_id"])]
                    == target["own_hash"],
                "Loop observes a different definition revision",
            )?,
            "about-intent" if nodes[from]["kind"] == "loop_run" => check(
                a(&source["receipt"]["checkpoint"]["scope"]).contains(&target["intent_id"]),
                "Loop names an unrelated subject",
            )?,
            _ => {}
        }
    }
    for node in nodes.values().filter(|node| node["kind"] == "observation") {
        check(
            nodes
                .get(s(&node["data"]["run"]))
                .is_some_and(|run| run["kind"] == "evidence_run"),
            "Observation run missing",
        )?;
    }
    Ok(())
}

pub fn validate(graph: &Value) -> Result<()> {
    check(
        exact_keys(graph, &["schema", "roots", "nodes", "edges", "fingerprint"])
            && graph["schema"] == SCHEMA,
        &format!("Expected {SCHEMA}"),
    )?;
    check(
        graph["nodes"].is_array() && graph["edges"].is_array(),
        "Nodes/edges must be arrays",
    )?;
    let mut nodes = BTreeMap::new();
    for node in a(&graph["nodes"]) {
        check(
            exact_keys(node, &["id", "kind", "provenance", "data"]),
            "Malformed node",
        )?;
        let kind = s(&node["kind"]);
        let data = &node["data"];
        check(
            provenance(kind).is_some() && data.is_object(),
            "Unknown kind or malformed data",
        )?;
        check(
            node["provenance"] == provenance(kind).unwrap() && node["id"] == node_id(kind, data),
            "Node provenance or content hash mismatch",
        )?;
        check(!nodes.contains_key(s(&node["id"])), "Duplicate node ID")?;
        validate_data(kind, data)?;
        if kind == "definition" {
            check(
                text(&data["profile"])
                    && s(&data["profile"]).contains('/')
                    && data["body"]["id"] == data["intent_id"]
                    && semantic_hash(&data["body"], s(&data["profile"])) == data["own_hash"],
                "Definition semantic hash/profile mismatch",
            )?;
        }
        nodes.insert(s(&node["id"]).to_owned(), node);
    }
    let roots = &graph["roots"];
    check(
        exact_keys(roots, &["candidate", "accepted_head", "attempts"]),
        "Malformed graph roots",
    )?;
    check(
        roots["candidate"].is_string()
            && nodes
                .get(s(&roots["candidate"]))
                .is_some_and(|node| node["kind"] == "candidate"),
        "Missing candidate root",
    )?;
    check(
        roots["accepted_head"].is_null()
            || (roots["accepted_head"].is_string()
                && nodes
                    .get(s(&roots["accepted_head"]))
                    .is_some_and(|node| node["kind"] == "accepted_basis")),
        "Invalid accepted head",
    )?;
    check(
        strings(&roots["attempts"], false)
            && a(&roots["attempts"]).iter().all(|identity| {
                nodes
                    .get(s(identity))
                    .is_some_and(|node| node["kind"] == "attempt")
            }),
        "Invalid attempt roots",
    )?;
    let mut seen = BTreeSet::new();
    for edge in a(&graph["edges"]) {
        check(
            exact_keys(edge, &["from", "to", "relation", "context"])
                && edge.as_object().unwrap().values().all(Value::is_string),
            "Malformed edge",
        )?;
        let from = s(&edge["from"]);
        let to = s(&edge["to"]);
        let context = s(&edge["context"]);
        let relation = s(&edge["relation"]);
        check(
            nodes.contains_key(from)
                && nodes.contains_key(to)
                && nodes.contains_key(context)
                && relation_endpoints(relation).is_some(),
            "Dangling endpoint/context or unknown relation",
        )?;
        check(
            ["candidate", "accepted_basis"].contains(&s(&nodes[context]["kind"])),
            "Invalid relation context",
        )?;
        let (starts, ends) = relation_endpoints(relation).unwrap();
        check(
            starts.contains(&s(&nodes[from]["kind"])) && ends.contains(&s(&nodes[to]["kind"])),
            &format!("Invalid endpoints for {relation}"),
        )?;
        if relation == "requires-check" {
            check(
                nodes[from]["data"]["intent_id"] == nodes[to]["data"]["subject"]
                    && nodes[from]["data"]["own_hash"] == nodes[to]["data"]["definition"],
                "Obligation refers to another definition",
            )?;
        }
        if relation == "supports-obligation" {
            check(
                nodes[from]["data"]["mapping"]["intent_id"] == nodes[to]["data"]["subject"]
                    && a(&nodes[from]["data"]["mapping"]["covers"])
                        .contains(&nodes[to]["data"]["obligation"]),
                "Mapping refers to another obligation",
            )?;
        }
        if relation == "mapped-on-target" {
            check(
                nodes[from]["data"]["target"] == nodes[to]["data"]["target_id"],
                "Mapping target mismatch",
            )?;
        }
        if relation == "selects" {
            check(
                nodes[context]["kind"] == "accepted_basis"
                    && nodes[from]["data"]["body"]["kind"] == "goal"
                    && nodes[to]["data"]["body"]["goal"] == nodes[from]["data"]["intent_id"],
                "Only an accepted basis may select its refinement",
            )?;
        }
        check(seen.insert(edge_tuple(edge)), "Duplicate edge")?;
    }
    validate_contexts(&nodes, a(&graph["edges"]), roots)?;
    let mut content = graph.clone();
    content.as_object_mut().unwrap().remove("fingerprint");
    check(
        graph["fingerprint"] == digest(&content),
        "Export fingerprint mismatch",
    )
}

pub fn trace(graph: &Value, identity: &str) -> Result<Value> {
    validate(graph)?;
    let nodes: BTreeMap<_, _> = a(&graph["nodes"])
        .iter()
        .map(|node| (s(&node["id"]).to_owned(), node))
        .collect();
    let concepts: Vec<_> = nodes
        .iter()
        .filter(|(_, node)| node["kind"] == "concept" && node["data"]["intent_id"] == identity)
        .map(|(id, _)| id.clone())
        .collect();
    check(
        !concepts.is_empty(),
        &format!("Unknown intent ID: {identity}"),
    )?;
    let mut selected: BTreeSet<_> = concepts.into_iter().collect();
    selected.extend(
        nodes
            .iter()
            .filter(|(_, node)| {
                ["definition", "resolution"].contains(&s(&node["kind"]))
                    && node["data"]["intent_id"] == identity
            })
            .map(|(id, _)| id.clone()),
    );
    let mut neighbors = selected.clone();
    let mut edges = BTreeSet::new();
    for edge in a(&graph["edges"])
        .iter()
        .filter(|edge| selected.contains(s(&edge["from"])) || selected.contains(s(&edge["to"])))
    {
        edges.insert(edge_tuple(edge));
        for key in ["from", "to", "context"] {
            neighbors.insert(s(&edge[key]).to_owned());
        }
    }
    neighbors.insert(s(&graph["roots"]["candidate"]).into());
    if !graph["roots"]["accepted_head"].is_null() {
        neighbors.insert(s(&graph["roots"]["accepted_head"]).into());
    }
    neighbors.extend(ids(&graph["roots"]["attempts"]));
    neighbors.extend(
        nodes
            .iter()
            .filter(|(_, node)| {
                node["kind"] == "assessment" && node["data"]["intent_id"] == identity
            })
            .map(|(id, _)| id.clone()),
    );
    fn envelope(kind: &str, relation: &str) -> bool {
        match kind {
            "obligation" => ["requires-check", "supports-obligation"].contains(&relation),
            "support_mapping" => ["supports-obligation", "mapped-on-target"].contains(&relation),
            "intent_relationship" => [
                "relates-behavior",
                "toward-outcome",
                "under-assumption",
                "explained-by",
            ]
            .contains(&relation),
            "support_assessment" => relation == "retains-support",
            "workspace_file" => relation == "contains-file",
            "loop_run" => relation == "has-loop",
            "observation" => [
                "has-observation",
                "on-target",
                "about-intent",
                "matches-resolution",
            ]
            .contains(&relation),
            "assessment" => ["on-target", "assesses"].contains(&relation),
            "accepted_basis" => relation == "authorized-by",
            "adoption_decision" => ["authorized-by", "based-on", "proposes"].contains(&relation),
            "attempt" => ["based-on", "reviews"].contains(&relation),
            "attempt_reference" => relation == "based-on",
            _ => false,
        }
    }
    loop {
        let before = neighbors.len();
        for edge in a(&graph["edges"]) {
            if ["from", "to"].iter().any(|key| {
                neighbors.contains(s(&edge[*key]))
                    && envelope(s(&nodes[s(&edge[*key])]["kind"]), s(&edge["relation"]))
            }) {
                edges.insert(edge_tuple(edge));
                for key in ["from", "to", "context"] {
                    neighbors.insert(s(&edge[key]).into());
                }
            }
        }
        if before == neighbors.len() {
            break;
        }
    }
    Ok(
        json!({"schema":"intent-trace/1","intent_id":identity,"graph_fingerprint":graph["fingerprint"],"roots":graph["roots"],"nodes":neighbors.iter().map(|id|nodes[id].clone()).collect::<Vec<_>>(),"edges":edges.iter().map(edge_value).collect::<Vec<_>>(),"coverage":"intent neighborhood with observation and decision provenance; not a complete graph","authority":"read-only-context; no adoption capability"}),
    )
}
pub fn context(
    graph: &Value,
    focus: &Value,
    purpose: &str,
    max_definitions: Option<usize>,
) -> Result<Value> {
    crate::query::context(graph, focus, purpose, max_definitions)
}
pub fn check_context(packet: &Value, current: &Value) -> Result<Value> {
    crate::query::check_context(packet, current)
}

pub fn rpc(function: &str, args: &[Value], kwargs: &Value) -> Result<Value> {
    let get = |index, name, default| argument(args, kwargs, index, name, default);
    match function {
        "build" => {
            let registry = get(3, "registry_path", Value::Null);
            let attempts = get(4, "attempts", json!([]));
            let workspace = get(5, "workspace", Value::Null);
            let loops = get(6, "loops", json!([]));
            let registry_path = if registry.is_null() {
                None
            } else {
                Some(path_arg(&registry)?)
            };
            let evidence = get(2, "evidence", Value::Null);
            let workspace_root = if !workspace.is_null() {
                check(
                    a(&workspace).len() == 2,
                    "Expected workspace metadata and root",
                )?;
                Some(path_arg(&workspace[1])?)
            } else {
                None
            };
            build_full(
                &get(0, "graph", Value::Null),
                &get(1, "targets", json!([])),
                (!evidence.is_null()).then_some(&evidence),
                registry_path.as_deref(),
                a(&attempts),
                workspace_root
                    .as_ref()
                    .map(|root| (&workspace[0], root.as_path())),
                a(&loops),
            )
        }
        "validate" => {
            let graph = get(0, "graph", Value::Null);
            validate(&graph)?;
            Ok(graph)
        }
        "node_id" => {
            let kind = get(0, "kind", Value::Null);
            check(provenance(s(&kind)).is_some(), "Unknown node kind")?;
            Ok(json!(node_id(s(&kind), &get(1, "data", Value::Null))))
        }
        "trace" => trace(
            &get(0, "graph", Value::Null),
            s(&get(1, "identity", Value::Null)),
        ),
        "context" => context(
            &get(0, "graph", Value::Null),
            &get(1, "focus", Value::Null),
            s(&get(2, "purpose", json!("design"))),
            optional_usize(
                &get(3, "max_definitions", Value::Null),
                "invalid_context_graph",
            )?,
        ),
        "check_context" => check_context(
            &get(0, "packet", Value::Null),
            &get(1, "current", Value::Null),
        ),
        _ => Err(IntentError::new(
            "not_implemented",
            format!("context_graph.{function} is not implemented"),
        )),
    }
}
