> **Branch scope (2026-12-04):** This manifest specification belongs to the deferred Rust-only compiler/emitter work preserved on branch `rust-only`. It is not a prerequisite for the first hybrid ZERO build on `development`, which uses the existing IREE AMD-AIE compiler/runtime. Preserve this specification for the future Rust-only rebuild; do not expand its custom parser/emitter as a blocker for hybrid NPU testing.

# ZERO Artifact Manifest Specification v0.1

Status: DRAFT — host-independent contract; not implemented or hardware-validated
Date: 2026-12-01
Target: AMD Ryzen 7 8700F / Phoenix NPU1 / AIE2 / KMQ
Policy: Rust-only production/compiler/build/runtime chain; all learned inference and final classification on NPU

## 1. Purpose and scope

This specification defines the versioned metadata contract for a ZERO workload package before compiler and loader implementation.

At workload level, the kernel documentation defines two binaries:
1. **XDNA array overlay** — configures the spatial partition and contains stream-switch configuration plus compute-tile ELF programs.
2. **ERT ctrlcode** — orchestrates overlay loading/execution as a sequence of XAie_TxnOpcode operations.

The compiler may expose additional intermediate and packaging products: per-tile ELF, CDO init/ELF/enable blobs, partition metadata, BIF and PDI. These are not additional peer workload binaries. For ZERO's direct amdxdna CU-configuration path, the overlay/package representation must include the PDI bytes consumed by the kernel; the exact XDNA PDI/container contract remains under research. The standard MLIR-AIE/XRT pipeline packages PDI into its xclbin output and uses the paired instruction stream at runtime.

An ELF file alone is not a complete workload. A validator MUST reject packages with missing overlay/package or ctrlcode products and dangling references.

This is a metadata contract only. It does not define ELF, CDO, PDI, TXN or ctrlcode binary encodings and does not claim ZERO can currently emit or execute them.

## 2. Normative language and conformance

MUST, MUST NOT, REQUIRED, SHOULD, SHOULD NOT and MAY are normative.

A conforming validator MUST:
- validate format version, required fields and field types;
- reject duplicate JSON keys, malformed UTF-8, integer overflow and unknown critical fields;
- verify every referenced artifact's exact byte length and SHA-256 before use;
- reject target, ABI, tensor, precision or feature-configuration mismatches;
- reject incomplete artifact sets, duplicate paths, path traversal and dangling references;
- fail closed on any validation or compatibility error.

A validator MUST NOT silently repair, reinterpret or downgrade an incompatible artifact.

## 3. Serialization and integrity

### 3.1 Manifest encoding

The v0.1 interchange format is UTF-8 JSON. Canonical bytes for hashing and reproducible builds use JSON Canonicalization Scheme (RFC 8785).

- Object keys MUST be unique.
- Floating-point values are forbidden in v0.1. Use bounded integers; use strings only for explicitly defined textual quantities.
- Binary payloads are separate files, never embedded as base64.
- Artifact paths MUST be normalized package-relative paths using forward slashes. Absolute paths and paths escaping the package root are forbidden.
- Host paths, usernames, timestamps, PCI BDF, file descriptors, process IDs, virtual addresses and runtime handles MUST NOT affect portable artifact identity.
- The manifest's own digest is external metadata and MUST NOT be self-referential.

### 3.2 Artifact record

Every artifact record MUST contain:
- path: normalized package-relative path;
- role: stable role identifier;
- media_type: stable ZERO media type, or application/octet-stream until assigned;
- size_bytes: exact byte count;
- sha256: lowercase 64-character hexadecimal SHA-256;
- producer_stage and intended_consumer.

SHA-256 provides integrity, not publisher authentication. Signature and trust-root policy are deferred; unsigned artifacts MUST NOT be called authenticated.

## 4. Top-level schema

A v0.1 manifest has these required top-level sections:

