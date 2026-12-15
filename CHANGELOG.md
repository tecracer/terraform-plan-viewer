# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `install-macos.sh`: builds the app and installs "Plan Viewer.app" into
  `/Applications` and the `plan-viewer` command into `~/.local/bin`;
  `--uninstall` removes both.

## [0.1.0] - 2026-12-15

First release.

### Added

- Desktop window that turns the text output of `terraform plan` into an overview.
- Overview at the top, details below:
  - **Module** list with the number of resources to create, update, destroy,
    replace and read in each module (root module included).
  - **Resource family** list (for example `aws_lambda_function`) with the same counts.
  - **Action** filters to show or hide creates, updates, destroys, replaces and reads.
  - **Resources** list grouped by module and resource family, each with its action.
  - **Details** panel with the full change block of the selected resource, with an
    "only changed lines" switch to hide unchanged attributes.
- Ignores the "Refreshing state..." and "Reading..." noise before the plan.
- Understands plans with or without colours (ANSI colour codes are removed).
- Recognises create, update in-place, destroy, replace (`-/+` and `+/-`) and
  data-source reads (`<=`).
- Checks the counts it found against terraform's own `Plan: X to add, Y to change,
  Z to destroy.` line and shows whether they match.
- Ways to load a plan: **Paste plan** (from the clipboard), **Open plan…**, drag and
  drop a file onto the window, or pass a file on the command line
  (`plan-viewer plan.txt`). **Reload** re-reads an opened file.
- Search box to find a resource by name.
- Copy buttons for a resource address and for a whole change block.
- Built-in example plan that shows when no plan is loaded.
- Version number shown next to the window title.
- `--screenshot <file.png>` option that saves a picture of the window and exits.
- Release builds for macOS (Apple Silicon and Intel), Windows (x64) and Linux (x64).

[Unreleased]: https://github.com/tecracer/terraform-plan-viewer/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/tecracer/terraform-plan-viewer/releases/tag/v0.1.0
