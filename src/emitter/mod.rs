//! Generating a specific target code from AST nodes.

mod c;
mod ftl;
#[cfg(feature = "llvm")]
mod llvm;

pub use c::Emitter as C;
pub use ftl::Emitter as Ftl;
#[cfg(feature = "llvm")]
pub use llvm::Emitter as LlvmIr;

/// Generates (target) code from AST nodes.
pub trait Emitter {
	/// The extension of a file with the generated code, e.g. `c`.
	const FILE_EXTENSION: &'static str;

	/// Generate code from the AST nodes and write it to the `writer`.
	///
	/// With `debug`, the generated code includes debug info, for debugging the compiled program. (Not implemented by
	/// any emitter yet.)
	fn codegen(
		ast_nodes: impl Iterator<Item = crate::ast::Node>,
		writer: Box<dyn std::io::Write>,
		debug: bool,
	) -> std::io::Result<()>;
}
