# Strict Rust-only AIE2 artifact/compiler research

Date: 2026-12-01
Target: Ryzen 7 8700F Phoenix NPU1 / AIE2 / KMQ
Policy: ZERO-authored production, build, compiler and runtime chain must be Rust-only. No C/C++, Python, C++ compiler binaries, Python IRON, Peano/aiecc, XRT or inference fallback.

## 1. Decision

**No complete strict-Rust Phoenix AIE2 artifact compiler/emitter has been identified.**

The research found useful partial components and reference projects, but none currently satisfies all required constraints:

- MIT-RLX has a Rust AIE-MLIR emitter, but its compile stage executes the native C++ mlir-aie aiecc binary and Peano/llvm-aie. Its direct runtime is based on a newer kernel 7.0 UAPI and is explicitly parked on Phoenix because commands are accepted but do not complete. It is not a ZERO production dependency.
- FIM43-Redeye/xdna-emu is a Rust AIE2 emulator, architecture database, decoder and binary parser, not a compiler that emits a complete executable NPU artifact. Its workspace includes a C++ decoder FFI build dependency, so its full build chain also violates ZERO's policy. It may be studied as a reference only after checking individual source/data licensing and provenance.
- warpfront/hipfire's pure-Rust peacemaker-npu GEMM emitter generates raw ISA bytes without a vendor compiler, but the inspected kernel is explicitly AIE2P / Strix Halo. It is not a Phoenix AIE2 implementation and cannot be treated as compatible.
- Xilinx mlir-aie and llvm-aie provide the mature Phoenix AIE2 compiler path, but they are C++/LLVM toolchains and therefore prohibited in ZERO's compiler/build/runtime chain.

The result is **NO-GO for adopting any of these as ZERO's strict-Rust compiler**. Continue with independent Rust-native feasibility research; do not weaken the language policy.

## 2. Candidate assessment

### 2.1 MIT-RLX rlx-xdna — useful emitter reference, compiler fails policy

Pinned source inspected: https://github.com/MIT-RLX/rlx/tree/9f3aacbe7518b282a7345148debeeb84b182f80a

License declared by the crate: MIT OR Apache-2.0.

Evidence:
- crates/backends/rlx-xdna/src/aie.rs emits AIE dialect MLIR as Rust-generated text. This demonstrates that graph/kernel lowering into AIE MLIR can be authored in Rust without the Python IRON API.
- crates/backends/rlx-xdna/src/compile.rs explicitly runs the native mlir-aie/bin/aiecc executable and uses Peano/llvm-aie. The source describes aiecc as a native ELF binary and invokes it through std::process::Command. This fails ZERO's rule against C++ compiler binaries in the chain even though Python is not required.
- crates/backends/rlx-xdna/README.md lists XRT + amdxdna shim and mlir-aie + Peano as prerequisites; it also documents a separately built C++ shim for its XRT path. These are not acceptable ZERO dependencies.
- crates/backends/rlx-xdna/src/direct.rs describes a direct ioctl path but pins its ABI to kernel 7.0, includes UMQ-related fields, and reports the Phoenix NPU1 path parked because commands are accepted but never complete. That is not proof for ZERO's 6.18.66 ABI or a working Phoenix direct executor.

What can be learned without adopting the toolchain:
- Rust-side AIE MLIR text generation and dialect version handling are useful architectural references.
- Its reported kernel/operator examples are not proof that ZERO can compile artifacts without aiecc/Peano.
- No RLX source is copied into ZERO by this research.

### 2.2 FIM43-Redeye/xdna-emu — architecture and emulator reference, not compiler

Pinned source inspected: https://github.com/FIM43-Redeye/xdna-emu/tree/ef15a7278899826ee3a8aeb9a9c765e8bcb576e7

Repository license declares MIT.

Evidence:
- The project targets Phoenix NPU1/AIE2 and contains Rust architecture specifications, instruction decode, emulator, ELF parser and format documentation.
- Its ELF documentation identifies AIE ELF32, machine 0x108, AIE2 e_flags 0x02 and per-tile core ELF loading through CDO DMA_WRITE commands. This helps enumerate artifact/container work ZERO would need.
- AGENTS.md states llvm-aie TableGen is the ISA source of truth and mlir-aie provides device models; its documented compiler driver is C++ aiecc.
- crates/xdna-archspec/Cargo.toml has a build dependency on tblgen-rs and a cc build dependency used to compile decoder_ffi/aie2_decoder.cpp. Thus the complete workspace build chain is not Rust-only.
- It is an emulator, not a proven Rust AIE2 assembler, ELF linker, CDO/TXN/PDI packager or hardware compiler.

Possible reference-only use:
- Study documented binary formats and hardware semantics.
- Independently implement ZERO-owned Rust parsers/encoders from authoritative public specifications and validate with independent vectors.
- Do not import its C++ FFI, build chain or unreviewed generated data. Perform license/provenance review before considering any source/data reuse.

### 2.3 warpfront/hipfire peacemaker-npu — raw Rust ISA emitter, wrong generation

Pinned source inspected:
- https://github.com/warpfront/hipfire/blob/c1061ff001f24d0fd42f575525bee5adc14256c9/docs/npu/gemm_i8.md
- https://github.com/warpfront/hipfire/blob/c1061ff001f24d0fd42f575525bee5adc14256c9/docs/npu/report.md

