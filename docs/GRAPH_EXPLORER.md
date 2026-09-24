# Local graph explorer

```sh
bin/intent explore --root /path/to/project
```

The command builds a current candidate graph from the selected Allium project and
target manifest, serves it on `127.0.0.1` using an available port, and opens your
default browser. Select a spec to trace its authored source, semantic neighbors,
target bindings, mapped check IDs, and declared target files. Expand a mapped
check to inspect its reviewed obligations and any native case IDs. Select a
target binding to reveal its files. Click a source or target file to open it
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
ID names reviewed obligations; it does not identify a particular test file
unless the manifest supplies that link. The runner entry file is marked when it
appears explicitly in the target command. No tests run when you browse.

File opening requires a click from the local page. The server binds only to
loopback, checks same-origin requests and an unguessable session token, and
opens only graph source or declared target files still inside the workspace.
It does not serve file contents to the browser beyond the selected Allium
excerpt already present in the graph view.
