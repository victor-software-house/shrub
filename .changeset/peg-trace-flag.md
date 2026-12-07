---
shrub: minor
---

The `debug-tracing` feature of `shrub-parser` is gone. To print each rule the `peg` parsers try, build with `RUSTFLAGS="--cfg shrub_peg_trace"` instead.
