use crate::commands::{
    self, AcceptArgs, ClaimArgs, DecisionArgs, ExploreArgs, FindingAction, FindingArgs,
    IngestArgs, InitArgs, ReviewArgs, RunArgs, SelectArgs, StatusArgs, TestsArgs,
};
use crate::explorer::ExplorerOptions;
use crate::render::{CommandOutput, format_error_json};
use intent_model::{
    ContributorKind, DecisionStatus, IntentError, ResolutionKind, Result, Verdict,
};
use pico_args::Arguments;
use std::ffi::OsString;
use std::path::PathBuf;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const TOP_HELP: &str = "\
intent — Allium-core behavioral verification and adoption harness

USAGE:
    intent [--root DIR] [--json] <COMMAND> [OPTIONS]

COMMANDS:
    init        Initialize intent.toml, intent-records/, and optional target config
    status      Inspect Allium snapshot, support matrix, blockers, and history
    select      Select a behavioral declaration or register competing candidates
    decision    Record or update an explicit design/policy decision
    tests       Bind test files and cases to behavioral obligations
    review      Inspect a test baseline or record an independent review verdict
    run         Execute configured target(s) and retain TestObservation records
    finding     Open, defer, resolve, supersede, or reopen a counterexample finding
    claim       Run an external verification checker and record VerificationClaim
    ingest      Verify and ingest .allium-loop/<slug>.* artifacts into LoopReceipt
    accept      Verify a committed Git tree and atomically advance accepted ref
    explore     Serve the local interactive specification graph explorer
    help        Show help for a command

GLOBAL OPTIONS:
    --root DIR  Workspace root (defaults to nearest ancestor with intent.toml)
    --json      Emit canonical RFC 8785 JSON on stdout
    -h, --help  Print help information
    -V, --version
                Print version information

EXIT CODES:
    0           Success
    1           Blocked, failed verification, or store/ref conflict
    2           Invalid arguments, missing file, Git error, or I/O failure
";

pub fn run_from_env() -> i32 {
    let raw: Vec<OsString> = std::env::args_os().skip(1).collect();
    run_with_args(raw)
}

pub fn run_with_args(raw: Vec<OsString>) -> i32 {
    let mut global_json = false;
    let mut global_root: Option<PathBuf> = None;
    let mut sub_idx: Option<usize> = None;

    let mut i = 0;
    while i < raw.len() {
        let s = raw[i].to_string_lossy();
        if s == "-h" || s == "--help" {
            print!("{TOP_HELP}");
            return 0;
        }
        if s == "-V" || s == "--version" {
            println!("intent {VERSION}");
            return 0;
        }
        if s == "--json" {
            global_json = true;
            i += 1;
            continue;
        }
        if s == "--root" {
            let Some(val) = raw.get(i + 1) else {
                let err = IntentError::InvalidInput("Missing value for --root".into());
                emit_error(&err, global_json);
                return err.exit_code();
            };
            global_root = Some(PathBuf::from(val));
            i += 2;
            continue;
        }
        if let Some(rest) = s.strip_prefix("--root=") {
            global_root = Some(PathBuf::from(rest));
            i += 1;
            continue;
        }
        if s.starts_with('-') {
            // Allow subcommand-like discovery if someone didn't pass a command? No, unknown global flag.
            let err = IntentError::InvalidInput(format!("Unknown global flag '{s}'"));
            emit_error(&err, global_json);
            return err.exit_code();
        }
        sub_idx = Some(i);
        break;
    }

    let Some(idx) = sub_idx else {
        print!("{TOP_HELP}");
        return 0;
    };

    let cmd = raw[idx].to_string_lossy().into_owned();
    let tail: Vec<OsString> = raw[idx + 1..].to_vec();

    if cmd == "help" {
        if let Some(target_cmd) = tail.first().and_then(|s| s.to_str()) {
            if let Some(help) = subcommand_help(target_cmd) {
                print!("{help}");
                return 0;
            }
            let err = IntentError::InvalidInput(format!("Unknown command '{target_cmd}'"));
            emit_error(&err, global_json);
            return err.exit_code();
        }
        print!("{TOP_HELP}");
        return 0;
    }

    // Peek if --json appears anywhere in tail so errors are formatted appropriately if requested.
    let tail_has_json = tail.iter().any(|a| a == "--json");
    let json_hint = global_json || tail_has_json;

    match dispatch(&cmd, tail, global_root, global_json) {
        Ok(Some((out, use_json))) => {
            if use_json {
                match intent_jcs::canonical_string(&out.json) {
                    Ok(s) => println!("{s}"),
                    Err(e) => {
                        let err = IntentError::Jcs(e);
                        emit_error(&err, true);
                        return err.exit_code();
                    }
                }
            } else if !out.human.is_empty() {
                print!("{}", out.human);
            }
            out.exit_code
        }
        Ok(None) => 0,
        Err(err) => {
            emit_error(&err, json_hint);
            err.exit_code()
        }
    }
}

