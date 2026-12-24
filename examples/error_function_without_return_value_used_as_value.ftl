# Fails to compile: `exit` has no return value, but its result is used in an addition
#
# Compile this file using: cargo run -- compile examples/error_function_without_return_value_used_as_value.ftl
#@expect:compile-error=NoValue: Expression has no value, but is used as a value.


# 'Import' the exit function from the C standard library, without a return value
extern exit(status: int)

def main(): int {
	var x: int = (1 + exit(1))
	return 0
}
