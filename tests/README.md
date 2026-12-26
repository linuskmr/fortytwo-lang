# Tests

`cargo test` runs the unit tests in `src/` and the FTL program tests in this folder.

## FTL program tests

[`examples.rs`](examples.rs) turns every `.ftl` file in `examples/` into a test per backend, named after the file,
with the backend as its kind:

```
test [c]    /…/examples/exit_code_arithmetic.ftl ... ok
test [llvm] /…/examples/exit_code_arithmetic.ftl ... ok
```

`cargo test` tests both backends: it turns on the `llvm` feature, through the dev-dependency on fortytwolang itself in
`Cargo.toml`, so it needs the LLVM 21 development files. `cargo build` does not.

Run a single program with `cargo test --test examples -- <name>`. The filter also matches the backend: `-- llvm` runs
only the LLVM tests. A new `.ftl` file in `examples/` becomes a test with no further registration.

For each program, the runner:

1. Reads the expected result from the program's `#@` directives.
2. Copies the program to `target/tmp/examples/<name>/<backend>/`, so build output stays out of `examples/` and tests
   run in parallel.
3. Runs `fortytwolang run --backend <backend>` on the copy and compares exit code, stdout and stderr with the
   directives.

## Directives

Directives are comments of the form `#@expect:<key>=<value>`, usually at the top of the program:

```
#@expect:exit-code=42
#@expect:stdout=Hello
#@expect:stdout=World
```

| Directive                       | Meaning                                                                                    |
|---------------------------------|--------------------------------------------------------------------------------------------|
| `#@expect:exit-code=<n>`        | The program compiles, runs and exits with `<n>`. Defaults to `0`.                          |
| `#@expect:stdout=<line>`        | One line of the expected stdout, in order. Without any, stdout is not checked.             |
| `#@expect:compile-error=<s>`    | Compilation fails and stderr contains `<s>`. Cannot be combined with the directives above. |

Everything after the first `=` is the value, taken verbatim (no spaces are trimmed), so a stdout line can start with
spaces or contain `=`.

An unknown directive fails the test, so a typo cannot silently disable a check.
