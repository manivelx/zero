"""Stage M0: Parakeet TDT 0.6B v2 with its encoder on a Phoenix NPU, under Linux.

A temporary harness around the NPU code of AbhiramJayasankar/ryzenai-npu-lab
(MIT), used unchanged from ~/zero-m0/lab. Run one stage at a time, in order:

  info      check files, memory limit and device name (no NPU program loaded)
  load      load the NPU program and buffers, run nothing
  silence   one NPU run on one second of silence
  five      5 clips, printed next to the CPU transcripts
  all       every exported clip
  repeat    200 runs, to look for hangs or changing results

Any error ends the process. Nothing is retried. Transcripts go only to the
clip directory in RAM ($XDG_RUNTIME_DIR/zero-m0).
"""

import faulthandler
import os
import resource
import sys
import time
import traceback
from pathlib import Path

ROOT = Path.home() / "zero-m0"
BUNDLE = ROOT / "model"
STAGES = ("info", "load", "silence", "five", "all", "repeat")
HANG_S = 60  # no single step may take longer
MEMLOCK_NEEDED = 1536 << 20


def stop(message):
    print(f"STOP: {message}")
    sys.stdout.flush()
    os._exit(1)


def watchdog():
    """Kill the process, with a traceback, if the next step hangs."""
    faulthandler.dump_traceback_later(HANG_S, exit=True)


def rss_mb():
    for line in Path("/proc/self/status").read_text().splitlines():
        if line.startswith("VmRSS:"):
            return int(line.split()[1]) // 1024
    return 0


def load_modules():
    sys.path[:0] = [str(ROOT / "lab" / "apps" / "npu_dictate"), str(ROOT / "lab" / "experiments")]
    import npu_runtime
    import parakeet_pipeline

    npu_runtime.SUPPORTED_NPUS = ("npu1",)  # the Linux driver calls Phoenix "RyzenAI-npu1"
    return npu_runtime, parakeet_pipeline


class Encoder:
    """What the lab's engine.py does: prefix on the CPU, 24 layers on the NPU."""

    def __init__(self, np, npu_runtime, pp, bundle):
        self.np = np
        self.prefix = pp.session(bundle / "encoder_prefix.onnx", ["CPUExecutionProvider"])
        self.npu = npu_runtime.NpuEncoder(bundle)

    def run(self, names, feeds):
        hidden = self.prefix.run(["hidden"], feeds)[0][0]
        n = hidden.shape[0]
        if n > self.npu.TPAD:
            raise ValueError(f"{n} encoder frames: audio longer than 10.24 s")
        x = self.npu.run(hidden, n)
        return [x.T[None], self.np.array([n], dtype=self.np.int64)]


def read_rows(path):
    return dict(line.split("\t", 1) for line in path.read_text(encoding="utf-8").splitlines())


def main(stage):
    watchdog()
    runtime_dir = os.environ.get("XDG_RUNTIME_DIR")
    if not runtime_dir:
        stop("XDG_RUNTIME_DIR is not set")
    clips = Path(runtime_dir) / "zero-m0"

    soft = resource.getrlimit(resource.RLIMIT_MEMLOCK)[0]
    if soft != resource.RLIM_INFINITY and soft < MEMLOCK_NEEDED:
        stop(f"memlock limit is {soft >> 10} KB. In this terminal run: "
             "sudo prlimit --pid $fish_pid --memlock=unlimited")

    npu_runtime, pp = load_modules()
    import numpy as np

    if stage == "info":
        problems = npu_runtime.verify(BUNDLE, quick=False)
        if problems:
            stop("; ".join(problems))
        xrt = npu_runtime.import_pyxrt()
        name = xrt.device(0).get_info(xrt.xrt_info_device.name)
        if "npu1" not in name:
            stop(f"unexpected NPU: {name}")
        print(f"PASS: model files match, memory limit is fine, device is {name}")
        return

    problems = npu_runtime.verify(BUNDLE)
    if problems:
        stop("; ".join(problems))
    names, cpu = [], {}
    if stage in ("five", "all", "repeat"):
        if not (clips / "cpu.tsv").is_file():
            stop(f"no clips in {clips}; run: zero export-clips {clips}")
        cpu = read_rows(clips / "cpu.tsv")
        names = sorted(cpu)

    started = time.perf_counter()
    encoder = Encoder(np, npu_runtime, pp, BUNDLE)
    model = pp.Parakeet(encoder, model_dir=BUNDLE)
    print(f"loaded in {time.perf_counter() - started:.1f} s, {rss_mb()} MB of RAM")
    if stage == "load":
        print("PASS: the NPU program loaded")
        return

    def transcribe(audio):
        watchdog()
        text, times = model.transcribe(audio)
        return text, times["total"], encoder.npu.npu_s

    _, total, npu = transcribe(np.zeros(pp.SR, np.float32))
    print(f"first run on silence: {total:.2f} s total, {npu * 1000:.0f} ms on the NPU")
    if stage == "silence":
        print("PASS: the NPU ran")
        return

    if stage == "five":
        for name in names[:5]:
            text, total, npu = transcribe(pp.load_audio(clips / name))
            print(f"{name} {total:.2f} s\n  cpu: {cpu[name]}\n  npu: {text}")
        print("DONE: check that the npu lines say the same as the cpu lines")
        return

    heard, totals, npus = {}, [], []
    runs = len(names) if stage == "all" else 200
    for i in range(runs):
        name = names[i % len(names)]
        text, total, npu = transcribe(pp.load_audio(clips / name))
        text = " ".join(text.split())
        if stage == "repeat" and heard.setdefault(name, text) != text:
            stop(f"run {i + 1}: {name} gave a different result than before")
        heard[name] = text
        totals.append(total)
        npus.append(npu)
        if (i + 1) % 25 == 0:
            print(f"{i + 1}/{runs}")

    print(f"{runs} runs: {sum(totals) / runs:.2f} s average, {max(totals):.2f} s slowest, "
          f"NPU {1000 * sum(npus) / runs:.0f} ms average, {rss_mb()} MB of RAM")
    if stage == "all":
        out = clips / "npu.tsv"
        out.write_text("".join(f"{n}\t{t}\n" for n, t in heard.items()), encoding="utf-8")
        print(f"now run: zero score {clips} {out}")
    else:
        print("PASS: no hang, no error, same result every time")


if __name__ == "__main__":
    if len(sys.argv) != 2 or sys.argv[1] not in STAGES:
        sys.exit(f"usage: m0.py {'|'.join(STAGES)}")
    code = 0
    try:
        main(sys.argv[1])
    except BaseException:
        traceback.print_exc()
        print("STOP: do not run it again; send this output first")
        code = 1
    sys.stdout.flush()
    sys.stderr.flush()
    os._exit(code)  # pyxrt objects can crash when Python tears them down
