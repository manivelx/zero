# ZERO Product Decisions

These decisions were confirmed by the project owner on 2026-11-30, with later dated confirmations called out in the relevant sections.

## Voice and language

- v1 recognizes Indian English only.
- Tamil is deferred to a later release so the first model and vocabulary remain focused.
- Direct command recognition is preferred; a full speech transcript is not required.
- Wake phrase: Hey Zero.

## Personal voice model and open-source model distribution

Confirmed by the project owner on 2026-12-07:

- Preserve the existing personal voice-specific model work, private recordings, dataset manifest, experiments and local artifacts. Do not delete or overwrite them.
- The owner has completed recording and does not want to record or re-record any more command phrases. Do not request additional personal recordings.
- Keep the personal model and its private data on the owner's machine. Do not commit or distribute the recordings, transcripts or private manifest.
- ZERO's public/open-source release must use a separate model path that does not depend on the owner's voice. Investigate legally reusable multi-speaker data or pretrained speech models and evaluate speaker-disjoint generalization.
- The personal model may remain a separate optional owner-specific build, but preserving it does not make it a production-accepted model or authorize live OS actions.

## Package management

- Flatpak is not part of the owner's current environment and is out of scope for the initial update workflow.
- Supported package tools: pacman, yay and paru.
- Spoken command 'update pacman' selects pacman; 'update yay' selects yay; 'update paru' selects paru.
- 'update system' is intended to cover official repository packages and AUR packages using the three installed tools.
- pacman performs the official repository upgrade once. AUR helpers must be constrained to AUR-only mode during the combined workflow to avoid repeating the repository upgrade.
- If only one AUR helper is available, prefer yay when installed; if yay is absent, use the available supported helper and report that choice.
- When both yay and paru are installed, ZERO may run each AUR-only update step as requested, but must explain that both helpers operate on the same system-wide AUR package set; the second may have nothing left to update.
- Before implementing the combined workflow, inspect the installed versions and verify the exact supported AUR-only flags for those versions.

## Confirmation and administrator authentication

- Destructive file/package operations require spoken confirmation before execution.
- Restart and shutdown require spoken confirmation.
- Confirmation is tied to the exact pending action and expires after a short timeout.
- Administrator credentials are never captured from speech. Use a trusted Polkit agent or secure terminal authentication prompt.

## Music

- Default 'play music' behaviour: open Spotify Web Player in Firefox.
- Pause, resume, next and previous use MPRIS/media-session integration where available.
- Avoid opening duplicate Spotify tabs when an existing player session can be reused.
- Report success only after playback state is verified.
- **Owner confirmation gap (2026-12-03):** the earlier wording that 'Play <song>' searches Spotify for the requested title is present in the project decision record, but the available owner-confirmation history does not establish an explicit approval for this exact parameterized command. Treat it as **pending owner confirmation**; do not implement or advertise it as a confirmed v1 requirement until the owner confirms it. This does not block the separately recorded 'play music' and MPRIS transport behaviours.

## Voice response assets

- 'Nova' is the current project label for the prerecorded response voice; it is not a commitment to use an OpenAI service, API, or specific OpenAI voice asset.
- The actual speaker/source, recording provenance, redistribution rights and licence of each clip are **unresolved**.
- Before any voice clips are committed or distributed, maintain an asset manifest recording the source/creator, exact licence and version/terms, attribution requirements, allowed modification/redistribution, and each asset's content hash.
- The selected voice and recordings must support the Indian-English v1 requirement and local/offline playback. No external TTS/API dependency is approved for v1.
- Do not describe any existing clip as OpenAI Nova or assume it is OpenAI-generated unless its provenance is independently established.

## Cross-platform product direction

Confirmed by the project owner on 2026-12-03:

- ZERO is intended to be one cross-platform assistant with a shared Rust core, not separate Linux and Windows products.
- Cross-platform compatibility is an architecture requirement from the beginning. Do not hard-code the shared core to Linux, CachyOS, BSPWM, X11, Linux paths, Unix sockets or Linux process/service semantics.
- **Current implementation target:** CachyOS/Linux only, initially the owner's BSPWM/X11 environment. Implement and validate the Linux adapter first.
- **Windows is reserved future work:** do not build or implement the Windows adapter now. Keep clean platform interfaces and portable contracts/configuration/state formats so a Windows adapter can be added later without rewriting ZERO Core. Start Windows implementation only when the owner explicitly requests it.
- Linux-specific audio, IPC, service, permissions, media, desktop and OS integrations must remain behind Linux adapter boundaries. Define the corresponding platform-neutral contracts now; Windows-specific implementations come later.
- A future Windows port must separately validate AMD Phoenix XDNA1 driver/runtime availability and compatibility. Cross-platform core design does not prove Windows NPU access.
- AMD Phoenix XDNA1 is the only active NPU target/backend. Other NPU vendors and generations are future work, not current implementation scope.
- The NPU-only inference rule applies on every platform. No CPU/GPU inference fallback is allowed.

