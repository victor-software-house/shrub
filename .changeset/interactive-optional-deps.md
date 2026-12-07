---
shrub: patch
---

`shrub-interactive` takes `indexmap` only with the `completion` feature and `radix_trie` only with `reedline`, the features whose code uses them. Both were required for every build, so the crate failed its own package check with the default features, where neither is used.
