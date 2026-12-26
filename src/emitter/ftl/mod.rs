//! FTL emitter used to format existing FTL code.

use std::io;

use crate::{
	ast::{
		self,
		expression::BinaryOperator,
		statement::{BasicDataType, DataType},
		Expression,
	},
	source::PositionContainer,
};

/// Emits FTL code.
///
/// This is mainly used to format existing FTL code.
pub struct Emitter {
	writer: Box<dyn io::Write>,
	/// Current indentation level, in tabs.
	indent: usize,
}

impl super::Emitter for Emitter {
	const FILE_EXTENSION: &'static str = "ftl";

	fn codegen(
		ast_nodes: impl Iterator<Item = ast::Node>,
		writer: Box<dyn io::Write>,
		_debug: bool,
	) -> io::Result<()> {
		let mut this = Self { writer, indent: 0 };
		let mut previous_was_extern = None;
		for ast_node in ast_nodes {
			let is_extern = matches!(ast_node, ast::Node::FunctionPrototype(_));
			// Separate top-level items by an empty line, but keep consecutive extern declarations together
			if previous_was_extern.is_some_and(|previous_was_extern| !(previous_was_extern && is_extern)) {
				writeln!(this.writer)?;
			}
			this.ast_node(ast_node)?;
			previous_was_extern = Some(is_extern);
		}
		Ok(())
	}
}

/// Each of the functions in this impl block is responsible for emitting the corresponding AST node.
impl Emitter {
	fn ast_node(&mut self, node: ast::Node) -> io::Result<()> {
		match node {
			ast::Node::FunctionPrototype(prototype) => self.extern_function(prototype),
			ast::Node::Function(function) => self.function(function),
			ast::Node::Struct(struct_) => self.struct_(struct_),
		}
	}

	/// Emits an external function declaration, e.g. `extern exit(status: int): int`.
	fn extern_function(&mut self, prototype: ast::FunctionPrototype) -> io::Result<()> {
		write!(self.writer, "extern ")?;
		self.function_prototype(prototype)?;
		writeln!(self.writer)
	}

	/// Emits the name, argument list and return type of a function, e.g. `add(a: int, b: int): int`. The return type
	/// is left out if the function has none.
	fn function_prototype(&mut self, prototype: ast::FunctionPrototype) -> io::Result<()> {
		write!(self.writer, "{}(", *prototype.name)?;
		for (i, arg) in prototype.args.into_iter().enumerate() {
			if i > 0 {
				write!(self.writer, ", ")?;
			}
			self.function_argument(arg)?;
		}
		write!(self.writer, ")")?;
		if let Some(return_type) = prototype.return_type {
			write!(self.writer, ": ")?;
			self.data_type(return_type)?;
		}
		Ok(())
	}

	fn function(&mut self, function: ast::FunctionDefinition) -> io::Result<()> {
		// Function header
		write!(self.writer, "def ")?;
		self.function_prototype(function.prototype)?;
		writeln!(self.writer, " {{")?;

		// Function body
		self.block(function.body)?;
		writeln!(self.writer, "}}")?;
		Ok(())
	}

