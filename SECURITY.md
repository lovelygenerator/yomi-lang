# Security policy

Yomi runs scripts that the host application did not write: mods, user settings, and code from AI agents. This page says what Yomi protects the host from, what it does not, and what the host has to do.

## Reporting a vulnerability

Please do not open a public issue. Use **Security > Report a vulnerability** on the [GitHub repository](https://github.com/lovelygenerator/yomi-lang/security/advisories/new).

Please include the versions of the crates, a script or bytes that show the problem, and what you expected. A panic of the host caused by a script, a save or a compiled program counts as a vulnerability.

Fixes go into the latest 0.x release. Older versions do not get fixes.

## What Yomi protects the host from

These hold for a host that uses `yomi-core` and `yomi-std` as libraries.

| Risk | What Yomi does |
| --- | --- |
| Reaching files, the network or other host functions | A script can call only the commands the host registered. Calling any other command is a compile error. Neither the core nor the standard packages have commands for files, the network or processes. |
| Endless loops | `max_cost_per_run` limits the work of one `run` (50 million by default), counted by instructions and by the size of the values that an operation goes through. Going over it is a runtime error. |
| Endless recursion | `max_call_depth` limits calls (256 by default). Script calls do not use the host's stack, except functions run by a method (such as `map` or `sort_by`), by an operator or by an iterator. Those nest at most 128 levels, so run the VM on a thread with a stack of 1 MiB or more (128 levels take up to about 0.7 MB in an optimized build, and about 10 MB in a debug build, which needs a stack of 16 MiB for scripts that recurse that deep). |
| Starting flows without end | `max_fibers` limits the flows alive at once (256 by default). |
| Very large values | `max_value_bytes` limits one value (16 MiB by default). Values nest at most 64 levels. |
| Types and constants that double at every line | The compiler limits the size of a type (256 parts), of a default value (4,096 values), of all constants together (64 MiB) and the work of `const fn` calls. Going over one is a compile error. |
| Variables that keep growing | `max_total_bytes` limits the total size of the values held in variables (64 MiB by default). See the limits of this below. |
| Memory corruption by Yomi's own code | Every Yomi crate forbids `unsafe` code. Dependencies may contain `unsafe`. |
| Broken bytes | Loading a broken save, persistent data or compiled program returns an error, or a program that stops with a runtime error. It must not panic. |

The limits are errors that `run` returns as `Err`, so the host keeps running. They are defined in [the execution limits](spec/host/01-execution/09-limits.md).

## What Yomi does not protect the host from

- **Total memory of the process.** `max_total_bytes` counts variables, not everything the VM holds. Arguments that a function does not change and values in the middle of an expression are not counted, so a script can make the process use a few GiB under the default limits. For scripts you do not trust, lower `max_value_bytes`, `max_call_depth` and `max_cost_per_run`, and set a memory limit on the process.
- **Time.** The work limit counts work, not seconds. For a deadline, call `InterruptHandle::interrupt` from another thread. The VM sees it between instructions and when a command returns, not in the middle of a command.
- **The size of the source.** The compiler limits how deeply code nests and how large types, default values and constants grow, so a short script cannot use up the memory. It does not limit the length of the source, and a long source takes longer than in proportion to its length. Limit the size of the source before you compile it.
- **Your commands.** A registered command has all the rights of the host. The VM neither limits its time nor catches its panics.
- **Changed saves and programs.** The checksums find damage, not tampering. Someone who can edit a save can set any variable, and someone who can edit a compiled program can change what it does. If that matters, sign the bytes and check the signature before you load them.
- **What a script says.** Yomi does not check the text, the numbers or the choices that a script passes to your commands.

## What the host should do

1. Register only the commands the script needs. Check paths, amounts and identifiers inside the command, not in the script.
2. Set the limits in `VmConfig` for your use. The defaults suit scripts you wrote yourself.
3. Limit the size of sources, saves and compiled programs before you hand them to Yomi.
4. Count the work of expensive commands with `ctx.charge`, and check `ctx.interrupted()` in long ones.
5. Ask a person before a command that cannot be undone. A stop command fits this: the script waits until the host answers.
6. For scripts from strangers, run the VM in a separate process with limits set by the operating system.

[Running safely](guide/en/07-running-safely.md) shows how to set the limits.

## The `yomi` command

- **Treat a project you did not write as code you did not write.** Commands such as `yomi check` and `yomi run` read its `yomi.toml`. They fetch its git dependencies with your `git` and your credentials, and `yomi run` opens the database file it names. With `--offline`, nothing is fetched.
- **`yomi mcp` is not a sandbox of the operating system.** `run`, `test`, `verify` and `play_*` start a child process with an empty environment, 5 seconds, 1 MiB of input, 1 MiB each of output and errors, and 1 GiB of memory (macOS may not enforce the memory limit). The child runs as your user, and the other tools run in the server itself. Tools that take a `path` can read files that you can read.
