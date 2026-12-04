#!/usr/bin/env python3
"""Fills the gaps left by fetch_wiki.py.

    python tools/fetch_extra.py fill    # retry missing Turkish summaries, then apply
                                        # tools/translations_tr.json for the rest
    python tools/fetch_extra.py flags   # flags: Wikidata P41 -> Wikimedia Commons PNG
                                        # -> data/flags.bin + data/flags.json

Translations in tools/translations_tr.json are made from the English Wikipedia
summary (CC BY-SA 4.0) and stay under that licence; the program marks them as
translated and links the English article.

Flags come from Wikimedia Commons (most are public domain); data/flags.json keeps
the file name and licence of every flag for the credits.
"""
import hashlib
import json
import struct
import sys
import time
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
UA = "DXCC-Explorer-data-builder/0.1 (open-source amateur radio atlas)"
FLAG_HEIGHT = 64  # px, PNG rendition from Commons
SUMMARIES = ROOT / "data" / "summaries.json"


def http(url, params=None, raw=False):
    q = url + ("?" + urllib.parse.urlencode(params) if params else "")
    for attempt in range(5):
        try:
            req = urllib.request.Request(q, headers={"User-Agent": UA})
            with urllib.request.urlopen(req, timeout=30) as r:
                return r.read() if raw else json.load(r)
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return None
            if attempt == 4:
                raise
            time.sleep(20 if e.code == 429 else 3 + attempt * 3)
        except Exception:  # noqa: BLE001
            if attempt == 4:
                raise
            time.sleep(3 + attempt * 3)


def wikidata(qids, props):
    out = {}
    for i in range(0, len(qids), 50):
        r = http("https://www.wikidata.org/w/api.php", {
            "action": "wbgetentities", "format": "json", "ids": "|".join(qids[i:i + 50]),
            "props": props, "sitefilter": "trwiki",
        })
        out.update(r["entities"])
        time.sleep(1)
    return out


def summary(lang, title):
    t = urllib.parse.quote(title.replace(" ", "_"), safe="")
    j = http(f"https://{lang}.wikipedia.org/api/rest_v1/page/summary/{t}")
    if not j or not j.get("extract", "").strip():
        return None
    return {
        "title": j.get("title", title),
        "text": j["extract"].strip(),
        "url": j.get("content_urls", {}).get("desktop", {}).get("page", ""),
    }


def fill():
    data = json.loads(SUMMARIES.read_text(encoding="utf-8"))
    missing = [k for k, v in data.items() if "tr" not in v["articles"] or v["articles"]["tr"].get("translated")]
    wd = wikidata([data[k]["qid"] for k in missing if data[k]["qid"]], "sitelinks")
    for k in missing:
        title = wd.get(data[k]["qid"] or "", {}).get("sitelinks", {}).get("trwiki", {}).get("title")
        if not title:
            continue
        time.sleep(3)
        s = summary("tr", title)
        print(k, title, "->", "ok" if s else "empty")
        if s:
            data[k]["articles"]["tr"] = s
    tr_file = ROOT / "tools" / "translations_tr.json"
    translations = json.loads(tr_file.read_text(encoding="utf-8")) if tr_file.exists() else {}
    for k, t in translations.items():
        if "tr" in data[k]["articles"] and not data[k]["articles"]["tr"].get("translated"):
            continue  # a real Turkish article exists now
        en = data[k]["articles"]["en"]
        data[k]["names"]["tr"] = t["title"]  # Wikidata has none or a poor one for these
        data[k]["articles"]["tr"] = {
            "title": t["title"],
            "text": t["text"],
            "url": en["url"],
            "translated": True,
        }
    SUMMARIES.write_text(json.dumps(data, ensure_ascii=False, indent=0), encoding="utf-8")
    left = [k for k, v in data.items() if "tr" not in v["articles"]]
    print("still without Turkish text:", left)


def best_claim(claims):
    """Current value of a Wikidata statement: preferred rank, else normal without end date."""
    pref = [c for c in claims if c.get("rank") == "preferred"]
    norm = [c for c in claims if c.get("rank") == "normal" and "P582" not in c.get("qualifiers", {})]
    for c in pref + norm:
        v = c.get("mainsnak", {}).get("datavalue", {}).get("value")
        if v:
            return v
    return None


