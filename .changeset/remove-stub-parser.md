---
shrub: minor
---

The stub `winnow` parser is removed: it failed on every input, so no working behaviour changes. Gone with it are the `winnow-parser` feature and the `winnow_str` module of `shrub-parser`, and the `experimental-parser` feature of `shrub-core`, `shrub-shell` and `shrub`. The `--experimental-parser` flag is gone too. With one parser left there is nothing to choose, so `ParserImpl`, `ParserOptions::parser_impl`, the `parser_impl` setting of `Parser::builder` and the `parser` field and setting of the shell builder's `CreateOptions` are removed.
