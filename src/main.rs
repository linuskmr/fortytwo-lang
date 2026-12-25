//! Command line interface to the fortytwo-lang compiler.

use std::{io, path::Path, process};

use fortytwolang::{
	compiler::Compiler,
	emitter::{self, Emitter},
	lexer::{self},
	parser::{self},
	semantic_analyzer::{self},
	source::SourcePositionRange,
};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod cli;

fn main() {
	tracing_subscriber::Registry::default()
		.with(tracing_subscriber::EnvFilter::from_default_env())
		/*.with(
			tracing_subscriber::fmt::layer()
				.with_file(true)
				.with_line_number(true),
		)*/
		.with(tracing_tree::HierarchicalLayer::new(2).with_targets(true).with_bracketed_fields(true))
		.init();

	let args = <cli::Args as clap::Parser>::parse();

	use cli::{Backend, Command, CompileOptions};
	let result = match args.command {
		Command::Compile { file: path, options: CompileOptions { backend: Backend::C, debug } } => {
			emitter::C::compile(&path, debug).map(drop)
		},
		Command::Run { file: path, options: CompileOptions { backend: Backend::C, debug } } => {
			emitter::C::run(&path, debug)
		},
		#[cfg(feature = "llvm")]
		Command::Compile { file: path, options: CompileOptions { backend: Backend::Llvm, debug } } => {
			emitter::LlvmIr::compile(&path, debug).map(drop)
		},
		#[cfg(feature = "llvm")]
		Command::Run { file: path, options: CompileOptions { backend: Backend::Llvm, debug } } => {
			emitter::LlvmIr::run(&path, debug)
		},
		#[cfg(not(feature = "llvm"))]
		Command::Compile { options: CompileOptions { backend: Backend::Llvm, .. }, .. }
		| Command::Run { options: CompileOptions { backend: Backend::Llvm, .. }, .. } => Err(anyhow::anyhow!(
			"The LLVM backend is not available: fortytwolang was built without the `llvm` feature"
		)),
		Command::Fmt { file: path } => format(&path),
	};

	if let Err(err) = result {
		print_error(err);
		// TODO: Use [`process::ExitCode::Failure.exit_process()`](https://doc.rust-lang.org/beta/std/process/struct.ExitCode.html#method.exit_process) when stable
		process::exit(1);
	}
}

/// Formats FTL source code using the FTL emitter.
fn format(path: &Path) -> anyhow::Result<()> {
	let ast_nodes = emitter::Ftl::frontend(path)?;

	emitter::Ftl::codegen(ast_nodes.into_iter(), Box::new(io::stdout()), false)?;
	Ok(())
}

fn print_error(err: anyhow::Error) {
	let mut message = String::new();

	if let Some(err) = err.downcast_ref::<lexer::Error>() {
		message += "LexerError\n";
		match err {
			lexer::Error::UnknownSymbol(symbol) => {
				message += &format!("{}\n{}", err, highlight_position_range(&symbol.position));
			},
			lexer::Error::IllegalSymbol(symbol) => {
				message += &format!(
					"{}\n{}",
					err,
					symbol.as_ref().map(|s| highlight_position_range(&s.position)).unwrap_or_default()
				);
			},
			lexer::Error::ParseNumberError(number_str) => {
				message += &format!("{}\n{}", err, highlight_position_range(&number_str.position));
			},
		}
	} else if let Some(err) = err.downcast_ref::<parser::Error>() {
		message += "ParserError\n";
		message += &format!(
			"{}\n{}",
			err,
			err.found.as_ref().map(|found| highlight_position_range(&found.position)).unwrap_or_default()
		);
	} else if let Some(err) = err.downcast_ref::<semantic_analyzer::Error>() {
		message += "SemanticError\n";
		match err {
			semantic_analyzer::Error::Redeclaration { new_declaration, .. } => {
				message += &format!("{}\n{}", err, highlight_position_range(&new_declaration.name.position))
			},
			semantic_analyzer::Error::UndeclaredVariable { name } => {
				message += &format!("{}\n{}", err, highlight_position_range(&name.position))
			},
			semantic_analyzer::Error::TypeMismatch { position, .. } => {
				message += &format!("{}\n{}", err, highlight_position_range(position))
			},
			semantic_analyzer::Error::UndefinedFunctionCall { function_call } => {
				message += &format!("{}\n{}", err, highlight_position_range(&function_call.name.position))
			},
			semantic_analyzer::Error::NoValue { expression } => {
				message += &format!("{}\n{}", err, highlight_position_range(&expression.source_position()))
			},
			semantic_analyzer::Error::ArgumentCountMismatch { function_call, .. } => {
				// TODO: Highlight position of `function_call.args` instead of `function_call.name.position`
				message += &format!("{}\n{}", err, highlight_position_range(&function_call.name.position))
			},
		}
	} else {
		message = err.to_string();
	}

	eprintln!("{}", message);
}

/// Highlights/underlines the affected position range in the source code line.
fn highlight_position_range(position: &SourcePositionRange) -> String {
	let affected_code = position.get_affected_lines();

	let mut output = String::new();

	for line_with_whitespaces in affected_code.lines() {
		let line = line_with_whitespaces.trim_start();
		let spaces_removed = line_with_whitespaces.len() - line.len();

		// Write source code line
		output.push_str(line);
		output.push('\n');

		// Write underline
		output.push_str(&" ".repeat(position.position.start.column - 1 - spaces_removed));
		let highlight_width = position.position.end.column - position.position.start.column + 1;
		output.push_str(&"^".repeat(highlight_width));
	}
	output
}
