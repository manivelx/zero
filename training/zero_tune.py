"""Fine-tunes Gemma 3 270M on ZERO's tools and writes a GGUF for llama-server.

Run on a GPU (free Google Colab is enough):
    python zero_tune.py data1.tsv data2.tsv ...

Rows are: request <TAB> expected_tool <TAB> argument
"""

import hashlib
import json
import os
import random
import re
import shutil
import subprocess
import sys

import torch
from transformers import AutoModelForCausalLM, AutoTokenizer

BASE = os.environ.get("ZERO_BASE", "unsloth/gemma-3-270m-it")
OUT = os.environ.get("ZERO_OUT", "zero-model")
GGUF = "zero-270m-q8.gguf"
EPOCHS = int(os.environ.get("ZERO_EPOCHS", "6"))
BATCH = 16

# Sentences of the two test lists, as hashes: a model trained on a test sentence
# would pass the test without having learned anything.
TESTS = set("""00da8a8c8846b3a2 0174ee080d5943a4 018bf103cb8ce8e1 04ac09d97c777de2 0b657583f4367409 0d6630caa4ef1b28 0fbab0994c1679dc 10240165f16b23a7 1055266cc967af5a 1081ab587758b81c 10d24710a55de021 12422cebeadd9736 1440f08c5063d126 149234a7d39dd666 177b7b637df1bb8a 1c5efa1639d27291 2138766a47cbdbaa 218eab296a928d30 2831df37e6012882 28ced833c81c71f7 292e5594b3dead5a 29ec72a70223fd05 343903ff5bd5f344 3630fac1ff2e586c 3714aa8d0f7565a0 37b35725d9e513f8 39322b1a757a5ab1 3bf2a6be76202f28 3ed578e4cfa0e527 47a7e794aaae2bac 4cd1f5869a54020e 545154d6ea0f724f 5461218c68bd5f9e 55417797d1b738e2 56530a3b235e068e 57ecaf19ce7e1488 59fdf1c694028929 5cc18acf81707ed9 5d77fad91d3b770c 5e0d7b642e1f4267 62fd1a63d7d691d6 634fe82da90783ce 65ad9fe4b68aa648 66f36e89161e85b1 67bdd593325e9c73 688953fb75b4f13a 6910130f5e6248fb 69c7cf0749f7a573 6c8cba6e7de6a327 6d925d7bafb9c68e 6dbfebe92e329fc0 6e73cdf0a63edcfd 6fd716185898f7e4 72492f78ae6ae047 7273828cb096257d 74e79b7263dd2583 753c21fa33e3e5d0 76e993f10f415279 785183384a1601d1 8053dd756cde5583 844a2b15845a76d3 8ac59570009c5e33 8af37ce7e8b314b9 8e3f63cc10b9036c 90acd3262d8b6a59 912c95da7b86daa9 91ab222ee3aecaae 94b4c213857018d9 96809bdc3166ddb1 97219f1be47d2942 9adbc7a08eae34d9 9d41fdb72039ff37 9eb7ed51cf3cc228 9ef3661b21e8f6fd a01ab6348f4d9372 a2d17ab27b2e1ebc a31bd1ad001a84ab a32aaab31665e191 a4aad499e99e677e a645ca6d1bf22089 a698d034f45bf3c0 a8a49305cddd6cab a9c79429ee4913be b88c44bce2d5896c b89781d682ed6fb0 b95de5c9de93ada2 b985320b4ffe15d1 b9cc66fb2bc3ae0b bab6c5a67c585898 bcd4b0a629d9e10c bed45b3f6d0cdc89 bf8508797d920301 bfaadf6eb7ced458 c03f79f2fe59e016 c2a51dd0a9182a75 c2b4cf4cfe354bc4 c50d5d4721503425 c840999d2819ad16 c86644a4bcb3f186 cc15006e9a32b7d1 cf4800344bf906d8 d0abee34fa18d1a9 d28a2de111e5dd4e d3f3367e295bb4ea d60578d272ee3cdd de94fd987974f185 e3993e47851a7423 e45dd864bd6f12f8 e64d743f228459ac eb01e8dec53b8382 eb591308624971c0 eb5c10fe18d97509 f03a068df4d66812 f1ed3beca74b922a f29730403c259ca3 fbd65dd08e3a5dde fd8d8778513cff1b fda59a5c1d01a584 fe72186bdac77e47 feefa82002257fc9""".split())

