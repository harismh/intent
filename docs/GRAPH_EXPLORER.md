# Local graph explorer

```sh
bin/intent explore
```

The command builds a current candidate graph from the selected Allium project and
target manifest, serves it on `127.0.0.1` using an available port, and opens your
default browser. Select a spec to trace its authored source, semantic neighbors,
target bindings, mapped check IDs, and declared target files. A version 4 target
manifest can declare exact implementation and test locations for each binding
or check; these appear as direct links. Expand a mapped check to inspect its
mapped obligations, any native case IDs, and its declared test locations.
Click a source or target file to open it
with the operating system's default app. If your IDE is the default app for
that file type, it opens there.

For an explicit editor with line navigation, pass a command template:

```sh
bin/intent explore --editor code \
  --editor-arg=--goto --editor-arg='{file}:{line}'
```

`--no-open` leaves the browser closed while the loopback server runs. `--port N`
selects a port; the default `0` chooses an available one. Stop the server with
Ctrl-C. The graph is a snapshot taken when the command starts; restart after
editing specs or target configuration.

The view projects existing `intent-context-graph/2` relationships and target
metadata. It adds no behavioral language or semantic judgment. A target binding
is a declared symbol, and its files are shared target artifacts. A mapped check
ID names proposed obligation links; it identifies a particular test location only
when `artifact_links` supplies that link. The runner entry file is marked when it
appears explicitly in the target command. No tests run when you browse.

Allium `propagate` reports generated test paths and hashes, but not the exact
code or test location for each obligation. After reviewing the actual tests,
record navigation links through the CLI. Use the intent ID and mapped check ID
shown in the explorer, and workspace-relative paths already registered as
target artifacts:

```sh
bin/intent advanced link --root DIR --target TARGET --intent INTENT_ID \
  --role implementation --path CODE_FILE --line CODE_LINE
bin/intent advanced link --root DIR --target TARGET --intent INTENT_ID \
  --role test --check CHECK_ID --path TEST_FILE --line TEST_LINE
```

Run `intent tests` again after changing links so its new review baseline
captures the target declaration, then inspect it with `intent review`. To
remove a link, repeat its command with `--remove`. The CLI updates the target
manifest and checks that each path is a declared, existing artifact and the
line exists. The manifest and file bytes enter the target fingerprint; a
captured review baseline retains the scoped links. A link is an explicit
navigation declaration to inspect during test review, not proof that the test
is adequate. When no link is declared, the explorer offers the target files
without guessing a location.

File opening requires a click from the local page. The server binds only to
loopback, checks same-origin requests and an unguessable session token, and
opens only graph source or declared target files still inside the workspace.
It does not serve file contents to the browser beyond the selected Allium
excerpt already present in the graph view.

For workspaces with retained native records, the explorer uses the same support
assessment as `intent status`: obligation links, review state, observed outcome
and currentness are shown separately. Intent/assumption panels link authored
behaviors and outcomes to the retained rationale. The accepted workspace commit
is historical context; current passing tests do not imply a new adoption.
