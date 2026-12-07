---
shrub: patch
---

Functions whose result is the point of the call are marked `#[must_use]`, so a caller that drops one gets a compiler warning. The code follows more of the shared lint table; behaviour does not change.
