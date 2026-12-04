#!/usr/bin/env python3
"""Builds the compact data files used by DXCC Explorer.

Inputs (downloaded into a folder given as argv[1]):
  - ne_50m_admin_0_countries.geojson   Natural Earth, public domain
  - cty.csv                            AD1C country files (country-files.com)

Outputs (written to the folder given as argv[2], normally ../data):
  - entities.json   340 current DXCC entities
  - world.bin       country polygons, each tagged with a DXCC entity number

Usage:  python tools/build_data.py _dl data
"""
import csv
import json
import math
import struct
import sys
from pathlib import Path

SRC = Path(sys.argv[1])
OUT = Path(sys.argv[2])
OUT.mkdir(parents=True, exist_ok=True)

# ---------------------------------------------------------------- entities
entities = []
for row in csv.reader(open(SRC / "cty.csv", encoding="ascii", errors="replace")):
    if not row or row[0].startswith("*"):  # '*' = WAE-only, not DXCC
        continue
    pfx, name, adif, cont, cq, itu, lat, lon, tz, prefixes = row[:10]
    entities.append({
        "adif": int(adif),
        "prefix": pfx,
        "name": name,
        "continent": cont,
        "cq": int(cq),
        "itu": int(itu),
        "lat": float(lat),
        "lon": -float(lon),          # cty files use west-positive longitude
        "utc_offset": -float(tz),    # cty files use west-positive offsets too
        "prefixes": prefixes.rstrip(";").split(),
    })
assert len(entities) == 340, len(entities)
by_adif = {e["adif"]: e for e in entities}

