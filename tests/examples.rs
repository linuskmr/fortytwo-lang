//! Runs every `.ftl` program in `examples/` through the compiler binary as its own test, once for each backend in
//! [`BACKENDS`].
//!
//! The expected result is given by directive comments (`#@expect:<key>=<value>`), see `tests/README.md`.
//!
//! Run a single program with `cargo test --test examples -- <name>`, e.g. `cargo test --test examples -- strings`.
//! The backend is the test's kind, e.g. `[llvm]`, which the filter matches as well: `-- llvm` runs the tests of the
//! LLVM backend.

use std::{
	fs,
	path::{Path, PathBuf},
	process::Command,
	str::FromStr,
};

use libtest_mimic::{Arguments, Failed, Trial};

fn main() {
	let args = Arguments::from_args();
	let trials = discover_programs()
		.into_iter()
		.flat_map(|path| {
			BACKENDS.iter().map(move |&backend| {
				let name = path.to_string_lossy().into_owned();
				let path = path.clone();
				Trial::test(name, move || run_program(&path, backend)).with_kind(backend)
			})
		})
		.collect();
	libtest_mimic::run(&args, trials).exit();
}

fn discover_programs() -> Vec<PathBuf> {
	let root = Path::new(env!("CARGO_MANIFEST_DIR"));
	let mut programs = Vec::new();
	for entry in fs::read_dir(root.join("examples/")).expect("reading program directory") {
		let path = entry.expect("reading directory entry").path();
		if path.extension().is_some_and(|ext| ext == "ftl") {
			programs.push(path);
		}
	}
	programs.sort();
	programs
}

/// The backends that every program is compiled with, as the values of `fortytwolang run --backend`. The LLVM backend
/// is only there if fortytwolang is built with the `llvm` feature. `cargo test` turns it on, through the
/// dev-dependency on fortytwolang itself in `Cargo.toml`.
#[cfg(feature = "llvm")]
const BACKENDS: &[&str] = &["c", "llvm"];
#[cfg(not(feature = "llvm"))]
const BACKENDS: &[&str] = &["c"];

/// Prefix of a directive comment, e.g. `#@expect:exit-code=42`.
const DIRECTIVE_PREFIX: &str = "#@";

/// What a program is expected to do, parsed from its directive comments.
#[derive(Debug, Default)]
struct Expectation {
	/// `#@expect:exit-code=<n>`
	exit_code: Option<i32>,
	/// `#@expect:stdout=<line>`, once per line
	stdout: Option<String>,
	/// `#@expect:compile-error=<text>`
	compile_error: Option<String>,
}

impl FromStr for Expectation {
	type Err = Failed;

	fn from_str(source: &str) -> Result<Self, Self::Err> {
		let mut expectation = Expectation::default();
		for (index, line) in source.lines().enumerate() {
			let Some(directive) = line.trim_start().strip_prefix(DIRECTIVE_PREFIX) else {
				continue;
			};
			let line_number = index + 1;
			let directive = directive.strip_prefix("expect:").ok_or_else(|| {
				format!("line {}: directive `{}` does not start with `#@expect:`", line_number, line.trim())
			})?;
			// Everything after the first `=` is the value, verbatim, so that stdout lines can start with spaces
			let (key, value) = directive
				.split_once('=')
				.ok_or_else(|| format!("line {}: directive `{}` has no `=<value>`", line_number, line.trim()))?;
			match key {
				"exit-code" => {
					let code = value
						.trim()
						.parse()
						.map_err(|err| format!("line {}: invalid exit code: {}", line_number, err))?;
					expectation.exit_code = Some(code);
				},
				"stdout" => {
					let stdout = expectation.stdout.get_or_insert_with(String::new);
					stdout.push_str(value);
					stdout.push('\n');
				},
				"compile-error" => expectation.compile_error = Some(value.trim().to_string()),
				unknown => return Err(format!("line {}: unknown directive `#@expect:{}`", line_number, unknown).into()),
			}
		}
		if expectation.compile_error.is_some() && (expectation.exit_code.is_some() || expectation.stdout.is_some()) {
			return Err("`#@expect:compile-error` cannot be combined with `#@expect:exit-code` or `#@expect:stdout`".into());
		}
		Ok(expectation)
	}
}

/// Compiles and runs the program at `source_path` with the `backend` and checks the result against its directives.
fn run_program(source_path: &Path, backend: &str) -> Result<(), Failed> {
	let source = fs::read_to_string(source_path).map_err(|err| format!("reading {:?}: {}", source_path, err))?;
	let expectation: Expectation = source.parse()?;

	// The compiler writes the executable next to the source, so work on a copy in a directory of its own. This keeps
	// `examples/` clean and lets tests run in parallel, also those of the same program with different backends.
	let file_name = source_path.file_name().unwrap();
	let work_dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
		.join("examples")
		.join(source_path.file_stem().unwrap())
		.join(backend);
	fs::create_dir_all(&work_dir).map_err(|err| format!("creating {:?}: {}", work_dir, err))?;
	let program_path = work_dir.join(file_name);
	fs::write(&program_path, &source).map_err(|err| format!("writing {:?}: {}", program_path, err))?;

	let output = Command::new(env!("CARGO_BIN_EXE_fortytwolang"))
		.arg("run")
		.args(["--backend", backend])
		.arg(&program_path)
		.output()
		.map_err(|err| format!("launching fortytwolang: {}", err))?;
	let stdout = String::from_utf8_lossy(&output.stdout);
	let stderr = String::from_utf8_lossy(&output.stderr);
	let report = |problem: String| -> Failed {
		let exit_code = output.status.code();
		format!("{}\n--- exit code: {:?}\n--- stdout:\n{}\n--- stderr:\n{}", problem, exit_code, stdout, stderr).into()
	};

	if let Some(expected_error) = &expectation.compile_error {
		if output.status.success() {
			return Err(report(format!("expected compilation to fail with `{}`, but it succeeded", expected_error)));
		}
		if !stderr.contains(expected_error.as_str()) {
			return Err(report(format!("expected stderr to contain `{}`", expected_error)));
		}
		return Ok(());
	}

	let expected_exit_code = expectation.exit_code.unwrap_or(0);
	if output.status.code() != Some(expected_exit_code) {
		return Err(report(format!("expected exit code {}", expected_exit_code)));
	}
	if let Some(expected_stdout) = &expectation.stdout {
		if stdout != *expected_stdout {
			return Err(report(format!("expected stdout:\n{}", expected_stdout)));
		}
	}
	Ok(())
}
