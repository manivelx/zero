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

## 6. AMD Linux NPU application-binary decomposition (2026-12-01)

### 6.1 Authoritative runtime contract

The Linux kernel AMD NPU documentation describes a workload as **two separate compiler outputs**, not one monolithic executable:

1. **XDNA Array overlay**
   - Configures the workload's spatial partition.
   - Contains stream-switch configuration and ELF programs for compute tiles.
   - Is loaded onto the partition bound to the workload context by its ERT instance.
2. **`ctrlcode`**
   - Orchestrates loading and execution of the overlay.
   - Runs inside the protected-mode ERT instance on the NPU microcontroller.
   - Is a sequence of `XAie_TxnOpcode` operations.

Source: https://origin.kernel.org/doc/html/latest/accel/amdxdna/amdnpu.html (sections “Application Binaries” and “Special Host Buffers”).

The same documentation states that each workload context has a host-resident 64 MiB instruction buffer mapped into ERT; the workload's ctrlcode is copied there. This is a runtime transport fact, not permission to submit a command: ZERO must still implement and validate the exact 6.18.66 ABI and artifact contract before hardware execution.

### 6.2 Phoenix geometry correction / reconciliation

The kernel documentation describes Phoenix as a **4 × 5 compute topology**: four compute rows across five columns, with one memory-tile row in each column. The previously queried AIE metadata reported a 5-column × 6-row array, with four core rows, one memory row and one shim row. These descriptions are consistent when the metadata's six rows include the shim row: the five compute/memory rows are 4+1, and the additional row is shim.

Do not describe Phoenix as a 5×6 compute array. The target contract should say:
- 5 columns;
- 4 compute rows;
- 1 memory row;
- 1 shim row;
- metadata array dimensions 5 columns × 6 rows.

The kernel documentation also states Phoenix/Hawk Point shared L2 is 2560 KiB and the resource solver assigns spatial columns based on workload metadata/hints. These values should be treated as platform facts to validate against the exact NPU1 metadata and partition constraints before code generation.

### 6.3 What compiler decomposition now follows

The compiler and artifact project must be split into independently testable products:

| Product | Required responsibility | ZERO status |
|---|---|---|
| Per-tile AIE2 ELF | Executable code and tile-local sections/symbols | Format research only |
| Overlay/configuration | Spatial partition, stream switch, DMA/locks and tile ELF loading | Format and semantics research only |
| ctrlcode/TXN | Ordered `XAie_TxnOpcode` stream that orchestrates overlay setup/execution | Format and opcode research only |
| Runtime manifest | NPU target, tile/partition allocation, artifact hashes, instruction buffer and argument ABI | Not yet specified |
| Runtime command packet | 6.18.66 ERT_START_NPU command and argument BO contract | Source-mapped; not implemented |
| Container/package | Exact package accepted by the kernel/firmware CU configuration path | Not yet proven |

AMD's public MLIR-AIE compilation-stage documentation independently lists per-core ELF files, an AIE CDO carrying per-core ELFs, a CDO enable stage, a BIF used to assemble PDI, and kernel metadata consumed by XRT. This is useful artifact inventory evidence, but the documented build flow invokes `aiecc`, Peano/Chess and Bootgen; it is **not** a compliant ZERO compiler path.

Sources:
- https://github.com/Xilinx/mlir-aie/blob/main/programming_guide/compilation_stages.md
- https://docs.amd.com/r/2023.1-English/ug1076-ai-engine-environment/Packaging

### 6.4 Phoenix instruction-set reference

Xilinx llvm-aie explicitly maps XDNA (Phoenix/Hawk Point) to target triple `aie2-none-unknown-elf`, and distinguishes XDNA2/Strix Point as `aie2p-none-unknown-elf`. It describes the AI Engine core as an in-order exposed-pipeline VLIW processor: instruction bundles can issue multiple functional-unit operations together and the pipeline has no stall logic. This reinforces that a correct AIE2 backend needs a real instruction scheduler and hazard/latency model, not just byte encoding.

Source: https://github.com/Xilinx/llvm-aie

The LLVM project remains a public technical reference only. ZERO may not invoke or link LLVM/Peano/Chess/aiecc or use Python IRON under the current strict Rust-only policy.

### 6.5 Updated decision

The artifact gate is more explicit now: a valid per-tile ELF alone is not a valid Phoenix workload. ZERO needs the tile ELF **and** the overlay configuration **and** ctrlcode/TXN plus a versioned runtime manifest/package contract. No one of these has been emitted or accepted by hardware.

**Status remains NO-GO for compiler adoption and NO-GO for hardware command submission.** All work in this section is offline documentation/source research; no device buffers, contexts or commands were created.

## 7. Phoenix AIE2 binary-format research and parser prototype (2026-12-01)

Follow-on research is recorded in `docs/research/PHOENIX-AIE2-BINARY-FORMAT-RESEARCH.md`.

- Kernel documentation defines the workload pair as array overlay + ERT ctrlcode; compiler CDO/ELF/BIF/PDI files are build intermediates or packaging layers, not peer workload binaries.
- Pinned LLVM-AIE source confirms `EM_AIE=264 (0x108)`, `EF_AIE_AIE2=0x02`, and AIE2 little-endian ELF32 test objects. AIE2P flags are explicitly distinct and rejected by ZERO's AIE2 validator.
- MLIR-AIE commit `04e049f3e6e60fb77b9fe3a759e9315bab105610` pins aie-codegen `3be6b59c8d89b9b82cf3289f4097dfdcd1a43edf`. Its TXN v0.1 reference identifies Phoenix generation 3, six metadata rows, five columns and one memory row. Opcode/firmware compatibility with the user's firmware 1.5.2.380 remains unproven.
- A Phoenix/NPU1 ELF fixture candidate is located at `test/Conversion/AIEToConfiguration/convert_aie_to_ctrl_pkts_elfs/core_0_2.elf` (blob SHA `71a94363e86a26b7aaf26bba96ce4ad9999a47af`, 7,568 bytes). Binary bytes have not yet been imported or independently hashed by ZERO.
- A dependency-free Rust crate `crates/zero-aie-elf` has been added as a read-only ELF32 little-endian parser prototype with AIE2 machine/flags checks and synthetic malformed-input tests. Local compilation/tests are pending user verification.
- No ELF writer, linker, CDO/PDI parser/emitter, firmware-compatible ctrlcode stream or hardware command submission has been demonstrated.

Decision: GO for offline ELF reader validation and fixture acquisition. Keep the complete compiler gate BLOCKED and hardware submission NO-GO.
