# ZERO licensing status

**Checked:** 2026-12-07  
**Status:** Owner decision required before describing ZERO as an OSI-licensed open-source project or accepting outside redistribution/contributions.

## Repository finding

The `development` branch currently has no root `LICENSE` file, and the root Cargo workspace and `zero-model-trainer` package do not declare an SPDX `license` or `license-file` field. Public source visibility alone does not grant the public permission to reuse, modify or redistribute the code.

Until the owner selects and adds a project licence, treat ZERO as source-visible with all rights reserved by default, not as an officially licensed open-source project.

## Separate licensing boundaries

- ZERO-authored source code requires an explicit project licence.
- The owner's private personal voice recordings, transcripts, manifests and personal model artifacts are not part of the public source release and are not licensed for redistribution by this document.
- Public pretrained model weights, tokenizers, datasets and audio recordings each retain their own licence and attribution requirements. A code licence does not relicense them.
- IREE, Peano/LLVM-AIE and other build/runtime dependencies retain their upstream licences.
- Do not bundle a dataset or model until its exact revision, weights licence, data provenance and redistribution terms have been reviewed.

## Owner choice required

Choose the project-wide SPDX licence before adding a root `LICENSE` and Cargo metadata. Common options include:

- `MIT`: short permissive licence.
- `Apache-2.0`: permissive licence with an explicit patent grant and additional notice requirements.
- `GPL-3.0-only`: strong copyleft for derivative distributions.

No licence has been selected on the owner's behalf. Do not add a guessed licence or claim that a particular licence was approved.
