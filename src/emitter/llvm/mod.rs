//! LLVM emitter.

use std::{
	collections::HashMap,
	io::{self, Write},
};

use inkwell::{
	AddressSpace, FloatPredicate, IntPredicate, OptimizationLevel,
	basic_block::BasicBlock,
	builder::{Builder, BuilderError},
	context::Context,
	module::{Linkage, Module},
	passes::PassBuilderOptions,
	targets::{CodeModel, InitializationConfig, RelocMode, Target, TargetMachine},
	types::{BasicMetadataTypeEnum, BasicType, BasicTypeEnum},
	values::{BasicMetadataValueEnum, BasicValueEnum, FloatValue, FunctionValue, IntValue, PointerValue},
};

use crate::{
	ast::{
		self,
		expression::{BinaryOperator, NumberKind},
		statement::{BasicDataType, DataType},
		Expression,
	},
	source::PositionContainer,
};

/// Emits LLVM IR.
pub struct Emitter<'ctx> {
	context: &'ctx Context,
	module: Module<'ctx>,
	builder: Builder<'ctx>,
	/// The variables of the function currently generated. Each one lives in a stack slot (`alloca`), so that it can
	/// be assigned to, and is read with a `load`.
	variables: HashMap<String, Variable<'ctx>>,
}

/// A variable's stack slot and the type of the value stored in it.
#[derive(Debug, Clone, Copy)]
struct Variable<'ctx> {
	pointer: PointerValue<'ctx>,
	data_type: BasicTypeEnum<'ctx>,
}

/// An error during LLVM code generation.
#[derive(Debug, thiserror::Error)]
pub enum Error {
	#[error("Unknown function `{0}`")]
	UnknownFunction(String),
	#[error("Unknown variable `{0}`")]
	UnknownVariable(String),
	#[error("Function `{0}` is defined multiple times")]
	FunctionRedefinition(String),
	#[error("Function `{0}` must return a value, but its body ends without one")]
	MissingReturnValue(String),
	#[error("Generated invalid LLVM IR for function `{0}`")]
	InvalidFunction(String),
	#[error("Function `{name}` expects {expected} arguments, but {found} were given")]
	ArgumentCountMismatch { name: String, expected: usize, found: usize },
	#[error("Function `{0}` has no return value, but returns one")]
	ReturnValueInVoidFunction(String),
	#[error("Function `{0}` has no return value, but is used as a value")]
	NoValue(String),
	#[error("A condition must be an `int` or `float`, but is `{0}`")]
	UnsupportedCondition(String),
	#[error("Operator {operator:?} cannot be applied to `{lhs}` and `{rhs}`")]
	UnsupportedOperands { operator: BinaryOperator, lhs: String, rhs: String },
	#[error("Cannot create a target machine for the host: {0}")]
	TargetMachine(String),
	#[error("Running the LLVM passes failed: {0}")]
	Passes(String),
	#[error(transparent)]
	Builder(#[from] BuilderError),
}

type Result<T> = std::result::Result<T, Error>;

impl super::Emitter for Emitter<'_> {
	const FILE_EXTENSION: &'static str = "ll";

	#[tracing::instrument(level = "debug", skip_all)]
	fn codegen(
		ast_nodes: impl Iterator<Item = ast::Node>,
		mut writer: Box<dyn io::Write>,
		debug: bool,
	) -> io::Result<()> {
		let context = Context::create();
		let this = Emitter::generate(&context, ast_nodes, debug)?;
		writer.write_all(this.module.print_to_string().to_bytes())
	}
}

impl<'ctx> Emitter<'ctx> {
	/// Generates the LLVM module for the AST nodes and runs [`PASSES`] over it. Returns the emitter, which holds the
	/// module.
	///
	/// TODO: With `debug`, include debug info in the module.
	fn generate(context: &'ctx Context, ast_nodes: impl Iterator<Item = ast::Node>, _debug: bool) -> io::Result<Self> {
		let mut this = Emitter {
			context,
			module: context.create_module("main"),
			builder: context.create_builder(),
			variables: HashMap::new(),
		};

		for ast_node in ast_nodes {
			this.ast_node(ast_node).map_err(io::Error::other)?;
		}
		this.run_passes().map_err(io::Error::other)?;

		Ok(this)
	}
}

