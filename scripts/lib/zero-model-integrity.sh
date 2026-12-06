#!/usr/bin/env bash
# Shared integrity checks for ZERO's local model build pipeline.
# Source this file; each function returns non-zero on any mismatch.

zero_verify_integrity_manifest() {
  local path="$1"
  local expected="$2"
  local actual

  [[ -f "$path" && ! -L "$path" && -s "$path" ]] || {
    echo "Training integrity manifest is missing, empty or not a regular file" >&2
    return 1
  }
  [[ "$expected" =~ ^[0-9a-f]{64}$ ]] || {
    echo "Training integrity digest is missing or invalid" >&2
    return 1
  }
  command -v sha256sum >/dev/null 2>&1 || {
    echo "sha256sum is required" >&2
    return 1
  }
  actual="$(sha256sum "$path" | awk '{print $1}')" || return 1
  [[ "$actual" == "$expected" ]] || {
    echo "Training integrity manifest hash mismatch" >&2
    return 1
  }
}

zero_verify_training_artifact() {
  local manifest="$1"
  local name="$2"
  local path="$3"
  local expected actual

  expected="$(awk -F '\t' -v key="$name" '$1 == key { count++; value=$2 } END { if (count == 1) print value; else exit 1 }' "$manifest")" || {
    echo "Training integrity manifest has no unique $name entry" >&2
    return 1
  }
  [[ "$expected" =~ ^[0-9a-f]{64}$ ]] || {
    echo "Training integrity manifest has no valid $name digest" >&2
    return 1
  }
  [[ -f "$path" && ! -L "$path" ]] || {
    echo "Training artifact is missing or is not a regular file: $name" >&2
    return 1
  }
  actual="$(sha256sum "$path" | awk '{print $1}')" || return 1
  [[ "$actual" == "$expected" ]] || {
    echo "Training artifact hash mismatch: $name" >&2
    return 1
  }
}

zero_verify_checksum_manifest() {
  local report_dir="$1"
  [[ -d "$report_dir" && ! -L "$report_dir" ]] || {
    echo "Artifact report directory is missing or is a symlink" >&2
    return 1
  }
  [[ -f "$report_dir/SHA256SUMS" && ! -L "$report_dir/SHA256SUMS" && -s "$report_dir/SHA256SUMS" ]] || {
    echo "Artifact checksum manifest is missing, empty or not a regular file" >&2
    return 1
  }
  (
    cd "$report_dir" &&
      sha256sum --check --status SHA256SUMS
  )
}
