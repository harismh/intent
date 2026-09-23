//! Direct current-application conformance from examples/billing/specs/shared/money.allium.
//! `currency: String` admits the empty string; amount retains its nonnegative constraint.
//! These permanent probes use current maintained Python and JavaScript implementations,
//! independently of the historical counterexample fixture used by workflow tests.
mod rebuild_support;
use rebuild_support::Fixture;
use serde_json::{json, Value};
use std::process::Command;

fn invoke(language: &str, currency: &str, amount: &str) -> std::process::Output {
    let app = Fixture::home().join(format!("examples/billing/implementations/{language}"));
    if language == "python" {
        Command::new("python3").args(["-I","-B","-c",
            "import importlib.util,json,sys; s=importlib.util.spec_from_file_location('billing_money',sys.argv[1]); m=importlib.util.module_from_spec(s); s.loader.exec_module(m); print(json.dumps(m.money(sys.argv[3],sys.argv[2]),ensure_ascii=False))"])
            .arg(app.join("python_app.py")).arg(currency).arg(amount).output().unwrap()
    } else {
        Command::new("node").args(["--input-type=module","-e",
            "const app = await import(process.argv[1]); console.log(JSON.stringify(app.money(process.argv[3], process.argv[2])));"])
            .arg(app.join("javascript_app.mjs")).arg(currency).arg(amount).output().unwrap()
    }
}

#[test]
fn both_maintained_money_implementations_accept_and_preserve_the_entire_string_currency_domain() {
    for language in ["python", "javascript"] {
        for currency in ["USD", "", "日本円🌏"] {
            let observed = invoke(language, currency, "1");
            assert!(
                observed.status.success(),
                "{language} rejected permitted currency {currency:?}: {}",
                String::from_utf8_lossy(&observed.stderr)
            );
            let value: Value = serde_json::from_slice(&observed.stdout)
                .expect("actual current application result");
            assert_eq!(
                value,
                json!({"amount":"1","currency":currency}),
                "{language} must preserve exact permitted currency bytes"
            );
        }
    }
}

#[test]
fn expanding_currency_coverage_does_not_weaken_the_nonnegative_amount_constraint() {
    for language in ["python", "javascript"] {
        let control = invoke(language, "USD", "0");
        assert!(
            control.status.success(),
            "{language} rejects valid zero amount"
        );
        let negative = invoke(language, "USD", "-1");
        assert!(
            !negative.status.success(),
            "{language} accepted a forbidden negative amount"
        );
    }
}
