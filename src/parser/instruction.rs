use std::iter::Peekable;

use super::Result;
use crate::{
	ast,
	ast::Statement,
	parser::{
		block::parse_block,
		expression,
		expression::{parse_float, parse_int, parse_parentheses, parse_text},
		function::parse_function_call,
		helper,
		variable::parse_variable_declaration,
		Error,
	},
	token::{Token, TokenKind},
};

pub fn parse_instruction(tokens: &mut Peekable<impl Iterator<Item = Token>>) -> Result<ast::Instruction> {
	match tokens.peek() {
		Some(Token { value: TokenKind::Identifier(_), .. }) => Ok(parse_identifier_instruction(tokens)?),
		Some(Token { value: TokenKind::Float(_), .. }) => {
			Ok(ast::Instruction::Expression(ast::Expression::Number(parse_float(tokens)?)))
		},
		Some(Token { value: TokenKind::Int(_), .. }) => {
			Ok(ast::Instruction::Expression(ast::Expression::Number(parse_int(tokens)?)))
		},
		Some(Token { value: TokenKind::Text(_), .. }) => {
			Ok(ast::Instruction::Expression(ast::Expression::Text(parse_text(tokens)?)))
		},
		Some(Token { value: TokenKind::OpeningParentheses, .. }) => {
			Ok(ast::Instruction::Expression(parse_parentheses(tokens)?))
		},
		Some(Token { value: TokenKind::If, .. }) => Ok(ast::Instruction::IfElse(Box::new(parse_if_else(tokens)?))),
		Some(Token { value: TokenKind::While, .. }) => {
			Ok(ast::Instruction::WhileLoop(Box::new(parse_while_loop(tokens)?)))
		},
		Some(Token { value: TokenKind::Var, .. }) => {
			Ok(ast::Instruction::Statement(Statement::VariableDeclaration(parse_variable_declaration(tokens)?)))
		},
		Some(Token { value: TokenKind::Return, .. }) => {
			tokens.next(); // Consume the TokenKind::Return
			Ok(ast::Instruction::Statement(Statement::Return(expression::parse_binary_expression(tokens)?)))
		},
		other => Err(Error {
			expected: vec![
				TokenKind::Identifier(String::new()),
				TokenKind::Float(0.0),
				TokenKind::Int(0),
				TokenKind::Text(String::new()),
				TokenKind::OpeningParentheses,
				TokenKind::If,
				TokenKind::While,
				TokenKind::Var,
				TokenKind::Return,
			],
			found: other.cloned(),
		}),
	}
}

pub fn parse_if_else(tokens: &mut Peekable<impl Iterator<Item = Token>>) -> Result<ast::IfElse> {
	helper::parse_if(tokens.next())?;
	let condition = expression::parse_binary_expression(tokens)?;
	let if_true = parse_block(tokens)?;
	let if_false = match tokens.peek() {
		Some(Token { value: TokenKind::Else, .. }) => {
			tokens.next(); // Consume the TokenKind::Else
			parse_block(tokens)?
		},
		_ => Vec::new(),
	};

	Ok(ast::IfElse { condition, if_true, if_false })
}

pub fn parse_while_loop(tokens: &mut Peekable<impl Iterator<Item = Token>>) -> Result<ast::WhileLoop> {
	helper::parse_while(tokens.next())?;
	let condition = expression::parse_binary_expression(tokens)?;
	let body = parse_block(tokens)?;
	Ok(ast::WhileLoop { condition, body })
}

pub fn parse_identifier_instruction(tokens: &mut Peekable<impl Iterator<Item = Token>>) -> Result<ast::Instruction> {
	let identifier = helper::parse_identifier(tokens.next())?;
	match tokens.peek() {
		Some(Token { value: TokenKind::OpeningParentheses, .. }) => {
			Ok(ast::Instruction::Expression(ast::Expression::FunctionCall(parse_function_call(tokens, identifier)?)))
		},
		Some(Token { value: TokenKind::Equal, .. }) => {
			tokens.next(); // Consume the TokenKind::Equal
			Ok(ast::Instruction::Statement(ast::Statement::VariableAssignment(ast::statement::VariableAssignment {
				name: identifier,
				value: expression::parse_binary_expression(tokens)?,
			})))
		},
		_ => Ok(ast::Instruction::Expression(ast::Expression::Variable(identifier))),
	}
}
