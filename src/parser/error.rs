use core::fmt;

use thiserror::Error;

use crate::token::{Token, TokenKind};

/// The parser found a token (or the end of the input, if `found` is `None`) that is not one of the `expected` tokens.
#[derive(Debug, Clone, PartialEq, Error)]
pub struct Error {
	/// The tokens that would have been accepted.
	/// For tokens that carry a value, like [`TokenKind::Identifier`], only the kind is relevant, not the value.
	pub expected: Vec<TokenKind>,
	/// The token that was found instead, or `None` at the end of the input.
	pub found: Option<Token>,
}

impl fmt::Display for Error {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		if let Some(token) = &self.found {
			write!(f, "{} ", token.position)?;
		}
		match self.expected.as_slice() {
			[] => write!(f, "Unexpected token")?,
			[expected] => write!(f, "Expected token {}", token_kind_name(expected))?,
			[expected @ .., last] => {
				write!(f, "Expected one of the tokens ")?;
				for (i, kind) in expected.iter().enumerate() {
					if i > 0 {
						write!(f, ", ")?;
					}
					write!(f, "{}", token_kind_name(kind))?;
				}
				write!(f, " or {}", token_kind_name(last))?;
			},
		}
		match &self.found {
			Some(token) => write!(f, ", found {:?}", token.value),
			None => write!(f, ", found end of file"),
		}
	}
}

/// Returns the name of a token kind, without the value of tokens that carry one. An expected identifier is shown as
/// `Identifier` instead of `Identifier("")`.
fn token_kind_name(kind: &TokenKind) -> String {
	match kind {
		TokenKind::Identifier(_) => "Identifier".to_owned(),
		TokenKind::Float(_) => "Float".to_owned(),
		TokenKind::Int(_) => "Int".to_owned(),
		TokenKind::Comment(_) => "Comment".to_owned(),
		TokenKind::Text(_) => "Text".to_owned(),
		kind => format!("{:?}", kind),
	}
}
