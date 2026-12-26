use super::{Error, Result};
use crate::{
	ast::expression::BinaryOperator,
	source::PositionContainer,
	token::{Token, TokenKind},
};

pub(crate) fn parse_identifier(token: Option<Token>) -> Result<PositionContainer<String>> {
	match token {
		Some(Token { position, value: TokenKind::Identifier(ident) }) => Ok(PositionContainer::new(ident, position)),
		_ => Err(Error { expected: vec![TokenKind::Identifier(String::new())], found: token }),
	}
}

pub(crate) fn parse_opening_parenthesis(token: Option<Token>) -> Result<()> {
	match token.as_deref() {
		Some(TokenKind::OpeningParentheses) => Ok(()),
		_ => Err(Error { expected: vec![TokenKind::OpeningParentheses], found: token }),
	}
}

pub(crate) fn parse_closing_parenthesis(token: Option<Token>) -> Result<()> {
	match token.as_deref() {
		Some(TokenKind::ClosingParentheses) => Ok(()),
		_ => Err(Error { expected: vec![TokenKind::ClosingParentheses], found: token }),
	}
}

pub(crate) fn parse_colon(token: Option<Token>) -> Result<()> {
	match token.as_deref() {
		Some(TokenKind::Colon) => Ok(()),
		_ => Err(Error { expected: vec![TokenKind::Colon], found: token }),
	}
}

pub(crate) fn parse_comma(token: Option<Token>) -> Result<()> {
	match token.as_deref() {
		Some(TokenKind::Comma) => Ok(()),
		_ => Err(Error { expected: vec![TokenKind::Comma], found: token }),
	}
}

pub(crate) fn parse_semicolon(token: Option<Token>) -> Result<()> {
	match token.as_deref() {
		Some(TokenKind::Semicolon) => Ok(()),
		_ => Err(Error { expected: vec![TokenKind::Semicolon], found: token }),
	}
}

pub(crate) fn parse_opening_curly_parenthesis(token: Option<Token>) -> Result<()> {
	match token.as_deref() {
		Some(TokenKind::OpeningCurlyBraces) => Ok(()),
		_ => Err(Error { expected: vec![TokenKind::OpeningCurlyBraces], found: token }),
	}
}

pub(crate) fn parse_closing_curly_parenthesis(token: Option<Token>) -> Result<()> {
	match token.as_deref() {
		Some(TokenKind::ClosingCurlyBraces) => Ok(()),
		_ => Err(Error { expected: vec![TokenKind::ClosingCurlyBraces], found: token }),
	}
}

pub(crate) fn parse_variable_declaration(token: Option<Token>) -> Result<()> {
	match token.as_deref() {
		Some(TokenKind::Var) => Ok(()),
		_ => Err(Error { expected: vec![TokenKind::Var], found: token }),
	}
}

pub(crate) fn parse_equal(token: Option<Token>) -> Result<()> {
	match token.as_deref() {
		Some(TokenKind::Equal) => Ok(()),
		_ => Err(Error { expected: vec![TokenKind::Equal], found: token }),
	}
}

pub(crate) fn parse_if(token: Option<Token>) -> Result<()> {
	match token.as_deref() {
		Some(TokenKind::If) => Ok(()),
		_ => Err(Error { expected: vec![TokenKind::If], found: token }),
	}
}

pub(crate) fn parse_struct(token: Option<Token>) -> Result<()> {
	match token.as_deref() {
		Some(TokenKind::Struct) => Ok(()),
		_ => Err(Error { expected: vec![TokenKind::Struct], found: token }),
	}
}

pub(crate) fn parse_while(token: Option<Token>) -> Result<()> {
	match token.as_deref() {
		Some(TokenKind::While) => Ok(()),
		_ => Err(Error { expected: vec![TokenKind::While], found: token }),
	}
}

/// The tokens [`parse_operator`] accepts.
const OPERATORS: [TokenKind; 10] = [
	TokenKind::Plus,
	TokenKind::Minus,
	TokenKind::Star,
	TokenKind::Slash,
	TokenKind::Equal,
	TokenKind::NotEqual,
	TokenKind::Less,
	TokenKind::Greater,
	TokenKind::LessEqual,
	TokenKind::GreaterEqual,
];

pub(crate) fn parse_operator(token: Option<Token>) -> Result<PositionContainer<BinaryOperator>> {
	match token {
		Some(token) => Ok(PositionContainer {
			position: token.position.clone(),
			value: match token.value {
				TokenKind::Plus => BinaryOperator::Add,
				TokenKind::Minus => BinaryOperator::Subtract,
				TokenKind::Star => BinaryOperator::Multiply,
				TokenKind::Slash => BinaryOperator::Divide,
				TokenKind::Equal => BinaryOperator::Equal,
				TokenKind::NotEqual => BinaryOperator::NotEqual,
				TokenKind::Less => BinaryOperator::Less,
				TokenKind::LessEqual => BinaryOperator::LessEqual,
				TokenKind::Greater => BinaryOperator::Greater,
				TokenKind::GreaterEqual => BinaryOperator::GreaterEqual,
				_ => return Err(Error { expected: OPERATORS.to_vec(), found: Some(token) }),
			},
		}),
		None => Err(Error { expected: OPERATORS.to_vec(), found: token }),
	}
}
