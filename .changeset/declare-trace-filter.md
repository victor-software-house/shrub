---
shrub: patch
---

`declare -r` with no names lists every readonly variable, and `declare -t` lists only traced variables, as bash does.
Before, the trace filter read the readonly option, so `declare -r` listed only variables that were both readonly and traced.
