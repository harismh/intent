# Historical Python conformance sources

These files are retained for the frozen migration and rebuild reports. They are
not the maintained harness test suite. Run the current Rust tests with
`cargo test --locked --manifest-path native/Cargo.toml`.

The Rust integration tests under `native/tests/` use Rust controllers and
fixtures. Python and JavaScript files inside target projects still test those
implementations in their own languages. The historical runners in this
directory preserve the original test bodies and case identities for comparison;
their old CLI expectations predate the current command surface.