	fn struct_(&mut self, struct_: ast::Struct) -> io::Result<()> {
		writeln!(self.writer, "struct {} {{", *struct_.name)?;
		self.indent += 1;
		for field in struct_.fields {
			self.indent()?;
			write!(self.writer, "{}: ", *field.name)?;
			self.data_type(field.data_type)?;
			writeln!(self.writer, ", ")?; // TODO: Remove trailing comma
		}
		self.indent -= 1;
		writeln!(self.writer, "}}")?;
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

	fn instruction(&mut self, instruction: ast::Instruction) -> io::Result<()> {
		self.indent()?;
		match instruction {
			ast::Instruction::Expression(expression) => {
				self.expression(expression)?;
				writeln!(self.writer)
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
		let parent = binary_expression.operator.value.clone();
		self.operand(*binary_expression.lhs, &parent, false)?;
		let operator = match parent {
			ast::expression::BinaryOperator::Add => "+",
			ast::expression::BinaryOperator::Subtract => "-",
			ast::expression::BinaryOperator::Multiply => "*",
			ast::expression::BinaryOperator::Divide => "/",
			BinaryOperator::Less => "<",
			BinaryOperator::Greater => ">",
			BinaryOperator::LessEqual => "<=",
			BinaryOperator::GreaterEqual => ">=",
			BinaryOperator::Equal => "=",
			BinaryOperator::NotEqual => "=/=",
		};
		write!(self.writer, " {} ", operator)?;
		self.operand(*binary_expression.rhs, &parent, true)?;
		Ok(())
	}

	/// Generates an operand of a binary expression with the operator `parent`. An operand that is a binary expression
	/// itself is put in parentheses only where the precedence rules would group it differently: if its operator binds
	/// weaker than `parent`, or, as the rhs, equally strong, because operators are left-associative (`a - (b - c)`).
	fn operand(&mut self, operand: ast::Expression, parent: &BinaryOperator, is_rhs: bool) -> io::Result<()> {
		let needs_parentheses = match &operand {
			Expression::BinaryExpression(binary_expression) => {
				let precedence = binary_expression.operator.precedence();
				precedence < parent.precedence() || (is_rhs && precedence == parent.precedence())
			},
			_ => false,
		};
		if needs_parentheses {
			write!(self.writer, "(")?;
			self.expression(operand)?;
			write!(self.writer, ")")
		} else {
			self.expression(operand)
		}
	}

	fn function_call(&mut self, function_call: ast::expression::FunctionCall) -> io::Result<()> {
		write!(self.writer, "{}(", *function_call.name)?;
		for param in function_call.params {
			self.expression(param)?;
		}
		write!(self.writer, ")")?;
		Ok(())
	}

	fn statement(&mut self, statement: ast::Statement) -> io::Result<()> {
		match statement {
			ast::statement::Statement::VariableDeclaration(variable_declaration) => {
				self.variable_declaration(variable_declaration)
			},
			ast::statement::Statement::VariableAssignment(assignment) => self.assignment(assignment),
			ast::Statement::Return(expression) => self.return_(expression),
		}
	}

	fn variable_declaration(&mut self, variable_declaration: ast::statement::VariableDeclaration) -> io::Result<()> {
		write!(self.writer, "var {} = ", *variable_declaration.name)?;
		self.expression(variable_declaration.value)?;
		writeln!(self.writer)?;
		Ok(())
	}

	fn assignment(&mut self, assignment: ast::statement::VariableAssignment) -> io::Result<()> {
		write!(self.writer, "{} = ", *assignment.name)?;
		self.expression(assignment.value)?;
		writeln!(self.writer)?;
		Ok(())
	}

	fn return_(&mut self, expression: ast::Expression) -> io::Result<()> {
		write!(self.writer, "return ")?;
		self.expression(expression)?;
		writeln!(self.writer)?;
		Ok(())
	}

	fn if_else(&mut self, if_else: ast::IfElse) -> io::Result<()> {
		// if block, always present
		write!(self.writer, "if (")?;
		self.expression(if_else.condition)?;
		writeln!(self.writer, ") {{")?;
		self.block(if_else.if_true)?;
		self.indent()?;
		writeln!(self.writer, "}}")?;

		// else block, optional
		if if_else.if_false.is_empty() {
			return Ok(());
		}
		self.indent()?;
		writeln!(self.writer, "else {{")?;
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
		write!(self.writer, "{}: ", *function_argument.name)?;
		self.data_type(function_argument.data_type)?;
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
			BasicDataType::Text => write!(self.writer, "text"),
		}
	}

	fn struct_name(&mut self, struct_name: String) -> io::Result<()> {
		write!(self.writer, "{}", struct_name)
	}

	fn pointer(&mut self, pointer: PositionContainer<ast::statement::DataType>) -> io::Result<()> {
		write!(self.writer, "ptr")?;
		self.data_type(pointer)
	}

	fn number(&mut self, number: ast::expression::Number) -> io::Result<()> {
		match *number {
			ast::expression::NumberKind::Int(int) => write!(self.writer, "{}", int)?,
			ast::expression::NumberKind::Float(float) => write!(self.writer, "{}", float)?,
		}
		Ok(())
	}

	/// Emits a text literal, escaping characters the same way the lexer unescapes them.
	fn text(&mut self, text: PositionContainer<String>) -> io::Result<()> {
		write!(self.writer, "\"")?;
		for symbol in text.value.chars() {
			match symbol {
				'"' => write!(self.writer, "\\\"")?,
				'\\' => write!(self.writer, "\\\\")?,
				'\n' => write!(self.writer, "\\n")?,
				'\r' => write!(self.writer, "\\r")?,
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
