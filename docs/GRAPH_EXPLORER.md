# Local graph explorer

```sh
bin/intent explore --root /path/to/project
```

The command builds a current candidate graph from the selected Allium project and
target manifest, serves it on `127.0.0.1` using an available port, and opens your
default browser. Select a spec to trace its authored source, semantic neighbors,
target bindings, mapped check IDs, and declared target files. A version 4 target
manifest can declare exact implementation and test locations for each binding
or check; these appear as direct links. Expand a mapped check to inspect its
reviewed obligations, any native case IDs, and its declared test locations.
Click a source or target file to open it
with the operating system's default app. If your IDE is the default app for
that file type, it opens there.

For an explicit editor with line navigation, pass a command template:

```sh
bin/intent explore --root /path/to/project --editor code \
  --editor-arg=--goto --editor-arg='{file}:{line}'
```

`--no-open` leaves the browser closed while the loopback server runs. `--port N`
selects a port; the default `0` chooses an available one. Stop the server with
Ctrl-C. The graph is a snapshot taken when the command starts; restart after
editing specs or target configuration.

The view projects existing `intent-context-graph/2` relationships and target
metadata. It adds no behavioral language or semantic judgment. A target binding
is a declared symbol, and its files are shared target artifacts. A mapped check
ID names reviewed obligations; it identifies a particular test location only
when `artifact_links` supplies that link. The runner entry file is marked when it
appears explicitly in the target command. No tests run when you browse.

Allium `propagate` reports generated test paths and hashes, but not the exact
code or test location for each obligation. After reviewing the actual tests,
declare navigation links in `targets.json` using `intent-targets/4`:

```json
"artifact_links": [
  {"role":"implementation","intent_id":"billing.issue","path":"implementations/python/python_app.py","line":18},
  {"role":"test","intent_id":"billing.issue","check_id":"billing.issue","path":"implementations/python/python_tests.py","line":29}
]
```

Each path must already appear in that target's `artifacts`. The manifest and
file bytes enter the target fingerprint; a captured review baseline retains
the scoped links. A link is an explicit navigation declaration to inspect
during test review, not proof that the test is adequate. When no link is
declared, the explorer offers the target files
without guessing a location.

File opening requires a click from the local page. The server binds only to
loopback, checks same-origin requests and an unguessable session token, and
opens only graph source or declared target files still inside the workspace.
It does not serve file contents to the browser beyond the selected Allium
excerpt already present in the graph view.