fn emit_error(err: &IntentError, use_json: bool) {
    if use_json {
        eprintln!("{}", format_error_json(err));
    } else {
        eprintln!("error: {err}");
    }
}

fn subcommand_help(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "init" => "\
USAGE:
    intent init [--root DIR] [--namespace NAME] [--spec PATH ...]
                [--target ID --command PROG [--arg ARG ...]
                 --adapter cargo_test|junit_xml|vitest_json|unittest|intent_json|exit_status
                 [--cwd DIR] [--junit-path PATH] [--timeout-ms MS]
                 [--artifact PATH ...] [--bind SUBJECT=SYMBOL ...]]
",
        "status" => "\
USAGE:
    intent status [--root DIR] [--history] [--json]
",
        "select" => "\
USAGE:
    intent select --subject ID [--candidate ID ...] [--choose ID]
                  --by ACTOR [--kind human|agent] --reason TEXT
",
        "decision" => "\
USAGE:
    intent decision --id ID --subject ID [--question TEXT] [--option OPT ...]
                    [--status open|resolved|deferred] [--choice OPT]
                    [--human-required] [--non-blocking]
                    --by ACTOR [--kind human|agent] --reason TEXT
",
        "tests" => "\
USAGE:
    intent tests --subject ID [--subject ID ...] --target TARGET
                 --test PATH [--test PATH ...] [--helper PATH ...]
                 --case CASE [--case CASE ...] [--covers SPEC ...]
                 [--reconciliation FILE] --by ACTOR [--kind human|agent] --reason TEXT
",
        "review" => "\
USAGE:
    intent review --subject ID --target TARGET [--inspect]
                  [--verdict approved|changes_requested|human_decision_required
                   --by ACTOR [--kind human|agent] --summary TEXT
                   [--expectations TEXT] [--coverage TEXT]]
",
        "run" => "\
USAGE:
    intent run [--subject ID] [--target TARGET] [--by ACTOR] [--kind human|agent]
",
        "finding" => "\
USAGE:
    intent finding <open|resolve|defer|supersede|reopen> --id ID --subject ID
                   [--target TARGET] [--counterexample TEXT] [--commit OID] [--file PATH]
                   [--decision ID] [--successor ID]
                   [--resolution implementation_correction|intent_change]
                   [--non-blocking] --by ACTOR [--kind human|agent] --reason TEXT
",
        "claim" => "\
USAGE:
    intent claim --id ID --subject ID --method NAME --version VER
                 --symbol SYM --file PATH [--obligation OB ...] [--assumption TEXT ...]
                 --command PROG [--arg ARG ...] [--timeout-ms MS]
                 --by ACTOR [--kind human|agent]
",
        "ingest" => "\
USAGE:
    intent ingest --slug SLUG [--subject ID ...] [--target TARGET ...]
                  [--harness-root DIR] --by ACTOR [--kind human|agent]
",
        "accept" => "\
USAGE:
    intent accept [--commit REV] --by ACTOR [--kind human|agent] --reason TEXT
",
        "explore" => "\
USAGE:
    intent explore [--root DIR] [--port PORT] [--no-open]
                   [--editor PROG] [--editor-arg ARG ...]
",
        _ => return None,
    })
}

struct CommonTail {
    root: Option<PathBuf>,
    json: bool,
}

fn take_common(
    args: &mut Arguments,
    global_root: Option<PathBuf>,
    global_json: bool,
) -> Result<CommonTail> {
    let tail_root: Option<PathBuf> = args
        .opt_value_from_str("--root")
        .map_err(|e| IntentError::InvalidInput(e.to_string()))?;
    let tail_json = args.contains("--json");
    Ok(CommonTail {
        root: tail_root.or(global_root),
        json: global_json || tail_json,
    })
}

