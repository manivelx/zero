# PipeWire capture transport

ZERO now includes a dependency-free Rust capture adapter that starts a persistent PipeWire recording process with a fixed, bounded configuration:

    pw-cat --record --raw --rate 48000 --channels 2 --format f32 -

PipeWire documents raw capture to stdout with the filename argument set to dash, and supports the record, raw, rate, channel-count and sample-format options used here: https://pipewire.pages.freedesktop.org/pipewire/page_man_pw-cat_1.html

The Rust reader:
- decodes native-endian f32 samples,
- preserves interleaved channel order and emits only complete channel frames,
- uses a bounded synchronous queue,
- fails closed on non-finite samples or queue overflow,
- terminates and joins the capture process/thread on stop or drop.

The caller passes each interleaved chunk and the configured sample rate/channel count to the existing deterministic mono/resampling/VAD pipeline. No audio is captured during build or CI. The owner must run the capture smoke on the actual CachyOS desktop before this transport is considered hardware-validated.

This is a Linux v1 transport using the installed PipeWire utility; it does not add C/C++/Python code or a Rust FFI dependency. A direct PipeWire library backend can be considered later if process-based capture proves insufficient.
