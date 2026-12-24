# Exits with a 'special', calculated exit code
#
# Run this file using: cargo run -- run examples/exit_code_arithmetic.ftl
#@expect:exit-code=42


# 'Import' the exit function from the C standard library
extern exit(status: int): int

def main(): int {
	var code: int = (20 * 2 + 2)
	exit(code)
}
