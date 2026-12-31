"""An experiment: can a small intent classifier choose ZERO's action better?

It only measures. Nothing in ZERO uses it yet.

    python zero_classify.py data.tsv agent_requests.tsv set2.tsv set3.tsv

A file is a test list when its name holds "test" or "agent_requests"; every
other file is training data. A sentence on a test list is never trained on.
"""

import hashlib
import os
import random
import re
import sys

import torch
from transformers import AutoModelForSequenceClassification, AutoTokenizer

ENCODERS = os.environ.get(
    "ZERO_ENCODERS",
    "sentence-transformers/all-MiniLM-L6-v2,"
    "BAAI/bge-small-en-v1.5",
).split(",")
EPOCHS = int(os.environ.get("ZERO_EPOCHS", "6"))
BATCH = 32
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


def predict(model, tokenizer, labels, rows, device):
    model.eval()
    out = []
    for at in range(0, len(rows), BATCH):
        part = [request for request, _ in rows[at : at + BATCH]]
        inputs = tokenizer(part, padding=True, truncation=True, max_length=64, return_tensors="pt")
        with torch.no_grad():
            chance = model(**inputs.to(device)).logits.softmax(-1)
        best, index = chance.max(-1)
        out.extend((labels[i], float(p)) for i, p in zip(index.tolist(), best.tolist()))
    return out


def score(rows, guesses, cut):
    """Below the cut-off ZERO does nothing."""
    right = wrong = 0
    for (_, want), (got, chance) in zip(rows, guesses):
        if chance < cut:
            got = "none"
        right += got == want
        wrong += got != want and got != "none"
    return right, wrong


CUTS = [0.0, 0.5, 0.7, 0.8, 0.9, 0.95, 0.98, 0.99]


def pick_cut(rows, guesses):
    """The most right answers among the cut-offs with the fewest wrong actions
    (up to 1 in 100 counts as few). Chosen without looking at any test list."""
    results = [(cut, *score(rows, guesses, cut)) for cut in CUTS]
    limit = max(min(wrong for _, _, wrong in results), len(rows) // 100)
    return max((r for r in results if r[2] <= limit), key=lambda r: r[1])[0]


def run(name, note, train, held, tests, device):
    random.seed(7)
    torch.manual_seed(7)
    labels = sorted({label for _, label in train})
    tokenizer = AutoTokenizer.from_pretrained(name)
    model = AutoModelForSequenceClassification.from_pretrained(name, num_labels=len(labels))
    model.float().to(device)
    rows = vary(balance(train))
    optimizer = torch.optim.AdamW(model.parameters(), lr=5e-5, weight_decay=0.01)
    steps = EPOCHS * ((len(rows) + BATCH - 1) // BATCH)
    schedule = torch.optim.lr_scheduler.LinearLR(optimizer, 1.0, 0.1, total_iters=steps)
    for _ in range(EPOCHS):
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

    guesses = predict(model, tokenizer, labels, held, device)
    cut = pick_cut(held, guesses)
    size = sum(p.numel() for p in model.parameters()) / 1e6
    print(f"\n=== {name}, {note} ({size:.0f} million parameters), cut-off {cut}")
    right, wrong = score(held, guesses, cut)
    print(f"unseen training rows: {right}/{len(held)} right, {wrong} wrong actions")
    for test, items in tests.items():
        guesses = predict(model, tokenizer, labels, items, device)
        right, wrong = score(items, guesses, cut)
        print(f"{test}: {right}/{len(items)} right, {wrong} wrong actions")
        table = ", ".join("{}: {}/{}".format(c, *score(items, guesses, c)) for c in CUTS)
        print(f"  right/wrong at each cut-off: {table}")
        for (request, want), (got, chance) in zip(items, guesses):
            kept = got if chance >= cut else "none"
            if kept != want:
                print(f"    {request} | want {want} | guessed {got} ({chance:.2f})")


def main(paths):
    train, tests = split(paths)
    print(f"{len(train)} training rows; test lists: {', '.join(tests) or 'none'}")
    if not train:
        sys.exit("no training rows")
    random.seed(7)
    random.shuffle(train)
    held = train[: max(1, len(train) // 7)]
    taken = {plain(r) for rows in [train, *tests.values()] for r, _ in rows}
    extra = outside(taken)
    print(f"{len(extra)} public 'none' sentences")
    train = train[len(held) :]
    device = "cuda" if torch.cuda.is_available() else "cpu"
    for name in ENCODERS:
        run(name, "your rows only", train, held, tests, device)
        if extra:
            run(name, "with public sentences", train + extra, held, tests, device)


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    main(sys.argv[1:])
