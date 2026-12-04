#!/usr/bin/env bash
# Read-only IREE/Bootgen provenance collector for the isolated ZERO Phoenix lab.
# Writes only its report log under $HOME/Downloads/zero-diagnostics (or ZERO_DIAGNOSTICS_DIR).
set -u

LAB="${ZERO_PHOENIX_LAB:-$HOME/Downloads/zero-npu-lab/phoenix}"
OUT_DIR="${ZERO_DIAGNOSTICS_DIR:-$HOME/Downloads/zero-diagnostics}"
STAMP="$(date +%Y%m%d-%H%M%S)"
LOG="$OUT_DIR/phoenix-iree-bootgen-provenance-$STAMP.log"
mkdir -p "$OUT_DIR" || exit 2

{
  echo "===== ZERO Phoenix IREE/Bootgen provenance audit ====="
  echo "Started: $(date --iso-8601=seconds 2>/dev/null || date)"
  echo "Host: $(hostname 2>/dev/null || printf unknown)"
  echo "Kernel: $(uname -a 2>&1)"
  echo "Lab: $LAB"
  echo "Log: $LOG"
  echo

  section() { printf '\n===== %s =====\n' "$1"; }
  command_info() {
    printf '\n--- command:'
    printf ' %q' "$@"
    printf ' ---\n'
    "$@"
    rc=$?
    printf '[exit=%s]\n' "$rc"
    return 0
  }

  section "1. Lab path and candidate compiler executables"
  if [[ ! -d "$LAB" ]]; then
    echo "ERROR: lab directory does not exist: $LAB"
  else
    for exe in "$LAB/source/iree-build/tools/iree-compile" "$LAB/iree-install/bin/iree-compile" "$LAB/python-bindings/iree-compile"; do
      if [[ -e "$exe" ]]; then
        ls -l "$exe"
        sha256sum "$exe"
        readelf -n "$exe" 2>&1 | grep -E 'Build ID|Displaying notes' || true
        echo "Dynamic dependencies:"
        ldd "$exe" 2>&1 || true
      else
        echo "NOT FOUND: $exe"
      fi
    done
  fi

  section "2. Locate libIREECompiler.so candidates"
  if [[ -d "$LAB" ]]; then
    find "$LAB" -type f -name 'libIREECompiler.so*' -print 2>&1 | sort
    while IFS= read -r lib; do
      [[ -f "$lib" ]] || continue
      echo
      echo "--- LIBRARY: $lib ---"
      ls -l "$lib"
      sha256sum "$lib"
      readelf -n "$lib" 2>&1 | grep -E 'Build ID|Displaying notes' || true
      echo "Bootgen-related dynamic symbols:"
      nm -D -C "$lib" 2>&1 | grep -iE 'bootgen|bootgen::|cdo-alloc|cdo_driver|cdocmd|ParseCdos' || echo "(no matching dynamic symbols found)"
      echo "Bootgen-related full symbol-table entries:"
      readelf -Ws "$lib" 2>&1 | grep -iE 'bootgen|cdo-alloc|cdo_driver|cdocmd|ParseCdos' || echo "(no matching symbol-table entries found)"
    done < <(find "$LAB" -type f -name 'libIREECompiler.so*' -print 2>/dev/null | sort)
  fi

  section "3. Compiler link metadata and Bootgen references"
  BUILD="$LAB/source/iree-build"
  if [[ -d "$BUILD" ]]; then
    find "$BUILD" -type f \( -name 'build.ninja' -o -name 'link.txt' -o -name '*.ninja' \) -print 2>/dev/null | sort
    while IFS= read -r meta; do
      [[ -f "$meta" ]] || continue
      matches="$(grep -nEi 'bootgen|cdo-alloc|cdo_driver|cdo-npi|bootgen.*\.a|\.a.*bootgen' "$meta" 2>/dev/null | awk '{ if (length($0) > 1600) print substr($0,1,1600) " ... [line truncated; full metadata remains in lab]"; else print }' || true)"
      if [[ -n "$matches" ]]; then
        echo
        echo "--- MATCHES IN $meta (long lines capped at 1600 chars) ---"
        printf '%s\n' "$matches"
      fi
    done < <(find "$BUILD" -type f \( -name 'build.ninja' -o -name 'link.txt' -o -name '*.ninja' \) -print 2>/dev/null | sort)
  else
    echo "NOT FOUND: $BUILD"
  fi

  section "3b. Bootgen archive and object hashes"
  if [[ -d "$BUILD" ]]; then
    while IFS= read -r artifact; do
      [[ -f "$artifact" ]] || continue
      echo "--- $artifact ---"
      ls -l "$artifact"
      sha256sum "$artifact"
      if [[ "$artifact" == *.a ]]; then
        ar t "$artifact" 2>&1 | head -n 80
      fi
    done < <(find "$BUILD" -type f \( -name 'libiree-aie-bootgen.a' -o -name 'libcdo_driver.a' -o -name 'cdo_driver.c.o' -o -path '*/iree-aie-bootgen.dir/*.o' \) -print 2>/dev/null | sort)
  fi

  section "3c. Final shared-library link command and response-file provenance"
  if command -v ninja >/dev/null 2>&1 && [[ -d "$BUILD" ]]; then
    link_count=0
    while IFS= read -r line; do
      [[ "$line" == *"libIREECompiler.so"* ]] || continue
      link_count=$((link_count + 1))
      echo "--- FINAL LINK COMMAND $link_count ---"
      printf 'command_length=%s command_sha256=' "${#line}"
      printf '%s' "$line" | sha256sum | awk '{print $1}'
      printf 'Direct Bootgen archive/object arguments: '
      direct_args="$(printf '%s\n' "$line" | grep -oE '[^[:space:]"]*(libiree-aie-bootgen\.a|libcdo_driver\.a|iree_aie_bootgen_main)[^[:space:]"]*' | sort -u || true)"
      if [[ -n "$direct_args" ]]; then printf '%s\n' "$direct_args"; else echo "(none in command text)"; fi

      rsp_count=0
      while IFS= read -r token; do
        rsp="${token#@}"
        rsp="${rsp#\"}"
        rsp="${rsp%\"}"
        [[ -n "$rsp" ]] || continue
        [[ "$rsp" == /* ]] || rsp="$BUILD/$rsp"
        if [[ -f "$rsp" ]]; then
          rsp_count=$((rsp_count + 1))
          echo "--- LINK RESPONSE FILE $rsp ---"
          stat -c 'size=%s mtime=%y inode=%i' "$rsp" 2>&1 || true
          sha256sum "$rsp" 2>&1 || true
          matches="$(grep -nEi 'bootgen|cdo-alloc|cdo_driver|cdo-npi|libcdo_driver|iree_aie_bootgen_main' "$rsp" 2>/dev/null || true)"
          if [[ -n "$matches" ]]; then printf '%s\n' "$matches"; else echo "(no Bootgen token in this response file)"; fi
        else
          echo "RESPONSE FILE NOT FOUND: $rsp"
        fi
      done < <(printf '%s\n' "$line" | grep -oE '@("[^"]+"|[^[:space:]]+)' | sort -u || true)
      echo "response_files_resolved=$rsp_count"
    done < <(ninja -C "$BUILD" -t commands 2>/dev/null)
    if [[ "$link_count" -eq 0 ]]; then
      echo "No command containing libIREECompiler.so was emitted by ninja -t commands."
    fi

    echo "--- Build-tree response files containing Bootgen references (cross-check) ---"
    while IFS= read -r rsp; do
      matches="$(grep -nEi 'bootgen|cdo-alloc|cdo_driver|cdo-npi|libcdo_driver|iree_aie_bootgen_main' "$rsp" 2>/dev/null || true)"
      if [[ -n "$matches" ]]; then
        echo "RESPONSE FILE: $rsp"
        stat -c 'size=%s mtime=%y inode=%i' "$rsp" 2>&1 || true
        sha256sum "$rsp" 2>&1 || true
        printf '%s\n' "$matches"
      fi
    done < <(find "$BUILD" -type f \( -name '*.rsp' -o -name '*.response' \) -print 2>/dev/null | sort)
  else
    echo "ninja or build directory unavailable; final link command not inspected."
  fi

  section "4. Bootgen submodule identity and working-tree status"
  BOOTGEN="$LAB/source/third_party/bootgen"
  if [[ -d "$BOOTGEN/.git" || -f "$BOOTGEN/.git" ]]; then
    command_info git -C "$BOOTGEN" rev-parse HEAD
    command_info git -C "$BOOTGEN" status --short
    command_info git -C "$BOOTGEN" diff --stat HEAD
    echo "Tracked diff SHA-256:"
    git -C "$BOOTGEN" diff HEAD --binary 2>&1 | sha256sum
    echo
    echo "Complete tracked diff (read-only):"
    git -C "$BOOTGEN" --no-pager diff --no-ext-diff --unified=3 HEAD -- cdo-alloc.c cdo-driver/cdo_driver.c cdo-npi.c main.cpp 2>&1
    echo
    echo "Untracked lock-file metadata:"
    find "$BOOTGEN" -maxdepth 3 -type f -name '*.lock' -printf '%p %s bytes\n' 2>&1 | sort
    while IFS= read -r lock; do
      [[ -f "$lock" ]] && sha256sum "$lock"
    done < <(find "$BOOTGEN" -maxdepth 3 -type f -name '*.lock' -print 2>/dev/null | sort)
  else
    echo "NOT FOUND: Bootgen submodule at $BOOTGEN"
  fi

  section "4b. Lock-file metadata and live holders"
  if [[ -d "$BOOTGEN" ]]; then
    while IFS= read -r -d '' lock; do
      echo
      echo "--- LOCK: $lock ---"
      stat -c 'path=%n size=%s inode=%i mode=%a owner=%U:%G uid=%u gid=%g mtime=%y ctime=%z birth=%w birth_epoch=%W' "$lock" 2>&1 || true
      lsattr "$lock" 2>&1 || true
      echo "lsof:"
      if command -v lsof >/dev/null 2>&1; then lsof -nP -- "$lock" 2>&1 || true; else echo "NOT AVAILABLE"; fi
      echo "fuser:"
      if command -v fuser >/dev/null 2>&1; then fuser -v "$lock" 2>&1 || true; else echo "NOT AVAILABLE"; fi
    done < <(find "$BOOTGEN" -maxdepth 3 -type f -name '*.lock' -print0 2>/dev/null | sort -z)
  fi

  section "4c. Compile-only CDO/PDI fixture inventory"
  if [[ -d "$LAB" ]]; then
    while IFS= read -r -d '' artifact; do
      echo
      echo "--- ARTIFACT: $artifact ---"
      stat -c 'size=%s bytes mtime=%y ctime=%z inode=%i' "$artifact" 2>&1 || true
      sha256sum "$artifact" 2>&1 || true
      file "$artifact" 2>&1 || true
    done < <(find "$LAB" -type f \( -name 'aie_cdo_*.bin' -o -name 'design.pdi' -o -name 'aie_image.0.0.bin' \) -print0 2>/dev/null | sort -z)

    while IFS= read -r -d '' bif; do
      echo
      echo "--- BIF INPUT ORDER: $bif ---"
      sha256sum "$bif" 2>&1 || true
      sed -n '1,240p' "$bif" 2>&1
    done < <(find "$LAB" -type f -name '*.bif' -print0 2>/dev/null | sort -z)
  fi

  section "4d. IREE, MLIR-AIE and compiler submodule revision inventory"
  if [[ -d "$LAB/source" ]]; then
    echo "--- Source checkout root ---"
    command_info git -C "$LAB/source" rev-parse --show-toplevel
    command_info git -C "$LAB/source" rev-parse HEAD
    command_info git -C "$LAB/source" status --short
    echo "--- Recursive submodule gitlinks ---"
    command_info git -C "$LAB/source" submodule status --recursive
    echo "--- Every nested Git checkout under the lab (read-only) ---"
    while IFS= read -r -d '' gitdir; do
      checkout="${gitdir%/.git}"
      echo "CHECKOUT: $checkout"
      git -C "$checkout" rev-parse --show-toplevel 2>&1 || true
      git -C "$checkout" rev-parse HEAD 2>&1 || true
      git -C "$checkout" status --short 2>&1 || true
      git -C "$checkout" diff --stat HEAD 2>&1 || true
      git -C "$checkout" diff HEAD --binary 2>/dev/null | sha256sum
    done < <(find "$LAB" \( -type d -o -type f \) -name .git -prune -print0 2>/dev/null | sort -z)
  fi

  section "5. Standalone Bootgen executable provenance"
  for exe in "$LAB/bootgen-cli.Lkc94V/bootgen-src/bootgen" "$LAB/bootgen/bootgen" "$LAB/source/third_party/bootgen/bootgen"; do
    if [[ -f "$exe" && -x "$exe" ]]; then
      echo "--- $exe ---"
      sha256sum "$exe"
      readelf -n "$exe" 2>&1 | grep -E 'Build ID|Displaying notes' || true
      "$exe" -help 2>&1 | head -n 12 || true
    fi
  done

  section "5b. AIE/LLVM compiler tool binary identities"
  echo "--- Compiler tools available on PATH ---"
  for tool_name in clang clang++ llc llvm-mc llvm-objdump llvm-readobj llvm-ar llvm-nm aie-opt aie-translate aiecc; do
    tool_path="$(command -v "$tool_name" 2>/dev/null || true)"
    [[ -n "$tool_path" ]] || continue
    tool_real="$(readlink -f "$tool_path" 2>/dev/null || printf '%s' "$tool_path")"
    echo "PATH_TOOL: $tool_name"
    echo "path=$tool_path"
    echo "resolved=$tool_real"
    if [[ -f "$tool_real" ]]; then
      stat -c 'size=%s bytes mode=%a mtime=%y' "$tool_real" 2>&1 || true
      sha256sum "$tool_real" 2>&1 || true
      file "$tool_real" 2>&1 || true
      readelf -n "$tool_real" 2>&1 | grep -E 'Build ID|Displaying notes' || true
      case "$tool_name" in clang|clang++|llc|llvm-mc|llvm-objdump|llvm-readobj|llvm-ar|llvm-nm)
        "$tool_real" --version 2>&1 | head -n 4 || true
        ;;
      esac
    fi
  done
  if [[ -d "$LAB" ]]; then
    while IFS= read -r -d '' tool; do
      echo "--- TOOL: $tool ---"
      stat -c 'size=%s bytes mode=%a mtime=%y' "$tool" 2>&1 || true
      sha256sum "$tool" 2>&1 || true
      file "$tool" 2>&1 || true
      readelf -n "$tool" 2>&1 | grep -E 'Build ID|Displaying notes' || true
    done < <(find "$LAB" -type f \( -name clang -o -name llc -o -name llvm-mc -o -name llvm-objdump -o -name llvm-readobj -o -name llvm-ar -o -name llvm-nm -o -name aie-opt -o -name aie-translate -o -name aiecc \) -perm /111 -print0 2>/dev/null | sort -z)
  fi

  section "6. End of report"
  echo "Finished: $(date --iso-8601=seconds 2>/dev/null || date)"
  echo "No build, install, source edit, driver operation, ioctl, firmware action, command submission or inference was performed by this collector."
} >"$LOG" 2>&1
STATUS=$?

echo "Phoenix provenance collector exit code: $STATUS"
echo "Complete report: $LOG"
echo "----- report tail (last 35 lines) -----"
tail -n 35 "$LOG"
exit "$STATUS"
