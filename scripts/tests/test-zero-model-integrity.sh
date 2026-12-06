#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
source "$ROOT/scripts/lib/zero-model-integrity.sh"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

for name in model normalization mlir metrics dataset_manifest; do
  printf '%s-data\n' "$name" > "$TMP/$name"
done

{
  printf 'artifact_or_sample_id\tsha256\n'
  for name in model normalization mlir metrics dataset_manifest; do
    printf '%s\t%s\n' "$name" "$(sha256sum "$TMP/$name" | awk '{print $1}')"
  done
} > "$TMP/integrity.tsv"

INTEGRITY_SHA256="$(sha256sum "$TMP/integrity.tsv" | awk '{print $1}')"
zero_verify_integrity_manifest "$TMP/integrity.tsv" "$INTEGRITY_SHA256"
ln -s "$TMP/integrity.tsv" "$TMP/integrity-link.tsv"
if zero_verify_integrity_manifest "$TMP/integrity-link.tsv" "$INTEGRITY_SHA256"; then
  echo "FAIL: symlinked training integrity manifest was accepted" >&2
  exit 1
fi
for name in model normalization mlir metrics dataset_manifest; do
  zero_verify_training_artifact "$TMP/integrity.tsv" "$name" "$TMP/$name"
done

ln -s "$TMP/model" "$TMP/model-link"
if zero_verify_training_artifact "$TMP/integrity.tsv" model "$TMP/model-link"; then
  echo "FAIL: symlinked training artifact was accepted" >&2
  exit 1
fi

printf 'duplicate\t%s\nduplicate\t%s\n' "$(printf duplicate | sha256sum | awk '{print $1}')" "$(printf duplicate | sha256sum | awk '{print $1}')" >> "$TMP/integrity.tsv"
if zero_verify_training_artifact "$TMP/integrity.tsv" duplicate "$TMP/model"; then
  echo "FAIL: duplicate integrity entries were accepted" >&2
  exit 1
fi

mkdir "$TMP/compile-report"
printf 'compiler-report\n' > "$TMP/compile-report/compile.log"
(
  cd "$TMP/compile-report"
  find . -type f ! -name SHA256SUMS -printf '%P\\0' | sort -z | xargs -0 sha256sum -- > SHA256SUMS
)
zero_verify_checksum_manifest "$TMP/compile-report"
ln -s "$TMP/compile-report" "$TMP/compile-report-link"
if zero_verify_checksum_manifest "$TMP/compile-report-link"; then
  echo "FAIL: symlinked compiler report directory was accepted" >&2
  exit 1
fi
mkdir "$TMP/checksum-symlink-report"
ln -s "$TMP/compile-report/SHA256SUMS" "$TMP/checksum-symlink-report/SHA256SUMS"
if zero_verify_checksum_manifest "$TMP/checksum-symlink-report"; then
  echo "FAIL: symlinked compiler checksum manifest was accepted" >&2
  exit 1
fi
mkdir "$TMP/evidence-symlink-report"
printf 'external evidence\n' > "$TMP/external-evidence"
ln -s "$TMP/external-evidence" "$TMP/evidence-symlink-report/evidence.bin"
(
  cd "$TMP/evidence-symlink-report"
  sha256sum evidence.bin > SHA256SUMS
)
if zero_verify_checksum_manifest "$TMP/evidence-symlink-report"; then
  echo "FAIL: symlinked compiler evidence file was accepted" >&2
  exit 1
fi
mkdir "$TMP/external-evidence-dir"
printf 'nested external evidence\n' > "$TMP/external-evidence-dir/evidence.bin"
mkdir "$TMP/parent-symlink-report"
ln -s "$TMP/external-evidence-dir" "$TMP/parent-symlink-report/nested"
(
  cd "$TMP/parent-symlink-report"
  sha256sum nested/evidence.bin > SHA256SUMS
)
if zero_verify_checksum_manifest "$TMP/parent-symlink-report"; then
  echo "FAIL: symlinked compiler evidence parent directory was accepted" >&2
  exit 1
fi
printf 'tampered\n' >> "$TMP/compile-report/compile.log"
if zero_verify_checksum_manifest "$TMP/compile-report"; then
  echo "FAIL: modified compiler report passed checksum verification" >&2
  exit 1
fi

echo "ZERO_MODEL_ARTIFACT_INTEGRITY_TEST=PASS"