/// The LLVM passes that run over the generated module, in this order, in the syntax of `opt -passes=...`. They are all
/// function passes, which run on each function of the module.
///
/// - `mem2reg` turns the stack slots of variables into registers (SSA values with phi nodes), where possible. It comes
///   first, because the other passes optimize registers much better than loads and stores.
/// - `instcombine` does simple "peephole" optimizations: it folds constants and replaces instructions by cheaper ones,
///   e.g. `x + 0` by `x` and `x * 2` by `x << 1`.
/// - `reassociate` reorders associative expressions so that constants end up together, e.g. `(1 + x) + 2` becomes
///   `x + 3`, and other passes can fold them.
/// - `gvn` (global value numbering) eliminates common subexpressions: a value computed twice is computed once and
///   reused. It also removes redundant loads.
/// - `simplifycfg` simplifies the control flow graph: it deletes unreachable blocks, merges a block into its only
///   predecessor and removes blocks that only branch elsewhere.
const PASSES: &str = "mem2reg,instcombine,reassociate,gvn,simplifycfg";

impl Emitter<'_> {
	/// Runs [`PASSES`] over the module. The passes need a target machine, which is that of the host. Its triple and
	/// data layout are also set on the module, so that the IR describes the machine it was generated for.
	///
	/// LLVM's `PassBuilder` parses the pass pipeline and registers the analyses that the passes use (e.g. the
	/// dominator tree for `gvn`) with the analysis managers for loops, functions, call graphs and the module.
	#[tracing::instrument(level = "debug", skip(self))]
	fn run_passes(&self) -> Result<()> {
		Target::initialize_native(&InitializationConfig::default()).map_err(Error::TargetMachine)?;
		let triple = TargetMachine::get_default_triple();
		let target = Target::from_triple(&triple).map_err(|err| Error::TargetMachine(err.to_string()))?;
		let machine = target
			.create_target_machine(
				&triple,
				&TargetMachine::get_host_cpu_name().to_string(),
				&TargetMachine::get_host_cpu_features().to_string(),
				OptimizationLevel::None,
				RelocMode::Default,
				CodeModel::Default,
			)
			.ok_or_else(|| Error::TargetMachine(format!("unsupported triple `{}`", triple)))?;

		self.module.set_triple(&triple);
		self.module.set_data_layout(&machine.get_target_data().get_data_layout());

		self.module
			.run_passes(PASSES, &machine, PassBuilderOptions::create())
			.map_err(|err| Error::Passes(err.to_string()))
	}
}

/// Each of the functions in this impl block is responsible for generating the corresponding AST node.
impl<'ctx> Emitter<'ctx> {
	fn ast_node(&mut self, node: ast::Node) -> Result<()> {
		match node {
			ast::Node::Function(function) => self.function(function).map(|_| ()),
			ast::Node::FunctionPrototype(prototype) => self.function_prototype(prototype).map(|_| ()),
			ast::Node::Struct(_) => todo!(),
		}
	}

	/// Generates a function definition. Reuses an existing declaration of the function (e.g. from an `extern`) if
	/// there is one, otherwise declares it first.
	fn function(&mut self, function: ast::FunctionDefinition) -> Result<FunctionValue<'ctx>> {
		let name: &str = &function.prototype.name;
		let function_value = match self.module.get_function(name) {
			Some(function_value) => function_value,
			None => self.function_prototype(function.prototype.clone())?,
		};

		if function_value.get_first_basic_block().is_some() {
			return Err(Error::FunctionRedefinition(name.to_string()));
		}

		let entry = self.context.append_basic_block(function_value, "entry");
		self.builder.position_at_end(entry);

