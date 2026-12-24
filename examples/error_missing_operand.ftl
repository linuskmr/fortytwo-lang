# Fails to compile: the addition is missing its right-hand operand
#
# Compile this file using: cargo run -- compile examples/error_missing_operand.ftl
#@expect:compile-error=Expected one of the tokens Identifier, Float, Int, Text or OpeningParentheses, found ClosingParentheses


def main(): int {
	var x: int = (1 +)
	return x
}