def flags():
    data = json.loads(SUMMARIES.read_text(encoding="utf-8"))
    ov_file = ROOT / "tools" / "flag_overrides.json"
    overrides = json.loads(ov_file.read_text(encoding="utf-8")) if ov_file.exists() else {}
    overrides.pop("_comment", None)
    wd = wikidata(sorted({v["qid"] for v in data.values() if v["qid"]}), "claims")
    files, source = {}, {}
    parents = {}
    for k, v in data.items():
        if k in overrides:
            if overrides[k]:
                files[k], source[k] = overrides[k], "override"
            continue
        claims = wd.get(v["qid"] or "", {}).get("claims", {})
        f = best_claim(claims.get("P41", []))
        if f:
            files[k], source[k] = f, "own"
            continue
        # a territory without its own flag flies its country's flag
        countries = [c["mainsnak"]["datavalue"]["value"]["id"] for c in claims.get("P17", [])
                     if c.get("rank") != "deprecated" and "datavalue" in c.get("mainsnak", {})]
        if len(set(countries)) == 1 and countries[0] != v["qid"]:
            parents[k] = countries[0]
    pw = wikidata(sorted(set(parents.values())), "claims")
    for k, q in parents.items():
        f = best_claim(pw.get(q, {}).get("claims", {}).get("P41", []))
        if f:
            files[k], source[k] = f, "country"
    # Commons: PNG rendition + licence
    info = {}
    names = sorted(set(files.values()))
    for i in range(0, len(names), 40):
        r = http("https://commons.wikimedia.org/w/api.php", {
            "action": "query", "format": "json", "formatversion": 2, "prop": "imageinfo",
            "iiprop": "url|extmetadata", "iiurlheight": FLAG_HEIGHT,
            "iiextmetadatafilter": "LicenseShortName",
            "titles": "|".join("File:" + n for n in names[i:i + 40]),
        })
        norm = {n["to"]: n["from"] for n in r["query"].get("normalized", [])}
        for p in r["query"]["pages"]:
            ii = (p.get("imageinfo") or [{}])[0]
            name = norm.get(p["title"], p["title"]).removeprefix("File:")
            info[name] = {
                "thumb": ii.get("thumburl"),
                "page": ii.get("descriptionurl"),
                "license": ii.get("extmetadata", {}).get("LicenseShortName", {}).get("value", ""),
            }
        time.sleep(1)
    cache = ROOT / "_dl" / "flags"
    cache.mkdir(parents=True, exist_ok=True)
    meta, blobs = {}, []
    for k in sorted(files, key=int):
        f = files[k]
        i = info.get(f, {})
        if not i.get("thumb"):
            print("no rendition:", k, f)
            continue
        png = cache / (hashlib.sha1(f.encode()).hexdigest()[:16] + ".png")
        if not png.exists():
            b = http(i["thumb"], raw=True)
            if not b:
                print("download failed:", k, f)
                continue
            png.write_bytes(b)
            time.sleep(0.5)
        b = png.read_bytes()
        if b[:8] != b"\x89PNG\r\n\x1a\n":
            print("not a PNG:", k, f)
            continue
        blobs.append((int(k), b))
        meta[k] = {"file": f, "page": i["page"], "license": i["license"], "source": source[k]}
    with open(ROOT / "data" / "flags.bin", "wb") as out:
        out.write(b"FLG1" + struct.pack("<I", len(blobs)))
        for adif, b in blobs:
            out.write(struct.pack("<HI", adif, len(b)) + b)
    (ROOT / "data" / "flags.json").write_text(json.dumps(meta, ensure_ascii=False, indent=0), encoding="utf-8")
    ents = {str(e["adif"]): e for e in json.loads((ROOT / "data" / "entities.json").read_text(encoding="utf-8"))}
    print(f"{len(blobs)} flags, {sum(len(b) for _, b in blobs) // 1024} KiB")
    print("own:", sum(m["source"] == "own" for m in meta.values()),
          "country:", sum(m["source"] == "country" for m in meta.values()),
          "override:", sum(m["source"] == "override" for m in meta.values()))
    for k in sorted(set(data) - set(meta), key=int):
        print("no flag:", k, ents[k]["prefix"], ents[k]["name"])
    for k, m in sorted(meta.items(), key=lambda x: int(x[0])):
        if m["source"] == "country":
            print("country flag:", k, ents[k]["prefix"], ents[k]["name"], "->", m["file"])
    lic = {}
    for m in meta.values():
        lic[m["license"]] = lic.get(m["license"], 0) + 1
    print("licences:", lic)


if __name__ == "__main__":
    {"fill": fill, "flags": flags}[sys.argv[1]]()
