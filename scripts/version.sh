#!/bin/bash
# Prints the version to build. Without an argument this is the version in Cargo.toml. With a build
# number, it replaces the last component: 0.1.0 and 7 give 0.1.7.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n '/^\[package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
if [[ ! $version =~ ^([0-9]+\.[0-9]+)\.[0-9]+$ ]]; then
  echo "Unexpected version in Cargo.toml: $version" >&2
  exit 1
fi
if [[ $# -gt 0 ]]; then
  version="${BASH_REMATCH[1]}.$1"
fi
echo "$version"