		// Copy the parameters into stack slots, so that they can be used like any other variable. The names come from
		// the definition, not from an earlier declaration, which may name the parameters differently.
		self.variables.clear();
		for (param, arg) in function_value.get_param_iter().zip(&function.prototype.args) {
			param.set_name(&arg.name);
			let data_type = param.get_type();
			let pointer = self.entry_alloca(data_type, &arg.name)?;
			self.builder.build_store(pointer, param)?;
			self.variables.insert(arg.name.value.clone(), Variable { pointer, data_type });
		}

		let body_value = self.block(function.body)?;
		// If the body ends with a `return`, it already has its terminator
		if !self.is_block_terminated() {
			if function.prototype.return_type.is_none() {
				self.builder.build_return(None)?;
			} else if let Some(value) = body_value {
				self.builder.build_return(Some(&value))?;
			} else {
				return Err(Error::MissingReturnValue(name.to_string()));
			}
		}

		if !function_value.verify(true) {
			return Err(Error::InvalidFunction(name.to_string()));
		}
		Ok(function_value)
	}

	/// Generates the instructions of a block. Returns the value of the last instruction, if it has one.
	///
	/// Instructions after a `return` are unreachable and not generated, because LLVM does not allow instructions
	/// after the terminator of a basic block.
	///
	/// Variables declared in the block are only visible until its end: Restoring the variables from before the block
	/// removes them again, and brings back an outer variable that a declaration in the block shadowed.
	fn block(&mut self, block: ast::Block) -> Result<Option<BasicValueEnum<'ctx>>> {
		let outer_variables = self.variables.clone();
		let mut value = None;
		for instruction in block {
			if self.is_block_terminated() {
				value = None;
				break;
			}
			value = self.instruction(instruction)?;
		}
		self.variables = outer_variables;
		Ok(value)
	}

	/// Whether the basic block that the builder currently appends to already ends with a terminator, like a `ret`.
	fn is_block_terminated(&self) -> bool {
		self.builder.get_insert_block().and_then(|block| block.get_terminator()).is_some()
	}

	/// The function that the builder currently generates code in.
	fn current_function(&self) -> FunctionValue<'ctx> {
		self.builder
			.get_insert_block()
			.and_then(|block| block.get_parent())
			.expect("builder is positioned inside a function")
	}

	/// Allocates a stack slot at the start of the current function's entry block. Keeping all `alloca`s there lets
	/// LLVM's `mem2reg` pass turn the slots into registers, even for variables declared inside a loop.
	fn entry_alloca(&self, data_type: BasicTypeEnum<'ctx>, name: &str) -> Result<PointerValue<'ctx>> {
		let entry = self.current_function().get_first_basic_block().expect("function has an entry block");
		let entry_builder = self.context.create_builder();
		match entry.get_first_instruction() {
			Some(first_instruction) => entry_builder.position_before(&first_instruction),
			None => entry_builder.position_at_end(entry),
		}
		Ok(entry_builder.build_alloca(data_type, name)?)
	}

	/// Generates an instruction. Returns its value, if it has one.
	fn instruction(&mut self, instruction: ast::Instruction) -> Result<Option<BasicValueEnum<'ctx>>> {
		match instruction {
			// As an instruction of its own, a call to a function may have no return value
			ast::Instruction::Expression(Expression::FunctionCall(function_call)) => self.function_call(function_call),
			ast::Instruction::Expression(expression) => self.expression(expression).map(Some),
			ast::Instruction::Statement(statement) => self.statement(statement).map(|()| None),
			ast::Instruction::IfElse(if_else) => self.if_else(*if_else),
			ast::Instruction::WhileLoop(while_loop) => self.while_loop(*while_loop).map(|()| None),
		}
	}

	/// Generates an if-else as a conditional branch to a `then` and an `else` block, which both continue in a `merge`
	/// block. If both bodies end with a value of the same type, the if-else has a value: a phi node in the merge block
	/// picks the one of the branch that was taken.
	fn if_else(&mut self, if_else: ast::IfElse) -> Result<Option<BasicValueEnum<'ctx>>> {
		let condition = self.condition(if_else.condition)?;

		let function = self.current_function();
		let then_block = self.context.append_basic_block(function, "then");
		let else_block = self.context.append_basic_block(function, "else");
		let merge_block = self.context.append_basic_block(function, "merge");
		self.builder.build_conditional_branch(condition, then_block, else_block)?;

		// TODO: A `return` in a body already terminates its block, and a block can only have one terminator. Check
		// whether the then and else blocks are already terminated and only add the unconditional branches if not.
		// Such a branch then does not reach the merge block and must be left out of the phi. If neither reaches it,
		// the merge block needs an `unreachable` terminator. Until then, a `return` in an if-else yields invalid IR.

		// Then
		self.builder.position_at_end(then_block);
		let then_value = self.block(if_else.if_true)?;
		self.builder.build_unconditional_branch(merge_block)?;
		// Generating the body can change the current block, e.g. a nested if-else ends in its own merge block. The
		// block that the builder is in now is the one that branches to the merge block, as needed for the phi.
		let then_block = self.builder.get_insert_block().expect("builder is positioned in a block");

		// Else. Inkwell cannot create a block without a function, so the else block was appended above. Moving it
		// behind the blocks of the then body, which may contain a nested if-else, keeps the IR in source order.
		self.move_to_end(else_block, function);
		self.builder.position_at_end(else_block);
		let else_value = self.block(if_else.if_false)?;
		self.builder.build_unconditional_branch(merge_block)?;
		let else_block = self.builder.get_insert_block().expect("builder is positioned in a block");

		// Merge
		self.move_to_end(merge_block, function);
		self.builder.position_at_end(merge_block);

		// The if-else has a value only if both bodies end with a value of the same type
		let (Some(then_value), Some(else_value)) = (then_value, else_value) else {
			return Ok(None);
		};
		if then_value.get_type() != else_value.get_type() {
			return Ok(None);
		}
		let phi = self.builder.build_phi(then_value.get_type(), "iftmp")?;
		phi.add_incoming(&[(&then_value, then_block), (&else_value, else_block)]);
		Ok(Some(phi.as_basic_value()))
	}

	/// Generates a while loop. The block before the loop branches to a `cond` block, which checks the condition on
	/// every iteration and branches either to the `body` or to the `exit` block. The body branches back to `cond`.
	///
	/// Variables used by the loop are regular variables, whose stack slots `entry_alloca` already puts into the
	/// function's entry block, also for those declared in the body. As the condition loads them from their slots, it
	/// sees the values that the body stored.
	fn while_loop(&mut self, while_loop: ast::WhileLoop) -> Result<()> {
		let function = self.current_function();
		let cond_block = self.context.append_basic_block(function, "cond");
		let body_block = self.context.append_basic_block(function, "body");
		let exit_block = self.context.append_basic_block(function, "exit");

		// Entry: the block before the loop falls through into the condition
		self.builder.build_unconditional_branch(cond_block)?;

		// Condition
		self.builder.position_at_end(cond_block);
		let condition = self.condition(while_loop.condition)?;
		self.builder.build_conditional_branch(condition, body_block, exit_block)?;

		// Body
		// TODO: A `return` in the body already terminates its block, and a block can only have one terminator. Only
		// add the branch back to the condition if the block is not terminated yet. Until then, a `return` in a while
		// loop yields invalid IR.
		self.builder.position_at_end(body_block);
		self.block(while_loop.body)?;
		self.builder.build_unconditional_branch(cond_block)?;

		// Exit. Moved behind the blocks of the body, which may contain a nested if-else or loop, to keep the IR in
		// source order.
		self.move_to_end(exit_block, function);
		self.builder.position_at_end(exit_block);
		Ok(())
	}

	/// Moves the block behind the last block of the function.
	fn move_to_end(&self, block: BasicBlock<'ctx>, function: FunctionValue<'ctx>) {
		let last_block = function.get_last_basic_block().expect("function has a block");
		if block != last_block {
			block.move_after(last_block).expect("both blocks belong to a function");
		}
	}

	/// Generates a condition as a boolean (`i1`). Like in C, a condition is true if it is not zero.
	fn condition(&mut self, expression: ast::Expression) -> Result<IntValue<'ctx>> {
		let value = match self.expression(expression)? {
			BasicValueEnum::IntValue(int) => {
				let zero = int.get_type().const_zero();
				self.builder.build_int_compare(IntPredicate::NE, int, zero, "cond")?
			},
			BasicValueEnum::FloatValue(float) => {
				let zero = float.get_type().const_zero();
				self.builder.build_float_compare(FloatPredicate::ONE, float, zero, "cond")?
			},
			other => return Err(Error::UnsupportedCondition(other.get_type().to_string())),
		};
		Ok(value)
	}

	/// Generates a statement. Statements have no value.
	fn statement(&mut self, statement: ast::Statement) -> Result<()> {
		match statement {
			ast::Statement::VariableDeclaration(variable_declaration) => {
				self.variable_declaration(variable_declaration)
			},
			ast::Statement::VariableAssignment(assignment) => self.variable_assignment(assignment),
			ast::Statement::Return(expression) => self.return_(expression),
		}
	}

	/// Generates a stack slot for the variable and stores the initial value in it. The variable is visible until the
	/// end of the block it is declared in, see [`Self::block`].
	fn variable_declaration(&mut self, variable_declaration: ast::statement::VariableDeclaration) -> Result<()> {
		let data_type = self.data_type(&variable_declaration.data_type);
		let value = self.expression(variable_declaration.value)?;
		let pointer = self.entry_alloca(data_type, &variable_declaration.name)?;
		self.builder.build_store(pointer, value)?;
		self.variables.insert(variable_declaration.name.value, Variable { pointer, data_type });
		Ok(())
	}

	/// Generates a store of the new value in the variable's stack slot.
	fn variable_assignment(&mut self, assignment: ast::statement::VariableAssignment) -> Result<()> {
		let name: &str = &assignment.name;
		let Variable { pointer, .. } =
			*self.variables.get(name).ok_or_else(|| Error::UnknownVariable(name.to_string()))?;
		let value = self.expression(assignment.value)?;
		self.builder.build_store(pointer, value)?;
		Ok(())
	}

	fn return_(&mut self, expression: ast::Expression) -> Result<()> {
		let function = self.current_function();
		if function.get_type().get_return_type().is_none() {
			let name = function.get_name().to_string_lossy().into_owned();
			return Err(Error::ReturnValueInVoidFunction(name));
		}
		let value = self.expression(expression)?;
		self.builder.build_return(Some(&value))?;
		Ok(())
	}

	/// Declares a function, e.g. an `extern` one. The returned function has no body yet.
	fn function_prototype(&mut self, prototype: ast::FunctionPrototype) -> Result<FunctionValue<'ctx>> {
		let param_types = prototype
			.args
			.iter()
			.map(|arg| self.data_type(&arg.data_type).into())
			.collect::<Box<[BasicMetadataTypeEnum]>>();
		let function_type = match &prototype.return_type {
			Some(return_type) => self.data_type(return_type).fn_type(&param_types, false),
			None => self.context.void_type().fn_type(&param_types, false),
		};
		let function = self.module.add_function(&prototype.name, function_type, Some(Linkage::External));

		// Name the parameters after the arguments, to make the IR readable
		for (param, arg) in function.get_param_iter().zip(&prototype.args) {
			param.set_name(&arg.name);
		}
		Ok(function)
	}

	fn data_type(&self, data_type: &DataType) -> BasicTypeEnum<'ctx> {
		match data_type {
			DataType::Basic(BasicDataType::Int) => self.context.i64_type().into(),
			DataType::Basic(BasicDataType::Float) => self.context.f64_type().into(),
			DataType::Basic(BasicDataType::Text) | DataType::Pointer(_) => {
				self.context.ptr_type(AddressSpace::default()).into()
			},
			DataType::Struct(_) => todo!(),
		}
	}

	fn expression(&mut self, expression: ast::Expression) -> Result<BasicValueEnum<'ctx>> {
		match expression {
			Expression::BinaryExpression(binary_expression) => self.binary_expression(binary_expression),
			Expression::FunctionCall(function_call) => {
				let name = function_call.name.value.clone();
				self.function_call(function_call)?.ok_or(Error::NoValue(name))
			},
			Expression::Number(number) => Ok(self.number(number)),
			Expression::Text(text) => self.text(text),
			Expression::Variable(variable) => self.variable(variable),
		}
	}

	fn number(&mut self, number: ast::expression::Number) -> BasicValueEnum<'ctx> {
		match number.value {
			NumberKind::Float(float) => self.context.f64_type().const_float(float).into(),
			// `const_int` takes the bits as u64, sign extension keeps negative numbers negative
			NumberKind::Int(int) => self.context.i64_type().const_int(int as u64, true).into(),
		}
	}

	/// Generates a read of a variable, i.e. a load from its stack slot.
	fn variable(&mut self, variable: ast::expression::Variable) -> Result<BasicValueEnum<'ctx>> {
		let name: &str = &variable.value;
		let Variable { pointer, data_type } =
			*self.variables.get(name).ok_or_else(|| Error::UnknownVariable(name.to_string()))?;
		Ok(self.builder.build_load(data_type, pointer, name)?)
	}

	/// Generates a text literal as a pointer to a global, null-terminated string constant, like a `char*` in C.
	fn text(&mut self, text: PositionContainer<String>) -> Result<BasicValueEnum<'ctx>> {
		let global_str = self.builder.build_global_string_ptr(&text.value, "str")?;
		Ok(global_str.as_pointer_value().into())
	}

	/// Generates an int or float operation, depending on the type of the operands. The type checker ensures that both
	/// operands have the same type.
	fn binary_expression(
		&mut self,
		binary_expression: ast::expression::BinaryExpression,
	) -> Result<BasicValueEnum<'ctx>> {
		let operator = binary_expression.operator.value;
		let lhs = self.expression(*binary_expression.lhs)?;
		let rhs = self.expression(*binary_expression.rhs)?;
		match (lhs, rhs) {
			(BasicValueEnum::IntValue(lhs), BasicValueEnum::IntValue(rhs)) => {
				Ok(self.int_binary_expression(operator, lhs, rhs)?.into())
			},
			(BasicValueEnum::FloatValue(lhs), BasicValueEnum::FloatValue(rhs)) => {
				Ok(self.float_binary_expression(operator, lhs, rhs)?.into())
			},
			(lhs, rhs) => Err(Error::UnsupportedOperands {
				operator,
				lhs: lhs.get_type().to_string(),
				rhs: rhs.get_type().to_string(),
			}),
		}
	}

	fn int_binary_expression(
		&mut self,
		operator: BinaryOperator,
		lhs: IntValue<'ctx>,
		rhs: IntValue<'ctx>,
	) -> Result<IntValue<'ctx>> {
		let value = match operator {
			BinaryOperator::Add => self.builder.build_int_add(lhs, rhs, "addtmp")?,
			BinaryOperator::Subtract => self.builder.build_int_sub(lhs, rhs, "subtmp")?,
			BinaryOperator::Multiply => self.builder.build_int_mul(lhs, rhs, "multmp")?,
			BinaryOperator::Divide => self.builder.build_int_signed_div(lhs, rhs, "divtmp")?,
			BinaryOperator::Less => self.int_compare(IntPredicate::SLT, lhs, rhs)?,
			BinaryOperator::Greater => self.int_compare(IntPredicate::SGT, lhs, rhs)?,
			BinaryOperator::LessEqual => self.int_compare(IntPredicate::SLE, lhs, rhs)?,
			BinaryOperator::GreaterEqual => self.int_compare(IntPredicate::SGE, lhs, rhs)?,
			BinaryOperator::Equal => self.int_compare(IntPredicate::EQ, lhs, rhs)?,
			BinaryOperator::NotEqual => self.int_compare(IntPredicate::NE, lhs, rhs)?,
		};
		Ok(value)
	}

	/// Compares `lhs` and `rhs` and extends the resulting boolean to an int of the operands' type, `0` or `1`.
	fn int_compare(
		&mut self,
		predicate: IntPredicate,
		lhs: IntValue<'ctx>,
		rhs: IntValue<'ctx>,
	) -> Result<IntValue<'ctx>> {
		let boolean = self.builder.build_int_compare(predicate, lhs, rhs, "cmptmp")?;
		Ok(self.builder.build_int_z_extend(boolean, lhs.get_type(), "booltmp")?)
	}

	fn float_binary_expression(
		&mut self,
		operator: BinaryOperator,
		lhs: FloatValue<'ctx>,
		rhs: FloatValue<'ctx>,
	) -> Result<FloatValue<'ctx>> {
		let value = match operator {
			BinaryOperator::Add => self.builder.build_float_add(lhs, rhs, "addtmp")?,
			BinaryOperator::Subtract => self.builder.build_float_sub(lhs, rhs, "subtmp")?,
			BinaryOperator::Multiply => self.builder.build_float_mul(lhs, rhs, "multmp")?,
			BinaryOperator::Divide => self.builder.build_float_div(lhs, rhs, "divtmp")?,
			BinaryOperator::Less => self.float_compare(FloatPredicate::ULT, lhs, rhs)?,
			BinaryOperator::Greater => self.float_compare(FloatPredicate::UGT, lhs, rhs)?,
			BinaryOperator::LessEqual => self.float_compare(FloatPredicate::ULE, lhs, rhs)?,
			BinaryOperator::GreaterEqual => self.float_compare(FloatPredicate::UGE, lhs, rhs)?,
			BinaryOperator::Equal => self.float_compare(FloatPredicate::UEQ, lhs, rhs)?,
			BinaryOperator::NotEqual => self.float_compare(FloatPredicate::UNE, lhs, rhs)?,
		};
		Ok(value)
	}

	/// Compares `lhs` and `rhs` and converts the resulting boolean to a float of the operands' type, `0.0` or `1.0`.
	fn float_compare(
		&mut self,
		predicate: FloatPredicate,
		lhs: FloatValue<'ctx>,
		rhs: FloatValue<'ctx>,
	) -> Result<FloatValue<'ctx>> {
		let boolean = self.builder.build_float_compare(predicate, lhs, rhs, "cmptmp")?;
		Ok(self.builder.build_unsigned_int_to_float(boolean, lhs.get_type(), "booltmp")?)
	}

	/// Generates a function call. Returns its value, or `None` if the function has no return value.
	fn function_call(
		&mut self,
		function_call: ast::expression::FunctionCall,
	) -> Result<Option<BasicValueEnum<'ctx>>> {
		let name: &str = &function_call.name;
		let function = self.module.get_function(name).ok_or_else(|| Error::UnknownFunction(name.to_string()))?;

		let expected = function.count_params() as usize;
		let found = function_call.params.len();
		if expected != found {
			return Err(Error::ArgumentCountMismatch { name: name.to_string(), expected, found });
		}

		let args = function_call
			.params
			.into_iter()
			.map(|param| self.expression(param).map(BasicMetadataValueEnum::from))
			.collect::<Result<Vec<_>>>()?;

		Ok(self.builder.build_call(function, &args, "calltmp")?.try_as_basic_value().basic())
	}
}
