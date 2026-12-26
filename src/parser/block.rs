use std::iter::Peekable;

use super::Result;
use crate::{
	ast::Instruction,
	parser::{helper, instruction::parse_instruction},
	token::{Token, TokenKind},
};

pub fn parse_block(tokens: &mut Peekable<impl Iterator<Item = Token>>) -> Result<Vec<Instruction>> {
	let mut block: Vec<Instruction> = Vec::new();
	helper::parse_opening_curly_parenthesis(tokens.next())?;
	while let Some(token) = tokens.peek() {
		match **token {
			TokenKind::ClosingCurlyBraces => {
				tokens.next(); // Consume TokenKind::ClosingCurlyBraces
				break; // End of block
			},
			// Comments are skipped, like at the top level
			TokenKind::Comment(_) => {
				tokens.next();
				continue;
			},
			_ => (),
		}
		let instruction = parse_instruction(tokens)?;
		block.push(instruction);
	}
	Ok(block)
}
