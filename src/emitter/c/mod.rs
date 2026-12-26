//! C emitter.

use std::io;

use crate::{
	ast,
	ast::{
		expression::BinaryOperator,
		statement::{BasicDataType, DataType},
		Expression,
	},
	source::PositionContainer,
};

/// Emits C code.
pub struct Emitter {
	writer: Box<dyn io::Write>,
	/// Current indentation level, in tabs.
	indent: usize,
}

impl super::Emitter for Emitter {
	const FILE_EXTENSION: &'static str = "c";

	fn codegen(
		ast_nodes: impl Iterator<Item = ast::Node>,
		writer: Box<dyn io::Write>,
		_debug: bool,
	) -> io::Result<()> {
		let mut this = Self { writer, indent: 0 };

		// Prelude
		writeln!(this.writer, "#include <stdio.h>\n#include <stdlib.h>")?;

		for ast_node in ast_nodes {
			this.ast_node(ast_node)?;
		}
		Ok(())
	}
}

/// Each of the functions in this impl block is responsible for emitting the corresponding AST node.
impl Emitter {
	fn ast_node(&mut self, node: ast::Node) -> io::Result<()> {
		match node {
			ast::Node::Function(function) => self.function(function),
			ast::Node::Struct(struct_) => self.struct_(struct_),
			ast::Node::FunctionPrototype(_) => Ok(()), // extern function
			_ => todo!(),
		}
	}

	fn function(&mut self, function: ast::FunctionDefinition) -> io::Result<()> {
		// Function header
		// Return type
		match function.prototype.return_type {
			Some(return_type) => self.data_type(return_type)?,
			None => write!(self.writer, "void")?,
		}
		write!(self.writer, " ")?;

		// Function name
		write!(self.writer, "{}(", *function.prototype.name)?;

		// Function arguments
		self.comma_separated(function.prototype.args, Self::function_argument)?;
		writeln!(self.writer, ") {{")?;

		// Function body
		self.block(function.body)?;
		writeln!(self.writer, "}}")?;
		Ok(())
	}

	fn struct_(&mut self, struct_: ast::Struct) -> io::Result<()> {
		writeln!(self.writer, "typedef struct {{",)?;
		self.indent += 1;
		for field in struct_.fields {
			self.indent()?;
			self.data_type(field.data_type)?;
			writeln!(self.writer, " {};", *field.name)?;
		}
		self.indent -= 1;
		writeln!(self.writer, "}} {};", *struct_.name)?;
		Ok(())
	}

	/// Writes the indentation for the current indentation level.
	fn indent(&mut self) -> io::Result<()> {
		for _ in 0..self.indent {
			write!(self.writer, "\t")?;
		}
		Ok(())
	}

	/// Emits the instructions of a block, indented one level deeper than the surrounding code.
	/// The caller emits the opening and closing braces.
	fn block(&mut self, instructions: Vec<ast::Instruction>) -> io::Result<()> {
		self.indent += 1;
		for instruction in instructions {
			self.instruction(instruction)?;
		}
		self.indent -= 1;
		Ok(())
	}

	/// Emits `items` separated by `, `, using `emit` for each item.
	fn comma_separated<T>(
		&mut self,
		items: impl IntoIterator<Item = T>,
		mut emit: impl FnMut(&mut Self, T) -> io::Result<()>,
	) -> io::Result<()> {
		let mut items = items.into_iter();
		if let Some(first) = items.next() {
			emit(self, first)?;
		}
		for item in items {
			write!(self.writer, ", ")?;
			emit(self, item)?;
		}
		Ok(())
	}

	fn instruction(&mut self, instruction: ast::Instruction) -> io::Result<()> {
		self.indent()?;
		match instruction {
			ast::Instruction::Expression(expression) => {
				self.expression(expression)?;
				writeln!(self.writer, ";")
			},
			ast::Instruction::Statement(statement) => self.statement(statement),
			ast::Instruction::IfElse(if_else) => self.if_else(*if_else),
			ast::Instruction::WhileLoop(while_loop) => self.while_loop(*while_loop),
		}
	}

	fn expression(&mut self, expression: ast::Expression) -> io::Result<()> {
		match expression {
			Expression::BinaryExpression(binary_expression) => self.binary_expression(binary_expression),
			Expression::FunctionCall(function_call) => self.function_call(function_call),
			Expression::Number(number) => self.number(number),
			Expression::Text(text) => self.text(text),
			Expression::Variable(variable) => self.variable(variable),
		}
	}

	fn binary_expression(&mut self, binary_expression: ast::expression::BinaryExpression) -> io::Result<()> {
		self.operand(*binary_expression.lhs)?;
		let operator = match *binary_expression.operator {
			ast::expression::BinaryOperator::Add => "+",
			ast::expression::BinaryOperator::Subtract => "-",
			ast::expression::BinaryOperator::Multiply => "*",
			ast::expression::BinaryOperator::Divide => "/",
			BinaryOperator::Less => "<",
			BinaryOperator::Greater => ">",
			BinaryOperator::LessEqual => "<=",
			BinaryOperator::GreaterEqual => ">=",
			BinaryOperator::Equal => "==",
			BinaryOperator::NotEqual => "!=",
		};
		write!(self.writer, " {} ", operator)?;
		self.operand(*binary_expression.rhs)?;
		Ok(())
	}

