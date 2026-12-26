# Sums up the numbers from 1 to n in a loop and prints the result
#
# Run this file using: cargo run -- run examples/sum_to_n.ftl
#@expect:stdout=Sum of 1 to 100: 5050


# 'Import' the printf function from the C standard library. Only declared with a single int argument, since FTL has no
# variadic functions.
extern printf(format: text, n: int): int

def sum_to_n(n: int): int {
	var sum: int = 0
	var i: int = 1
	while (i < (n + 1)) {
		sum = (sum + i)
		i = (i + 1)
	}
	return sum
}

def main(): int {
	var result: int = sum_to_n(100)
	printf("Sum of 1 to 100: %d\n", result)
	return 0
}
