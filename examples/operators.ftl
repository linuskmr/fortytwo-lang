# Tests the comparison operators, operator precedence, binary expressions as call arguments and in variable
# declarations, and comments inside a function body
#
# Run this file using: cargo run -- run examples/operators.ftl
#@expect:stdout=1 < 2: 1
#@expect:stdout=2 < 1: 0
#@expect:stdout=2 > 1: 1
#@expect:stdout=1 > 2: 0
#@expect:stdout=1 <= 2: 1
#@expect:stdout=2 <= 2: 1
#@expect:stdout=3 <= 2: 0
#@expect:stdout=2 >= 1: 1
#@expect:stdout=2 >= 2: 1
#@expect:stdout=1 >= 2: 0
#@expect:stdout=2 + 3 * 4: 14
#@expect:stdout=(2 + 3) * 4: 20
#@expect:stdout=20 - 6 - 4: 10
#@expect:stdout=2 * 3 - 4 * 5 - 1: -15
#@expect:stdout=1 + 2 < 4: 1
#@expect:stdout=1 = 1 + 1 < 3: 1
#@expect:stdout=true float comparisons: 6


extern printf(format: text, n: int): int

def main(): int {
	# Comparisons of ints are 1 if true, else 0
	printf("1 < 2: %d\n", 1 < 2)
	printf("2 < 1: %d\n", 2 < 1)
	printf("2 > 1: %d\n", 2 > 1)
	printf("1 > 2: %d\n", 1 > 2)
	printf("1 <= 2: %d\n", 1 <= 2)
	printf("2 <= 2: %d\n", 2 <= 2)
	printf("3 <= 2: %d\n", 3 <= 2)
	printf("2 >= 1: %d\n", 2 >= 1)
	printf("2 >= 2: %d\n", 2 >= 2)
	printf("1 >= 2: %d\n", 1 >= 2)

	# Precedence: `*` and `/` bind stronger than `+` and `-`, which bind stronger than comparisons, which bind
	# stronger than `=` and `=/=`. Operators of the same precedence are left-associative.
	printf("2 + 3 * 4: %d\n", 2 + 3 * 4)
	printf("(2 + 3) * 4: %d\n", (2 + 3) * 4)
	var difference: int = 20 - 6 - 4 # A comment after an instruction
	printf("20 - 6 - 4: %d\n", difference)
	printf("2 * 3 - 4 * 5 - 1: %d\n", 2 * 3 - 4 * 5 - 1)
	printf("1 + 2 < 4: %d\n", 1 + 2 < 4)
	printf("1 = 1 + 1 < 3: %d\n", 1 = 1 + 1 < 3)

	# Comparisons of floats, as conditions. Each true comparison adds 1, each false one 100.
	var x: float = 1.5
	var y: float = 2.5
	var trues: int = 0
	if (x < y) {
		trues = trues + 1
	}
	if (x > y) {
		trues = trues + 100
	}
	if (x <= y) {
		trues = trues + 1
	}
	if (x <= x) {
		trues = trues + 1
	}
	if (x >= y) {
		trues = trues + 100
	}
	if (y >= x) {
		trues = trues + 1
	}
	if (x = x) {
		trues = trues + 1
	}
	if (x =/= y) {
		trues = trues + 1
	}
	printf("true float comparisons: %d\n", trues)
	return 0
	# A comment at the end of the body
}
