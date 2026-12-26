# Returns early from inside the body of an if, in the then branch and in the else branch
#
# Run this file using: cargo run -- run examples/return_in_if.ftl
#
# With the LLVM backend (`--backend llvm`), this fails: the body's `return` already terminates its basic block, and the
# emitter adds the branch to the merge block after it, which yields invalid IR (see the TODO in `if_else` in
# `src/emitter/llvm/mod.rs`).
#@expect:exit-code=42


extern exit(status: int): int

# Returns 1 for a negative number, else 2. Both returns end the body of a branch.
def sign_class(x: int): int {
	if (x < 0) {
		return 1
	} else {
		return 2
	}
	return 0
}

# Returns 40 if `x` is greater than 10. Otherwise, the function continues after the if, which has no else.
def at_least(x: int): int {
	if (x > 10) {
		return 40
	}
	return x
}

def main(): int {
	# 1 + 2 + 40 - 1 = 42
	exit(sign_class(0 - 5) + sign_class(5) + at_least(11) - 1)
}