# ---------------------------------------------------------------- feature -> DXCC candidates
M = {
 "ZWE":[452],"ZMB":[482],"YEM":[492],"VNM":[293],"VEN":[148],"VAT":[295],"VUT":[158],"UZB":[292],
 "URY":[144],"FSM":[173],"MHL":[168],"MNP":[166],"VIR":[285],"GUM":[103],"ASM":[9,515],"PRI":[202,43],
 "USA":[291,6,110,138,174],"SGS":[235,240],"IOT":[33],"SHN":[250,205,274],"PCN":[172,513],"AIA":[12],
 "FLK":[141],"CYM":[69],"BMU":[64],"VGB":[65],"TCA":[89],"MSR":[96],"JEY":[122],"GGY":[106],"IMN":[114],
 "GBR":[223,279,294,265],"ARE":[391],"UKR":[288],"UGA":[286],"TKM":[280],"TUR":[390],"TUN":[474],
 "TTO":[90],"TON":[160],"TGO":[483],"TLS":[511],"THA":[387],"TZA":[470],"TJK":[262],"TWN":[386,505],
 "SYR":[384],"CHE":[287],"SWE":[284],"SWZ":[468],"SUR":[140],"SDS":[521],"SDN":[466],"LKA":[315],
 "ESP":[281,21,29,32],"KOR":[137],"ZAF":[462,201],"SOM":[232],"SOL":[232],"SLB":[185,507],"SVK":[504],
 "SVN":[499],"SGP":[381],"SLE":[458],"SYC":[379],"SRB":[296],"SEN":[456],"SAU":[378],"STP":[219],
 "SMR":[278],"WSM":[190],"VCT":[98],"LCA":[97],"KNA":[249],"RWA":[454],"RUS":[54,15,126,61],"ROU":[275],
 "QAT":[376],"PRT":[272,256,149],"POL":[269],"PHL":[375],"PER":[136],"PRY":[132],"PNG":[163],"PAN":[88],
 "PLW":[22],"PAK":[372],"OMN":[370],"NOR":[266,259,118,24],"PRK":[344],"NGA":[450],"NER":[187],"NIC":[86],
 "NZL":[170,34,133,16,270],"NIU":[188],"COK":[191,234],"NLD":[263,519,520],"ABW":[91],"CUW":[517,520],
 "NPL":[369],"NRU":[157],"NAM":[464],"MOZ":[181],"MAR":[446],"SAH":[302],"MNE":[514],"MNG":[363],
 "MDA":[179],"MCO":[260],"MEX":[50,204],"MUS":[165,207,4],"MRT":[444],"MLT":[257],"MLI":[442],
 "MDV":[159],"MYS":[299,46],"MWI":[440],"MDG":[438],"MKD":[502],"LUX":[254],"LTU":[146],"LIE":[251],
 "LBY":[436],"LBR":[434],"LSO":[432],"LBN":[354],"LVA":[145],"LAO":[143],"KGZ":[135],"KWT":[348],
 "KOS":[522],"KIR":[301,31,48,490],"KEN":[430],"KAZ":[130],"JOR":[342],"JPN":[339,192,177],"JAM":[82],
 "ITA":[248,225],"ISR":[336],"PSX":[510],"IRL":[245],"IRQ":[333],"IRN":[330],"IDN":[327],
 "IND":[324,11,142],"ISL":[242],"HUN":[239],"HND":[80],"HTI":[78],"GUY":[129],"GNB":[109],"GIN":[107],
 "GTM":[76],"GRD":[77],"GRC":[236,45,40,180],"GHA":[424],"DEU":[230],"GEO":[75],"GMB":[422],"GAB":[420],
 "FRA":[227,214,63,79,84,453,169],"SPM":[277],"WLF":[298],"MAF":[213],"BLM":[516],"PYF":[175,508,509],
 "NCL":[162,512],"ATF":[41,131,10,124,99,276],"ALD":[5],"FIN":[224],"FJI":[176,460],"ETH":[53],
 "EST":[52],"ERI":[51],"GNQ":[49,195],"SLV":[74],"EGY":[478],"ECU":[120,71],"DOM":[72],"DMA":[95],
 "DJI":[382],"GRL":[237],"FRO":[222],"DNK":[221],"CZE":[503],"CYN":[215],"CYP":[215],"CUB":[70,105],
 "HRV":[497],"CIV":[428],"CRI":[308,37],"COD":[414],"COG":[412],"COM":[411],"COL":[116,216,161],
 "CHN":[318],"MAC":[152],"HKG":[321],"CHL":[112,47,125,217],"TCD":[410],"CAF":[408],"CPV":[409],
 "CAN":[1,211,252],"CMR":[406],"KHM":[312],"MMR":[309],"BDI":[404],"BFA":[480],"BGR":[212],"BRN":[345],
 "BRA":[108,56,253,273],"BWA":[402],"BIH":[501],"BOL":[104],"BTN":[306],"BEN":[416],"BLZ":[66],
 "BEL":[209],"BLR":[27],"BRB":[62],"BGD":[305],"BHR":[304],"BHS":[60],"AZE":[18],"AUT":[206],
 "AUS":[150,147,153,171,303],"IOA":[35,38],"HMD":[111],"NFK":[189],"ARM":[14],"ARG":[100],"ATG":[94],
 "AGO":[401],"AND":[203],"DZA":[400],"ALB":[7],"AFG":[3],"KAS":[324],"ATA":[13,199,241,238],
 "SXM":[518],"TUV":[282],
}
for a3, ids in M.items():
    for i in ids:
        assert i in by_adif, (a3, i)

# Mainland polygons that two DXCC entities share are cut along a meridian.
# (feature, lon) -> west part gets 'west', east part gets 'east'
SPLITS = {"RUS": (60.0, 54, 15)}


def centroid(ring):
    xs = [p[0] for p in ring]; ys = [p[1] for p in ring]
    return sum(xs) / len(xs), sum(ys) / len(ys)


def gdist(lon1, lat1, lon2, lat2):
    r = math.radians
    h = (math.sin(r(lat2 - lat1) / 2) ** 2 +
         math.cos(r(lat1)) * math.cos(r(lat2)) * math.sin(r(lon2 - lon1) / 2) ** 2)
    return 2 * math.asin(min(1.0, math.sqrt(h)))


