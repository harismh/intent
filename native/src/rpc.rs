//! Test-only transport for executing the native public boundary from frozen tests.
use crate::util::*;
use serde_json::{json, Value};
use std::io::Write;

pub fn dispatch(request: &Value) -> Result<Value> {
    require(
        request.is_object()
            && request["module"].is_string()
            && request["function"].is_string()
            && request["args"].is_array()
            && request["kwargs"].is_object()
            && strings(&request["callbacks"], false),
        "Invalid native RPC request",
        "invalid_input",
    )?;
    set_callbacks(&request["callbacks"]);
    let args = a(&request["args"]);
    let kwargs = &request["kwargs"];
    if request["module"] == "__main__" && request["function"] == "main" {
        let argv = argument(args, kwargs, 0, "argv", json!([]));
        require(
            argv.is_array() && a(&argv).iter().all(Value::is_string),
            "Expected CLI argument strings",
            "invalid_input",
        )?;
        let argv = a(&argv).iter().map(|v| s(v).to_owned()).collect::<Vec<_>>();
        let (code, stdout, stderr) = crate::cli::execute(&argv);
        return Ok(json!({"ok":true,"result":code,"stdout":stdout,"stderr":stderr}));
    }
    let arg = |index, key, default| argument(args, kwargs, index, key, default);
    let mut updates = Value::Null;
    let value = match (s(&request["module"]), s(&request["function"])) {
        ("allium", "documents") => {
            json!(crate::allium::documents(s(&arg(0, "output", Value::Null)))?)
        }
        ("allium", "normalize_ast") => {
            let supplied = arg(1, "spans", Value::Null);
            let mut spans = supplied.as_object().cloned().unwrap_or_default();
            let value = crate::allium::normalize_ast(
                &arg(0, "value", Value::Null),
                &mut spans,
                s(&arg(2, "pointer", json!(""))),
            );
            if !supplied.is_null() {
                updates = if kwargs.get("spans").is_some() {
                    json!({"kwargs":{"spans":spans}})
                } else {
                    json!({"args":{"1":spans}})
                };
            }
            value
        }
        ("allium", "tool") => {
            let binary = optional_path(&arg(0, "binary", Value::Null))?;
            let (path, metadata) = crate::allium::tool(binary.as_deref())?;
            json!([path, metadata])
        }
        ("allium", "lower") => {
            let binary = optional_path(&arg(1, "binary", Value::Null))?;
            let commit = arg(2, "source_commit", Value::Null);
            crate::allium::lower_with_commit(
                &path_arg(&arg(0, "project", Value::Null))?,
                binary.as_deref(),
                commit.as_str(),
            )?
        }
        ("allium", "lower_commit") => {
            let binary = optional_path(&arg(3, "binary", Value::Null))?;
            crate::allium::lower_commit(
                &path_arg(&arg(0, "repository", Value::Null))?,
                s(&arg(1, "revision", Value::Null)),
                s(&arg(2, "project", Value::Null)),
                binary.as_deref(),
            )?
        }
        ("allium", "run") => {
            let binary = path_arg(&arg(0, "binary", Value::Null))?;
            let command = args
                .iter()
                .skip(1)
                .map(|v| s(v).to_string())
                .collect::<Vec<_>>();
            let cwd = optional_path(&arg(usize::MAX, "cwd", Value::Null))?;
            let result = crate::allium::run(&binary, &command, cwd.as_deref())?;
            let mut argv = vec![binary.to_string_lossy().into_owned()];
            argv.extend(command);
            result.value(&argv, false)
        }
        ("graph", "digest") => json!(digest(&argument(args, kwargs, 0, "value", Value::Null))),
        ("frontend", "validate") => {
            let module = argument(args, kwargs, 0, "module", Value::Null);
            crate::frontend::validate(&module)?;
            module
        }
        ("frontend", "to_linked") => {
            crate::frontend::to_linked(&argument(args, kwargs, 0, "module", Value::Null))?
        }
        ("catalog", "read_json") => {
            read_json(&path_arg(&argument(args, kwargs, 0, "path", Value::Null))?)?
        }
        ("service", "write_json") => {
            write_json(
                &path_arg(&argument(args, kwargs, 0, "path", Value::Null))?,
                &argument(args, kwargs, 1, "value", Value::Null),
            )?;
            Value::Null
        }
        ("verification", function) => crate::verification::rpc(function, args, kwargs)?,
        ("service", function) => crate::service::rpc(function, args, kwargs)?,
        ("workspace", function) => crate::workspace::rpc(function, args, kwargs)?,
        ("retrieval", function) => crate::retrieval::rpc(function, args, kwargs)?,
        ("context_graph", function) => crate::context_graph::rpc(function, args, kwargs)?,
        ("registry", function) => crate::registry::rpc(function, args, kwargs)?,
        ("git_registry", function) => crate::git_registry::rpc(function, args, kwargs)?,
        ("workflow", function) => crate::workflow::rpc(function, args, kwargs)?,
        ("__main__", "analyze") => crate::service::rpc("analyze", args, kwargs)?,
        _ => {
            return Err(IntentError::new(
                "not_implemented",
                format!(
                    "Native {}.{} is not implemented yet",
                    s(&request["module"]),
                    s(&request["function"])
                ),
            ))
        }
    };
    let mut response = json!({"ok":true,"result":value});
    if !updates.is_null() {
        response["updates"] = updates;
    }
    Ok(response)
}
pub fn serve() -> Result<()> {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    let response = match parse_json(&line).and_then(|r| dispatch(&r)) {
        Ok(value) => value,
        Err(error) => json!({"ok":false,"error":error.detail}),
    };
    println!("{}", canonical(&response));
    std::io::stdout().flush()?;
    Ok(())
}
