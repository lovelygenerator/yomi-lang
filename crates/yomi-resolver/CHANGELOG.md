# Changelog

Changes to the `yomi-resolver` crate. Its first version is 0.5.0, listed in the repository's `CHANGELOG.md`. From then on, `yomi-resolver` has its own version.

## 0.5.2 (2027-01-01)

### Added

- `project::is_drive_top` tells whether a path is the top of a file system (`/`, `C:\`).

### Fixed

- `modules.root` that is the top of a drive (`/`, `C:/`) is an error (`project_file_root`). The whole drive was searched for modules, which took minutes on Windows.

## 0.5.1 (2026-12-31)

### Security

- **A git dependency could make `yomi check` overwrite a file outside the project.** A dependency that holds a symbolic link named `.yomi-checkout` had the file the link points to replaced by a commit hash. The link itself is replaced now. 0.5.0 has this problem.
- `vendor` no longer writes through a symbolic link.
- **A `yomi.lock` from someone else could delete a directory outside the cache and put files in its place.** The commit of a package in `yomi.lock` was used as the name of a directory without a check. It has to be a full commit now (`lock_file_syntax` otherwise).
- **A `yomi.lock` that is a symbolic link made commands write outside the project.** The link itself is replaced now.
- **A `yomi.toml` from someone else could run a command.** The `git` URL of a dependency that starts with `-` was read as an option of `git`, so commands that take dependencies, such as `yomi check` and `yomi run`, could run a program the file named. The URL is no longer read as an option. Only 0.5.0 has this problem. The language server and the debug adapter do not take dependencies, and neither do commands with `--offline`; of the tools of the MCP server, only `runs_*` did.

### Fixed

- `yomi check` in a hook of git (such as `pre-commit`) failed when the project has a git dependency: git's variables for the repository of the hook reached the `git` that takes the dependency.
