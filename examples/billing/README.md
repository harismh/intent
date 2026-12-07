# Billing workspace

Start at [the specification map](specs/README.md), then follow the context that owns the behavior.
[intent.toml](intent.toml) declares the Allium entry specifications, durable subject aliases,
and independent `python` and `javascript` implementation targets.

From the repository root:

```sh
bin/intent status --root examples/billing
bin/intent status --root examples/billing --json
bin/intent explore --root examples/billing
```

The map, folder names, and [decisions](decisions/README.md) aid navigation. Behavior lives in
Allium (`specs/**/*.allium`); `intent-records/` retains atomic RFC 8785 JCS evidence; Git
adoption records accepted commits on `refs/heads/intent-accepted`.
