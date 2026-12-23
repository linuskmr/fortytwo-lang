use std::{fmt, ops::Deref};

use super::Expression;
use crate::source::{PositionContainer, SourcePositionRange};

/// A function call, i.e. the execution of a [`FunctionDefinition`](crate::ast::FunctionDefinition) with concrete parameters.
#[derive(Debug, PartialEq, Clone)]
pub struct FunctionCall {
	/// The name of the function to be called.
	pub name: PositionContainer<String>,
	/// The parameters to invoke the called function with.
	pub params: Vec<Expression>,
}

impl FunctionCall {
	/// Returns the position from the start of the name to the end of the last parameter.
	/// The closing parenthesis is not included, since its position is not stored.
	pub fn source_position(&self) -> SourcePositionRange {
		let mut position = self.name.position.clone();
		if let Some(last_param) = self.params.last() {
			position.position.end = last_param.source_position().position.end;
		}
		position
	}
}

impl fmt::Display for FunctionCall {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "`{}(...)` at {}", self.name.deref(), self.name.position)
	}
}
