---
shrub: patch
---

A negative index into an indexed array with gaps now counts back from one past the highest index, as bash does, so `a[5]=x; echo "${a[-1]}"` prints `x`. Reading, assigning and `unset` all follow this rule.

`declare -c` no longer panics when a value starts with a character of more than one byte, such as `élan`; the character is capitalized.

A process substitution argument such as `<(echo hi)` is displayed with one pair of parentheses instead of two.

A binary `test` expression such as `1 -eq 2` is displayed with its operator between the operands instead of before them.
