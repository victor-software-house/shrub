## 🧪 End-to-end suites

**❌ 2/4 adapters passed** · 49 tests · 41 ✅ (85.4%) · 2 ❌ · 5 ❎ · 1 ⏩ · ⏱ 1m43.0s

|    | adapter | % pass | ✅ pass | ❌ fail | ❎ xfail | ⏩ skip | ⏱ time |
|:--:|---------|-------:|--------:|--------:|---------:|--------:|--------:|
| 🟡 | atuin | 80.0% | 4 |  | 1 |  | 7.0s |
| ❌ | fzf | 87.9% | 29 | 1 | 3 | 1 | 1m35.0s |
| 💥 | nvm | — | — | — | — | — | 1.0s |
| 📊 | bash-completion | 80.0% | 8 | 1 | 1 |  | 5m00.0s |

<details open><summary>❌ fzf · 1 failed</summary>

- `test_ctrl_r_delete`
  ```
  Expected: "foo"
    Actual: ""
  ```
  Reproduce: `cargo xtask test e2e fzf -- -n /test_ctrl_r_delete/`
</details>

<details open><summary>🎉 fzf · 1 passed unexpectedly: remove from e2e/fzf/xfail-list.txt</summary>

- `test_alt_c`
</details>

<details><summary>⏩ fzf · 1 did not run</summary>

- `test_ctrl_r_abort`
</details>

<details open><summary>💥 nvm · run error</summary>

```
container build failed
```
</details>

<details><summary>❌ bash-completion · 1 failed</summary>

- `test_1`
</details>
