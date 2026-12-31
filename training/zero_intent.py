"""Trains ZERO's intent classifier and writes zero-intent.zip.

Run on a GPU (free Google Colab is enough):
    python zero_intent.py data.tsv more.tsv test_lists.tsv ...

Rows are: request <TAB> expected_tool <TAB> argument. A file is a test list when
its name holds "test" or "agent_requests"; a sentence on one is never trained on.
"""

import json
import os
import random
import re
import sys
import zipfile

import torch
from transformers import AutoModelForSequenceClassification, AutoTokenizer

BASE = os.environ.get("ZERO_BASE", "BAAI/bge-small-en-v1.5")
EPOCHS = int(os.environ.get("ZERO_EPOCHS", "6"))
BATCH = 32
OUT = "intent"
# Below this certainty ZERO does nothing. Risky actions also ask "confirm".
CUT = 0.8
# Public sentences (CLINC150) about banking and travel, which ZERO cannot do.
# Its "out of scope" set is left out: it holds questions one might search for.
OUTSIDE = (
    "balance transfer pay_bill credit_score book_flight book_hotel car_rental "
    "insurance pto_balance direct_deposit oil_change_how application_status "
    "rollover_401k interest_rate"
).split()


LABELS = set(
    "volume_up volume_down volume_set volume_mute volume_unmute brightness_up "
    "brightness_down brightness_set media_play media_pause media_next "
    "media_previous power_shutdown power_reboot power_suspend lock workspace "
    "open_app open_url open_file web_search timer type_text none".split()
)


def plain(text):
    return " ".join(re.findall(r"[a-z0-9]+", text.lower()))


def action(tool, value):
    """What the classifier has to choose. Code reads everything else."""
    if tool == "volume":
        if value in ("mute", "unmute"):
            return "volume_" + value
        return "volume_" + {"+": "up", "-": "down"}.get(value[:1], "set")
    if tool == "brightness":
        return "brightness_" + {"+": "up", "-": "down"}.get(value[:1], "set")
    if tool in ("media", "power"):
        return f"{tool}_{value}"
    return tool


def read(path):
    rows = []
    with open(path, encoding="utf-8-sig") as file:
        for line in file:
            line = re.sub(r"\\$", "", line.rstrip("\r\n"))
            line = re.sub(r"\\([:.~_\-*()\[\]])", r"\1", line).replace("<TAB>", "\t")
            cells = [c.strip() for c in line.split("\t")]
            if len(cells) < 2 or cells[0] in ("request", ""):
                continue
            label = action(cells[1], cells[2] if len(cells) > 2 else "")
            if label in LABELS:
                rows.append((cells[0], label))
            else:
                print(f"skipped a row with an unknown action: {cells[0]} | {label}")
    return rows


def split(paths):
    tests, train, seen = {}, [], set()
    for path in paths:
        name = os.path.basename(path)
        if "test" in name or "agent_requests" in name:
            tests[name] = read(path)
            seen.update(plain(request) for request, _ in tests[name])
    for path in paths:
        if os.path.basename(path) not in tests:
            for request, label in read(path):
                if plain(request) not in seen:
                    seen.add(plain(request))
                    train.append((request, label))
    return train, tests


def outside(taken):
    """Extra "do nothing" sentences. The run goes on without them."""
    try:
        from datasets import load_dataset

        data = load_dataset("clinc/clinc_oos", "plus", split="train")
        names = data.features["intent"].names
        count, rows = {}, []
        for row in data:
            name = names[row["intent"]]
            key = plain(row["text"])
            if name in OUTSIDE and count.get(name, 0) < 25 and key not in taken:
                count[name] = count.get(name, 0) + 1
                rows.append((row["text"], "none"))
        return rows
    except Exception as error:  # no network, or the data set moved
        print(f"WARNING: no public 'none' sentences ({error})")
        return []


def vary(rows):
    out = []
    for request, label in rows:
        bare = request.rstrip(".?!")
        low = bare[:1].lower() + bare[1:]
        forms = {request, low, random.choice(["okay ", "um ", "so ", "hey zero "]) + low}
        out.extend((form, label) for form in sorted(forms))
    return out


