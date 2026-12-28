import json
from pathlib import Path

import er115
import rn1162
import tx1, tx2, tx3, tx4, tx5

listing_dir = Path(__file__).resolve().parent.parent
texts = {**tx1.T, **tx2.T, **tx3.T, **tx4.T, **tx5.T}
privacy = {**er115.ER, **tx5.ER}
if len(texts) != 49 or texts.keys() != rn1162.RN.keys() or texts.keys() != privacy.keys():
    raise ValueError("The descriptions, privacy text and release notes must cover all 49 non-English listings.")


def bullets(lines):
    return "\n".join("- " + line for line in lines)


out = {}
for code, text in texts.items():
    parts = [text["p1"], text["p2"], text["head"] + "\n" + bullets(text["b"])]
    if text.get("note"):
        parts.append(text["note"])
    parts.append(text["p3"] + " " + privacy[code])
    description = "\n\n".join(parts)
    lines = rn1162.RN[code].copy()
    if text.get("rnote"):
        lines.append(text["rnote"])
    notes = bullets(lines)
    features = text["f"]
    if len(text["b"]) != 8 or len(features) != 10 or len(rn1162.RN[code]) != len(rn1162.EN):
        raise ValueError(f"{code}: incomplete listing")
    if len(notes) > 1500 or len(description) > 10000 or any(len(f) > 200 for f in features):
        raise ValueError(f"{code}: Store text limit exceeded")
    out[code] = {"title": "hotcpu", "description": description, "releaseNotes": notes, "features": features}

guide = (listing_dir.parent / "STORE_SUBMISSION.md").read_text(encoding="utf-8")
for code, notes in [("en", bullets(rn1162.EN)), ("tr", out["tr"]["releaseNotes"])]:
    if len(notes) > 1500 or notes not in guide:
        raise ValueError(f"{code}: check the release notes in STORE_SUBMISSION.md")
(listing_dir / "store-listings.json").write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
print(f"Validated {len(out) + 1} languages.")
