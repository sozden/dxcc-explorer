#!/usr/bin/env python3
"""QO-100 DXCC list -> data/qo100.json

    python tools/fetch_qo100.py

Source: QO-100 Dx Club, https://qo100dx.club/dxcc-entities: the DXCC entities
inside the QO-100 footprint that count for the club's DXCC award, whether one of
them has been contacted through the satellite yet, and the first/last QSO date.
The program shows this list as its "QO-100 DXCC" map layer and credits the club.
"""
import html
import json
import re
import sys
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
UA = "DXCC-Explorer-data-builder/0.1 (open-source amateur radio atlas)"
URL = "https://qo100dx.club/dxcc-entities"

# club prefix -> ADIF entity number, where the name/prefix match is not obvious
OVERRIDES = {
    "SV/A": 180,    # Mount Athos
    "FT5/W": 41,    # Crozet
    "FT5/X": 131,   # Kerguelen
    "FT5Z": 10,     # Amsterdam & St Paul
    "FT/G": 99,     # Glorioso
    "FT/J": 124,    # Juan de Nova, Europa
    "FT/T": 276,    # Tromelin
    "3Y/B": 24,     # Bouvet
    "R1F": 61,      # Franz Josef Land
    "VP8G": 235,    # South Georgia
    "VP8O": 238,    # South Orkney
    "VP8S": 240,    # South Sandwich
    "UA0": 15,      # Asiatic Russia
    "UA2": 126,     # Kaliningrad
    "UA": 54,       # European Russia
    "4U1ITU": 117,  # ITU HQ
    "1A0": 246,     # Sov Mil Order of Malta
    "3B7": 4,       # Agalega & St Brandon
    "E4": 510,      # Palestine
    "Z6": 522,      # Kosovo
}


def norm(s):
    return re.sub(r"[^a-z0-9]", "", s.lower().replace("&", "and"))


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else None
    if path:
        page = Path(path).read_text(encoding="utf-8")
    else:
        req = urllib.request.Request(URL, headers={"User-Agent": UA})
        with urllib.request.urlopen(req, timeout=30) as r:
            page = r.read().decode("utf-8", "replace")
    body = page[page.find("<tbody"):page.find("</tbody>")]
    rows = []
    for tr in re.split(r"<tr[^>]*>", body)[1:]:  # the page leaves </tr> out
        cells = [html.unescape(re.sub(r"<[^>]+>", "", c)).strip() for c in re.findall(r"<td.*?</td>", tr, re.S)]
        if len(cells) >= 6:
            rows.append(cells[1:6])
    if len(rows) < 150:
        sys.exit(f"only {len(rows)} rows found, the page layout may have changed")

    ents = json.loads((ROOT / "data" / "entities.json").read_text(encoding="utf-8"))
    by_adif = {e["adif"]: e for e in ents}
    by_name = {norm(e["name"]): e["adif"] for e in ents}
    by_prefix = {e["prefix"]: e["adif"] for e in ents}
    by_any = {}
    for e in ents:
        for p in e["prefixes"]:
            if not p.startswith("="):
                by_any.setdefault(re.split(r"[(\[<{~]", p)[0], e["adif"])

    out, bad = [], []
    for prefix, name, contacted, first, last in rows:
        adif = OVERRIDES.get(prefix) or by_prefix.get(prefix) or by_name.get(norm(name)) or by_any.get(prefix)
        if not adif:
            bad.append((prefix, name))
            continue
        out.append({
            "adif": adif,
            "prefix": prefix,
            "name": name,
            "contacted": contacted.lower() == "yes",
            "first": first[:10],
            "last": last[:10],
        })
    if bad:
        sys.exit(f"no ADIF match for {bad}; add them to OVERRIDES")
    dup = {a for a in [o["adif"] for o in out] if [o["adif"] for o in out].count(a) > 1}
    if dup:
        sys.exit(f"two club entries map to the same entity: {sorted(dup)}")
    for o in out:  # print the matches so they can be checked by eye
        print(f'{o["prefix"]:7} {o["name"][:32]:32} -> {o["adif"]:3} {by_adif[o["adif"]]["name"]}')
    doc = {
        "source": URL,
        "fetched": time.strftime("%Y-%m-%d", time.gmtime()),
        "entities": out,
    }
    (ROOT / "data" / "qo100.json").write_text(json.dumps(doc, ensure_ascii=False, indent=0), encoding="utf-8")
    print(f'{len(out)} entities, {sum(o["contacted"] for o in out)} contacted')


if __name__ == "__main__":
    main()
