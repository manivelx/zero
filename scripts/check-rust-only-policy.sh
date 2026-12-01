#!/usr/bin/env bash
set -euo pipefail

# ZERO's application, model emitter and runtime must remain Rust-only.
# Shell is used only for diagnostics, CI and installation orchestration.
# This check catches forbidden source files and common native/Python Cargo
# dependencies; it does not replace manual auditing of system-linked libraries.

root="$(git rev-parse --show-toplevel)"
cd "$root"

bad_files=()
while IFS= read -r -d '' file; do
  relative="${file#./}"
  case "$relative" in
    *.c|*.cc|*.cpp|*.cxx|*.c++|*.h|*.hh|*.hpp|*.hxx|*.h++|*.m|*.mm|*.py|*.pyi|*.pyx|*.pxd|*.ipynb|CMakeLists.txt|*.cmake)
      bad_files+=("$relative")
      ;;
  esac
done < <(find . -type f -not -path './.git/*' -not -path './target/*' -print0)

if (("${#bad_files[@]}" > 0)); then
  printf 'Forbidden non-Rust source/build files found:\n' >&2
  printf '  %s\n' "${bad_files[@]}" >&2
  exit 1
fi

dependency_graph="$(cargo tree --workspace --all-features --edges all --locked --prefix none --format '{p}')"
dependencies="$(printf '%s\n' "$dependency_graph" | awk '{ print $1 }' | sort -u)"

for dependency in $dependencies; do
  case "$dependency" in
    cc|cmake|bindgen|cxx|cxx-build|cpp|cpp_build|cpp_common|autocxx|autocxx-bindgen)
      printf 'Forbidden C/C++ native build dependency in Cargo graph: %s\\n' "$dependency" >&2
      exit 1
      ;;
    pyo3|cpython|pythonize|python3-sys)
      printf 'Forbidden Python dependency in Cargo graph: %s\\n' "$dependency" >&2
      exit 1
      ;;
    torch-sys|tch|opencv|clang-sys|llvm-sys|mlir-sys|xrt|xrt-sys|peano|mlir-aie|iron)
      printf 'Forbidden native ML/C++ dependency in Cargo graph: %s\\n' "$dependency" >&2
      exit 1
      ;;
  esac
done

printf 'Rust-only source/dependency policy: PASS\n'
