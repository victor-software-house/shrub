---
shrub: minor
---

Three fields of the syntax tree in `shrub-parser` that were named `value` now say what they hold. `Word::value` and `UnexpandedArithmeticExpr::value` are `text`: each holds the text as written. `CaseClauseCommand::value` is `word`, the word of `case word in`. The serialized names follow the Rust names.