def simplify(ring, tol):
    """Douglas-Peucker on a closed ring (keeps at least 4 points)."""
    if len(ring) < 8:
        return ring
    pts = ring
    keep = [False] * len(pts)
    keep[0] = keep[-1] = True
    stack = [(0, len(pts) - 1)]
    while stack:
        a, b = stack.pop()
        ax, ay = pts[a]; bx, by = pts[b]
        dx, dy = bx - ax, by - ay
        L = math.hypot(dx, dy) or 1e-12
        best, bi = -1.0, -1
        for i in range(a + 1, b):
            px, py = pts[i]
            d = abs(dy * px - dx * py + bx * ay - by * ax) / L if L > 1e-12 else math.hypot(px - ax, py - ay)
            if d > best:
                best, bi = d, i
        if bi >= 0 and best > tol:
            keep[bi] = True
            stack += [(a, bi), (bi, b)]
    out = [p for p, k in zip(pts, keep) if k]
    return out if len(out) >= 4 else ring


def clip(ring, lon, keep_west):
    """Sutherland-Hodgman against a meridian."""
    inside = (lambda p: p[0] <= lon) if keep_west else (lambda p: p[0] >= lon)
    out = []
    n = len(ring)
    for i in range(n):
        cur, prev = ring[i], ring[i - 1]
        if inside(cur):
            if not inside(prev):
                t = (lon - prev[0]) / (cur[0] - prev[0])
                out.append((lon, prev[1] + t * (cur[1] - prev[1])))
            out.append(cur)
        elif inside(prev):
            t = (lon - prev[0]) / (cur[0] - prev[0])
            out.append((lon, prev[1] + t * (cur[1] - prev[1])))
    return out


geo = json.load(open(SRC / "ne_50m_admin_0_countries.geojson", encoding="utf-8"))
polys = []   # (dxcc or 0, [rings], area)
unmapped = set()
for f in geo["features"]:
    a3 = f["properties"]["ADM0_A3"]
    cands = M.get(a3, [])
    if not cands:
        unmapped.add((a3, f["properties"]["NAME"]))
    g = f["geometry"]
    parts = g["coordinates"] if g["type"] == "MultiPolygon" else [g["coordinates"]]
    for part in parts:
        rings = [[(round(x, 3), round(y, 3)) for x, y in r[:-1]] for r in part]
        rings = [simplify(r, 0.03) for r in rings]
        pieces = []
        if a3 in SPLITS:
            lon, west, east = SPLITS[a3]
            outer = rings[0]
            xs = [p[0] for p in outer]
            if min(xs) < lon < max(xs):
                w = clip(outer, lon, True); e = clip(outer, lon, False)
                if len(w) >= 3: pieces.append(([w], west))
                if len(e) >= 3: pieces.append(([e], east))
            else:
                pieces.append((rings, west if max(xs) <= lon else east))
        else:
            cx, cy = centroid(rings[0])
            best = None
            for c in cands:
                e = by_adif[c]
                d = gdist(cx, cy, e["lon"], e["lat"])
                if best is None or d < best[0]:
                    best = (d, c)
            pieces.append((rings, best[1] if best else 0))
        for rr, dx in pieces:
            xs = [p[0] for p in rr[0]]; ys = [p[1] for p in rr[0]]
            area = (max(xs) - min(xs)) * (max(ys) - min(ys))
            polys.append((dx, rr, area))

# draw big ones first so enclaves (Lesotho, San Marino ...) stay visible
polys.sort(key=lambda p: -p[2])

with open(OUT / "world.bin", "wb") as fo:
    fo.write(b"DXW1")
    fo.write(struct.pack("<I", len(polys)))
    for dx, rings, _ in polys:
        fo.write(struct.pack("<HH", dx, len(rings)))
        for r in rings:
            fo.write(struct.pack("<I", len(r)))
            fo.write(b"".join(struct.pack("<ff", x, y) for x, y in r))

json.dump(entities, open(OUT / "entities.json", "w", encoding="utf-8"), ensure_ascii=False, indent=0)

covered = {p[0] for p in polys if p[0]}
print(f"entities: {len(entities)}  polygons: {len(polys)}  "
      f"vertices: {sum(len(r) for _, rs, _ in polys for r in rs)}  "
      f"entities with an area: {len(covered)}")
if unmapped:
    print("features without a DXCC:", sorted(unmapped))
