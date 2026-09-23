# Retained evidence

This directory holds trial observations and frozen conformance inputs. Its
reports describe the behavior and command surface at the time they were run;
they are not current setup instructions. For today's workflow, use the
[user guide](../USER_GUIDE.md) and `bin/intent --help`.

The supported product is the Rust harness and the Allium-first authoring loop.
Historical `demo/`, `demo-v0.7/` and `rust-migration/demo-native-final/`
records document older isolated trials; there is no current `intent demo`
command. In particular, the `demo/` and `demo-v0.7/` bytes are pinned by
[frozen work-execution test design](work-execution/frozen-test-design-v2.json).
Changing or deleting them would invalidate that retained evidence.

Use fresh output paths outside this tree, such as a directory from `mktemp -d`,
for everyday verification, graph, context, and agent-loop runs. Add a report
here only when it is a reviewed, named evidence set with a short index, exact
inputs, observed result, and the tests or decision that need it. Retain the
original raw bytes when a frozen manifest or provenance receipt pins them;
otherwise summarize reproducible observations in Markdown and keep bulky
disposable output out of Git. Some historical records contain old command
spellings or machine-local paths; their hashes are preserved as evidence.