| Section | Purpose |
|---|---|
| manifest_format, manifest_version | Format identifier and semantic version |
| package_id, package_revision | Stable workload identity |
| target | Accelerator family and geometry |
| compatibility | Driver/UAPI/runtime compatibility |
| compiler | Compiler revision and toolchain provenance |
| model | Canonical model graph and operator identity |
| feature_pipeline | Deterministic input-feature contract |
| artifacts | Hashed package-wide artifact inventory |
| partition | Tile/resource allocation |
| tile_programs | Per-tile ELF metadata |
| overlay | Array overlay metadata and artifact reference |
| ctrlcode | ERT transaction-stream metadata |
| runtime | Runtime command, instruction and buffer ABI |
| tensor_abi | Tensor shapes, types, layouts, strides and bounds |
| classification | NPU-side final classification contract |
| provenance | Licences, sources, dependencies and reproducibility |
| extensions | Namespaced extension metadata |

The schema MUST NOT infer omitted values from the host. An example or test manifest containing placeholders is not loadable.

## 5. Target identity and compatibility

### 5.1 Target identity

The target object identifies the accelerator family independently of machine-local BDF.

| Field | Recorded target value | Evidence/status |
|---|---|---|
| vendor_id | 0x1022 | Observed PCI vendor |
| device_id | 0x1502 | Observed Phoenix NPU1 |
| device_family | phoenix-npu1 | Target classification |
| architecture | aie2 | NPU1 architecture |
| vbnv | RyzenAI-npu1 | Metadata query |
| queue_mode | kmq | NPU1 descriptor |
| aie_version | 1.1 | Metadata query |
| array_columns | 5 | Metadata query |
| compute_rows | 4 | Metadata query |
| memory_rows | 1 | Metadata query |
| shim_rows | 1 | Metadata query |
| metadata_array_rows | 6 | Metadata query |

The geometry MUST NOT be called a 5×6 compute array. The metadata dimensions comprise four compute rows, one memory row and one shim row across five columns.

The recorded host BDF is 0000:14:00.1. BDF, firmware revision and installed kernel package belong in diagnostic evidence or execution attestation, not portable artifact identity. The runtime MUST independently verify the actual device before use.

### 5.2 Compatibility

The compatibility object MUST specify required XDNA generation, architecture, queue mode, supported device IDs, amdxdna UAPI/ABI fingerprint, compatible ABI range when known, runtime protocol, artifact-container versions, precision profile and operator-set identifiers.

A kernel release string alone is not an ABI identity. Prefer a versioned fingerprint derived from the relevant public UAPI definitions and ZERO's explicitly supported ioctl contract.

The current research baseline is CachyOS 6.18.66-1-cachyos-lts; eight relevant CachyOS source files were verified byte-identical to upstream v6.18.66. This is not yet a portable compatibility range. The exact manifest ABI fingerprint and supported range remain TBD.

### 5.3 Partition and resource constraints

The partition object MUST describe tile coordinates and roles, reserved/unavailable columns and rows, memory-tile allocation, shim resources, stream-switch endpoints/routes, DMA channels, locks, shared resources, placement hints and solver version.

A manifest MUST NOT assume all five columns are available. The actual resource solver, reserved columns and partition constraints remain TBD until sourced and validated.

## 6. Compiler, model and feature identity

### 6.1 Compiler

Compiler metadata MUST include name/version, immutable source revision, build identifier, target backend identifier (phoenix-aie2), configuration digest, complete toolchain/dependency versions and hashes, and language-policy attestation.

ZERO-authored production/compiler/build/emission components MUST be Rust. C, C++, Python, C++ compiler binaries (including Peano/aiecc), Python IRON and their runtime dependencies are prohibited under the current owner policy. A manifest cannot waive this policy.

### 6.2 Model

Model metadata MUST include stable model ID/revision, canonical model-graph digest, input/output tensor IDs, ordered operator-set ID/version, precision profile, quantization parameters or hashed parameter artifact, and model constants/weight references.

The graph digest MUST cover a defined canonical representation, not nondeterministic debug output.

### 6.3 Feature pipeline

Feature metadata MUST bind the model to feature schema/version, sample rate, channels, frame/window/hop parameters, transform ID/version, output tensor shape/layout/type and canonical feature-configuration digest.

CPU capture and deterministic preprocessing may run on CPU. The manifest MUST make the CPU/NPU boundary explicit and MUST NOT authorize CPU execution of learned layers or final classification.

