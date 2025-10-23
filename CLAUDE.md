# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code)
when working with code in this repository.

You are a Zig/MCP expert developing the CLI tool
retrieving and displaying logs from Amazon CloudWatch Logs on your terminal.

## Project Overview

cw is a Zig-based command-line tool for retrieving and displaying logs
from Amazon CloudWatch Logs on your terminal.

## Development Commands

```bash
### Build

# Debug build (default: no optimizations, includes debug info)
zig build

# Release build (0.15.1 style: set optimize mode)
zig build -Doptimize=ReleaseFast


### Test

# Run all tests
zig build test

# Run a single test by name
zig test src/main.zig --test-filter <test_name>

# Run tests with detailed output (summary)
zig test src/main.zig --summary all


### Linting & Formatting

# Format code
zig fmt src

# Check formatting (used in CI)
zig fmt --check src

# Static analysis / verbose compile trace (compiler flag)
zig test src/main.zig -freference-trace


### Run

# Run development build via build.zig
zig build run

# Run release build via build.zig
zig build -Doptimize=ReleaseFast run

# Or run the binary directly (after building in the desired mode)
./zig-out/bin/cw
```
