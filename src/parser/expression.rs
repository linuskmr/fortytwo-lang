use std::iter::Peekable;

use super::Result;
use crate::{
	ast,
	ast::{
		expression::NumberKind,
		Expression,
	},
	parser::{function::parse_function_call, helper, helper::parse_operator, Error},
	source::PositionContainer,
	token::{Token, TokenKind},
};

pub(crate) fn parse_primary_expression(tokens: &mut Peekable<impl Iterator<Item = Token>>) -> Result<ast::Expression> {
	match tokens.peek() {
		Some(Token { value: TokenKind::Identifier(_), .. }) => Ok(parse_identifier_expression(tokens)?),
		Some(Token { value: TokenKind::Float(_), .. }) => Ok(ast::Expression::Number(parse_float(tokens)?)),
		Some(Token { value: TokenKind::Int(_), .. }) => Ok(ast::Expression::Number(parse_int(tokens)?)),
		Some(Token { value: TokenKind::Text(_), .. }) => Ok(ast::Expression::Text(parse_text(tokens)?)),
		Some(Token { value: TokenKind::OpeningParentheses, .. }) => Ok(parse_parentheses(tokens)?),
		other => Err(Error {
			expected: vec![
				TokenKind::Identifier(String::new()),
				TokenKind::Float(0.0),
				TokenKind::Int(0),
				TokenKind::Text(String::new()),
				TokenKind::OpeningParentheses,
			],
			found: other.cloned(),
		}),
	}
}

pub fn parse_float(tokens: &mut Peekable<impl Iterator<Item = Token>>) -> Result<PositionContainer<NumberKind>> {
	match tokens.next() {
		Some(Token { value: TokenKind::Float(float), position }) => {
			Ok(PositionContainer::new(NumberKind::Float(float), position))
		},
		Some(Token { value: TokenKind::Int(int), position }) => {
			Ok(PositionContainer::new(NumberKind::Int(int), position))
		},
		other => Err(Error { expected: vec![TokenKind::Float(0.0), TokenKind::Int(0)], found: other }),
	}
}

pub fn parse_int(tokens: &mut Peekable<impl Iterator<Item = Token>>) -> Result<PositionContainer<NumberKind>> {
	match tokens.next() {
		Some(Token { value: TokenKind::Int(int), position }) => {
			Ok(PositionContainer::new(NumberKind::Int(int), position))
		},
		other => Err(Error { expected: vec![TokenKind::Int(0)], found: other }),
	}
}

pub fn parse_text(tokens: &mut Peekable<impl Iterator<Item = Token>>) -> Result<PositionContainer<String>> {
	match tokens.next() {
		Some(Token { value: TokenKind::Text(text), position }) => Ok(PositionContainer::new(text, position)),
		other => Err(Error { expected: vec![TokenKind::Text(String::new())], found: other }),
	}
}

pub fn parse_identifier_expression(tokens: &mut Peekable<impl Iterator<Item = Token>>) -> Result<ast::Expression> {
	let identifier = helper::parse_identifier(tokens.next())?;
	match tokens.peek() {
		Some(Token { value: TokenKind::OpeningParentheses, .. }) => {
			Ok(ast::Expression::FunctionCall(parse_function_call(tokens, identifier)?))
		},
		_ => Ok(ast::Expression::Variable(identifier)),
	}
}

pub fn parse_parentheses(tokens: &mut Peekable<impl Iterator<Item = Token>>) -> Result<ast::expression::Expression> {
	helper::parse_opening_parenthesis(tokens.next())?;
	let expression = parse_binary_expression(tokens)?;
	helper::parse_closing_parenthesis(tokens.next())?;
	Ok(expression)
}

/// Parses an expression with binary operators, e.g. `a + b * c`, respecting the operators'
/// [precedence](ast::expression::BinaryOperator::precedence). The expression ends at the first token after an operand
/// that is not an operator.
pub(crate) fn parse_binary_expression(
	tokens: &mut Peekable<impl Iterator<Item = Token>>,
) -> Result<ast::expression::Expression> {
	let lhs = parse_primary_expression(tokens)?;
	parse_binary_expression_rhs(lhs, 0, tokens)
}

/// Parses the operators and operands that follow `lhs`, as long as the operators have at least `min_precedence`
/// (precedence climbing). Returns `lhs` combined with them.
fn parse_binary_expression_rhs(
	mut lhs: Expression,
	min_precedence: u8,
	tokens: &mut Peekable<impl Iterator<Item = Token>>,
) -> Result<ast::expression::Expression> {
	loop {
		// Read the operator after lhs. Without one, or with one that binds weaker than allowed here, lhs is complete.
		let Ok(operator) = parse_operator(tokens.peek().cloned()) else {
			return Ok(lhs);
		};
		if operator.precedence() < min_precedence {
			return Ok(lhs);
		}
		tokens.next(); // Consume the operator

		let mut rhs = parse_primary_expression(tokens)?;

		// If the next operator binds stronger than this one, rhs is its lhs: e.g. in `a + b * c`, rhs becomes `b * c`.
		// The recursion takes all operators that bind stronger than this one, so that an operator with the same
		// precedence is left for this loop, which makes it left-associative.
		if let Ok(next_operator) = parse_operator(tokens.peek().cloned()) {
			if next_operator.precedence() > operator.precedence() {
				rhs = parse_binary_expression_rhs(rhs, operator.precedence() + 1, tokens)?;
			}
		}

		lhs = ast::Expression::BinaryExpression(ast::expression::BinaryExpression {
			lhs: Box::new(lhs),
			rhs: Box::new(rhs),
			operator,
		});
	}
}
