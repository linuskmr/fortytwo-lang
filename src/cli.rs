/// FORTYTWO-LANG COMPILER
#[derive(clap::Parser, Debug)]
#[clap(author, version, about)]
pub struct Args {
	#[clap(subcommand)]
	pub command: Command,
}

#[derive(clap::Parser, Debug)]
pub enum Command {
	/// Format the code.
	Fmt {
		/// The file to format. Note that this file will be overwritten.
		file: std::path::PathBuf,
	},

	/// Compile to an executable.
	Compile {
		/// The file to compile.
		file: std::path::PathBuf,
		#[clap(flatten)]
		options: CompileOptions,
	},

	/// Compile and execute.
	Run {
		/// The file to run.
		file: std::path::PathBuf,
		#[clap(flatten)]
		options: CompileOptions,
	},
}

/// Options for compiling to an executable, shared by `compile` and `run`.
#[derive(clap::Args, Debug)]
pub struct CompileOptions {
	/// The code generator to compile with.
	#[clap(long, value_enum, default_value_t = Backend::C)]
	pub backend: Backend,
	/// Keep the generated files (intermediate code, object file) and print the directory in the temp dir they are in.
	/// Without this option, they are deleted after a successful compile, and kept and printed only if compiling fails.
	/// Also asks the backend to include debug info in the generated code (not implemented yet).
	#[clap(long)]
	pub debug: bool,
}

/// A code generator that turns FTL into an executable.
#[derive(clap::ValueEnum, Clone, Copy, Debug)]
pub enum Backend {
	/// Emit C code, compile it to an object file with `cc` and link that with `cc`.
	C,
	/// Emit LLVM IR, compile it to an object file with `clang` and link that with `cc`. Needs the compiler to be built
	/// with the `llvm` feature.
	Llvm,
}
