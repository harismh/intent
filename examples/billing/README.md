# Billing workspace

Start at [the specification map](specs/README.md), then follow the context that owns the behavior.
[Project identities](project.json) and [reviewed target mappings](targets.json) bind the same
Allium declarations to independent Python and JavaScript implementations.

From the repository root:

```sh
bin/intent advanced discover --root examples/billing
bin/intent advanced workspace-view --root examples/billing --by context
bin/intent advanced workspace-graph --root examples/billing --output /tmp/billing-workspace.json
```

The map, folder names and ADRs aid navigation. Behavior lives in Allium; Git adoption records
accepted revisions. Test evidence and Allium loop convergence remain separate observations.
