#!/usr/bin/env python3
"""Build production/owasp-guidance.json from pinned OWASP and MITRE sources.

The station cites OWASP guidance on its vulnerability pages from a reviewed,
versioned snapshot, not from a runtime feed (docs/08 "OWASP guidance"). This
script is the only writer of that snapshot. Inputs:

  tools/owasp-guidance/sources.json   pinned source identities: repository,
                                      commit, file SHA-256, CWE content
                                      version, the KEV catalog and CVE sample
  tools/owasp-guidance/reviewed.json  hand-written and hand-checked: project
                                      names and attribution, the guidance
                                      library with our action sentences, the
                                      CWE map, explicit gaps, categories
  tools/owasp-guidance/cve-sample.txt the CVE ids of the evidence sample

Commands (run from the repository root, always with -I):

  python3 -I tools/owasp-guidance.py build --cache DIR [--check]
      Fetch every pinned input into DIR (reused on later runs), verify the
      pins, and write the snapshot. --check writes nothing and fails if the
      committed snapshot differs from a fresh build.
  python3 -I tools/owasp-guidance.py pin --cache DIR
      Record the sha256 of every file reviewed.json cites, at the commits in
      sources.json. Run after moving a commit pin; review the diff.
  python3 -I tools/owasp-guidance.py propose --cache DIR --out FILE
      For every evidence CWE, write what the pinned Top 10 2025 lists, the
      CWE hierarchy and OpenCRE suggest, next to the current review. OpenCRE
      is not pinned, so its answers only inform the reviewer; build never
      reads them.
  python3 -I tools/owasp-guidance.py coverage --cache DIR [--db FILE] [--examples N]
      Print coverage of the evidence CWEs. With --db, also check that every
      KEV and CVE record in a newsroom database is in the pinned evidence,
      and print N example vulnerability-page action lines from its KEV rows.

Fetched files are data: they are parsed as JSON or scanned as text, never
executed. Keep DIR outside the repository.
"""
import argparse
import hashlib
import json
import pathlib
import re
import sqlite3
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
INPUTS = ROOT / "tools/owasp-guidance"
OUTPUT = ROOT / "production/owasp-guidance.json"
USER_AGENT = "Mozilla/5.0 (compatible; guidance-snapshot-builder)"
MAX_BYTES = 16 * 1024 * 1024
CWE_ID = re.compile(r"^CWE-[0-9]+$")
HEX40 = re.compile(r"^[0-9a-f]{40}$")
AUDIENCES = {
    "consumer",
    "enterprise",
    "developer",
    "critical_infrastructure",
    "internet_infrastructure",
    "emerging_technology",
}
CWE_BATCH = 40


class BuildError(Exception):
    pass


def fetch(url, cache):
    """GET url once; later calls read the copy in the cache directory."""
    key = hashlib.sha256(url.encode()).hexdigest()
    path = cache / key
    if path.exists():
        return path.read_bytes()
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    for attempt in range(3):
        try:
            with urllib.request.urlopen(request, timeout=60) as response:
                body = response.read(MAX_BYTES + 1)
            break
        except urllib.error.HTTPError as err:
            if err.code < 500 or attempt == 2:
                raise BuildError(f"{url}: HTTP {err.code}") from err
        except urllib.error.URLError as err:
            if attempt == 2:
                raise BuildError(f"{url}: {err.reason}") from err
        time.sleep(2 * (attempt + 1))
    if len(body) > MAX_BYTES:
        raise BuildError(f"{url}: larger than {MAX_BYTES} bytes")
    path.write_bytes(body)
    return body


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def raw_url(repository, commit, path):
    return "https://raw.githubusercontent.com/{}/{}/{}".format(
        repository, commit, urllib.parse.quote(path)
    )


def pinned_file(repository, commit, path, expected, cache):
    data = fetch(raw_url(repository, commit, path), cache)
    actual = sha256(data)
    if expected is not None and actual != expected:
        raise BuildError(f"{repository}@{commit}:{path}: sha256 {actual}, pinned {expected}")
    return data, actual


