import argparse
import json
import sys
from pathlib import Path
from .syntax import IntentError, parse
from .graph import link, impact
from .runtime import load_manifest
from .service import verify, analyze, plan, write_json, load_evidence


def main(argv=None):
    parser = argparse.ArgumentParser(description="Intent 0.1 semantic linker and conformance prototype")
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("parse", "link", "verify", "check", "plan"):
        command = commands.add_parser(name)
        command.add_argument("files", nargs="+")
        command.add_argument("--output", required=name == "verify")
        if name in ("verify", "check", "plan"):
            command.add_argument("--manifest", required=True)
        if name in ("check", "plan"):
            command.add_argument("--evidence")
    difference = commands.add_parser("impact")
    difference.add_argument("--before", required=True)
    difference.add_argument("--after", required=True)
    difference.add_argument("--output")
    demonstration = commands.add_parser("demo")
    demonstration.add_argument("--output", default="reports/demo")
    args = parser.parse_args(argv)
    code = 0
    try:
        protected = set()
        if args.command == "parse":
            result = {"documents": [parse(path) for path in args.files]}
            protected.update(str(Path(path).resolve()) for path in args.files)
        elif args.command == "impact":
            protected.update(str(Path(path).resolve()) for path in (args.before, args.after))
            with open(args.before) as stream:
                before = json.load(stream)
            with open(args.after) as stream:
                after = json.load(stream)
            result = impact(before, after)
        elif args.command == "demo":
            from .demo import run_demo
            result = run_demo(args.output)
        else:
            graph = link(args.files)
            protected.update(graph["documents"])
            if args.command == "link":
                result = graph
            else:
                targets = load_manifest(args.manifest, graph)
                protected.add(str(Path(args.manifest).resolve()))
                for target in targets:
                    protected.update(str((Path(target["cwd"]) / name).resolve()) for name in target["artifacts"])
                if getattr(args, "evidence", None):
                    protected.add(str(Path(args.evidence).resolve()))
                if args.command == "verify":
                    result = verify(graph, targets)
                    code = int(any(r["outcome"] != "passing-examples" for r in result["records"]))
                else:
                    result = analyze(graph, targets, load_evidence(args.evidence))
                    if args.command == "plan":
                        result = plan(result)
        if args.command != "demo" and args.output:
            if str(Path(args.output).resolve()) in protected:
                raise IntentError("invalid_input", "Output would overwrite an input document, manifest, artifact, or evidence file")
            write_json(args.output, result)
            print(json.dumps({"output": str(args.output), "summary": result.get("summary"), "exit_code": code}, indent=2))
        else:
            print(json.dumps(result, indent=2))
        return code
    except IntentError as exc:
        print(json.dumps({"error": exc.detail}, indent=2), file=sys.stderr)
        return 2
    except (OSError, ValueError) as exc:
        print(json.dumps({"error": {"code": "invalid_input", "message": str(exc)}}, indent=2), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