	/// Generates an operand of a binary expression. An operand that is a binary expression itself is put in
	/// parentheses, so that the grouping of the AST is kept, whatever C's precedence rules are.
	fn operand(&mut self, operand: ast::Expression) -> io::Result<()> {
		if let Expression::BinaryExpression(_) = operand {
			write!(self.writer, "(")?;
			self.expression(operand)?;
			write!(self.writer, ")")
		} else {
			self.expression(operand)
		}
	}

	fn function_call(&mut self, function_call: ast::expression::FunctionCall) -> io::Result<()> {
		write!(self.writer, "{}(", *function_call.name)?;
		self.comma_separated(function_call.params, Self::expression)?;
		write!(self.writer, ")")?;
		Ok(())
	}

	fn statement(&mut self, statement: ast::Statement) -> io::Result<()> {
		match statement {
			ast::statement::Statement::VariableDeclaration(variable_declaration) => {
				self.variable_declaration(variable_declaration)
			},
			ast::statement::Statement::VariableAssignment(assignment) => self.variable_assignment(assignment),
			ast::statement::Statement::Return(expression) => self.return_(expression),
		}
	}

	fn variable_declaration(&mut self, variable_declaration: ast::statement::VariableDeclaration) -> io::Result<()> {
		self.data_type(variable_declaration.data_type)?;
		write!(self.writer, " {} = ", *variable_declaration.name)?;
		self.expression(variable_declaration.value)?;
		writeln!(self.writer, ";")?;
		Ok(())
	}

	fn variable_assignment(&mut self, assignment: ast::statement::VariableAssignment) -> io::Result<()> {
		write!(self.writer, "{} = ", *assignment.name)?;
		self.expression(assignment.value)?;
		writeln!(self.writer, ";")?;
		Ok(())
	}

	fn return_(&mut self, expression: ast::Expression) -> io::Result<()> {
		write!(self.writer, "return ")?;
		self.expression(expression)?;
		writeln!(self.writer, ";")?;
		Ok(())
	}

	fn if_else(&mut self, if_else: ast::IfElse) -> io::Result<()> {
		// if block, always present
		write!(self.writer, "if (")?;
		self.expression(if_else.condition)?;
		writeln!(self.writer, ") {{")?;
		self.block(if_else.if_true)?;
		self.indent()?;

		// else block, optional
		if if_else.if_false.is_empty() {
			writeln!(self.writer, "}}")?;
			return Ok(());
		}
		writeln!(self.writer, "}} else {{")?;
		self.block(if_else.if_false)?;
		self.indent()?;
		writeln!(self.writer, "}}")?;

		Ok(())
	}

	fn while_loop(&mut self, while_loop: ast::WhileLoop) -> io::Result<()> {
		write!(self.writer, "while (")?;
		self.expression(while_loop.condition)?;
		writeln!(self.writer, ") {{")?;
		self.block(while_loop.body)?;
		self.indent()?;
		writeln!(self.writer, "}}")?;
		Ok(())
	}

	fn function_argument(&mut self, function_argument: ast::statement::FunctionArgument) -> io::Result<()> {
		self.data_type(function_argument.data_type)?;
		write!(self.writer, " {}", *function_argument.name)?;
		Ok(())
	}

	fn data_type(&mut self, data_type: PositionContainer<ast::statement::DataType>) -> io::Result<()> {
		match data_type.value {
			DataType::Basic(basic_data_type) => self.basic_data_type(basic_data_type),
			DataType::Struct(struct_name) => self.struct_name(struct_name),
			DataType::Pointer(pointer) => self.pointer(*pointer),
		}
	}

	fn basic_data_type(&mut self, basic_data_type: ast::statement::BasicDataType) -> io::Result<()> {
		match basic_data_type {
			BasicDataType::Int => write!(self.writer, "int"),
			BasicDataType::Float => write!(self.writer, "float"),
			BasicDataType::Text => write!(self.writer, "char*"),
		}
	}

	fn struct_name(&mut self, struct_name: String) -> io::Result<()> {
		write!(self.writer, "{}", struct_name)
	}

	fn pointer(&mut self, pointer: PositionContainer<ast::statement::DataType>) -> io::Result<()> {
		write!(self.writer, "*")?;
		self.data_type(pointer)
	}

	fn number(&mut self, number: ast::expression::Number) -> io::Result<()> {
		match *number {
			ast::expression::NumberKind::Int(int) => write!(self.writer, "{}", int)?,
			ast::expression::NumberKind::Float(float) => write!(self.writer, "{}", float)?,
		}
		Ok(())
	}

	/// Emits a text literal, escaping characters that cannot appear literally in a C string literal.
	fn text(&mut self, text: PositionContainer<String>) -> io::Result<()> {
		write!(self.writer, "\"")?;
		for symbol in text.value.chars() {
			match symbol {
				'"' => write!(self.writer, "\\\"")?,
				'\\' => write!(self.writer, "\\\\")?,
				'\n' => write!(self.writer, "\\n")?,
				'\r' => write!(self.writer, "\\r")?,
				'\t' => write!(self.writer, "\\t")?,
				// Octal escape for other control characters. Always three digits, so a following digit is not
				// read as part of the escape.
				symbol if symbol.is_ascii_control() => write!(self.writer, "\\{:03o}", symbol as u32)?,
				symbol => write!(self.writer, "{}", symbol)?,
			}
		}
		write!(self.writer, "\"")
	}

	fn variable(&mut self, variable: ast::expression::Variable) -> io::Result<()> {
		write!(self.writer, "{}", *variable)?;
		Ok(())
	}
}