fn require_str(args: &mut Arguments, key: &'static str) -> Result<String> {
    args.opt_value_from_str(key)
        .map_err(|e| IntentError::InvalidInput(e.to_string()))?
        .ok_or_else(|| IntentError::InvalidInput(format!("Missing required flag {key}")))
}

fn opt_str(args: &mut Arguments, key: &'static str) -> Result<Option<String>> {
    args.opt_value_from_str(key)
        .map_err(|e| IntentError::InvalidInput(e.to_string()))
}

fn many_str(args: &mut Arguments, key: &'static str) -> Result<Vec<String>> {
    args.values_from_str(key)
        .map_err(|e| IntentError::InvalidInput(e.to_string()))
}

fn parse_kind(raw: Option<String>) -> Result<ContributorKind> {
    match raw.as_deref() {
        None | Some("human") => Ok(ContributorKind::Human),
        Some("agent") => Ok(ContributorKind::Agent),
        Some(other) => Err(IntentError::InvalidInput(format!(
            "Invalid --kind '{other}'; expected 'human' or 'agent'"
        ))),
    }
}

fn finish_args(args: Arguments) -> Result<()> {
    let rest = args.finish();
    if !rest.is_empty() {
        let joined = rest
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ");
        return Err(IntentError::InvalidInput(format!(
            "Unexpected argument(s): {joined}"
        )));
    }
    Ok(())
}