def balance(rows):
    """Repeats rare actions until each is as common as the commonest command.
    Without this the model is never sure of an action that has few rows."""
    groups = {}
    for row in rows:
        groups.setdefault(row[1], []).append(row)
    most = max(len(g) for label, g in groups.items() if label != "none")
    out = []
    for group in groups.values():
        times = max(1, most // len(group))
        out.extend(group * times)
        if len(group) < most:
            out.extend(random.sample(group, most - len(group) * times))
    return out


def train_model(rows, device):
    labels = sorted({label for _, label in rows})
    tokenizer = AutoTokenizer.from_pretrained(BASE)
    model = AutoModelForSequenceClassification.from_pretrained(
        BASE, num_labels=len(labels), attn_implementation="eager"
    )
    model.float().to(device)
    rows = vary(balance(rows))
    optimizer = torch.optim.AdamW(model.parameters(), lr=5e-5, weight_decay=0.01)
    steps = EPOCHS * ((len(rows) + BATCH - 1) // BATCH)
    schedule = torch.optim.lr_scheduler.LinearLR(optimizer, 1.0, 0.1, total_iters=steps)
    for epoch in range(EPOCHS):
        model.train()
        random.shuffle(rows)
        for at in range(0, len(rows), BATCH):
            part = rows[at : at + BATCH]
            inputs = tokenizer(
                [r for r, _ in part], padding=True, truncation=True, max_length=64, return_tensors="pt"
            ).to(device)
            target = torch.tensor([labels.index(l) for _, l in part], device=device)
            # Smoothing keeps the model from being sure of everything.
            loss = torch.nn.functional.cross_entropy(model(**inputs).logits, target, label_smoothing=0.05)
            loss.backward()
            torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
            optimizer.step()
            schedule.step()
            optimizer.zero_grad()
        print(f"epoch {epoch + 1}/{EPOCHS} done")
    return model.cpu().eval(), tokenizer, labels


class Logits(torch.nn.Module):
    def __init__(self, model):
        super().__init__()
        self.model = model

    def forward(self, input_ids, attention_mask):
        return self.model(input_ids=input_ids, attention_mask=attention_mask).logits


def export(model, tokenizer, labels):
    """Writes the files ZERO reads: a small (8-bit) ONNX model and its lists."""
    from onnxruntime.quantization import QuantType, quantize_dynamic

    os.makedirs(OUT, exist_ok=True)
    sample = torch.ones((1, 8), dtype=torch.long)
    moving = {0: "batch", 1: "length"}
    torch.onnx.export(
        Logits(model),
        (sample, sample),
        "full.onnx",
        input_names=["input_ids", "attention_mask"],
        output_names=["logits"],
        dynamic_axes={"input_ids": moving, "attention_mask": moving, "logits": {0: "batch"}},
        opset_version=17,
        dynamo=False,
    )
    quantize_dynamic("full.onnx", f"{OUT}/intent.onnx", weight_type=QuantType.QInt8)
    os.remove("full.onnx")
    vocabulary = tokenizer.get_vocab()
    with open(f"{OUT}/vocab.txt", "w", encoding="utf-8") as file:
        file.write("\n".join(sorted(vocabulary, key=vocabulary.get)) + "\n")
    with open(f"{OUT}/intent.json", "w", encoding="utf-8") as file:
        json.dump({"labels": labels, "cut": CUT}, file)
    with zipfile.ZipFile("zero-intent.zip", "w", zipfile.ZIP_DEFLATED) as archive:
        for name in ("intent.onnx", "vocab.txt", "intent.json"):
            archive.write(f"{OUT}/{name}", name)


def check(tokenizer, labels, tests):
    """Scores the file that ZERO will load, on the action alone."""
    import numpy
    import onnxruntime

    session = onnxruntime.InferenceSession(f"{OUT}/intent.onnx", providers=["CPUExecutionProvider"])
    for test, rows in tests.items():
        right = wrong = 0
        for request, want in rows:
            ids = tokenizer(request, truncation=True, max_length=64)["input_ids"]
            inputs = {
                "input_ids": numpy.array([ids], dtype=numpy.int64),
                "attention_mask": numpy.ones((1, len(ids)), dtype=numpy.int64),
            }
            scores = session.run(None, inputs)[0][0]
            chance = numpy.exp(scores - scores.max())
            chance /= chance.sum()
            got = labels[int(chance.argmax())] if chance.max() >= CUT else "none"
            right += got == want
            wrong += got != want and got != "none"
        print(f"{test}: {right}/{len(rows)} actions right, {wrong} wrong")


def main(paths):
    random.seed(7)
    torch.manual_seed(7)
    train, tests = split(paths)
    if not train:
        sys.exit("no training rows")
    taken = {plain(r) for rows in [train, *tests.values()] for r, _ in rows}
    extra = outside(taken)
    print(f"{len(train)} training rows, {len(extra)} public 'none' sentences")
    device = "cuda" if torch.cuda.is_available() else "cpu"
    model, tokenizer, labels = train_model(train + extra, device)
    export(model, tokenizer, labels)
    check(tokenizer, labels, tests)
    size = os.path.getsize("zero-intent.zip") / 1e6
    print(f"Done: zero-intent.zip ({size:.0f} MB)")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    main(sys.argv[1:])
