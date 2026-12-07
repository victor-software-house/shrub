---
shrub: patch
---

The exported macro `minus_or_plus_flag_arg!` takes the `+` form of its flag as a fourth argument. On Windows and WebAssembly, `shrub_core::sys` exports only the functions those targets use: the stubs that nothing called are gone, and the WebAssembly filesystem functions sit in the wasm module.