## 7. Artifact inventory and products

The package-wide artifact inventory is keyed by stable artifact ID. Every record follows §3.2.

| Required role | Content | Current status |
|---|---|---|
| tile-elf | AIE2 executable for each programmed compute tile | ELF32/AIE2 identifiers source-confirmed; loader rules and ZERO emitter absent |
| overlay-package | XDNA array overlay packaged for the target loader; direct 6.18.66 CU configuration consumes PDI bytes | Exact XDNA PDI/container contract unproven |
| ctrlcode-txn | ERT ctrlcode / ordered transaction stream | TXN v0.1 source reference identified; target firmware compatibility unproven |
| runtime-metadata | Runtime argument and buffer contract | Defined by this specification |
| model-parameters | Immutable model weights/constants | No model artifact yet |

A role MAY span multiple files. Every file MUST be listed and hashed. Per-tile ELF and CDO blobs may be build-stage inputs/intermediates to overlay packaging rather than independent runtime workload binaries. BIF is a packaging input, not a runtime workload binary. PDI is treated as the overlay/package representation for the direct kernel CU-configuration path, not as a third peer workload binary alongside overlay and ctrlcode. Unreferenced executable payloads MUST be rejected unless explicitly classified as non-executable documentation or test data.

The v0.1 compiler inventory SHOULD record CDO init, CDO ELF, CDO enable, partition metadata and BIF as optional build/intermediate artifacts with explicit roles; their exact binary schemas remain unresolved.

### 7.1 Per-tile ELF

Each tile_programs entry MUST identify artifact ID, tile coordinate (column,row) in the documented coordinate system, tile role, ELF class, endianness, machine, flags, ABI version, raw ELF `e_entry` field value, separately established loader start/entry semantics (if any), required sections/symbols/relocation policy, code/data/BSS sizes, tile-local memory requirements and digest reference.

Pinned LLVM-AIE source defines EM_AIE as 264 (0x108) and EF_AIE_AIE2 as 0x02; its AIE2 target streamer selects those flags and its linker tests use ELF32 little-endian. Treat these identifiers as source-confirmed target checks, not as proof of Phoenix loader acceptance. Section, relocation and loader constraints remain TBD. A located Phoenix/NPU1 per-core ELF fixture has `e_entry = 0`; ZERO MUST NOT assume that this field alone defines the tile's execution start. See docs/research/PHOENIX-AIE2-BINARY-FORMAT-RESEARCH.md.

### 7.2 Overlay

The overlay object MUST reference the overlay-package artifact and describe target partition, compute tile program set, stream-switch topology, DMA configuration, lock/event configuration, memory-tile use, overlay format/version and producer revision.

The compiler may create multiple CDO intermediates (initialization, per-core ELF transfer and enable). These contribute to the overlay/package but are not peer workload binaries. The precise overlay/CDO representation and XDNA PDI packaging remain open research items. Parsing a CDO or PDI does not alone prove it is valid.

### 7.3 Ctrlcode / transaction stream

The ctrlcode object MUST reference the ctrlcode/TXN artifact and declare transaction format/version, ordered operation count, opcode-set ID/version, ERT execution mode, overlay dependency, buffer/instruction references and entry/termination semantics.

The workload model is that ERT ctrlcode orchestrates overlay loading/execution through XAie_TxnOpcode operations. The pinned MLIR-AIE/aie-codegen reference identifies a Phoenix TXN v0.1 header and opcode layouts; the user's firmware 1.5.2.380 acceptance of this complete opcode set remains unproven. ZERO must pin the exact source revision and target firmware compatibility for every emitted stream. No guessed opcode or hand-authored transaction may be submitted to hardware. See docs/research/PHOENIX-AIE2-BINARY-FORMAT-RESEARCH.md.

Implementation progress (2026-12-04): ZERO has a source-backed Rust TXN v0.1 encoder/decoder subset for WRITE32, BLOCKWRITE, MASKWRITE32, TCT and DDR_PATCH. The writer recomputes header counts/sizes and has a synthetic byte-exact all-five-record round-trip test. This does not emit the ERT command wrapper or resolve high-level addresses, and it does not establish firmware acceptance. All other opcodes remain unsupported and must fail closed.

