---
shrub: patch
---

The pipes of a new coprocess take the lowest descriptor numbers the shell has closed, instead of always taking unused numbers until the limit of 1024.