Evidence:
- The GEMM note says peacemaker_npu::kernels::gemm_i8 emits isa::Program bytes directly and does not invoke a vendor compiler.
- The same note explicitly labels the kernel as AIE2P / Strix Halo, with 8 columns × 4 rows and AIE2P instruction references.
- Its historical report records hardware bring-up on Strix Halo / NPU5 (PCI 1022:17f0), not Phoenix NPU1.
- The repo describes a Rust encoder/simulator and a hardware deployment route for AIE2P. It is not a validated Phoenix AIE2 emitter.

Decision: **not reusable as the Phoenix backend**. The general design of a Rust ISA encoder, scheduler, binary artifact generator and simulator may inform ZERO's independent design, but all AIE2P instruction semantics and geometry must be kept separate from Phoenix AIE2.

The license of the inspected repository/artifacts was not established in this review. No code or data is copied.

### 2.4 Xilinx mlir-aie / llvm-aie — technically mature, policy prohibited

Sources:
- https://github.com/Xilinx/mlir-aie
- https://github.com/Xilinx/llvm-aie

These projects supply the mature AIE2 dialect lowering, placement/routing, DMA/lock/stream configuration, AIE ELF code generation and PDI/CDO/xclbin packaging pipeline. The compiler path uses C++/LLVM and Peano/aiecc. They remain valuable public technical references, but using their compiler binaries or C++ libraries in ZERO's build/runtime chain violates the user's strict language policy.

## 3. What a complete Rust-native Phoenix compiler must implement

Emitting AIE MLIR text alone is insufficient. The strict-Rust path must eventually cover:

1. **Model/kernel IR:** ZERO-owned typed operator graph, shape/layout/precision rules, target NPU1 AIE2 profile.
2. **Kernel selection and lowering:** legalize each operation to AIE2-supported instructions and memory/DMA operations; no host fallback for learned inference or final classification.
3. **AIE2 code generation:** instruction selection, encoding, register allocation, VLIW bundle formation, scheduling, hazard/latency validation, loops and control flow.
4. **Per-tile ELF:** ELF32 container, AIE machine/architecture flags, sections, symbols, relocations and entry points as required by the loader.
5. **Placement and routing:** Phoenix NPU1 geometry, reserved tiles, core/memory/shim topology, stream-switch routes, DMA channels, buffer placement, locks and tile-local memory budgets.
6. **Configuration artifacts:** CDO/TXN generation, PDI construction and exact partition metadata required by the kernel/firmware CU configuration path.
7. **Runtime instruction/argument contract:** instruction buffer, PDI BO, function index, CU mask, argument BO layout, offsets, alignment and sizes must be derived from a versioned artifact manifest.
8. **Independent validation:** deterministic golden binaries, decoder round-trips, structural validators, simulator/reference comparison, malformed-artifact rejection and hardware acceptance only after the earlier gates.

A compiler that emits only ELF code but omits placement/routing or PDI/CDO/TXN is not an executable Phoenix overlay. A compiler that emits a PDI but cannot produce the instruction stream and runtime metadata is also incomplete.

## 4. Recommended ZERO research sequence

1. **Freeze the target contract:** Phoenix NPU1/AIE2, 5×6 array, KMQ, physical column reservations, AIE 1.1 metadata and the 6.18.66 driver ABI. Do not mix AIE2P facts into the target.
2. **Define an artifact manifest before codegen:** target identity, compiler revision, model/operator graph digest, precision, shapes, tile allocation, per-tile ELF hashes, PDI/CDO/TXN hashes, instruction-buffer size, CU function index and argument ABI.
3. **Start with offline Rust binary-format work:** ELF32 read/write, checked section/symbol/relocation parsing, CDO/TXN/PDI format research and byte-exact fixtures. No device access.
4. **Build a minimal AIE2 instruction research slice:** first identify the smallest legal kernel and its full instruction semantics/encoding from public AIE2 TableGen/manual sources. Build a Rust-only decoder/encoder test pair and validate each encoding against independently generated reference fixtures. Do not assume AIE2P encoder code is compatible.
5. **Only then design a minimal Phoenix placement/configuration emitter:** one core tile, one input path, one output path, bounded DMA and lock topology. Do not begin with a full model compiler.
6. **Prove arithmetic and data movement independently:** exact input/output contracts, no hidden CPU compute, deterministic simulator/golden tests, and explicit rejection of unsupported operations.
7. **Only after the compiler artifact is valid:** revisit the direct Rust transport and separately request approval for a minimal BO/HWCTX/EXEC_CMD experiment.

## 5. Current blocker and decision

**B-002/B-007 remain HIGH:** no complete Rust-only AIE2 Phoenix artifact compiler/emitter has been demonstrated.

The most promising research direction is not to wrap a vendor compiler. It is to define a narrow ZERO-owned Phoenix artifact pipeline and prove each layer independently, beginning with binary formats and a minimal AIE2 instruction encoder. This is substantial compiler work; it may take longer than using Peano/aiecc, but it is the only direction consistent with the user's explicit policy.

No package was installed. No host configuration was changed. No NPU command was submitted. No external source was copied into ZERO.
