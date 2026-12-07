---
shrub: patch
---

`shrub-builtins` built with a subset of its builtin features pulls in less and always compiles. `uucore`, `rlimit` and `procfs` are optional and come with `builtin.printf`, `builtin.ulimit` and `builtin.umask`; `builtin.popd` and `builtin.pushd` enable `builtin.dirs`, whose directory stack they use; and `uucore` is built without its unused `signals` feature.