RELATIVE = r"[+-]?(100|[1-9]?[0-9])"
SHAPES = {
    "volume": rf"{RELATIVE}|mute|unmute",
    "brightness": RELATIVE,
    "media": r"play|pause|next|previous",
    "workspace": r"[1-9]|next|previous",
    "open_app": r".{1,40}",
    "lock": r"",
    "power": r"shutdown|reboot|suspend",
    "open_url": r"https://[a-z0-9.-]{3,60}(/[a-zA-Z0-9._/-]{0,60})?",
    "web_search": r".{1,120}",
    "open_file": r".{1,120}",
    "timer": r"[0-9]{1,3}[hms]([0-9]{1,2}[ms]){0,2}",
    "type_text": r".{1,400}",
    "none": r"",
}
# A label must not guess an app the speaker never named.
GENERIC = {
    "thunar": "file_manager", "dolphin": "file_manager", "nautilus": "file_manager",
    "galculator": "calculator", "gnome-calculator": "calculator",
    "gedit": "text_editor", "kitty": "terminal", "rhythmbox": "music_player",
    "gnome-control-center": "settings", "gnome-system-monitor": "system_monitor",
    "firefox": "browser", "chromium": "browser",
}


def plain(text):
    return " ".join(re.findall(r"[a-z0-9]+", text.lower()))


def unescape(line):
    """Removes the backslashes that copying from a chat window leaves behind."""
    line = re.sub(r"\\$", "", line.rstrip("\r\n"))
    return re.sub(r"\\([:.~_\-*()\[\]])", r"\1", line)


def read(paths):
    rows, seen, dropped = [], set(), {"bad": 0, "duplicate": 0, "test": 0}
    for path in paths:
        with open(path, encoding="utf-8-sig") as file:
            for line in file:
                cells = [c.strip() for c in unescape(line).replace("<TAB>", "\t").split("\t")]
                if len(cells) < 2 or cells[0] in ("request", ""):
                    continue
                request, tool = cells[0], cells[1]
                value = cells[2] if len(cells) > 2 else ""
                if tool == "open_app":
                    value = value.lower()
                    name = value.split("-")[-1]
                    if value in GENERIC and name not in plain(request):
                        value = GENERIC[value]
                if tool not in SHAPES or not re.fullmatch(SHAPES[tool], value):
                    dropped["bad"] += 1
                    continue
                key = plain(request)
                if hashlib.sha256(key.encode()).hexdigest()[:16] in TESTS:
                    dropped["test"] += 1
                elif key in seen:
                    dropped["duplicate"] += 1
                else:
                    seen.add(key)
                    rows.append((request, tool, value))
    print(f"{len(rows)} rows used; dropped: {dropped}")
    return rows


def vary(rows):
    """The same request as speech-to-text might write it."""
    out = []
    for request, tool, value in rows:
        bare = request.rstrip(".?!")
        low = bare[:1].lower() + bare[1:]
        forms = {request, bare + ".", "Hey zero, " + low, random.choice(["Okay, ", "Um, ", "So, "]) + low}
        out.extend((form, tool, value) for form in sorted(forms))
    return out


def answer(tool, value):
    return json.dumps({"tool": tool, "value": value}, separators=(",", ":"), ensure_ascii=False)


def encode(tokenizer, row):
    request, tool, value = row
    user = {"role": "user", "content": request}
    prompt = tokenizer.apply_chat_template([user], tokenize=False, add_generation_prompt=True)
    full = tokenizer.apply_chat_template(
        [user, {"role": "assistant", "content": answer(tool, value)}], tokenize=False
    )
    ids = lambda text: tokenizer(text, add_special_tokens=False)["input_ids"]
    start, all_ids = len(ids(prompt)), ids(full)
    return all_ids, [-100] * start + all_ids[start:]


