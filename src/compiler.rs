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

	/// Checks whether the executable for the FTL file at `path`, which is next to it, is up to date: whether it exists
	/// and the build key embedded in it is the one [`build_key`] computes for the source, this backend and
	/// `debug_build`. The check and its steps are logged as debug events.
	///
	/// `debug_build` is the `debug` of [`compile`](Compiler::compile). It is named differently because `tracing`'s
	/// macros cannot use a variable named `debug`: they import the function `tracing::field::debug`.
	#[tracing::instrument(level = "debug")]
	fn is_up_to_date(path: &Path, debug_build: bool) -> anyhow::Result<BuildCheck> {
		let executable_path = path.with_extension("");
		let key = build_key(path, Self::FILE_EXTENSION, debug_build)
			.context(format!("Reading FTL source file `{:?}`", path))?;
		tracing::debug!("Computed build key: {}", key);

		let up_to_date = get_embedded_build_key(&executable_path).as_ref() == Some(&key);
		tracing::debug!(up_to_date);
		Ok(BuildCheck { executable_path, key, up_to_date })
	}

	/// Compiles the FTL file at `path` to an executable next to it, and returns the executable's path.
	///
	/// The files generated on the way (IR, object file) go to a directory of their own in the temp
	/// dir. It is deleted after a successful compile, unless `debug` is set: then it is kept and its location printed,
	/// and the generated code includes debug info. It is also kept if a step fails, so that it can be inspected.
	///
	/// The executable contains a build key (see [`build_key`]) of the source and the compiler. If the executable
	/// already exists and its key matches, it is up to date and nothing is compiled. With `debug`, it is always
	/// compiled, so that the generated files are there to inspect.
	#[tracing::instrument(level = "debug")]
	fn compile(path: &Path, debug_build: bool) -> anyhow::Result<PathBuf> {
		let BuildCheck { executable_path, key, up_to_date } = Self::is_up_to_date(path, debug_build)?;
		match (up_to_date, debug_build) {
			(true, false) => {
				tracing::debug!("Not compiling");
				return Ok(executable_path);
			},
			(true, true) => tracing::debug!("Compiling anyway because of --debug"),
			(false, _) => tracing::debug!("Compiling"),
		}

		let ast_nodes = Self::frontend(path)?;

		// The process id keeps parallel compilations of files with the same name apart
		let stem = path.file_stem().context("Source path has no file name")?.to_string_lossy();
		let work_dir = std::env::temp_dir().join(format!("fortytwolang-{}-{}", process::id(), stem));
		fs::create_dir_all(&work_dir).context(format!("Creating directory `{:?}`", work_dir))?;
		let ir_path = work_dir.join(format!("{}.{}", stem, Self::FILE_EXTENSION));
		let object_path = work_dir.join(format!("{}.o", stem));
		let metadata_path = work_dir.join("ftl_metadata.c");

		let result = Self::compile_to_ir(ast_nodes, &ir_path, debug_build)
			.and_then(|()| Self::build_obj_file(&ir_path, &object_path))
			.and_then(|()| write_metadata_file(&metadata_path, &key))
			.and_then(|()| {
				let objects = [object_path.as_os_str(), metadata_path.as_os_str()];
				invoke("cc", objects.into_iter().chain(["-o".as_ref(), executable_path.as_os_str()]))
			});

		if debug_build || result.is_err() {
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

/// The section of the executable that holds the build key. Mach-O section names start with `__` and belong to a
/// segment, which the C attribute names as well.
#[cfg(target_vendor = "apple")]
const METADATA_SECTION: (&str, &str) = ("__ftl_metadata", "__DATA,__ftl_metadata");
#[cfg(not(target_vendor = "apple"))]
const METADATA_SECTION: (&str, &str) = (".ftl_metadata", ".ftl_metadata");

/// Starts the content of the [`METADATA_SECTION`], followed by the build key as [`BUILD_KEY_LEN`] hex digits. It
/// gives the version of this format, so that a future format is not misread.
const BUILD_KEY_PREFIX: &str = "FTL-BUILD-KEY-V2:";

/// The number of hex digits of a build key: a SHA-256 hash has 32 bytes.
const BUILD_KEY_LEN: usize = 64;

/// Computes the build key, as lowercase hex digits: a SHA-256 hash of everything an executable depends on. That is
/// the content of the FTL file at `path`, the backend (by its `ir_extension`), `debug_build`, and the compiler itself.
/// As the compiler's identity, the version and the size and modification time of its executable are used, so that
/// rebuilding the compiler invalidates all executables.
///
/// The FTL file is not read at once, but streamed into the hash in chunks.
///
/// `debug_build` is not named `debug`, because `tracing`'s macros cannot use a variable of that name: they import the
/// function `tracing::field::debug`.
#[tracing::instrument(level = "debug")]
fn build_key(path: &Path, ir_extension: &str, debug_build: bool) -> io::Result<String> {
	use sha2::{Digest, Sha256};

	/// Feeds what is written into the hasher, so that [`io::copy`] can stream a file into it.
	struct HashWriter(Sha256);
	impl Write for HashWriter {
		fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
			self.0.update(buf);
			Ok(buf.len())
		}
		fn flush(&mut self) -> io::Result<()> {
			Ok(())
		}
	}

	let compiler_identity = std::env::current_exe()
		.and_then(fs::metadata)
		.map(|metadata| format!("{}:{:?}", metadata.len(), metadata.modified().ok()))
		.unwrap_or_default();
	tracing::debug!("Compiler identity: {}", compiler_identity);
	let debug_part = if debug_build { "debug" } else { "" };

	let mut hasher = Sha256::new();
	for part in [env!("CARGO_PKG_VERSION"), &compiler_identity, ir_extension, debug_part] {
		// The length separates the parts, so that e.g. `ab`+`c` and `a`+`bc` hash differently. The source comes last
		// and so needs no length.
		hasher.update((part.len() as u64).to_le_bytes());
		hasher.update(part);
	}
	let mut writer = HashWriter(hasher);
	let source_len = io::copy(&mut File::open(path)?, &mut writer)?;
	tracing::debug!("Hashed {} bytes of source", source_len);

	Ok(writer.0.finalize().iter().map(|byte| format!("{:02x}", byte)).collect())
}

/// Writes a C file to `path` that, linked into the executable, embeds the build `key` in it, in a section of its own.
fn write_metadata_file(path: &Path, key: &str) -> anyhow::Result<()> {
	let code = format!(
		"__attribute__((used, section(\"{}\"))) static const char ftl_build_key[] = \"{}{}\";\n",
		METADATA_SECTION.1, BUILD_KEY_PREFIX, key
	);
	fs::write(path, code).context(format!("Writing metadata file `{:?}`", path))
}

/// Reads the build key from the [`METADATA_SECTION`] of the executable at `path`. Returns `None` if there is no
/// executable, it cannot be parsed, or it has no build key.
#[tracing::instrument(level = "debug")]
fn get_embedded_build_key(path: &Path) -> Option<String> {
	use object::{Object, ObjectSection};

	let file = File::open(path)
		.inspect_err(|err| tracing::debug!("Cannot open executable: {}", err))
		.ok()?;
	// The cache reads only the parts of the file that are accessed: the headers and the section
	let cache = object::ReadCache::new(file);
	let executable = object::File::parse(&cache)
		.inspect_err(|err| tracing::debug!("Cannot parse executable: {}", err))
		.ok()?;
	tracing::debug!("Parsed executable: {:?}, {:?}", executable.format(), executable.architecture());

	let Some(section) = executable.section_by_name(METADATA_SECTION.0) else {
		tracing::debug!("Executable has no section `{}`", METADATA_SECTION.0);
		return None;
	};
	let data = section
		.data()
		.inspect_err(|err| tracing::debug!("Cannot read section `{}`: {}", METADATA_SECTION.0, err))
		.ok()?;
	let key = data
		.strip_prefix(BUILD_KEY_PREFIX.as_bytes())
		.and_then(|rest| rest.get(..BUILD_KEY_LEN))
		.filter(|hex| hex.iter().all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f')))
		.map(|hex| String::from_utf8_lossy(hex).into_owned());
	match &key {
		Some(key) => tracing::debug!("Embedded build key: {}", key),
		None => {
			let content = String::from_utf8_lossy(data);
			tracing::debug!("Section `{}` holds no build key: {:?}", METADATA_SECTION.0, content)
		},
	}
	key
}

/// The result of [`Compiler::is_up_to_date`], with what it found out on the way, which compiling needs.
#[derive(Debug)]
pub struct BuildCheck {
	/// The path of the executable, next to the FTL file.
	pub executable_path: PathBuf,
	/// The build key computed for the FTL file, see [`build_key`].
	pub key: String,
	/// Whether the executable exists and has this build key embedded.
	pub up_to_date: bool,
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