def load_inputs():
    sources = json.loads((INPUTS / "sources.json").read_text())
    reviewed = json.loads((INPUTS / "reviewed.json").read_text())
    sample = [
        line.strip()
        for line in (INPUTS / "cve-sample.txt").read_text().splitlines()
        if line.strip() and not line.startswith("#")
    ]
    return sources, reviewed, sample


# Evidence ------------------------------------------------------------------


def kev_catalog(sources, cache):
    pin = sources["evidence"]["kev"]
    data, _ = pinned_file(pin["repository"], pin["commit"], pin["path"], pin["sha256"], cache)
    catalog = json.loads(data)
    if catalog.get("catalogVersion") != pin["catalog_version"]:
        raise BuildError(f"KEV catalogVersion {catalog.get('catalogVersion')}, pinned {pin['catalog_version']}")
    return {v["cveID"]: sorted(set(v.get("cwes") or [])) for v in catalog["vulnerabilities"]}


def cve_record_cwes(record):
    found = set()
    containers = record.get("containers", {})
    for container in [containers.get("cna", {})] + containers.get("adp", []):
        for problem in container.get("problemTypes", []):
            for description in problem.get("descriptions", []):
                if description.get("cweId"):
                    found.add(description["cweId"])
    return sorted(found)


def cve_sample(sources, sample, cache):
    pin = sources["evidence"]["cve_sample"]
    lines, out = [], {}
    for cve in sorted(sample):
        _, year, number = cve.split("-")
        path = "cves/{}/{}xxx/{}.json".format(year, int(number) // 1000, cve)
        data, digest = pinned_file(pin["repository"], pin["commit"], path, None, cache)
        lines.append(f"{cve} {digest}")
        out[cve] = cve_record_cwes(json.loads(data))
    combined = sha256("\n".join(lines).encode())
    if combined != pin["sha256"]:
        raise BuildError(f"CVE sample digest {combined}, pinned {pin['sha256']}")
    return out


def cwe_api(sources, path, cache):
    return json.loads(fetch(sources["evidence"]["cwe"]["api"] + path, cache))


def cwe_details(sources, ids, cache):
    """Name, entry type and ChildOf parents (research view 1000) per CWE."""
    pin = sources["evidence"]["cwe"]
    version = cwe_api(sources, "/cwe/version", cache)
    if version.get("ContentVersion") != pin["content_version"]:
        raise BuildError(f"CWE content {version.get('ContentVersion')}, pinned {pin['content_version']}")
    numbers = sorted({i.split("-")[1] for i in ids}, key=int)
    kinds = {}
    for start in range(0, len(numbers), CWE_BATCH):
        batch = numbers[start : start + CWE_BATCH]
        for item in cwe_api(sources, "/cwe/" + ",".join(batch), cache):
            kinds[item["ID"]] = item["Type"]
    out = {}
    weaknesses = [n for n in numbers if kinds.get(n, "").endswith("weakness")]
    categories = [n for n in numbers if kinds.get(n) == "category"]
    for start in range(0, len(weaknesses), CWE_BATCH):
        batch = weaknesses[start : start + CWE_BATCH]
        for w in cwe_api(sources, "/cwe/weakness/" + ",".join(batch), cache)["Weaknesses"]:
            parents = [
                "CWE-" + r["CweID"]
                for r in w.get("RelatedWeaknesses", [])
                if r.get("Nature") == "ChildOf" and r.get("ViewID") == "1000"
            ]
            out["CWE-" + w["ID"]] = {"name": w["Name"], "type": "weakness", "status": w.get("Status"), "parents": parents}
    for start in range(0, len(categories), CWE_BATCH):
        batch = categories[start : start + CWE_BATCH]
        for c in cwe_api(sources, "/cwe/category/" + ",".join(batch), cache)["Categories"]:
            out["CWE-" + c["ID"]] = {"name": c["Name"], "type": "category", "status": c.get("Status"), "parents": []}
    missing = sorted(set(ids) - set(out), key=lambda i: int(i.split("-")[1]))
    if missing:
        raise BuildError(f"CWE content {pin['content_version']} has no weakness or category entry for {missing}")
    return out


def top25(sources, cache):
    pin = sources["evidence"]["cwe"]
    view = cwe_api(sources, "/cwe/view/" + pin["top25_view"], cache)["Views"][0]
    members = ["CWE-" + m["CweID"] for m in view.get("Members", [])]
    if members != pin["top25"]:
        raise BuildError(f"CWE view {pin['top25_view']} lists {members}, pinned {pin['top25']}")
    return members


def evidence(sources, sample, cache):
    kev = kev_catalog(sources, cache)
    cves = cve_sample(sources, sample, cache)
    kev_cwes = sorted({c for cw in kev.values() for c in cw}, key=lambda i: int(i.split("-")[1]))
    cve_cwes = sorted({c for cw in cves.values() for c in cw}, key=lambda i: int(i.split("-")[1]))
    return kev, cves, kev_cwes, cve_cwes, top25(sources, cache)


# OWASP Top 10 2025 --------------------------------------------------------


def top10_mapped(sources, reviewed, cache):
    """CWE -> guidance id of the Top 10 2025 category that lists it."""
    project = sources["projects"]["top10"]
    out = {}
    for gid, entry in reviewed["guidance"].items():
        if entry["project"] != "top10":
            continue
        data, _ = pinned_file(project["repository"], project["commit"], entry["path"], project["files"][entry["path"]], cache)
        text = data.decode()
        if "## List of Mapped CWEs" not in text:
            raise BuildError(f"{entry['path']}: no 'List of Mapped CWEs' section")
        section = re.split(r"\n## ", text.split("## List of Mapped CWEs", 1)[1])[0]
        for number in re.findall(r"CWE-([0-9]+)", section):
            out.setdefault("CWE-" + number, gid)
    return out


# Build --------------------------------------------------------------------


def https_owasp(url):
    parts = urllib.parse.urlsplit(url)
    host = parts.hostname or ""
    if parts.scheme != "https" or parts.query or parts.fragment or parts.username:
        return False
    if host == "owasp.org" or host.endswith(".owasp.org"):
        return True
    return host == "github.com" and parts.path.startswith("/OWASP/")


def check_action(gid, action):
    if not action.endswith(".") or len(action) > 160 or ". " in action or not action[0].isupper():
        raise BuildError(f"{gid}: action must be one sentence of at most 160 characters")


def build_entries(sources, reviewed, cache):
    entries = {}
    for gid, entry in sorted(reviewed["guidance"].items()):
        project = sources["projects"].get(entry["project"])
        if project is None or entry["project"] not in reviewed["projects"]:
            raise BuildError(f"{gid}: unknown project {entry['project']}")
        if entry["audience"] not in AUDIENCES:
            raise BuildError(f"{gid}: unknown audience {entry['audience']}")
        if not https_owasp(entry["url"]):
            raise BuildError(f"{gid}: {entry['url']} is not an https owasp.org or github.com/OWASP URL")
        check_action(gid, entry["action"])
        expected = project["files"].get(entry["path"])
        if expected is None:
            raise BuildError(f"{gid}: {entry['path']} has no pinned sha256 in sources.json")
        _, digest = pinned_file(project["repository"], project["commit"], entry["path"], expected, cache)
        entries[gid] = {
            "project": entry["project"],
            "title": entry["title"],
            "url": entry["url"],
            "action": entry["action"],
            "audience": entry["audience"],
            "source_sha256": digest,
        }
    return entries


ANCESTOR_DEPTH = 4


def ancestors(cwe, details):
    seen, frontier = [], [cwe]
    for _ in range(ANCESTOR_DEPTH):
        frontier = [p for c in frontier for p in details.get(c, {}).get("parents", []) if p not in seen]
        seen.extend(frontier)
    return seen


def lineage_details(sources, ids, cache):
    """cwe_details for ids and their ChildOf ancestors, ANCESTOR_DEPTH levels up."""
    details, wanted = {}, set(ids)
    for _ in range(ANCESTOR_DEPTH + 1):
        if not wanted:
            break
        details.update(cwe_details(sources, sorted(wanted), cache))
        wanted = {p for d in details.values() for p in d["parents"]} - set(details)
    return details


def build(sources, reviewed, sample, cache):
    kev, _, kev_cwes, cve_cwes, top = evidence(sources, sample, cache)
    required = sorted(set(kev_cwes) | set(cve_cwes) | set(top), key=lambda i: int(i.split("-")[1]))
    cwe_map, gaps = reviewed["cwe"], reviewed["gaps"]
    both = sorted(set(cwe_map) & set(gaps))
    if both:
        raise BuildError(f"both mapped and listed as gaps: {both}")
    uncovered = [c for c in required if c not in cwe_map and c not in gaps]
    if uncovered:
        raise BuildError(f"evidence CWEs neither mapped nor listed as gaps: {uncovered}")
    entries = build_entries(sources, reviewed, cache)
    details = lineage_details(sources, sorted(set(required) | set(cwe_map) | set(gaps)), cache)
    top10 = top10_mapped(sources, reviewed, cache)
    cwe_out = {}
    for cwe in sorted(cwe_map, key=lambda i: int(i.split("-")[1])):
        ids = cwe_map[cwe]
        if not ids or len(ids) != len(set(ids)):
            raise BuildError(f"{cwe}: empty or repeated guidance list")
        for gid in ids:
            if gid not in entries:
                raise BuildError(f"{cwe}: unknown guidance id {gid}")
            if entries[gid]["project"] == "top10":
                # A Top 10 category is cited only for a CWE it lists, or a
                # CWE whose ancestor it lists.
                lineage = [cwe] + ancestors(cwe, details)
                if not any(top10.get(c) == gid for c in lineage):
                    raise BuildError(f"{cwe}: {gid} does not list it or an ancestor")
        cwe_out[cwe] = {"name": details[cwe]["name"], "guidance": [entries[g] for g in ids]}
    gaps_out = {}
    for cwe in sorted(gaps, key=lambda i: int(i.split("-")[1])):
        if not gaps[cwe].strip():
            raise BuildError(f"{cwe}: gap without a reason")
        gaps_out[cwe] = {"name": details[cwe]["name"], "reason": gaps[cwe]}
    categories = []
    for category in reviewed["categories"]:
        for gid in category["guidance"]:
            if gid not in entries:
                raise BuildError(f"category {category['id']}: unknown guidance id {gid}")
        categories.append(
            {
                "id": category["id"],
                "label": category["label"],
                "evidence_kinds": category["evidence_kinds"],
                "ecosystems": category["ecosystems"],
                "terms": category["terms"],
                "exclusions": category["exclusions"],
                "attack_vector": category.get("attack_vector", []),
                "user_interaction": category.get("user_interaction", []),
                "guidance": [entries[g] for g in category["guidance"]],
            }
        )
    ev = sources["evidence"]
    projects = {}
    for pid, names in sorted(reviewed["projects"].items()):
        pin = sources["projects"][pid]
        projects[pid] = {
            "name": names["name"],
            "version": names["version"],
            "licence": names["licence"],
            "attribution": names["attribution"],
            "repository": pin["repository"],
            "tag": pin.get("tag"),
            "commit": pin["commit"],
        }
    return {
        "version": reviewed["format_version"],
        "library_id": "owasp-guidance-" + reviewed["release"],
        "note": reviewed["note"],
        "generated_by": "tools/owasp-guidance.py build",
        "credit_format": reviewed["credit_format"],
        "projects": projects,
        "evidence": {
            "kev": {
                "repository": ev["kev"]["repository"],
                "commit": ev["kev"]["commit"],
                "sha256": ev["kev"]["sha256"],
                "catalog_version": ev["kev"]["catalog_version"],
                "records": len(kev),
                "cwes": kev_cwes,
            },
            "cve_sample": {
                "repository": ev["cve_sample"]["repository"],
                "commit": ev["cve_sample"]["commit"],
                "sha256": ev["cve_sample"]["sha256"],
                "records": len(sample),
                "cwes": cve_cwes,
            },
            "cwe": {
                "content_version": ev["cwe"]["content_version"],
                "top25_year": ev["cwe"]["top25_year"],
                "top25": top,
            },
        },
        "cwe": cwe_out,
        "gaps": gaps_out,
        "categories": categories,
    }


def render(snapshot):
    return json.dumps(snapshot, indent=2, ensure_ascii=False) + "\n"


# Propose ------------------------------------------------------------------


def opencre_cheatsheets(cwe, cache):
    """Cheat sheets OpenCRE links (not auto-links) to the CREs a CWE maps to."""
    number = cwe.split("-")[1]
    try:
        found = json.loads(fetch(f"https://opencre.org/rest/v1/standard/CWE?sectionID={number}", cache))
    except BuildError:
        return []
    names = set()
    for standard in found.get("standards", []):
        for link in standard.get("links", []):
            doc = link.get("document", {})
            if doc.get("doctype") != "CRE":
                continue
            cre = json.loads(fetch(f"https://opencre.org/rest/v1/id/{doc['id']}", cache))
            for inner in cre.get("data", {}).get("links", []):
                d = inner.get("document", {})
                if inner.get("ltype") == "Linked To" and d.get("name") == "OWASP Cheat Sheets":
                    names.add(d.get("section"))
    return sorted(n for n in names if n)


def propose(sources, reviewed, sample, cache, out):
    _, _, kev_cwes, cve_cwes, top = evidence(sources, sample, cache)
    required = sorted(set(kev_cwes) | set(cve_cwes) | set(top), key=lambda i: int(i.split("-")[1]))
    details = lineage_details(sources, required, cache)
    top10 = top10_mapped(sources, reviewed, cache)
    rows = {}
    for cwe in required:
        lineage = ancestors(cwe, details)
        rows[cwe] = {
            "name": details[cwe]["name"],
            "type": details[cwe]["type"],
            "status": details[cwe]["status"],
            "in": [n for n, s in (("kev", kev_cwes), ("cve_sample", cve_cwes), ("top25", top)) if cwe in s],
            "top10": top10.get(cwe),
            "ancestors": [{"cwe": a, "name": details.get(a, {}).get("name"), "top10": top10.get(a)} for a in lineage],
            "opencre_cheatsheets": opencre_cheatsheets(cwe, cache),
            "reviewed": reviewed["cwe"].get(cwe),
            "gap": reviewed["gaps"].get(cwe),
        }
    pathlib.Path(out).write_text(json.dumps(rows, indent=2) + "\n")
    print(f"wrote {len(rows)} proposals to {out}")


# Pin ----------------------------------------------------------------------


def pin(sources, reviewed, cache):
    """Record the sha256 of every file reviewed.json cites, at each project's
    pinned commit, replacing the file list in sources.json."""
    files = {pid: {} for pid in sources["projects"]}
    for gid, entry in sorted(reviewed["guidance"].items()):
        project = sources["projects"].get(entry["project"])
        if project is None:
            raise BuildError(f"{gid}: unknown project {entry['project']}")
        _, digest = pinned_file(project["repository"], project["commit"], entry["path"], None, cache)
        files[entry["project"]][entry["path"]] = digest
    for pid, project in sources["projects"].items():
        project["files"] = dict(sorted(files[pid].items()))
    (INPUTS / "sources.json").write_text(json.dumps(sources, indent=2) + "\n")
    print("updated tools/owasp-guidance/sources.json; review the diff before building")


# Coverage -----------------------------------------------------------------


def credit(snapshot, entry):
    project = snapshot["projects"][entry["project"]]
    return snapshot["credit_format"].format(project=project["name"], version=project["version"])


def coverage(sources, reviewed, sample, cache, db, examples):
    snapshot = json.loads(OUTPUT.read_text())
    kev, cves, kev_cwes, cve_cwes, top = evidence(sources, sample, cache)
    for label, cwes in (("KEV", kev_cwes), ("CVE sample", cve_cwes), ("CWE Top 25", top)):
        mapped = [c for c in cwes if c in snapshot["cwe"]]
        gaps = [c for c in cwes if c in snapshot["gaps"]]
        print(f"{label}: {len(cwes)} CWEs, {len(mapped)} mapped, {len(gaps)} gaps {gaps}")
    with_cwe = [c for c, cw in kev.items() if cw]
    resolved = [c for c in with_cwe if any(w in snapshot["cwe"] for w in kev[c])]
    print(f"KEV records: {len(kev)}, {len(with_cwe)} with a CWE, {len(resolved)} resolve to guidance")
    if db is None:
        return
    uri = "file:{}?mode=ro".format(urllib.parse.quote(str(pathlib.Path(db).resolve())))
    con = sqlite3.connect(uri, uri=True)
    rows = con.execute(
        "SELECT kind, record_id, body FROM observations WHERE kind IN ('kev', 'vulnerability') ORDER BY id"
    ).fetchall()
    seen = {"kev": set(), "vulnerability": set()}
    payloads = {}
    for kind, record, body in rows:
        seen[kind].add(record)
        if kind == "kev":
            payloads[record] = json.loads(body)["payload"]
    print(f"database: {len(seen['kev'])} KEV records, {len(seen['kev'] - set(kev))} not in the pinned catalog")
    print(f"database: {len(seen['vulnerability'])} CVE records, {len(seen['vulnerability'] - set(cves))} not in the pinned sample")
    shown = 0
    for cve in sorted(payloads, reverse=True):
        mapped = [w for w in kev.get(cve, []) if w in snapshot["cwe"]]
        if not mapped or shown >= examples:
            continue
        p = payloads[cve]
        cwe = snapshot["cwe"][mapped[0]]
        entry = cwe["guidance"][0]
        print(f"\n{cve} {p['vendor_project']} {p['product']}: {p['vulnerability_name']}")
        print(f"  {mapped[0]} {cwe['name']}")
        print(f"  [{entry['audience']}] {entry['action']}")
        print(f"  {credit(snapshot, entry)} - {entry['title']} - {entry['url']}")
        shown += 1


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    b = sub.add_parser("build")
    b.add_argument("--cache", required=True)
    b.add_argument("--check", action="store_true")
    p = sub.add_parser("propose")
    p.add_argument("--cache", required=True)
    p.add_argument("--out", required=True)
    sub.add_parser("pin").add_argument("--cache", required=True)
    c = sub.add_parser("coverage")
    c.add_argument("--cache", required=True)
    c.add_argument("--db")
    c.add_argument("--examples", type=int, default=10)
    args = parser.parse_args()
    cache = pathlib.Path(args.cache).resolve()
    if ROOT in cache.parents or cache == ROOT:
        raise SystemExit("--cache must be outside the repository")
    cache.mkdir(parents=True, exist_ok=True)
    sources, reviewed, sample = load_inputs()
    try:
        if args.command == "build":
            text = render(build(sources, reviewed, sample, cache))
            if args.check:
                if not OUTPUT.exists() or OUTPUT.read_text() != text:
                    raise BuildError(f"{OUTPUT.relative_to(ROOT)} differs from a fresh build")
                print("snapshot matches its pinned sources")
            else:
                OUTPUT.write_text(text)
                print(f"wrote {OUTPUT.relative_to(ROOT)}")
        elif args.command == "propose":
            propose(sources, reviewed, sample, cache, args.out)
        elif args.command == "pin":
            pin(sources, reviewed, cache)
        else:
            coverage(sources, reviewed, sample, cache, args.db, args.examples)
    except BuildError as err:
        raise SystemExit(f"error: {err}")


if __name__ == "__main__":
    main()