def batches(tokenizer, rows, device):
    random.shuffle(rows)
    pad = tokenizer.pad_token_id or 0
    for at in range(0, len(rows), BATCH):
        encoded = [encode(tokenizer, row) for row in rows[at : at + BATCH]]
        width = max(len(ids) for ids, _ in encoded)
        fill = lambda seq, value: seq + [value] * (width - len(seq))
        yield {
            "input_ids": torch.tensor([fill(i, pad) for i, _ in encoded], device=device),
            "labels": torch.tensor([fill(l, -100) for _, l in encoded], device=device),
            "attention_mask": torch.tensor([fill([1] * len(i), 0) for i, _ in encoded], device=device),
        }


def check(model, tokenizer, rows, device):
    """Exact answers on rows the model was not trained on."""
    model.eval()
    right = acted = 0
    for request, tool, value in rows:
        prompt = tokenizer.apply_chat_template(
            [{"role": "user", "content": request}], tokenize=False, add_generation_prompt=True
        )
        inputs = tokenizer(prompt, add_special_tokens=False, return_tensors="pt").to(device)
        with torch.no_grad():
            output = model.generate(**inputs, max_new_tokens=60, do_sample=False)
        text = tokenizer.decode(output[0][inputs["input_ids"].shape[1] :], skip_special_tokens=True)
        right += text.strip() == answer(tool, value)
        acted += tool == "none" and '"tool":"none"' not in text
    nones = sum(tool == "none" for _, tool, _ in rows)
    print(f"Unseen rows exactly right: {right}/{len(rows)}; acted on a 'none' row: {acted}/{nones}")


def main(paths):
    random.seed(7)
    torch.manual_seed(7)
    rows = read(paths)
    if len(rows) < 1000:
        print(f"WARNING: only {len(rows)} rows. Collect about 1500 before trusting the result.")
    random.shuffle(rows)
    held = max(1, len(rows) // 10)
    unseen, train = rows[:held], vary(rows[held:])

    device = "cuda" if torch.cuda.is_available() else "cpu"
    if device == "cpu":
        print("WARNING: no GPU. In Colab: Runtime > Change runtime type > T4 GPU.")
    tokenizer = AutoTokenizer.from_pretrained(BASE)
    model = AutoModelForCausalLM.from_pretrained(BASE, attn_implementation="eager").float().to(device)

    optimizer = torch.optim.AdamW(model.parameters(), lr=5e-5)
    steps = EPOCHS * ((len(train) + BATCH - 1) // BATCH)
    schedule = torch.optim.lr_scheduler.LinearLR(optimizer, 1.0, 0.1, total_iters=steps)
    for epoch in range(EPOCHS):
        model.train()
        losses = []
        for batch in batches(tokenizer, train, device):
            loss = model(**batch, use_cache=False).loss
            loss.backward()
            torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
            optimizer.step()
            schedule.step()
            optimizer.zero_grad()
            losses.append(loss.item())
        print(f"epoch {epoch + 1}/{EPOCHS}: loss {sum(losses) / len(losses):.4f}")
    check(model, tokenizer, unseen, device)

    model.save_pretrained(OUT)
    tokenizer.save_pretrained(OUT)
    if os.environ.get("ZERO_SKIP_GGUF"):
        return
    convert()


def convert():
    """llama.cpp's own converter, with the original SentencePiece file."""
    from huggingface_hub import hf_hub_download

    shutil.copy(hf_hub_download(BASE, "tokenizer.model"), OUT)
    if not os.path.isdir("llama.cpp"):
        subprocess.run(["git", "clone", "--depth", "1", "https://github.com/ggml-org/llama.cpp"], check=True)
    subprocess.run([sys.executable, "-m", "pip", "install", "-q", "./llama.cpp/gguf-py", "sentencepiece", "protobuf"], check=True)
    subprocess.run([sys.executable, "llama.cpp/convert_hf_to_gguf.py", OUT, "--outfile", GGUF, "--outtype", "q8_0"], check=True)
    print(f"Done: {GGUF}")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    main(sys.argv[1:])
