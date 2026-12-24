# Prints strings: a literal, a variable and a function parameter, with escaped characters
#
# Run this file using: cargo run -- run examples/strings.ftl
#@expect:stdout=Hello, "FortyTwo"!
#@expect:stdout=C:\ftl\examples
#@expect:stdout="two
#@expect:stdout=lines"


# 'Import' the puts function from the C standard library. It prints a string followed by a newline.
extern puts(s: text): int
# Only declared with a single string argument, since FTL has no variadic functions.
extern printf(format: text, s: text): int

def print_quoted(s: text) {
	printf("\"%s\"\n", s)
}

def main(): int {
	puts("Hello, \"FortyTwo\"!")
	var path: text = "C:\\ftl\\examples"
	puts(path)
	print_quoted("two\nlines")
	return 0
}
