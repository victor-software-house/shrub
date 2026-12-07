---
shrub: patch
---

Public types implement `Debug`. `kill -n` with a signal number above `i32::MAX` reports an invalid signal number; it used to wrap the number and could send the signal it wrapped to.
