# Agent Host Integration Hooks

Agent hosts (Antigravity, Claude Code, Codex) execute the pinned JUXT Allium loop
(`vendor/allium/` pinned by `allium-workflow.lock.json`) and emit artifacts under
`.allium-loop/`:

- `.allium-loop/<slug>.json` — loop ledger (`goal`, `mode`, `open_questions`, `generated_test_hashes`, `last_results`)
- `.allium-loop/<slug>.witness.json` — independent witness verdict (`PASS` | `FAIL` | `INCONCLUSIVE`) and `checks`
- `.allium-loop/<slug>.trace.jsonl` — per-tick trace entries (optional)

## Post-Loop Ingestion Hook

Run `integrations/agent-hooks/post-allium-loop.sh` after the Allium loop finishes
to verify the vendored workflow lock, check ledger/trace/witness consistency,
persist a `LoopReceipt` record into `intent-records/`, and emit the updated
`WorkspaceAssessment` JSON (`intent status --json`):

```sh
integrations/agent-hooks/post-allium-loop.sh \
  --root /path/to/workspace \
  --slug billing-check \
  --by allium-loop \
  --kind agent
```

Exit codes match the `intent` CLI contract:

- `0`: witness passed (`WitnessPass`) and receipt published.
- `1`: witness or consistency check blocked (`Blocked`) — `LoopReceipt` is still retained with its `blockers`.
- `2`: invalid arguments, missing artifacts, or workflow lock mismatch.

## Host Configuration Examples

### Claude Code / Codex Hook

Register a post-tool or stop hook invoking `post-allium-loop.sh` whenever `.allium-loop/*.witness.json` is updated:

```json
{
  "hooks": {
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "if ls .allium-loop/*.witness.json >/dev/null 2>&1; then integrations/agent-hooks/post-allium-loop.sh --root .; fi"
          }
        ]
      }
    ]
  }
}
```

### Antigravity / Direct CLI Workflow

Agents query current readiness and blockers via canonical RFC 8785 JSON before acting:

```sh
bin/intent status --root . --json
bin/intent ingest --root . --slug my-slice --by antigravity --kind agent --json
```
