//! Human CLI views over existing results; no workflow or evidence authority.
use crate::{
    util::{a, s},
    IntentError,
};
use serde_json::Value;
use std::collections::BTreeSet;

pub const ACTIONS: &[&str] = &[
    "setup",
    "select",
    "alternatives",
    "choose",
    "tests",
    "review",
    "prepare",
    "run",
    "status",
    "accept",
    "explore",
];

fn purpose(action: &str) -> &str {
    match action {
        "setup" => "Discover Allium sources and configure a workspace or native target.",
        "select" => "Record an explicit selection of authored behavior.",
        "alternatives" => "Relate candidate behaviors without selecting a winner.",
        "choose" => "Record a reviewed interpretation choice.",
        "tests" => "Map actual native cases to Allium obligations; this does not approve tests.",
        "review" => "Inspect the exact test basis, then record an independent verdict.",
        "prepare" => "Write a pinned Allium host handoff. This does not launch a skill or tests.",
        "run" => "Run the reviewed target and retain observations. This does not adopt work.",
        "status" => "Read current choices, reviews, observations, blockers and next actions.",
        "accept" => "Explicitly adopt an exact reviewed Git commit when policy permits.",
        "link" => "Record reviewed source or test locations without inferring coverage.",
        _ => "Inspect or operate the lower-level interface.",
    }
}
fn example(action: &str) -> &str {
    match action {
        "setup" => "intent setup\n  intent setup --target native --command RUNNER --arg=--test \\\n    --artifact src --artifact tests --adapter intent_json",
        "select" => "intent select --source SOURCE --by NAME --kind agent --reason TEXT",
        "alternatives" => "intent alternatives --intent SOURCE --candidate A --candidate B \\\n    --by NAME --kind agent --reason TEXT",
        "choose" => "intent choose --intent SOURCE --candidate SOURCE \\\n    --by NAME --kind agent --reason TEXT",
        "tests" => "intent tests --candidate SOURCE --target TARGET --test FILE \\\n    --case CASE --covers behavior=CASE --by AUTHOR --kind agent --reason TEXT",
        "review" => "intent review --candidate SOURCE --target TARGET --by REVIEWER --kind agent\n  intent review --candidate SOURCE --target TARGET --by REVIEWER --kind agent \\\n    --verdict approved --summary TEXT --expectations TEXT --coverage TEXT \\\n    --observation TEXT --judgment TEXT",
        "prepare" => "intent prepare --goal GOAL --output handoff.json\n  intent prepare --goal GOAL --phase propagate --focus INTENT_ID --target TARGET",
        "run" => "intent run\n  intent run --candidate SOURCE --target TARGET --json",
        "status" => "intent status\n  intent status --target TARGET --verbose\n  intent status --json",
        "accept" => "intent accept --commit COMMIT --reason TEXT",
        _ => "intent advanced link --target TARGET --intent INTENT_ID \\\n    --role implementation --path FILE --line 1",
    }
}
fn describe(key: &str) -> &str {
    match key {
        "root" => "DIR — nearest configured ancestor, otherwise current directory",
        "json" => "One JSON result on stdout; structured errors on stderr",
        "output" => "FILE — also save the complete JSON result",
        "verbose" => "Show complete provenance and dependency details",
        "quiet" => "Suppress progress messages; preserve results and errors",
        "spec" => "FILE — authored Allium entry; repeat for multiple entries",
        "project" => "FILE — configured Allium project entry points",
        "manifest" => "FILE — configured implementation targets",
        "namespace" => "NAME — explicit workspace identity",
        "target" => "TARGET — configured native implementation",
        "command" => "PROGRAM — native runner executable",
        "arg" => "VALUE — repeat in argv order; use --arg=--flag for dash values",
        "artifact" => "PATH — declared implementation, test or helper input",
        "adapter" => "NAME — intent_json, unittest, cargo or exit_status",
        "timeout-ms" => "MILLISECONDS — target time limit (default 10000)",
        "source" | "candidate" | "intent" => {
            "SOURCE — authored file#selector (or exact linked identity)"
        }
        "by" => "NAME — contributor identity; reviewer must differ from test author",
        "kind" => "human|agent — actual contributor kind, never impersonated",
        "reason" => "TEXT — rationale retained with the action",
        "test" | "helper" => "FILE — actual source to include in the review basis",
        "case" => "CASE — actual native case identity, not an assertion count",
        "covers" => "OBLIGATION=CASE — explicit reviewed coverage mapping",
        "reconciliation" => "FILE — exact intent-reconciliation/1 propagation links",
        "verdict" => "approved|changes-requested|human-decision-required",
        "summary" => "TEXT — verdict summary; required when recording a verdict",
        "expectations" => "TEXT — explain expected behavior; required for a verdict",
        "coverage" => "TEXT — explain case adequacy and limits; required for a verdict",
        "observation" => "TEXT — explain how tests observe behavior; required for a verdict",
        "judgment" => "TEXT — independent review rationale; required for a verdict",
        "goal" => "TEXT — desired outcome (required for prepare)",
        "slug" => "NAME — stable host run label",
        "phase" => {
            "elicit|propagate|review|implementation — host work phase (default implementation)"
        }
        "focus" => "INTENT_ID — selected graph subject; may be repeated",
        "history" => "Include retained decisions and observation history",
        "commit" => "COMMIT — exact source Git commit to adopt",
        "loop-receipt" => "FILE — retained loop receipt if required by policy",
        "role" => "implementation|test — artifact location role",
        "check" => "CASE — required for test links",
        "path" => "FILE — workspace-relative declared artifact",
        "line" => "NUMBER — existing one-based source line",
        "remove" => "Remove the exact artifact link",
        _ => "VALUE",
    }
}
pub fn help_result(action: &str) -> (i32, String, String) {
    match crate::authoring::options(action) {
        Ok(options) => {
            let prefix = if action == "link" {
                "intent advanced"
            } else {
                "intent"
            };
            let mut out = format!(
                "{}\n\nUsage: {prefix} {action} [options]\n\nExamples:\n  {}\n\nOptions:\n",
                purpose(action),
                example(action)
            );
            let required: &[&str] = match action {
                "select" => &["source", "by", "kind", "reason"],
                "alternatives" | "choose" => &["intent", "candidate", "by", "kind", "reason"],
                "tests" => &[
                    "candidate",
                    "target",
                    "test",
                    "case",
                    "by",
                    "kind",
                    "reason",
                ],
                "review" => &["candidate", "target", "by", "kind"],
                "prepare" => &["goal"],
                "accept" => &["commit", "reason"],
                "link" => &["target", "intent", "role", "path"],
                _ => &[],
            };
            if action == "setup" {
                out.push_str(
                    "  New targets require --target, --command, --adapter and --artifact.\n\n",
                );
            }
            for key in options {
                out.push_str(&format!(
                    "  --{key}{}{}\n      {}{}\n",
                    if ["json", "verbose", "quiet", "history", "remove"].contains(&key) {
                        ""
                    } else if key == "root" {
                        " DIR"
                    } else if key == "output" {
                        " FILE"
                    } else {
                        " VALUE"
                    },
                    if required.contains(&key) {
                        " (required)"
                    } else {
                        ""
                    },
                    describe(key),
                    if crate::authoring::repeated(action, key) {
                        " (repeatable)"
                    } else {
                        ""
                    }
                ));
            }
            out.push_str("\nExit codes: 0 success, 1 failed/blocked action, 2 invocation/runtime error.\nInterrupted runs: 130 (SIGINT), 143 (SIGTERM), after cleanup and retention.\nStatus returns 0 when the query succeeds, even if work is blocked.\nUse --json for scripts; progress and errors go to stderr.\n");
            (0, out, String::new())
        }
        Err(e) => error(&[action.into()], &e),
    }
}
pub fn advanced_help(args: &[String]) -> (i32, String, String) {
    if args[0] == "link" {
        return help_result("link");
    }
    match crate::cli::command_options(&args[0]) {
        Ok(o) => {
            let op = if args[0] == "core" {
                args.get(1)
                    .filter(|s| !s.starts_with('-'))
                    .map(String::as_str)
                    .unwrap_or("OPERATION")
            } else {
                ""
            };
            let mut out = format!(
                "Lower-level {} interface\n\nUsage: intent advanced {} {} [options]\n\nOptions:\n",
                args[0], args[0], op
            );
            for key in &o.allowed {
                if *key == "operation" && !op.is_empty() {
                    continue;
                }
                let value = if o.flags.contains(key) { "" } else { " VALUE" };
                let required = if o.required.contains(key) {
                    " (required)"
                } else {
                    ""
                };
                let repeated = if o.repeated.contains(key) {
                    " (repeatable)"
                } else {
                    ""
                };
                let default = o
                    .defaults
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, v)| format!(" (default {v})"))
                    .unwrap_or_default();
                out.push_str(&format!("  --{key}{value}{required}{repeated}{default}\n"));
            }
            out.push_str("\nResults and errors use JSON; progress uses stderr.\nSee docs/CLI_REFERENCE.md for operation contracts.\n");
            if args[0] == "core" {
                out.push_str("For phase input and projection examples, see WORKFLOW_SPEC.md.\n");
                out.push_str("Process recovery: core recover --store DIR --input FILE; supply an exact observation {id,revision}, contributor {id,kind}, and reason. Read-only checks append evidence; incomplete inventories need an attested host restart boundary. See docs/CLI_REFERENCE.md.\n");
            }
            (0, out, String::new())
        }
        Err(e) => error(args, &e),
    }
}
fn distance(a: &str, b: &str) -> usize {
    let mut prev: Vec<_> = (0..=b.chars().count()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut next = vec![i + 1];
        for (j, y) in b.chars().enumerate() {
            next.push(
                (prev[j + 1] + 1)
                    .min(next[j] + 1)
                    .min(prev[j] + usize::from(x != y)),
            );
        }
        prev = next;
    }
    *prev.last().unwrap()
}
pub fn error(argv: &[String], error: &IntentError) -> (i32, String, String) {
    if argv.iter().any(|a| a == "--json") {
        return (
            2,
            String::new(),
            crate::util::pretty(&serde_json::json!({"error":error.detail})),
        );
    }
    let message = s(&error.detail["message"]);
    let action = argv.first().map(String::as_str).unwrap_or("");
    let mut out = format!("Error: {message}\n");
    let choices: Vec<String> = if message.starts_with("Unknown argument") {
        crate::authoring::options(action)
            .unwrap_or_default()
            .iter()
            .map(|s| format!("--{s}"))
            .collect()
    } else {
        ACTIONS.iter().map(|s| s.to_string()).collect()
    };
    let unknown = message.split_whitespace().last().unwrap_or(action);
    if let Some(best) = choices.iter().min_by_key(|s| distance(unknown, s)) {
        if distance(unknown, best) <= 2 {
            out.push_str(&format!("\nDid you mean {best}?\n"));
        }
    }
    let help = if ACTIONS.contains(&action) {
        format!("intent {action} --help")
    } else {
        "intent --help".into()
    };
    out.push_str(&format!("\nHelp: {help}\n"));
    (2, String::new(), out)
}
fn row(out: &mut String, label: &str, value: &str) {
    if !value.is_empty() {
        out.push_str(&format!("  {label:<12} {value}\n"));
    }
}
fn blocker_lines(gate: &Value) -> Vec<String> {
    let diagnostics = a(&gate["diagnostics"]);
    let has_questions = diagnostics.iter().any(|d| !a(&d["questions"]).is_empty());
    let mut lines = BTreeSet::new();
    for d in diagnostics {
        if !a(&d["questions"]).is_empty() {
            for q in a(&d["questions"]) {
                lines.insert(format!(
                    "{}:{} — {}",
                    s(&d["source"]["file"]),
                    d["source"]["line"],
                    s(q)
                ));
            }
        } else if !(has_questions && s(&d["message"]).starts_with("Unresolved Allium meaning")) {
            lines.insert(s(&d["message"]).to_owned());
        }
    }
    lines.into_iter().collect()
}
fn coverage(out: &mut String, summary: &Value) {
    if !summary.is_object() {
        return;
    }
    out.push_str("\nCoverage scope\n");
    for (field, label) in [
        ("machine", "Planner"),
        ("declaration_review", "Decl review"),
    ] {
        let counts = &summary[field];
        if !counts.is_object() {
            continue;
        }
        let mut text = format!("{} / {} mapped", counts["mapped"], counts["total"]);
        if let Some(reviewed) = counts["reviewed"].as_u64() {
            text.push_str(&format!(
                " · {reviewed} reviewed · {} passing",
                counts["passing"]
            ));
        }
        row(out, label, &text);
    }
    row(out, "Units", s(&summary["units"]));
    row(
        out,
        "Limit",
        "Prose is reviewed by declaration; individual invariant coverage is not established.",
    );
}

