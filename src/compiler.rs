//! Compiling FTL source code to an executable, and running it.

use std::{
	ffi::OsStr,
	fs::{self, File},
	io::{self, Write},
	os::unix::process::CommandExt,
	path::{Path, PathBuf},
	process,
	sync::Arc,
};

use anyhow::Context;
use crate::{
	ast,
	emitter::{self, Emitter},
	lexer::{self, Lexer},
	parser::Parser,
	semantic_analyzer::{SymbolTable, TypeChecker},
	source::Source,
	token::Token,
};

/// Compiles FTL source code to an executable and runs it, with the emitter as backend.
///
/// Compiling goes through these steps, each of which a backend can override:
/// 1. [`frontend`](Compiler::frontend): Turns FTL source code into a checked AST.
/// 2. [`compile_to_ir`](Compiler::compile_to_ir): The emitter generates the IR (intermediate representation: C code or
///    LLVM IR, with [`Emitter::FILE_EXTENSION`]) from the AST.
/// 3. [`build_obj_file`](Compiler::build_obj_file): Builds an object file from the IR.
/// 4. [`compile`](Compiler::compile): Links the object file to an executable.
///
/// [`run`](Compiler::run) compiles and then executes the executable. A backend could override it to run the program
/// with a JIT instead.
pub trait Compiler: Emitter {
	/// Reads the FTL file at `path` and runs lexer, parser and semantic analysis on it. Returns the AST nodes, which
	/// passed the semantic analysis and can be given to the emitter.
	fn frontend(path: &Path) -> anyhow::Result<Vec<ast::Node>> {
		let content = fs::read_to_string(path).context(format!("Reading FTL source file `{:?}`", path))?;

		let source = Arc::new(Source::new(path.to_str().unwrap().to_string(), content));
		let lexer = Lexer::new(source.iter());
		let tokens = lexer.collect::<Result<Vec<Token>, lexer::Error>>().context("Lexing error")?;

		let parser = Parser::new(tokens.into_iter());
		let ast_nodes = parser.collect::<Result<Vec<_>, _>>().context("Parser error")?;
		tracing::trace!("AST parsed: {:#?}", ast_nodes);

		let symbol_table = SymbolTable::global_symbol_scan(ast_nodes.iter()).context("Global symbol scan error")?;
		TypeChecker::type_check(symbol_table, ast_nodes.iter()).context("Type checking error")?;

		Ok(ast_nodes)
	}

	/// Generates the IR (intermediate representation, e.g. C code or LLVM IR) for the AST nodes and writes it to
	/// `ir_path`. With `debug`, the IR includes debug info.
	///
	/// The default writes the code of [`Emitter::codegen`].
	fn compile_to_ir(ast_nodes: Vec<ast::Node>, ir_path: &Path, debug: bool) -> anyhow::Result<()> {
		let ir_file =
			File::create(ir_path).context(format!("Creating .{} file `{:?}`", Self::FILE_EXTENSION, ir_path))?;
		Self::codegen(ast_nodes.into_iter(), Box::new(ir_file), debug)?;
		Ok(())
	}

	/// Builds an object file at `object_path` from the IR at `ir_path`, which
	/// [`compile_to_ir`](Compiler::compile_to_ir) wrote. The default fails, for emitters whose code cannot be compiled,
	/// like FTL.
	fn build_obj_file(_ir_path: &Path, _object_path: &Path) -> anyhow::Result<()> {
		anyhow::bail!("Code emitted as .{} cannot be compiled to an object file", Self::FILE_EXTENSION)
	}

	/// Compiles the FTL file at `path` to an executable next to it, and returns the executable's path.
	///
	/// The files generated on the way (IR, object file) go to a directory of their own in the temp
	/// dir. It is deleted after a successful compile, unless `debug` is set: then it is kept and its location printed,
	/// and the generated code includes debug info. It is also kept if a step fails, so that it can be inspected.
	fn compile(path: &Path, debug: bool) -> anyhow::Result<PathBuf> {
		let ast_nodes = Self::frontend(path)?;

		// The process id keeps parallel compilations of files with the same name apart
		let stem = path.file_stem().context("Source path has no file name")?.to_string_lossy();
		let work_dir = std::env::temp_dir().join(format!("fortytwolang-{}-{}", process::id(), stem));
		fs::create_dir_all(&work_dir).context(format!("Creating directory `{:?}`", work_dir))?;
		let ir_path = work_dir.join(format!("{}.{}", stem, Self::FILE_EXTENSION));
		let object_path = work_dir.join(format!("{}.o", stem));
		let executable_path = path.with_extension("");

		let result = Self::compile_to_ir(ast_nodes, &ir_path, debug)
			.and_then(|()| Self::build_obj_file(&ir_path, &object_path))
			.and_then(|()| invoke("cc", [object_path.as_os_str(), "-o".as_ref(), executable_path.as_os_str()]));

		if debug || result.is_err() {
			eprintln!("Generated files: {}", work_dir.display());
		} else {
			let _ = fs::remove_dir_all(&work_dir);
		}

		result.map(|()| executable_path)
	}

	/// Compiles the FTL file at `path` and runs the program. On success, this does not return: the program replaces
	/// this process, so the process exit code is the program's.
	fn run(path: &Path, debug: bool) -> anyhow::Result<()> {
		let executable = Self::compile(path, debug)?;

		// Prefix relative paths with `./` so that the executable is not looked up in `$PATH`. Joining an absolute path
		// onto `.` yields the absolute path unchanged.
		let executable = Path::new(".").join(executable);
		// `exec` replaces this process, so the program inherits stdin, stdout and stderr.
		let executing_err = process::Command::new(&executable).exec();
		Err(executing_err).context("Running executable")
	}
}

/// Runs the external `program` with the `args`. If it fails, its output is printed and an error returned.
fn invoke<'a>(program: &str, args: impl IntoIterator<Item = &'a OsStr>) -> anyhow::Result<()> {
	let output = process::Command::new(program).args(args).output().context(format!("Invoking `{}`", program))?;
	if !output.status.success() {
		io::stdout().write_all(&output.stdout).unwrap();
		io::stderr().write_all(&output.stderr).unwrap();
		anyhow::bail!("`{}` failed with {}", program, output.status);
	}
	Ok(())
}

/// Emits FTL source code, for formatting. FTL code cannot be compiled, so [`Compiler::compile`] and
/// [`Compiler::run`] fail.
impl Compiler for emitter::Ftl {}

/// Emits C code and compiles it with `cc`.
impl Compiler for emitter::C {
	fn build_obj_file(ir_path: &Path, object_path: &Path) -> anyhow::Result<()> {
		invoke("cc", [OsStr::new("-c"), ir_path.as_os_str(), "-o".as_ref(), object_path.as_os_str()])
	}
}

/// Emits LLVM IR and compiles it with `clang`.
#[cfg(feature = "llvm")]
impl Compiler for emitter::LlvmIr<'_> {
	fn build_obj_file(ir_path: &Path, object_path: &Path) -> anyhow::Result<()> {
		invoke("clang", [OsStr::new("-c"), ir_path.as_os_str(), "-o".as_ref(), object_path.as_os_str()])
	}
}