fn dispatch(
    cmd: &str,
    tail: Vec<OsString>,
    global_root: Option<PathBuf>,
    global_json: bool,
) -> Result<Option<(CommandOutput, bool)>> {
    let mut args = Arguments::from_vec(tail);
    if args.contains(["-h", "--help"]) {
        if let Some(help) = subcommand_help(cmd) {
            print!("{help}");
            return Ok(None);
        }
        return Err(IntentError::InvalidInput(format!("Unknown command '{cmd}'")));
    }

    let common = take_common(&mut args, global_root, global_json)?;

    let out = match cmd {
        "init" => {
            let namespace = opt_str(&mut args, "--namespace")?;
            let specs = many_str(&mut args, "--spec")?;
            let target = opt_str(&mut args, "--target")?;
            let command = opt_str(&mut args, "--command")?;
            let cmd_args = many_str(&mut args, "--arg")?;
            let adapter = opt_str(&mut args, "--adapter")?;
            let cwd = opt_str(&mut args, "--cwd")?;
            let junit_path = opt_str(&mut args, "--junit-path")?;
            let timeout_ms: Option<u64> = args
                .opt_value_from_str("--timeout-ms")
                .map_err(|e| IntentError::InvalidInput(e.to_string()))?;
            let artifacts = many_str(&mut args, "--artifact")?;
            let binds = many_str(&mut args, "--bind")?;
            finish_args(args)?;
            commands::cmd_init(InitArgs {
                root: common.root,
                namespace,
                specs,
                target,
                command,
                args: cmd_args,
                adapter,
                cwd,
                junit_path,
                timeout_ms,
                artifacts,
                binds,
            })?
        }
        "status" => {
            let history = args.contains("--history");
            finish_args(args)?;
            commands::cmd_status(StatusArgs {
                root: common.root,
                history,
            })?
        }
        "select" => {
            let subject = require_str(&mut args, "--subject")?;
            let candidates = many_str(&mut args, "--candidate")?;
            let choose = opt_str(&mut args, "--choose")?;
            let by = require_str(&mut args, "--by")?;
            let kind = parse_kind(opt_str(&mut args, "--kind")?)?;
            let reason = require_str(&mut args, "--reason")?;
            finish_args(args)?;
            commands::cmd_select(SelectArgs {
                root: common.root,
                subject,
                candidates,
                choose,
                by,
                kind,
                reason,
            })?
        }
        "decision" => {
            let id = require_str(&mut args, "--id")?;
            let subject = require_str(&mut args, "--subject")?;
            let question = opt_str(&mut args, "--question")?;
            let options = many_str(&mut args, "--option")?;
            let status = match opt_str(&mut args, "--status")? {
                None => None,
                Some(s) => Some(match s.as_str() {
                    "open" => DecisionStatus::Open,
                    "resolved" => DecisionStatus::Resolved,
                    "deferred" => DecisionStatus::Deferred,
                    other => {
                        return Err(IntentError::InvalidInput(format!(
                            "Invalid --status '{other}'; expected open, resolved, or deferred"
                        )));
                    }
                }),
            };
            let choice = opt_str(&mut args, "--choice")?;
            let human_required = args.contains("--human-required");
            let non_blocking = args.contains("--non-blocking");
            let by = require_str(&mut args, "--by")?;
            let kind = parse_kind(opt_str(&mut args, "--kind")?)?;
            let reason = require_str(&mut args, "--reason")?;
            finish_args(args)?;
            commands::cmd_decision(DecisionArgs {
                root: common.root,
                id,
                subject,
                question,
                options,
                status,
                choice,
                human_required,
                non_blocking,
                by,
                kind,
                reason,
            })?
        }
        "tests" => {
            let subjects = many_str(&mut args, "--subject")?;
            let target = require_str(&mut args, "--target")?;
            let tests = many_str(&mut args, "--test")?;
            let helpers = many_str(&mut args, "--helper")?;
            let cases = many_str(&mut args, "--case")?;
            let covers = many_str(&mut args, "--covers")?;
            let reconciliation: Option<PathBuf> = args
                .opt_value_from_str("--reconciliation")
                .map_err(|e| IntentError::InvalidInput(e.to_string()))?;
            let by = require_str(&mut args, "--by")?;
            let kind = parse_kind(opt_str(&mut args, "--kind")?)?;
            let reason = require_str(&mut args, "--reason")?;
            finish_args(args)?;
            commands::cmd_tests(TestsArgs {
                root: common.root,
                subjects,
                target,
                tests,
                helpers,
                cases,
                covers,
                reconciliation,
                by,
                kind,
                reason,
            })?
        }
        "review" => {
            let subject = require_str(&mut args, "--subject")?;
            let target = require_str(&mut args, "--target")?;
            let inspect = args.contains("--inspect");
            let verdict = match opt_str(&mut args, "--verdict")? {
                None => None,
                Some(v) => Some(match v.as_str() {
                    "approved" => Verdict::Approved,
                    "changes_requested" => Verdict::ChangesRequested,
                    "human_decision_required" => Verdict::HumanDecisionRequired,
                    other => {
                        return Err(IntentError::InvalidInput(format!(
                            "Invalid --verdict '{other}'; expected approved, changes_requested, or human_decision_required"
                        )));
                    }
                }),
            };
            let by = opt_str(&mut args, "--by")?;
            let kind = parse_kind(opt_str(&mut args, "--kind")?)?;
            let summary = opt_str(&mut args, "--summary")?;
            let expectations = opt_str(&mut args, "--expectations")?;
            let coverage = opt_str(&mut args, "--coverage")?;
            finish_args(args)?;
            commands::cmd_review(ReviewArgs {
                root: common.root,
                subject,
                target,
                inspect,
                verdict,
                by,
                kind,
                summary,
                expectations,
                coverage,
            })?
        }
        "run" => {
            let subject = opt_str(&mut args, "--subject")?;
            let target = opt_str(&mut args, "--target")?;
            let by = opt_str(&mut args, "--by")?;
            let kind = parse_kind(opt_str(&mut args, "--kind")?)?;
            finish_args(args)?;
            commands::cmd_run(RunArgs {
                root: common.root,
                subject,
                target,
                by,
                kind,
            })?
        }
        "finding" => {
            let action_str: String = args
                .opt_free_from_str()
                .map_err(|e| IntentError::InvalidInput(e.to_string()))?
                .ok_or_else(|| {
                    IntentError::InvalidInput(
                        "Missing finding action (open|resolve|defer|supersede|reopen)".into(),
                    )
                })?;
            let action = match action_str.as_str() {
                "open" => FindingAction::Open,
                "resolve" => FindingAction::Resolve,
                "defer" => FindingAction::Defer,
                "supersede" => FindingAction::Supersede,
                "reopen" => FindingAction::Reopen,
                other => {
                    return Err(IntentError::InvalidInput(format!(
                        "Unknown finding action '{other}'; expected open, resolve, defer, supersede, or reopen"
                    )));
                }
            };
            let id = require_str(&mut args, "--id")?;
            let subject = require_str(&mut args, "--subject")?;
            let target = opt_str(&mut args, "--target")?;
            let counterexample = opt_str(&mut args, "--counterexample")?;
            let commit = opt_str(&mut args, "--commit")?;
            let file = opt_str(&mut args, "--file")?;
            let decision = opt_str(&mut args, "--decision")?;
            let successor = opt_str(&mut args, "--successor")?;
            let resolution = match opt_str(&mut args, "--resolution")? {
                None => None,
                Some(r) => Some(match r.as_str() {
                    "implementation_correction" => ResolutionKind::ImplementationCorrection,
                    "intent_change" => ResolutionKind::IntentChange,
                    other => {
                        return Err(IntentError::InvalidInput(format!(
                            "Invalid --resolution '{other}'; expected implementation_correction or intent_change"
                        )));
                    }
                }),
            };
            let non_blocking = args.contains("--non-blocking");
            let by = require_str(&mut args, "--by")?;
            let kind = parse_kind(opt_str(&mut args, "--kind")?)?;
            let reason = require_str(&mut args, "--reason")?;
            finish_args(args)?;
            commands::cmd_finding(FindingArgs {
                root: common.root,
                action,
                id,
                subject,
                target,
                counterexample,
                commit,
                file,
                decision,
                successor,
                resolution,
                non_blocking,
                by,
                kind,
                reason,
            })?
        }
        "claim" => {
            let id = require_str(&mut args, "--id")?;
            let subject = require_str(&mut args, "--subject")?;
            let method = require_str(&mut args, "--method")?;
            let version = require_str(&mut args, "--version")?;
            let symbol = require_str(&mut args, "--symbol")?;
            let file = require_str(&mut args, "--file")?;
            let obligations = many_str(&mut args, "--obligation")?;
            let assumptions = many_str(&mut args, "--assumption")?;
            let command = require_str(&mut args, "--command")?;
            let cmd_args = many_str(&mut args, "--arg")?;
            let timeout_ms: Option<u64> = args
                .opt_value_from_str("--timeout-ms")
                .map_err(|e| IntentError::InvalidInput(e.to_string()))?;
            let by = require_str(&mut args, "--by")?;
            let kind = parse_kind(opt_str(&mut args, "--kind")?)?;
            finish_args(args)?;
            commands::cmd_claim(ClaimArgs {
                root: common.root,
                id,
                subject,
                method,
                version,
                symbol,
                file,
                obligations,
                assumptions,
                command,
                args: cmd_args,
                timeout_ms,
                by,
                kind,
            })?
        }
        "ingest" => {
            let slug = require_str(&mut args, "--slug")?;
            let subjects = many_str(&mut args, "--subject")?;
            let targets = many_str(&mut args, "--target")?;
            let harness_root: Option<PathBuf> = args
                .opt_value_from_str("--harness-root")
                .map_err(|e| IntentError::InvalidInput(e.to_string()))?;
            let by = require_str(&mut args, "--by")?;
            let kind = parse_kind(opt_str(&mut args, "--kind")?)?;
            finish_args(args)?;
            commands::cmd_ingest(IngestArgs {
                root: common.root,
                slug,
                subjects,
                targets,
                harness_root,
                by,
                kind,
            })?
        }
        "accept" => {
            let commit = opt_str(&mut args, "--commit")?.unwrap_or_else(|| "HEAD".to_string());
            let by = require_str(&mut args, "--by")?;
            let kind = parse_kind(opt_str(&mut args, "--kind")?)?;
            let reason = require_str(&mut args, "--reason")?;
            finish_args(args)?;
            commands::cmd_accept(AcceptArgs {
                root: common.root,
                commit,
                by,
                kind,
                reason,
            })?
        }
        "explore" => {
            let port: u16 = args
                .opt_value_from_str("--port")
                .map_err(|e| IntentError::InvalidInput(e.to_string()))?
                .unwrap_or(0);
            let no_open = args.contains("--no-open");
            let editor = opt_str(&mut args, "--editor")?;
            let editor_args = many_str(&mut args, "--editor-arg")?;
            finish_args(args)?;
            commands::cmd_explore(ExploreArgs {
                root: common.root,
                options: ExplorerOptions {
                    port,
                    no_open,
                    editor,
                    editor_args,
                },
            })?
        }
        other => {
            return Err(IntentError::InvalidInput(format!(
                "Unknown command '{other}'. Run `intent --help` for usage."
            )));
        }
    };

    Ok(Some((out, common.json)))
}