pub fn render(v: &Value, verbose: bool) -> String {
    if verbose {
        return crate::authoring::render_detailed(v);
    }
    let details = &v["details"];
    let mut out = format!(
        "{}\n\n{}\n",
        s(&v["action"]).to_uppercase(),
        s(&v["summary"])
    );
    if v["action"] == "status" {
        coverage(&mut out, &details["assessment"]["coverage"]);
        for entry in a(&details["workflow"]["entries"]) {
            out.push_str(&format!(
                "\n{} / {}\n",
                s(&entry["candidate"]["name"]),
                entry["target"].as_str().unwrap_or("no target")
            ));
            row(&mut out, "Source", s(&entry["candidate"]["selector"]));
            row(&mut out, "State", s(&entry["activity"]));
            row(&mut out, "Implement", s(&entry["gates"]["implementation"]));
            for evidence in a(&entry["evidence"]) {
                let label = match s(&evidence["kind"]) {
                    "review" => "Review",
                    "phase" => "Phase",
                    _ => "Observation",
                };
                let state = evidence["state"]
                    .as_str()
                    .or(evidence["outcome"].as_str())
                    .unwrap_or("recorded");
                row(
                    &mut out,
                    label,
                    &format!(
                        "{}{state} ({})",
                        if evidence["kind"] == "phase" {
                            format!("{}: ", s(&evidence["phase"]))
                        } else {
                            String::new()
                        },
                        if evidence["current"] == true {
                            "current"
                        } else {
                            "stale"
                        }
                    ),
                );
            }
            for blocker in blocker_lines(&entry["implementation_check"]) {
                row(&mut out, "Blocked", &blocker);
            }
            for d in a(&entry["implementation_check"]["diagnostics"]) {
                for command in a(&d["repair_commands"]) {
                    row(&mut out, "Repair", s(command));
                }
            }
            row(
                &mut out,
                "Next",
                entry["next_command"]
                    .as_str()
                    .or(entry["next_action"].as_str())
                    .unwrap_or(""),
            );
        }
        for raw in a(&details["workflow"]["raw_observations"]) {
            row(
                &mut out,
                "Raw command",
                &format!(
                    "{}: {} (case coverage unverified)",
                    s(&raw["target"]),
                    s(&raw["outcome"])
                ),
            );
        }
        if a(&details["workflow"]["entries"]).is_empty() {
            for diagnostic in a(&details["workflow"]["source_diagnostics"]) {
                row(
                    &mut out,
                    "Blocked",
                    &format!(
                        "{}:{} [{}] {}",
                        s(&diagnostic["source"]["file"]),
                        diagnostic["source"]["line"],
                        s(&diagnostic["code"]),
                        s(&diagnostic["message"])
                    ),
                );
            }
            for source in a(&details["workflow"]["available_sources"]) {
                row(&mut out, "Source", s(&source["selector"]));
            }
            row(
                &mut out,
                "Next",
                details["next_command"]
                    .as_str()
                    .or(v["next_action"].as_str())
                    .unwrap_or(""),
            );
        }
        row(
            &mut out,
            "Accepted",
            details["accepted"]["source_commit"]
                .as_str()
                .unwrap_or("none"),
        );
    } else {
        row(&mut out, "Behavior", s(&details["candidate"]["selector"]));
        row(&mut out, "Target", s(&details["target"]));
        coverage(&mut out, &details["coverage"]);
        if v["action"] == "review" && details["runner"].is_object() {
            out.push_str("\nReview basis\n");
            row(
                &mut out,
                "Runner",
                &a(&details["runner"]["argv"])
                    .iter()
                    .map(|v| shell(s(v)))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
            row(&mut out, "Directory", s(&details["runner"]["cwd"]));
            row(
                &mut out,
                "Timeout",
                &format!("{} ms", details["runner"]["timeout_ms"]),
            );
            for field in ["sources", "tests", "helpers"] {
                for file in a(&details[field]) {
                    out.push_str(&format!(
                        "\n{} — {}\n",
                        field.to_uppercase(),
                        s(&file["path"])
                    ));
                    for (n, line) in s(&file["content"]).lines().enumerate() {
                        out.push_str(&format!("  {:>4}  {line}\n", n + 1));
                    }
                }
            }
            out.push_str("\nCoverage mapping\n");
            for mapping in a(&details["mapping"]) {
                out.push('\n');
                row(
                    &mut out,
                    "Case",
                    &crate::target_runner::case_ids(mapping).join(", "),
                );
                row(&mut out, "Source", s(&mapping["intent_id"]));
                row(
                    &mut out,
                    "Obligations",
                    &a(&mapping["covers"])
                        .iter()
                        .map(s)
                        .collect::<Vec<_>>()
                        .join(", "),
                );
            }
        }
        if v["action"] == "prepare" {
            out.push_str("\nHandoff\n");
            row(&mut out, "Phase", s(&details["phase"]));
            row(
                &mut out,
                "Host action",
                s(&details["handoff"]["host_action"]),
            );
            for cue in a(&details["handoff"]["elicitation_focus"]) {
                row(&mut out, "Elicit", s(cue));
            }
            row(&mut out, "Blocked", s(&details["diagnostic"]));
        }
        if details["observation"].is_object() {
            let obs = &details["observation"];
            out.push_str("\nObserved cases\n");
            let c = &obs["tests"];
            if c.is_object() {
                row(
                    &mut out,
                    "Results",
                    &format!(
                        "{} passed · {} failed · {} skipped · {} total",
                        c["passed"], c["failed"], c["skipped"], c["total"]
                    ),
                );
            }
            row(&mut out, "Cessation", s(&obs["cessation"]));
            out.push_str("\nRetained output\n");
            for key in ["stdout", "stderr", "process"] {
                row(&mut out, key, s(&obs["output"][key]));
            }
        }
        for key in ["gate", "request"] {
            for message in blocker_lines(&details[key]) {
                row(&mut out, "Blocked", &message);
            }
        }
        for gap in a(&details["uncovered"]) {
            row(
                &mut out,
                "Missing",
                &format!("{} / {}", s(&gap["intent_id"]), s(&gap["obligation"])),
            );
        }
        for scope in [
            &details["scope_context"],
            &details["handoff"]["scope_context"],
        ] {
            for file in a(&scope["unloaded_sources"]) {
                row(&mut out, "Not loaded", s(file));
            }
            for item in a(&scope["excluded"]) {
                row(&mut out, "Out of scope", s(&item["subject"]));
            }
        }
        for assumption in a(&details["assumptions"]) {
            row(&mut out, "Limit", s(assumption));
        }
        row(&mut out, "Repair note", s(&details["repair_guidance"]));
        for command in a(&details["repair_commands"]) {
            row(&mut out, "Repair", s(command));
        }
        if let Some(next) = v["next_action"].as_str() {
            out.push_str(&format!("\nNext\n  {next}\n"));
        }
        // Choice/setup actions retain their meaningful action-specific view.
        if !["review", "prepare", "run", "tests"].contains(&s(&v["action"])) {
            return crate::authoring::render_detailed(v);
        }
    }
    out.push_str("\nUse --verbose for provenance or --json for the complete result.\n");
    out
}
pub(crate) fn shell(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}
