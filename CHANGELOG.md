# Changelog

## shrub [0.8.0-rc.11](https://github.com/victor-software-house/shrub/compare/v0.8.0-rc.10...v0.8.0-rc.11) - 2026-12-07

- `declare -r` with no names lists every readonly variable, and `declare -t` lists only traced variables, as bash does.
  Before, the trace filter read the readonly option, so `declare -r` listed only variables that were both readonly and traced ([`65c5a20`](https://github.com/victor-software-house/shrub/commit/65c5a20241648c02f53170c44a8f7f1a14425e70)).
- The pipes of a new coprocess take the lowest descriptor numbers the shell has closed, instead of always taking unused numbers until the limit of 1024 ([`6b64473`](https://github.com/victor-software-house/shrub/commit/6b6447328534ee3689221e879ea3ce71ec9f6e0e)).

## shrub [0.8.0-rc.10](https://github.com/victor-software-house/shrub/compare/v0.8.0-rc.9...v0.8.0-rc.10) - 2026-12-07

- A negative index into an indexed array with gaps now counts back from one past the highest index, as bash does, so `a[5]=x; echo "${a[-1]}"` prints `x`. Reading, assigning and `unset` all follow this rule ([`9e6e47e`](https://github.com/victor-software-house/shrub/commit/9e6e47ece43642c9100ec66223840cfc3ce0e3c1)).

  `declare -c` no longer panics when a value starts with a character of more than one byte, such as `élan`; the character is capitalized.

  A process substitution argument such as `<(echo hi)` is displayed with one pair of parentheses instead of two.

  A binary `test` expression such as `1 -eq 2` is displayed with its operator between the operands instead of before them.

## shrub [0.8.0-rc.9](https://github.com/victor-software-house/shrub/compare/v0.8.0-rc.8...v0.8.0-rc.9) - 2026-12-07

- The `debug-tracing` feature of `shrub-parser` is gone. To print each rule the `peg` parsers try, build with `RUSTFLAGS="--cfg shrub_peg_trace"` instead ([`50643dd`](https://github.com/victor-software-house/shrub/commit/50643dd62b7cfea79228e8054a9081e3bbe1f0bc)).
- The stub `winnow` parser is removed: it failed on every input, so no working behaviour changes. Gone with it are the `winnow-parser` feature and the `winnow_str` module of `shrub-parser`, and the `experimental-parser` feature of `shrub-core`, `shrub-shell` and `shrub`. The `--experimental-parser` flag is gone too. With one parser left there is nothing to choose, so `ParserImpl`, `ParserOptions::parser_impl`, the `parser_impl` setting of `Parser::builder` and the `parser` field and setting of the shell builder's `CreateOptions` are removed ([`d042261`](https://github.com/victor-software-house/shrub/commit/d0422612b493a40b2ea8ad31d41349340c871b41)).

## shrub [0.8.0-rc.8](https://github.com/victor-software-house/shrub/compare/v0.8.0-rc.7...v0.8.0-rc.8) - 2026-12-07

- Three fields of the syntax tree in `shrub-parser` that were named `value` now say what they hold. `Word::value` and `UnexpandedArithmeticExpr::value` are `text`: each holds the text as written. `CaseClauseCommand::value` is `word`, the word of `case word in`. The serialized names follow the Rust names ([`7f4d9ef`](https://github.com/victor-software-house/shrub/commit/7f4d9ef1c8af2a38cdd3ba06de26a0e3bdd18982)).

## shrub [0.8.0-rc.7](https://github.com/victor-software-house/shrub/compare/v0.8.0-rc.6...v0.8.0-rc.7) - 2026-12-07

- Public names that ended in a word that fits anything (`Kind`, `Type`, `Info`, `Item`, `Value`, `Data`, `Helper`, `Manager`) now say what they are. The words the shell's own vocabulary uses stay: `ShellValue`, `AssignmentValue`, `CaseItem` and a field named `value`. In `shrub-core`: `SourceInfo` is `SourceOrigin` (module `sourceorigin`, fields `source_origin`), `ErrorKind` is `Failure` with `Error::failure()`, and its variants `RedirectionFailure`, `ChildCreationFailure`, `PrintfFailure`, `UnexpectedScopeType`, `TooMuchData` and `HistoryItemNotFound` are `FailedRedirection`, `FailedToCreateChild`, `FailedPrintf`, `UnexpectedScope`, `InputTooLarge` and `HistoryEventNotFound`. `history::Item` is `Event` (`EventTimestamp`, `History::delete_event_by_id`, `remove_nth_event`, `FlushOptions::unsaved_events_only`, `max_events`), `JobManager` is `JobTable`, `ShellValueUnsetType` is `DeclaredShape`, `ShellOptionKind` is `OptionNamespace`, `builtins::ContentType` is `HelpFormat`, `callstack::FrameType` and `ScriptCallType` are `FrameOrigin` and `ScriptInvocation`, `snapshot::NotKeptKind` and `StateKind` are `UncopiedResource` and `RestoreStep`, the module `int_utils` is `radix`, and `ShellVariable::resolve_value`, `ShellValue::element_values` and `PathCache::to_value` are `resolve`, `elements` and `to_associative_array`. In `shrub-parser`: `SourceInfo` is `SourceName`, `CompoundListItem` is `CompoundTerm`, `CommandPrefixOrSuffixItem` is `CommandAffix`, `IoFileRedirectKind` is `IoFileRedirectOperator`, `ProcessSubstitutionKind` is `ProcessSubstitutionDirection`, `ExtendedGlobKind` is `ExtglobOperator`, `ParameterTestType` is `ParameterTest`, `SubstringMatchKind` is `MatchScope`, `KeySequenceItem` is `KeyToken`, the `ParameterExpr` fields `test_type`, `default_value`, `alternative_value` and `match_kind` are `test`, `word`, `word` and `scope`, and `ForClauseCommand.values` is `words`. In `shrub-interactive`, `HighlightKind` is `SyntaxRole` and `HighlightSpan.kind` is `role`. In `shrub-shell`, `InputBackendType` is `InputBackendName` and `CommandLineArgs::default_values` is `defaults`. Serialized names follow the Rust names, so the serialized AST and call stack change with them, and `Frame::origin` is no longer written as `frame_type` ([`0451ccc`](https://github.com/victor-software-house/shrub/commit/0451ccc9cc07ffb41cb2eab420508a0a074c08e2)).

## shrub [0.8.0-rc.6](https://github.com/victor-software-house/shrub/compare/v0.8.0-rc.5...v0.8.0-rc.6) - 2026-12-07

- No function takes a `bool` whose meaning a call does not show, so several public signatures change. In `shrub-parser`, `pattern_to_regex_str` and `pattern_has_glob_metacharacters` take a `GlobSyntax`, and `ParseError::to_pretty_error` is now `into_pretty_error`. In `shrub-core`, `ShellVariable::assign` and `assign_at_index` take an `AssignmentMode`, `History::flush` takes `FlushOptions`, `compose_spawn` takes a `CommandEnvironment`, `Shell::find_executables_in_path_with_prefix` takes a `CaseSensitivity`, `Frame::frame_type` is now `Frame::origin`, and `ExecutionExitCode::is_success` takes `self` by value. These no longer return a `Result`, because they could not fail: `History::add`, `get_by_id`, `delete_item_by_id`, `clear` and `search`, `Shell::start_interactive_session`, `Shell::add_to_history`, `Job::poll_done` and `JobManager::poll`. In `shrub-interactive`, `ShellError::ShellError` is now `ShellError::Shell`, and `ReedlineInputBackend::new` returns `Self`. In `shrub-shell`, `load_config` takes a `ConfigLoadBehavior` ([`f0e9996`](https://github.com/victor-software-house/shrub/commit/f0e999675996dff6fc7f5971272e8369fa2a4309)).

## shrub [0.8.0-rc.5](https://github.com/victor-software-house/shrub/compare/v0.8.0-rc.4...v0.8.0-rc.5) - 2026-12-07

- The exported macro `minus_or_plus_flag_arg!` takes the `+` form of its flag as a fourth argument. On Windows and WebAssembly, `shrub_core::sys` exports only the functions those targets use: the stubs that nothing called are gone, and the WebAssembly filesystem functions sit in the wasm module ([`8a1066f`](https://github.com/victor-software-house/shrub/commit/8a1066fd51e42f822b055db7df4c823428a19310)).

## shrub [0.8.0-rc.4](https://github.com/victor-software-house/shrub/compare/v0.8.0-rc.3...v0.8.0-rc.4) - 2026-12-07

- `shrub-builtins` built with a subset of its builtin features pulls in less and always compiles. `uucore`, `rlimit` and `procfs` are optional and come with `builtin.printf`, `builtin.ulimit` and `builtin.umask`; `builtin.popd` and `builtin.pushd` enable `builtin.dirs`, whose directory stack they use; and `uucore` is built without its unused `signals` feature ([`cafd7c8`](https://github.com/victor-software-house/shrub/commit/cafd7c8eea3e30b5122de2732214312cd7898761)).
- Public types implement `Debug`. `kill -n` with a signal number above `i32::MAX` reports an invalid signal number; it used to wrap the number and could send the signal it wrapped to ([`af3afeb`](https://github.com/victor-software-house/shrub/commit/af3afebd205ab6e7440b2874fcbe4f0efaafd263)).

## shrub [0.8.0-rc.3](https://github.com/victor-software-house/shrub/compare/v0.8.0-rc.2...v0.8.0-rc.3) - 2026-12-07

- Functions whose result is the point of the call are marked `#[must_use]`, so a caller that drops one gets a compiler warning. The code follows more of the shared lint table; behaviour does not change ([`8640a4a`](https://github.com/victor-software-house/shrub/commit/8640a4aea397ee793ab8d0fba67a852c572db755)).

## shrub [0.8.0-rc.2](https://github.com/victor-software-house/shrub/compare/v0.8.0-rc.1...v0.8.0-rc.2) - 2026-12-07

- `shrub-interactive` takes `indexmap` only with the `completion` feature and `radix_trie` only with `reedline`, the features whose code uses them. Both were required for every build, so the crate failed its own package check with the default features, where neither is used ([`e9c08e1`](https://github.com/victor-software-house/shrub/commit/e9c08e15badc2f59d09fe29e65a50a3ecedf5aac)).

## shrub 0.8.0-rc.1

- The experimental listing and read-window builtins follow their programs more closely: ([`a5b4c71`](https://github.com/victor-software-house/shrub/commit/a5b4c71a092265c0418e79e82c92d8a7a547fc0f)).

  - `ls` with several operands lists each in the order given under its own header, and passes `--` before a path it hands to the `ls` program; GNU's `-I`, `-T` and `-w` keep their values.
  - `tree` marks a directory it cannot read where it stands and goes on, does not descend into a lister's entry whose name is not one path component, and walks on a thread of its own through `ShellTasks::spawn_blocking`, now public in `shrub-core`.
  - `cat` with a windowed operand reads every operand from one stream, so `-n` and `-s` span files; `-n` is not taken as taking a value; `head` and `tail` honour `-q` and `-v`, and pass `--` before a path.
- A program that embeds shrub can list some directories itself.
  `shrub_core::listing::DirectoryLister` answers for the directories it knows, one `ListedEntry` per entry with the line a listing shows, and the embedder sets it in `RuntimeOptions::directory_lister`.
  Two experimental builtins ask it first, each behind its own feature of `shrub-experimental-builtins`, off by default: ([`be3f8e1`](https://github.com/victor-software-house/shrub/commit/be3f8e1c80304a080e12706254d8c8e20ac4ac46)).

  - `ls` (`builtin.ls`) prints the lister's lines for a directory it answers for, and runs the `ls` program in `PATH` with the same arguments for any other path.
  - `tree` (`builtin.tree`, with `-a` and `-L`) prints a directory tree, descending through the lister where it answers and through the file system elsewhere.
- shrub formats and stores times with `jiff` instead of `chrono`, which RUSTSEC-2026-0543 marks unmaintained.
  This breaks `shrub-core`'s API: `shrub_core::history::ItemTimestamp` is now `jiff::Timestamp`, and `ErrorKind` gains `TimeFormatError`.
  `shrub_core::time_format::format_local` formats a timestamp in the system time zone, as the prompt's `\D{format}` and `HISTTIMEFORMAT` do.
  Their conversions still print as in the POSIX locale.
  An unknown conversion now prints as written, as glibc's `strftime` leaves it, where it used to stop the shell with a panic.
  `%f`, which `strftime` lacks, now prints the fraction of a second without trailing zeros, where `chrono` padded it to nine digits ([`2fcc1ac`](https://github.com/victor-software-house/shrub/commit/2fcc1ac12d61b3de16728f0b639e5494dbd5ea34)).
- A program that embeds shrub can serve a file from a later first byte, such as an output whose oldest bytes it dropped in place.
  `shrub_core::window::ReadWindow` names the first byte to read of the files it answers for, and the embedder sets it in `RuntimeOptions::read_window`.
  Three experimental builtins ask it first, each behind its own feature of `shrub-experimental-builtins`, off by default: `cat` (`builtin.cat`), `head` (`builtin.head`) and `tail` (`builtin.tail`).
  Each runs the program of its name in `PATH`; a file the window answers for is opened at that byte and given to the program on its standard input, so the program's options and output stay, and `head` and `tail` print a header per file when given several ([`29511ca`](https://github.com/victor-software-house/shrub/commit/29511ca0a661cfd2e56d575d4e552fc9ad59b0ee)).
- The interactive shell's line editor moves to reedline 0.53.0, which drops `chrono`.
  History times reach reedline in milliseconds since the epoch, its new `HistoryTimestamp` ([`a4cc192`](https://github.com/victor-software-house/shrub/commit/a4cc1928e5ff39f94d69a6cb59be0e042a581843)).
- The coreutils builtins and `shrub-builtins` move to uutils 0.13.0.
  uucore 0.13.0 depends on procfs without its default features, so `chrono`, which RUSTSEC-2026-0543 marks unmaintained, is no longer a dependency on Linux ([`d380f92`](https://github.com/victor-software-house/shrub/commit/d380f9206d1b91b2700bae663999b52cd2476242)).

## shrub 0.7.0

- A new crate, `shrub-process`, launches processes for shrub and for programs that embed it: one spawn request, `Spawn`, started by `spawn` or `exec`, with the child setup that runs between the fork and exec (the cgroup join, the open-file and process limits, the process counts, the descriptor map, the process group and the terminal) behind safe functions.
A request with no setup step and no extra descriptor starts with `posix_spawn`, Linux included; `Spawn::sh_fallback` asks for the shell's rule, a file with no `#!` line run with `/bin/sh`, which on Linux needs a fork and exec.
`shrub-core` now runs every external command through it, with that fallback, so a program that embeds shrub launches its own processes exactly as the shell does, without the interpreter and without unsafe code of its own.

Breaking changes in `shrub-core`, each caller updated here:

- `commands::compose_std_command`, which returned a `std::process::Command`, is now `commands::compose_spawn`, which returns a `shrub_process::Spawn`. Its callers, the external command path in `shrub-core` and the `exec` builtin in `shrub-builtins`, use it.
- `SpawnOptions`, `PidsLimit`, `SpawnedProcess` and `SpawnGuard` are defined in `shrub-process`; `shrub_core::options` re-exports them under the same names.
- The `sys::commands` extension traits `CommandFdInjectionExt`, `CommandFgControlExt`, `CommandCgroupExt`, `CommandOpenFileLimitExt`, `CommandProcessLimitExt` and `CommandPidsLimitsExt` are gone; their steps are `shrub-process`'s. `commands::process_error` maps a `shrub_process::Error` to a shell error.
- A setup step the platform cannot take now fails the spawn, in `shrub_process::spawn` or `exec`, rather than the composition ([#77](https://github.com/victor-software-house/shrub/pull/77)).

## shrub 0.6.2

- `Shell::tasks` returns a handle to every task a shell and its subshells start: background jobs, coprocesses, pipeline stages, and command and process substitutions. `ShellTasks::abort` aborts them and every one started later, and `ShellTasks::abort_and_wait` also completes once each has ended, so an embedder that stops a command stops what the command started in the background too. A copy from `Shell::fork_state` has tasks of its own ([#73](https://github.com/victor-software-house/shrub/pull/73)).

## shrub 0.6.1

- On macOS, an external command with no descriptor beyond standard input, output and error no longer registers an empty descriptor mapping, so when no other step needs to run between the fork and exec, the standard library starts it with `posix_spawn` instead of fork and exec ([#71](https://github.com/victor-software-house/shrub/pull/71)).

## shrub 0.6.0

- `SpawnOptions::process_limit` sets each external command's soft and hard `RLIMIT_NPROC` after its fork and before its program runs, or keeps its hard limit when that is lower, so the kernel refuses a fork by the command or its descendants once the user id holds that many processes; root and a process with `CAP_SYS_RESOURCE` or `CAP_SYS_ADMIN` are not bound.
Only Linux sets it; on another platform, setting it fails every external command.
The `exec` builtin refuses to replace the shell while it is set, since a failed exec would leave the shell under a hard limit it cannot raise.
Breaking: `SpawnOptions` gains a public field, so a struct expression that names every field must add `process_limit`; one that ends in `..SpawnOptions::default()` is unchanged ([#61](https://github.com/victor-software-house/shrub/pull/61)).

## shrub 0.5.0

- `SpawnOptions::before_spawn` is called before each external command is spawned, and the shell holds the `SpawnGuard` it returns until `on_spawn` has returned, or until the spawn fails.
An embedder that reaps processes it did not spawn, such as a child subreaper, holds a lock in the guard, so it never reaps a child that exited before `on_spawn` told it the child is the shell's.
Breaking: `SpawnOptions` gains a public field, so a struct expression that names every field must add `before_spawn`; one that ends in `..SpawnOptions::default()` is unchanged ([#59](https://github.com/victor-software-house/shrub/pull/59)).

## shrub 0.4.0

- `Shell::fork_state` returns a copy of the shell's state at the same level, not as a subshell: the copy keeps the shell's depth, so `$BASH_SUBSHELL` is unchanged and `exec` replaces the process instead of running as `command`.
Like `Clone::clone`, the copy starts with an empty job table, so a job it starts with `&` belongs to the copy alone.
An embedder can run a command in the copy and then keep it in place of the shell or drop it.
The `fork-state-cost` example of `shrub-shell` times `fork_state` and `clone` on a shell with 200 variables, 50 functions and a directory stack, next to one run of the external `true` program, found on `PATH` ([#49](https://github.com/victor-software-house/shrub/pull/49)).
- Each module with unsafe code now says why safe code cannot do its job, and each `unsafe` block's `SAFETY:` comment names the callee's preconditions and how they are met.
A child that takes the foreground no longer calls `std::io::stdin()` between the fork and `exec`, whose first call allocates; it calls `tcsetpgrp` on descriptor 0, and still ignores its failure.
A child that leads a session builds its `setsid` and `TIOCSCTTY` errors from the errno instead of allocating a message, so the spawn error is the OS error alone.
`sys::fd::try_get_file_for_open_fd` and `try_iter_open_fds` duplicate a descriptor number with `fcntl(F_DUPFD_CLOEXEC)` instead of borrowing a descriptor that may have closed ([#51](https://github.com/victor-software-house/shrub/pull/51)).

## shrub 0.3.1

- The lockfile moves tokio from 1.53.2 to 1.53.3, the fixed release for [RUSTSEC-2026-0386](https://rustsec.org/advisories/RUSTSEC-2026-0386), an unsound `AsyncFd` constructor.
shrub does not use `AsyncFd`; the update clears the advisory for builds that use the lockfile, such as `cargo install --locked` ([#54](https://github.com/victor-software-house/shrub/pull/54)).

## shrub 0.3.0

- `RuntimeOptions` gains `max_kept_descriptors`, the most file descriptors above standard error a shell keeps across commands, and `CreateOptions::max_kept_descriptors` sets it; left unset, as in `CreateOptions::default()`, it is `options::DEFAULT_MAX_KEPT_DESCRIPTORS` (64).
An `exec` redirection or a `coproc` that would keep more fails, and the shell keeps the descriptors it had, so a script that opens descriptors in a loop cannot exhaust the process that embeds the shell.
A change that does not grow the set is allowed even above the cap, so a script can still close descriptors; `None` keeps any number, as before.
The cap is a shell option, so pipeline stages and subshells, which run on copies of the shell, carry it.
Breaking: `Shell::replace_open_files` now returns a `Result`, and `ErrorKind` gains `TooManyKeptDescriptors`, which a `match` over every variant must handle ([#40](https://github.com/victor-software-house/shrub/pull/40)).
- `SpawnOptions` gains `open_file_limit`, the soft `RLIMIT_NOFILE` each external process gets, set after the fork and before its program runs, so an embedder that raised its own soft limit can give its children the one it started with.
A value above the hard limit sets the hard limit; `None`, the default, leaves the inherited limit, and on a platform without resource limits setting it fails every external command ([#41](https://github.com/victor-software-house/shrub/pull/41)).
- `SpawnOptions` gains `pids_limits`, a list of `options::PidsLimit` (an open `pids.current` file and the highest count allowed) that each external process checks after it joins `cgroup_procs` and before its program runs.
The kernel does not apply `pids.max` to a process that moves into a cgroup, so a child whose count is above a limit, or cannot be read, fails its spawn without running its program: the command fails to execute, with status 126, and `on_spawn` is not called.
The check reads only descriptors opened before the fork, allocates nothing, and returns an error instead of exiting, and the `exec` builtin refuses to replace the shell while the list is non-empty, with status 126 and before any step runs, because in the shell's own process a count would include every thread of the shell; an empty list, the default, checks nothing, and on a platform without the check a non-empty list fails every external command ([#42](https://github.com/victor-software-house/shrub/pull/42)).

## shrub 0.2.0

- `Shell::snapshot` copies the state a command can change into a `snapshot::ShellSnapshot`, and `Shell::restore_snapshot` applies one to a fresh shell, so an embedder can carry a shell across a process restart or an upgrade.
A snapshot holds the working directory, global variables with their attributes, functions, aliases, traps, `set -o` and `shopt` options, disabled builtins, the directory stack, the positional parameters and `$?`; it names the background jobs, file descriptors above 2 and functions it could not copy.
It is plain data with no serialization of its own, and `SnapshotOptions` leaves out the variables an embedder sets itself and any names it excludes.
Restoring runs nothing as a command: every item is applied through the shell's API, and an item that does not apply is reported by name, never by value.
`ShellVariableUpdateTransform` and `ShellValueUnsetType` now implement `PartialEq` and `Eq`, and `ShellValueUnsetType` implements `Copy`.
Breaking: `ErrorKind` gains `NotBetweenCommands`, which a `match` over every variant must handle ([#36](https://github.com/victor-software-house/shrub/pull/36)).

## shrub 0.1.0

- `RuntimeOptions` gains `spawn: SpawnOptions`, which an embedder uses to see each external process the shell starts (`on_spawn`, called with its pid and process group) and to move each one into a cgroup v2 before its program runs (`cgroup_procs`, a `cgroup.procs` path the child writes `0` to).
A child that cannot write that file fails to execute, so no command runs outside its cgroup; on a platform without cgroups, setting the path fails every external command.
An external command or `exec` whose cgroup file is gone fails with an error that names the file, not as a missing program; `commands::missing_cgroup` makes that check.
The default does neither, so existing callers behave as before ([#33](https://github.com/victor-software-house/shrub/pull/33)).

## shrub 0.0.4

- The shared verify runs verctl's version guard: ctl-core's Rust tasks at 0.6.27 and verctl at 0.5.3, so a manifest version changes only on the Version PR ([#26](https://github.com/victor-software-house/shrub/pull/26)).

## shrub 0.0.3

- A brace sequence with an increment too large for a 64-bit integer, such as `echo {1..3..99999999999999999999}`, no longer panics and stays literal text, as in bash, and a very large increment that does fit no longer overflows or loops forever while the sequence is expanded ([#23](https://github.com/victor-software-house/shrub/pull/23)).
- Every fallible or panicking public function now documents when it errors or panics ([#14](https://github.com/victor-software-house/shrub/pull/14)).

## shrub 0.0.2

- Arithmetic takes `++` or `--` before anything but a variable as two signs, as bash does, so `$((++0))` is 0 instead of a parse error ([#9](https://github.com/victor-software-house/shrub/pull/9)).
- Every library crate has a docs.rs landing page, and docs.rs builds each crate with all features enabled ([#15](https://github.com/victor-software-house/shrub/pull/15)).
- First release of shrub, a hard fork of brush: every crate is published under the shrub name ([#2](https://github.com/victor-software-house/shrub/pull/2)).
- The `shrub` crate now holds the only `shrub` binary and passes through every shrub-shell feature, so install with `cargo install shrub`. shrub-shell is now a library; its command line and entry point moved to `shrub` ([#11](https://github.com/victor-software-house/shrub/pull/11)).

