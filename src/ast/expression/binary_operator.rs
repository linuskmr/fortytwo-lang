use std::cmp::Ordering;

// TODO: Implement Copy for BinaryOperator? See parser::Parser::parse_binary_operation_rhs() at `If the next binary
//  operator binds stronger with rhs than with current, let it go with rhs`
/// A binary operator connecting a lhs and a rhs.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum BinaryOperator {
	/// Comparison if lhs is smaller/less than rhs (`<`).
	Less,
	/// Comparison if lhs is bigger/greater than rhs (`>`).
	Greater,
	/// Comparison if lhs is smaller/less than or equal to rhs (`<=`).
	LessEqual,
	/// Comparison if lhs is bigger/greater than or equal to rhs (`>=`).
	GreaterEqual,
	/// Addition (`+`).
	Add,
	/// Subtraction (`-`).
	Subtract,
	/// Multiplication (`*`)
	Multiply,
	/// Division (`/`)
	Divide,
	Equal,
	NotEqual,
}

impl BinaryOperator {
	/// How strongly the operator binds its operands. An operator with a higher precedence binds stronger, e.g. `*`
	/// binds stronger than `+`, so `a + b * c` is `a + (b * c)`. Operators with the same precedence are
	/// left-associative: `a - b - c` is `(a - b) - c`.
	pub fn precedence(&self) -> u8 {
		match self {
			BinaryOperator::Equal | BinaryOperator::NotEqual => 5,
			BinaryOperator::Less | BinaryOperator::Greater | BinaryOperator::LessEqual | BinaryOperator::GreaterEqual => {
				10
			},
			BinaryOperator::Add | BinaryOperator::Subtract => 20,
			BinaryOperator::Multiply | BinaryOperator::Divide => 30,
		}
	}
}

/// Compares the [precedence](BinaryOperator::precedence) of operators.
impl PartialOrd for BinaryOperator {
	fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
		self.precedence().partial_cmp(&other.precedence())
	}
}