### 7.4 PDI/package

The overlay-package metadata MUST identify the exact container accepted by the kernel/firmware CU configuration path, its version, constituent overlay/CDO artifacts, offsets, lengths and integrity digests. The current direct amdxdna research path configures the CU using PDI bytes in a device BO; the standard MLIR-AIE/XRT path packages PDI into XCLBIN and pairs that with ctrlcode/insts, while the documented HSA path consumes PDI + insts directly. These are distinct host-loading routes over the workload's overlay + ctrlcode concepts. The pinned IREE NPU1 producer builds a Versal `type=cdo` BIF from ordered CDO inputs, runs Bootgen to produce `design.pdi`, then packages that PDI with AIE partition/kernel/memory metadata into XCLBIN. The direct kernel CU-config path treats the PDI BO contents as opaque and passes its device address to firmware; it does not provide a PDI parser contract. ZERO's exact firmware-accepted PDI/container contract remains unproven. No byte-available Phoenix/NPU1 PDI golden fixture has been found in the checked public repositories. The overlay-package remains a required unresolved product, not an optional peer binary.

## 8. Runtime and buffer ABI

Runtime metadata MUST declare runtime contract version, expected amdxdna ABI fingerprint, queue mode and command protocol, instruction-buffer size/alignment, command-buffer role/constraints, CU/function index contract, argument count/order, BO roles/access/alignment/lifetime, synchronization/completion mechanism and timeout policy.

The 6.18.66 kernel-source review identifies 32 KiB device-BO alignment and a KMQ ERT submission path with context syncobj timeline completion. These are backend constraints to encode only after the ZERO runtime contract is checked against the exact UAPI.

Public AMD NPU documentation describes a 64 MB host-resident instruction buffer mapped into ERT. This is a reference observation and MUST be revalidated against the exact target driver/runtime before becoming a fixed manifest requirement.

The manifest MUST NOT encode runtime file descriptors, mmap addresses, BO/syncobj handles, process IDs or host virtual addresses.

## 9. Tensor and argument ABI

Every tensor descriptor MUST define stable tensor ID/role, element type/bit width, rank/dimensions, layout/dimension ordering, byte strides, quantization representation where applicable, byte size/alignment, producer/consumer stages, runtime buffer/argument slot, bounds and permitted aliasing.

All dimension/stride/size arithmetic MUST be overflow-checked. Validators MUST reject negative dimensions, disallowed zero dimensions, overlapping ranges not explicitly permitted, out-of-bounds offsets and alignment violations.

The manifest MUST distinguish input feature tensors crossing the CPU/NPU boundary, intermediate tensors that remain on NPU, and the final output containing only the NPU-selected class/intent ID. CPU MUST NOT receive logits, confidence values or candidate scores to make the final decision.

## 10. Final classification contract

Classification metadata MUST specify bounded integer class/intent output type, class-map ID/digest, NPU reduction/max implementation, NPU confidence/rejection implementation, NPU argmax/final-selection implementation, unknown/reject semantics, threshold/decision parameter artifact digest and evidence status for each operation.

Final max/reduction, confidence, threshold/rejection and argmax/class selection MUST execute on NPU. CPU may read only the final small class/intent ID and map it to a typed ZERO intent. If any required operation is missing, unsupported or fails, inference MUST return a structured error and no class result. No CPU, NVIDIA GPU, CUDA, ROCm, Vulkan or software-inference fallback is permitted.

A manifest describing these operations is not proof they are implemented. Proof status MUST remain unproven until supported by hardware execution evidence and a code/operator-placement audit.

## 11. Provenance, licensing and reproducibility

Provenance MUST include source repositories and immutable revisions, SPDX license identifiers where established, source/data provenance for generated tables and instruction descriptions, dependency names/versions/hashes/licenses, reproducible build settings, golden-fixture origin and independent validation method.

No third-party source, generated table, instruction encoding, fixture or model data may be copied before license and provenance review. Technical references MUST be labelled as references.

A reproducible-build claim requires two independent clean builds from identical declared inputs to produce byte-identical artifacts and canonical manifest bytes. ZERO has not established this yet.

