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
  local line digest separator relative target cursor component count=0
  local -a path_components=()
  declare -A seen=()

  [[ -d "$report_dir" && ! -L "$report_dir" ]] || {
    echo "Artifact report directory is missing or is a symlink" >&2
    return 1
  }
  [[ -f "$report_dir/SHA256SUMS" && ! -L "$report_dir/SHA256SUMS" && -s "$report_dir/SHA256SUMS" ]] || {
    echo "Artifact checksum manifest is missing, empty or not a regular file" >&2
    return 1
  }

  while IFS= read -r line; do
    [[ "${#line}" -ge 67 && "${line:0:1}" != "\\" ]] || {
      echo "Malformed or escaped compiler checksum entry" >&2
      return 1
    }
    digest="${line:0:64}"
    separator="${line:64:2}"
    relative="${line:66}"
    [[ "$digest" =~ ^[0-9a-f]{64}$ && ( "$separator" == "  " || "$separator" == " *" ) ]] || {
      echo "Malformed compiler checksum entry" >&2
      return 1
    }
    [[ -n "$relative" && "$relative" != /* && "/$relative/" != *"/../"* && "/$relative/" != *"/./"* ]] || {
      echo "Unsafe compiler evidence path: $relative" >&2
      return 1
    }
    [[ -z "${seen[$relative]+present}" ]] || {
      echo "Duplicate compiler evidence path: $relative" >&2
      return 1
    }
    seen["$relative"]=1
    path_components=()
    IFS='/' read -r -a path_components <<< "$relative"
    cursor="$report_dir"
    for component in "${path_components[@]}"; do
      [[ -n "$component" && "$component" != "." && "$component" != ".." ]] || {
        echo "Unsafe compiler evidence path component: $relative" >&2
        return 1
      }
      cursor="$cursor/$component"
      [[ ! -L "$cursor" ]] || {
        echo "Compiler evidence path contains a symlink: $relative" >&2
        return 1
      }
    done
    target="$report_dir/$relative"
    [[ -f "$target" && ! -L "$target" ]] || {
      echo "Compiler evidence is missing or is not a regular file: $relative" >&2
      return 1
    }
    count=$((count + 1))
  done < "$report_dir/SHA256SUMS"

  [[ "$count" -gt 0 ]] || {
    echo "Compiler checksum manifest contains no evidence files" >&2
    return 1
  }
  (
    cd "$report_dir" &&
      sha256sum --check --status SHA256SUMS
  )
}