## Implementation language and NPU execution

Confirmed by the project owner on 2026-12-01:

- ZERO must be implemented in Rust only. No C++ or Python in ZERO-authored source, generated code, build pipeline or production runtime.
- Do not add a C++ bridge, Python worker, Python inference runtime, or C++/Python compiler dependency as a convenience shortcut.
- The model's final classification—including confidence, rejection, argmax and final class selection—must execute on the AMD XDNA1 NPU.
- CPU may perform deterministic audio DSP/feature extraction and orchestration, and may read the final small class/intent ID. It must not calculate the model result or final class.
- No CPU/GPU inference fallback is permitted. NPU failure must fail closed.
- Third-party C++/Python libraries or compiler binaries are not automatically exempt. Any such dependency requires a separate explicit owner exception; none is currently approved.
- The existing operating-system kernel driver is a platform dependency and must not be modified without explicit approval.

## Audit resolution — 2026-12-03

- **NPU-only inference is a hard product/release requirement, not a research preference.** Any audit recommendation to add CPU inference fallback is rejected. CPU remains permitted only for deterministic signal processing, feature extraction, orchestration and OS actions as specified above.
- The exact Bootgen source dependency pinned by the IREE AMD-AIE source tree is Xilinx/bootgen commit `92e09bf37ea17d7b1f0e102a2548f27fb768651c` (v2024.1), under the pinned IREE AMD-AIE producer commit `fddfec1be6ceefbdb890079d957947dfa1fe0848`.
- The standalone Bootgen executable was built separately from that same source commit. Its binary hash is not the hash of an executable embedded in IREE.
- The IREE compiler executable hashes are recorded, but the exact resolved `libIREECompiler.so` hash and Bootgen object/archive/link provenance remain open. Do not claim the embedded Bootgen binary/object is fully identified until those are captured.
- The pinned Bootgen `ParseCdos()` path calls `cdocmd_post_process_cdo()`; that path enables `auto_align=1`. The prior contrary call-path statement is withdrawn. Per-NOP alignment attribution, byte-for-byte replay and semantic equivalence remain open.

## Superseding implementation decision — 2026-12-04

The owner explicitly changed the implementation sequence:

- Preserve the existing Rust-only compiler/runtime work on branch `rust-only`.
- Build and complete the first ZERO product on `development` using existing compatible Phoenix XDNA1 compiler/runtime components.
- Keep ZERO's own application, core, skills, safety policy, orchestration and Linux adapter in Rust.
- Permit third-party compiler/runtime dependencies and build-time Python tooling for this first hybrid build, subject to version pinning, licence/provenance review and exact-host compatibility testing.
- Prefer a Rust FFI integration to a documented native runtime C ABI for the final product path. Do not use a Python process per inference or make a Python server the default product runtime.
- Keep NPU-only inference, no CPU/GPU fallback, Phoenix-only scope, Linux-first scope and all host-protection rules unchanged.
- After the hybrid ZERO is complete and tested on the actual NPU, resume the fully Rust-only compiler/runtime project from `rust-only`.

This decision supersedes the 2026-12-01 strict prohibition on third-party compiler/runtime language dependencies for the first hybrid build only. It does not authorize arbitrary host changes or weaken the NPU-only inference requirement. See [ADR-0001](decisions/ADR-0001-hybrid-npu-toolchain.md).

### Toolchain selection refinement — 2026-12-04

The primary existing Phoenix execution candidate is now IREE AMD-AIE with the Peano/LLVM-AIE compiler and IREE's `amdxdna` HAL targeting `npu1_4col`. This choice reuses the owner's existing IREE compile-only Phoenix lab and is distinct from the previously audited XRT C API executor. MLIR-AIE/IRON + HRX remains secondary because the current HRX runbook is XDNA2-oriented. Exact compatibility with the owner's firmware 1.5.2.380 and CachyOS kernel remains an acceptance gate, not an assumption.


## Spoken confirmation implementation — 2026-12-05

The current Rust voice loop now follows the spoken-confirmation requirement: after a shutdown/restart intent, ZERO asks the user to speak the same intent again within 15 seconds. A different recognized intent cancels the pending action, and an expired confirmation cannot authorize it. No typed confirmation is required in the live voice loop.


## Voice feedback implementation — 2026-12-05

The live assistant no longer invokes `spd-say` or `espeak-ng`. Until a prerecorded voice asset has verified source, licence, redistribution terms and content hash, the assistant uses a short locally generated beep for feedback. This preserves the no-unapproved-TTS requirement; the intended Nova voice remains pending an approved asset.


## Pre-acceptance integration testing

ZERO may run in explicit `--dry-run` mode after a completed, hash-verified Phoenix batch evaluation. This mode may capture microphone audio and run NPU inference but must not execute Linux actions. Live OS actions require the executable to verify the complete evidence bundle and independently recompute a passing, owner-approved acceptance policy; a text marker cannot authorize execution.