## 12. Versioning and extensions

- manifest_version uses semantic versioning.
- Changes to required field meaning, artifact interpretation, target compatibility or runtime ABI require a major version.
- Additive optional metadata may use a minor version only when older validators can safely ignore it.
- Patch versions are non-semantic corrections/clarifications.
- Unknown fields outside extensions are rejected by v0.1 validators.
- Extension keys MUST be namespaced and MUST NOT override core field meaning.
- Unsupported major versions MUST be rejected; silent downgrade is forbidden.

## 13. Validation and acceptance stages

1. Syntax: UTF-8, JSON parse, unique keys, schema and version.
2. Package integrity: normalized paths, file presence, byte lengths and SHA-256.
3. Target compatibility: device family, architecture, queue mode, AIE version and driver ABI fingerprint.
4. Artifact closure: tile ELF, overlay, ctrlcode/TXN, PDI/package and metadata references all exist and agree.
5. Structural validation: ELF/overlay/transaction/package parsers validate lengths, offsets, bounds, references and supported versions.
6. Semantic validation: tile placement, resource use, tensor ABI, operator set, precision and final-classification placement are consistent.
7. Reproducibility: independent builds produce byte-identical artifacts.
8. Hardware acceptance: only after all prior gates and separate explicit owner approval.

This specification does not authorize BO creation, HW context creation, CU configuration or command submission. Until a Rust-only compiler emits a complete artifact set and each layer has independent fixtures, the compiler gate remains BLOCKED and hardware command submission remains NO-GO.

## 14. Unresolved items

- Authoritative, license-safe Phoenix AIE2 ELF specification and independent fixtures.
- Full AIE2 instruction coverage, packet composition, scheduling/hazards and a minimal legal compute-tile program. Current Rust encoders cover only scalar ADD, VADD.16, dense VMAC, VLDA.128 and indexed VLDB.128 single-slot forms.
- Phoenix partition solver and reserved-column/resource constraints.
- Overlay/CDO format and stream-switch/DMA/lock semantics.
- Full XAie_TxnOpcode coverage and ctrlcode container/validation rules. ZERO currently writes only the five source-backed TXN v0.1 record types WRITE32, BLOCKWRITE, MASKWRITE32, TCT and DDR_PATCH.
- PDI/container format accepted by the exact 6.18.66 kernel/firmware path; Bootgen producer path is source-traced, but no Phoenix/NPU1 PDI bytes are available for independent parser validation.
- Exact instruction-buffer and runtime argument ABI for target KMQ.
- Stable amdxdna UAPI fingerprint and compatibility range.
- Tensor dtype/layout/stride support and validated precision/operator set.
- Signature/trust-root policy.
- Rust-only compiler implementation and reproducible artifact output.

## 15. Current ZERO status

| Item | Status |
|---|---|
| Manifest contract v0.1 | Specified here; not implemented |
| Rust manifest parser/validator | Not started |
| ELF32 parser/writer | Strict ELF32/AIE2 parser plus bounded one-PT_LOAD ET_EXEC writer; owner-side Peano LLVM-AIE objdump validation passed 2026-12-04 for six typed instruction forms (32 focused Rust tests and Clippy passed); no symbols, relocations, BSS or proven Phoenix loader acceptance; CI #775 passed 196 workspace tests |
| AIE2 encoder/scheduler | Typed instruction IR over six bounded single-slot encoders (ADD, VADD.16, dense VMAC, VLDA.128, indexed VLDB.128, indexed VST.128) with pinned golden tests; packet composer and scheduler not implemented; CI #760 passed 192 workspace tests |
| Overlay/CDO/TXN/ctrlcode emitter | CDO v2 fixture replay and bounded five-opcode TXN writer exist; overlay/stream-switch, full TXN set and ERT ctrlcode wrapper remain unimplemented |
| PDI/package emitter | Not started |
| Complete Rust-only Phoenix compiler | Blocked / not demonstrated |
| Complete workload artifact | Not produced |
| NPU command submission | Not authorized or attempted |
| NPU inference | Not demonstrated |

No package was installed, no host configuration was changed, and no NPU BO, hardware context, CU configuration or command was created for this specification.
