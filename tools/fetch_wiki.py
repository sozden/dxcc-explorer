#!/usr/bin/env python3
"""Fetches short Wikipedia summaries (English + Turkish) for every DXCC entity.

    python tools/fetch_wiki.py resolve   # step 1: map entities to articles -> tools/wiki_titles.json
    python tools/fetch_wiki.py fetch     # step 2: download summaries      -> data/summaries.json

Then tools/fetch_extra.py fills the gaps (missing Turkish texts, flags).

Text from Wikipedia is CC BY-SA 4.0; every entry keeps its article URL so the
program can credit it. Wikidata labels are CC0.
"""
import json
import sys
import time
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
UA = "DXCC-Explorer-data-builder/0.1 (open-source amateur radio atlas)"

# cty.csv name -> English Wikipedia article, where the plain name is not right
OVERRIDES = json.loads((ROOT / "tools" / "wiki_overrides.json").read_text(encoding="utf-8")) \
    if (ROOT / "tools" / "wiki_overrides.json").exists() else {}


def get(url, params):
    q = url + "?" + urllib.parse.urlencode(params)
    for attempt in range(4):
        try:
            req = urllib.request.Request(q, headers={"User-Agent": UA})
            with urllib.request.urlopen(req, timeout=30) as r:
                return json.load(r)
        except Exception as e:  # noqa: BLE001
            if attempt == 3:
                raise
            # 429 = too many requests: back off properly
            time.sleep(15 if getattr(e, "code", 0) == 429 else 2 + attempt * 3)


def resolve():
    ents = json.loads((ROOT / "data" / "entities.json").read_text(encoding="utf-8"))
    out = {}
    names = [(str(e["adif"]), OVERRIDES.get(str(e["adif"]), e["name"])) for e in ents]
    for i in range(0, len(names), 40):
        chunk = names[i:i + 40]
        r = get("https://en.wikipedia.org/w/api.php", {
            "action": "query", "format": "json", "formatversion": 2, "redirects": 1,
            "prop": "pageprops", "ppprop": "wikibase_item|disambiguation",
            "titles": "|".join(t for _, t in chunk),
        })
        q = r["query"]
        norm = {n["from"]: n["to"] for n in q.get("normalized", [])}
        redir = {n["from"]: n["to"] for n in q.get("redirects", [])}
        pages = {p["title"]: p for p in q["pages"]}
        for adif, t in chunk:
            t2 = norm.get(t, t)
            t3 = redir.get(t2, t2)
            p = pages.get(t3, {})
            out[adif] = {
                "query": t, "title": t3,
                "missing": bool(p.get("missing")),
                "disambiguation": "disambiguation" in p.get("pageprops", {}),
                "qid": p.get("pageprops", {}).get("wikibase_item"),
            }
        time.sleep(2)
    (ROOT / "tools" / "wiki_titles.json").write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
    bad = {k: v for k, v in out.items() if v["missing"] or v["disambiguation"] or not v["qid"]}
    by = {str(e["adif"]): e for e in ents}
    for k, v in bad.items():
        print(k, by[k]["prefix"], "|", v["query"], "|", "MISSING" if v["missing"] else "DISAMBIG" if v["disambiguation"] else "NOQID")
    print(f"{len(out)} resolved, {len(bad)} need a look")


def fetch():
    titles = json.loads((ROOT / "tools" / "wiki_titles.json").read_text(encoding="utf-8"))
    # Wikidata: Turkish label + Turkish article title for every entity
    qids = [v["qid"] for v in titles.values() if v["qid"]]
    wd = {}
    for i in range(0, len(qids), 50):
        r = get("https://www.wikidata.org/w/api.php", {
            "action": "wbgetentities", "format": "json", "ids": "|".join(qids[i:i + 50]),
            "props": "labels|sitelinks", "languages": "en|tr", "sitefilter": "enwiki|trwiki",
        })
        wd.update(r["entities"])
        time.sleep(0.5)

    def summary(lang, title):
        t = urllib.parse.quote(title.replace(" ", "_"), safe="")
        url = f"https://{lang}.wikipedia.org/api/rest_v1/page/summary/{t}"
        req = urllib.request.Request(url, headers={"User-Agent": UA})
        for attempt in range(4):
            try:
                with urllib.request.urlopen(req, timeout=30) as r:
                    j = json.load(r)
                return {
                    "title": j.get("title", title),
                    "text": j.get("extract", "").strip(),
                    "url": j.get("content_urls", {}).get("desktop", {}).get("page", ""),
                }
            except urllib.error.HTTPError as e:
                if e.code == 404:
                    return None
                time.sleep(15 if e.code == 429 else 2 + attempt * 3)
            except Exception:  # noqa: BLE001
                time.sleep(2 + attempt * 3)
        return None

    out = {}
    for n, (adif, v) in enumerate(titles.items()):
        e = wd.get(v["qid"] or "", {})
        tr_title = e.get("sitelinks", {}).get("trwiki", {}).get("title")
        entry = {"qid": v["qid"], "names": {}, "articles": {}}
        tr_label = e.get("labels", {}).get("tr", {}).get("value")
        if tr_label:
            entry["names"]["tr"] = tr_label
        en = summary("en", v["title"])
        if en and en["text"]:
            entry["articles"]["en"] = en
        if tr_title:
            tr = summary("tr", tr_title)
            if tr and tr["text"]:
                entry["articles"]["tr"] = tr
        out[adif] = entry
        if n % 20 == 0:
            print(n, v["title"], "| tr:", tr_title)
        time.sleep(0.6)
    (ROOT / "data" / "summaries.json").write_text(json.dumps(out, ensure_ascii=False, indent=0), encoding="utf-8")
    print("en:", sum("en" in x["articles"] for x in out.values()),
          "tr:", sum("tr" in x["articles"] for x in out.values()),
          "name_tr:", sum("tr" in x["names"] for x in out.values()))


if __name__ == "__main__":
    {"resolve": resolve, "fetch": fetch}[sys.argv[1]]()
