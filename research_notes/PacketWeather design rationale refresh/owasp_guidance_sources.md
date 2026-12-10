# OWASP protective-guidance sources for PacketWeather: state as of December 2026

Retrieved 2026-12-09 (US time; the checks ran between about 2026-12-10T06:00Z and 07:15Z).

How these notes were made, for the report writer:
- "Verified live" means a plain GET from an unauthenticated client with a generic user agent (`Mozilla/5.0 (compatible; research-client)`). The status code and final URL after redirects were recorded. GitHub metadata (repos, tags, releases, asset `digest` fields, commit SHAs) came from the authenticated GitHub REST API (`gh api`).
- Where a sha256 is given for an asset without a GitHub `digest`, the file was downloaded into a scratch directory and hashed locally. It was never executed. These hashes are marked "computed".
- "Unverified" marks anything that could not be confirmed from a primary source during the check window.
- Licensing is settled for this non-commercial station. Licence details appear here only because they create an attribution duty for the credit line.

## Summary

- The snapshot generator has enough machine-readable OWASP material to map CWE ids to protective guidance at build time, without calling any OWASP service at run time.
- **CWE to guidance, direct mappings.** The Top 10:2025 lists its mapped CWEs in every category file. MASWE v1.0.0 carries per-weakness `cwe` arrays in a release YAML that has a GitHub digest. The LLM Top 10 2026 ships a CWE 4.20 mapping file.
- **CWE to guidance, via OpenCRE.** OpenCRE (CC0) links CWE to Cheat Sheets, but only through older editions (ASVS 4.0.3, Top 10 2021, Proactive Controls 2018).
- **ASVS 5.0.0 has no CWE mapping.** It dropped CWE mappings on purpose. The only CWE file left is a frozen "just-in-case" export keyed to pre-renumbering `v5.0.be` ids.
- **Cheat Sheet Series has no releases.** Pin it by commit. Its `IndexASVS.md` (ASVS 5.0 sections) and `IndexProactiveControls.md` (Proactive Controls 2024) are current, parseable Markdown. `IndexTopTen.md` still maps the 2021 Top 10, not 2025.
- **New editions since 2025.** LLM Top 10 2026 (released 2 Sept 2026), Top 10 for Agentic Applications 2026 (9 Dec 2025), MASTG v2.0.0 (30 June 2026), MASWE v1.0.0 (17 Aug 2026), SAMM v2.2.0 (6 July 2026), CycloneDX 1.7.2 (17 Sept 2026; ECMA-424 2nd edition, December 2025).
- **Unchanged.** API Security Top 10 is still the 2023 edition. SCVS is still 1.0 (2020). No 2026 CWE Top 25 exists; the 2025 list is current. The current CWE version is 4.21 (2026-10-28).
- **Licence notices disagree.** Three OWASP sites carry footer licences that differ from their repositories:
  - top10.owasp.org footer: CC BY 3.0. The Top 10 repo and its About page: CC BY-SA 4.0.
  - mas.owasp.org footer: CC-BY-4.0. The MAS repos: CC-BY-SA-4.0.
  - GitHub reports `NOASSERTION` for the Top 10 and API Security repos, although their text says CC BY-SA 4.0.
  The credit line should follow the document's own "Copyright and License" text, CC BY-SA 4.0.

## Inventory

| Project | Version (date) | Maturity | Licence | Machine-readable form | Pin (tag / commit / checksum) | Station use |
|---|---|---|---|---|---|---|
| Cheat Sheet Series | rolling, no releases; master HEAD 2026-12-10T01:04Z | Flagship | CC-BY-SA-4.0 | Markdown in `OWASP/CheatSheetSeries` (`cheatsheets/*.md`, 144 files; `Index*.md`) | no tag; commit `d2c42cf6e5f92ff1dc0921d2e2f01eabd966e85d`; checksum: compute at build time over the tarball of the commit | Primary "what to do" link per CWE and topic |
| ASVS | 5.0.0 (2025-05-30) | Flagship | CC-BY-SA-4.0 | Release assets: `.json`, `.flat.json`, `.csv`, `.xml`, `.cdx.json`, legacy variants | tag `v5.0.0_release` → commit `5cf9b032440be53ce345ab3c130fda46ba1ce7a2`; assets have no GitHub digest; flat.json computed sha256 `8201b20e…2311` | Requirement ids `v5.0.0-<ch>.<sec>.<req>` for developer and enterprise audiences; no CWE link |
| Top 10 | 2025 (RC label removed 2025-12-24) | Flagship | CC-BY-SA-4.0 (document text); site footer says CC BY 3.0 | Markdown `2025/docs/en/A0n_2025-*.md`, with a "List of Mapped CWEs" section in each | no 2025 tag (only 2017 tags exist); commit `3a31f35346c3f4e90f350395124382fa53af2afe`; checksum: compute at build time | Category label for CWE; broad awareness |
| API Security Top 10 | 2023 (no newer edition) | Production | CC-BY-SA-4.0 (README); GitHub `NOASSERTION` | Markdown `editions/2023/en/0xa*.md` with CWE references | tag `v2.7.0` → commit `c697e4d031b7a4966863a4923f46d9c666c4b449` (2024-12-31); checksum: compute at build time | API category for API CVEs |
| MASVS | v2.1.0 (2024-01-18) | Flagship (MAS) | CC-BY-SA-4.0 | `OWASP_MASVS.yaml`, `.cdx.json` release assets | tag `v2.1.0` (annotated `1de2913f…`) → commit `8e133d09f4140518ed04cc254b18be9ff4990ffc`; YAML computed sha256 `1175fe92…34a8` | Mobile control ids |
| MASWE | v1.0.0 (2026-08-17) | Flagship (MAS) | CC-BY-SA-4.0 | `OWASP_MASWE.yaml` (78 weaknesses, `mappings.cwe`) | tag `v1.0.0` → commit `308b82b4bbe29166934fb5a621b40471cfea61db`; asset digest `sha256:55288b0ff60003691a877a693f28f07455a5352d5c0f9163b434b5a9e4b563d7` | CWE → mobile weakness → MASVS control |
| MASTG | v2.0.0 (2026-06-30) | Flagship (MAS) | CC-BY-SA-4.0 | Markdown with structured metadata in repo; no release assets | tag `v2.0.0` → commit `990472dbcffe126f5556045d60270c4ffdfdde72`; checksum: compute at build time | Testing depth; low broadcast value |
| LLM Top 10 | 2026 (2026-09-02); 2025 still published | Flagship per project README; owasp.org project page says Lab | CC-BY-SA-4.0 | Markdown `2026/final/LLM*.md`; `2026/final/mappings/cwe-4.20.json` and 8 other mapping files | no tag; `GenAI-Security-Project/GenAI-LLM-Top10` commit `9253e38ade58e959b531c0c5c9a4842272c9cd0e`; Zenodo version DOI 10.5281/zenodo.22109015 | AI product category guidance |
| Agentic Top 10 | 2026 edition (published 2025-12-09) | GenAI Security Project initiative | CC BY-SA 4.0 (site-wide notice) | Web pages and PDF; no released machine-readable list found | no tag found; checksum: compute at build time over the PDF (unverified) | Agentic-AI category guidance |
| AIBOM | Generator, no releases | GenAI initiative | Apache-2.0 (generator LICENSE; GitHub shows "Other") | Tool that emits CycloneDX 1.6 JSON | `GenAI-Security-Project/aibom-generator` HEAD `45851cb96dbe16209f29c88fc3f5b9d9d19ecf7e` | Not a citation source |
| CycloneDX | 1.7 (2025-10-21); patch 1.7.2 (2026-09-17); ECMA-424 2nd ed. (Dec 2025) | Flagship | Apache-2.0 | JSON/XML/Protobuf schemas in `CycloneDX/specification` | tag `1.7.2` → commit `349314a9d7671d7d2ca5b711a725f49a73979da6`; no assets | Explainer reference for SBOM/VEX/ML-BOM |
| SCVS | 1.0 (2020-06-25) | Lab | CC-BY-SA-4.0 | Release assets `OWASP_SCVS-1.0.json/.csv/.xml` | tag `1.0` → commit `c4e5bc8d15f85a82c02f343467c44bd2c28d7bf9`; JSON computed sha256 `5434c4f7…cf63` | Supply-chain verification ids |
| Dependency-Track | 5.2.3 and 4.14.8 (2026-12-09) | Flagship | Apache-2.0 | Self-hosted service | not pinned (not used) | None |
| Dependency-Check | 13.0.0 (2026-08-03) | Flagship | Apache-2.0 | CLI/build plugin | not pinned (not used) | None |
| OpenCRE | site live; repo tag v3.0.4 (2024) is stale | Production | CC0-1.0 | Public REST API `/rest/v1/*`, OpenAPI spec | build-time fetch; repo HEAD `2402133d177e7a86a88ef5862cb87882b55e8606`; checksum: hash the fetched JSON | CWE → CRE → Cheat Sheets cross-walk, reviewed by hand |
| MITRE CWE | 4.21 (2026-10-28) | n/a (MITRE) | CWE Terms of Use | REST API, XML/CSV downloads | `ContentVersion` 4.21; `cwec_v4.21.xml.zip` | CWE names, parents, CAPEC links |
| CWE Top 25 | 2025 (page last updated 2025-12-15) | n/a (MITRE) | CWE Terms of Use | View 1435 via API; `1435.csv.zip` | view 1435 at CWE 4.21 | Priority weighting |

## OWASP Cheat Sheet Series

### Takeaway
This is the best source of protective guidance per weakness. It has no releases, so pin a commit. Three index files are parseable Markdown. `IndexASVS.md` maps ASVS 5.0 sections to cheat sheets. `IndexProactiveControls.md` maps Proactive Controls 2024. `IndexTopTen.md` still maps the 2021 Top 10.

### Cited Findings
- Repo `OWASP/CheatSheetSeries`, default branch `master`, licence `CC-BY-SA-4.0`. No releases or tags. — [GitHub API repo](https://api.github.com/repos/OWASP/CheatSheetSeries)
- Pinned commit: master HEAD `d2c42cf6e5f92ff1dc0921d2e2f01eabd966e85d`, committed 2026-12-10T01:04:54Z ("LLM Prompt Injection Prevention: pre-execution hooks for coding agents, approval fatigue under HITL (#3185)"). Checksum: compute at build time over the tarball of the commit. — [commit](https://github.com/OWASP/CheatSheetSeries/commit/d2c42cf6e5f92ff1dc0921d2e2f01eabd966e85d)
- At that commit the tree has 144 `cheatsheets/*.md` files. Top-level index files: `Index.md`, `IndexASVS.md` (ASVS 5.0), `IndexASVS4.md`, `IndexMASVS.md`, `IndexProactiveControls.md`, `IndexTopTen.md`. The generator script is `scripts/Update_CheatSheets_Index.py`. — [tree](https://github.com/OWASP/CheatSheetSeries/tree/d2c42cf6e5f92ff1dc0921d2e2f01eabd966e85d)
- `IndexASVS.md` structure: `## V1: Encoding and Sanitization`, then `### V1.2 Injection Prevention`, then paragraph links `[Name](cheatsheets/<File>.md)`. The section ids match ASVS 5.0.0. 666 lines. — [IndexASVS.md](https://github.com/OWASP/CheatSheetSeries/blob/d2c42cf6e5f92ff1dc0921d2e2f01eabd966e85d/IndexASVS.md)
- `IndexTopTen.md` heading: "OWASP Top Ten 2021 : Related Cheat Sheets". Its sections are `## [A01:2021 – Broken Access Control](https://owasp.org/Top10/A01_2021-Broken_Access_Control/)` with bullet links. It has not been updated for Top 10:2025. — [IndexTopTen.md](https://github.com/OWASP/CheatSheetSeries/blob/d2c42cf6e5f92ff1dc0921d2e2f01eabd966e85d/IndexTopTen.md)
- `IndexProactiveControls.md` maps "OWASP Top Ten Proactive Controls 2024", with headings `## [C1. Implement Access Control](https://top10proactive.owasp.org/archive/2024/the-top-10/c1-accesscontrol/)` and paragraph links. — [IndexProactiveControls.md](https://github.com/OWASP/CheatSheetSeries/blob/d2c42cf6e5f92ff1dc0921d2e2f01eabd966e85d/IndexProactiveControls.md)
- The README tells users to cite the website, not the Markdown: "In order to read the cheat sheets and **reference** them, use the project [official website](https://cheatsheetseries.owasp.org)". It also says "Markdown files are the working sources and aren't intended to be referenced in any external documentation, books or websites." — [README](https://github.com/OWASP/CheatSheetSeries/blob/d2c42cf6e5f92ff1dc0921d2e2f01eabd966e85d/README.md)
- `LICENSE.md` starts "# Attribution-ShareAlike 4.0 International // SPDX-License-Identifier: CC-BY-SA-4.0". — [LICENSE.md](https://github.com/OWASP/CheatSheetSeries/blob/d2c42cf6e5f92ff1dc0921d2e2f01eabd966e85d/LICENSE.md)
- Attribution wording (site footer): "©Copyright - Cheat Sheets Series Team - This work is licensed under Creative Commons Attribution-ShareAlike 4.0 International." — [XSS Prevention Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Cross_Site_Scripting_Prevention_Cheat_Sheet.html)
- Maturity: owasp.org lists it as a "Flagship Project", "Documentation", CC BY-SA 4.0. — [project page](https://owasp.org/projects/cheat-sheet-series)
- Canonical item URL: `https://cheatsheetseries.owasp.org/cheatsheets/<File>.html`, where `<File>` is the Markdown basename. Verified live: XSS Prevention returned 200, and `IndexASVS.html`, `IndexTopTen.html` and `IndexProactiveControls.html` returned 200. — [example](https://cheatsheetseries.owasp.org/cheatsheets/Cross_Site_Scripting_Prevention_Cheat_Sheet.html); [IndexASVS](https://cheatsheetseries.owasp.org/IndexASVS.html)

## ASVS 5.0

### Takeaway
ASVS 5.0.0 is the stable release and ships JSON, flat JSON, CSV, XML and CycloneDX exports. It deliberately has no CWE mapping. The repo's `latest` release is a bleeding-edge rebuild of master, so never pin it.

### Cited Findings
- Release `v5.0.0_release`, published 2025-05-30T09:35:31Z, tag → commit `5cf9b032440be53ce345ab3c130fda46ba1ce7a2`. — [release](https://github.com/OWASP/ASVS/releases/tag/v5.0.0_release); [tag ref](https://api.github.com/repos/OWASP/ASVS/git/ref/tags/v5.0.0_release)
- Assets: `OWASP_Application_Security_Verification_Standard_5.0.0_en.{json,flat.json,csv,xml,cdx.json,pdf,docx}`, plus `.legacy.json`, `.legacy.csv`, `.legacy.xml` and `.flat.legacy.json`. GitHub publishes no `digest` for these 2025 assets. The flat JSON was downloaded and hashed: sha256 `8201b20eec2908c3380ac600c91c8ba746346fbb808859366abb232027532311` (computed). Its shape is `{"requirements":[{"chapter_id":"V1","chapter_name":…,"section_id":"V1.1","section_name":…,"req_id":"V1.1.1","req_description":…,"L":"2"}…]}`: 345 requirements and no CWE field. — [release API](https://api.github.com/repos/OWASP/ASVS/releases)
- A `latest` release exists, titled "OWASP Application Security Verification Standard (Bleeding Edge)": "automatically recreated with the latest changes from the master branch … should be used for testing and preview purposes only". It was regenerated 2026-12-08 at commit `55c2dab2…`. Its assets do carry digests, but they change on every rebuild. — [latest release](https://github.com/OWASP/ASVS/releases/tag/latest)
- CWE dropped, verbatim: "Direct mappings to CWE and NIST are no longer maintained … challenges such as category-only CWEs, difficulties in mapping requirements to a single CWE, and the presence of imprecise mappings in version 4.x have led to the decision to discontinue direct CWE mappings in version 5.0." — [0x05-For-Users-Of-4.0.md](https://github.com/OWASP/ASVS/blob/v5.0.0_release/5.0/en/0x05-For-Users-Of-4.0.md)
- Separate mapping file: `5.0/mappings/v5.0.be_cwe_mapping.json` is described as "v5.0.be requirement ids and mapping to CWE identifiers before those were removed". It is keyed by `v5.0.be-<id>` (for example `"v5.0.be-1.2.4": "306"`), not by 5.0.0 ids. It was last changed 2025-03-24. To use it, chain it through `mapping_v5.0.be_to_v5.0.0.yml`. — [mappings README](https://github.com/OWASP/ASVS/blob/master/5.0/mappings/README.md); [file](https://github.com/OWASP/ASVS/blob/master/5.0/mappings/v5.0.be_cwe_mapping.json)
- Identifier convention (README): "it is preferable for other documents, reports, or tools to use the following format: `v<version>-<chapter>.<section>.<requirement>` … For example: `v5.0.0-1.2.5`." — [README](https://github.com/OWASP/ASVS/blob/master/README.md)
- Attribution wording (Frontispiece): "Copyright © 2008-2025 The OWASP Foundation. This document is released under the Creative Commons Attribution-ShareAlike 4.0 International License. For any reuse or distribution, you must clearly communicate the license terms of this work to others." — [0x01-Frontispiece.md](https://github.com/OWASP/ASVS/blob/master/5.0/en/0x01-Frontispiece.md)
- Maturity and site: `owasp.org/www-project-application-security-verification-standard/` redirects to `https://asvs.owasp.org/` (200). That page shows "OWASP · Flagship project" and "ASVS 5.0.0 Published 30 May 2025 Stable release". Requirements have no stable per-item web URL. Cite the GitHub chapter file at the tag plus the `v5.0.0-x.y.z` id. — [asvs.owasp.org](https://asvs.owasp.org/)

## OWASP Top 10:2025

### Takeaway
The 2025 edition is final. The RC notice was removed on 2025-12-24, after an RC on about 2025-11-06. The site moved to `top10.owasp.org`. Every category file lists its mapped CWEs as Markdown links, which parse cleanly. There is no 2025 git tag, so pin a commit.

### Cited Findings
- The Top 10:2025 categories: A01 Broken Access Control; A02 Security Misconfiguration; A03 Software Supply Chain Failures; A04 Cryptographic Failures; A05 Injection; A06 Insecure Design; A07 Authentication Failures; A08 Software or Data Integrity Failures; A09 Security Logging & Alerting Failures; A10 Mishandling of Exceptional Conditions. — [0x00_2025-Introduction.md](https://github.com/OWASP/Top10/blob/master/2025/docs/en/0x00_2025-Introduction.md)
- Final-release date, derived from commits: "Remove RC notice" (2025-12-24T20:24Z), "Removed RC" (2025-12-24T21:17Z), "Removed RC from ttitle" (2025-12-24T21:13Z). No OWASP press release was read, so the exact announcement date is unverified. — [commits on index.md](https://github.com/OWASP/Top10/commits/master/2025/docs/en/index.md)
- Repo `OWASP/Top10`: the only tags are `2017-RC2*`, and there are no releases. Pin master HEAD `3a31f35346c3f4e90f350395124382fa53af2afe` (2026-09-24, "Updated build-all.sh and generate-redirects.sh to use new website top10.owasp.org"). Checksum: compute at build time over the tarball of the commit. — [tags API](https://api.github.com/repos/OWASP/Top10/tags); [commit](https://github.com/OWASP/Top10/commit/3a31f35346c3f4e90f350395124382fa53af2afe)
- Machine-readable form: `2025/docs/en/A0n_2025-<Name>.md`, each with a `## List of Mapped CWEs` section of lines `* [CWE-79 Improper Neutralization …](https://cwe.mitre.org/data/definitions/79.html)`. A01 lists 40 CWEs, A03 lists 6, and A05 states "37 CWEs in this category". There is no JSON/CSV of mappings; `2025/Data/` holds only sample submission files. — [A05_2025-Injection.md](https://github.com/OWASP/Top10/blob/master/2025/docs/en/A05_2025-Injection.md)
- URL pattern: `https://top10.owasp.org/2025/A01_2025-Broken_Access_Control/`, verified live 200. The old `https://owasp.org/Top10/2025/A01_2025-Broken_Access_Control/` takes 3 redirects (first a 308) to the same page. Store the top10.owasp.org form. — [A01](https://top10.owasp.org/2025/A01_2025-Broken_Access_Control/)
- Attribution wording, document text: "Copyright © 2003-2025 The OWASP® Foundation, Inc. This document is released under the Creative Commons Attribution Share-Alike 4.0 license. For any reuse or distribution, you must make it clear to others the license terms of this work." The repo `LICENSE` is the CC BY-SA 4.0 legal code. — [0x01_2025-About_OWASP.md](https://github.com/OWASP/Top10/blob/master/2025/docs/en/0x01_2025-About_OWASP.md); [LICENSE](https://github.com/OWASP/Top10/blob/master/LICENSE)
- Conflict: the site footer reads "© Copyright 2021-2025 - OWASP Top 10 Team - This work is licensed under a Creative Commons Attribution 3.0 Unported License." GitHub reports the licence as `NOASSERTION`. Follow the document's CC BY-SA 4.0 statement. — [top10.owasp.org/2025](https://top10.owasp.org/2025/); [repo API](https://api.github.com/repos/OWASP/Top10)
- Maturity: "Flagship Project", "Latest Version 2025". — [project page](https://owasp.org/projects/top-ten)

## OWASP API Security Top 10

### Takeaway
The 2023 edition is still current. No 2025 or 2026 edition exists in the repo or on the project page. Each risk page lists CWE references.

### Cited Findings
- owasp.org project page: "Production Project", "API Security", CC-BY-SA-4.0, "Latest Version 2023". — [project page](https://owasp.org/projects/api-security-project)
- The repo `OWASP/API-Security` has only `editions/2019` and `editions/2023`; branches are `develop`, `gh-pages`, `master`. The newest tag is `v2.7.0` (annotated, tagger date 2024-12-31; message "OWASP API Security Top 10 2023 Português (Portugal) translation added") → commit `c697e4d031b7a4966863a4923f46d9c666c4b449`. Master HEAD is `33cea37b2ffde3e2e62f6b5d79a029a22a846633` (2026-09-21). There are no release assets. — [tags](https://api.github.com/repos/OWASP/API-Security/tags); [tag object](https://api.github.com/repos/OWASP/API-Security/git/tags/989cf1410d2114588402667ed9c8e2771caad93c)
- CWE references are inline per risk. For example, API1:2023 lists "CWE-285: Improper Authorization" and "CWE-639: Authorization Bypass Through User-Controlled Key". — [0xa1-broken-object-level-authorization.md](https://github.com/OWASP/API-Security/blob/master/editions/2023/en/0xa1-broken-object-level-authorization.md)
- Licence and attribution: the README says "licensed under the Creative Commons Attribution-ShareAlike 4.0 license … as long as you attribute the work". The document text says "Copyright © 2003-2023 The OWASP Foundation. This document is released under the Creative Commons Attribution Share-Alike 4.0 license. For any reuse or distribution, you must make it clear to others the license terms of this work." The site footer says "© Copyright 2023 - OWASP API Security Project team". GitHub shows `NOASSERTION`. — [README](https://github.com/OWASP/API-Security/blob/master/README.md); [0x01-about-owasp.md](https://github.com/OWASP/API-Security/blob/master/editions/2023/en/0x01-about-owasp.md); [site](https://api-security.owasp.org/editions/2023/en/0xa1-broken-object-level-authorization/)
- URL pattern: `https://api-security.owasp.org/editions/2023/en/0xa<n>-<slug>/`, verified live 200. The old owasp.org/API-Security/… path redirects there. — [API1:2023](https://api-security.owasp.org/editions/2023/en/0xa1-broken-object-level-authorization/)

## MASVS, MASTG and MASWE (OWASP Mobile Application Security)

### Takeaway
MASVS v2.1.0 is still the current standard. MASWE v1.0.0 (August 2026) is the piece that matters most here: a stable, renumbered weakness list with CWE mappings per entry, released as a YAML file with a GitHub digest. MASTG reached v2.0.0 in June 2026.

### Cited Findings
- MAS maturity: owasp.org shows "Flagship Project", "Standards"; the repo READMEs carry the flagship badge. — [project page](https://owasp.org/projects/mobile-application-security); [masvs README](https://github.com/OWASP/masvs/blob/master/README.md)
- MASVS release `v2.1.0`, 2024-01-18. Annotated tag `1de2913fe799137ac4695eabaae633da693070cd` → commit `8e133d09f4140518ed04cc254b18be9ff4990ffc`. Assets: `OWASP_MASVS.yaml`, `OWASP_MASVS.cdx.json`, `.pdf`, `.epub`, none with a digest. The YAML hashed to sha256 `1175fe92ddb846c327b48f8efbd3fcb0148397cfb1ae0bb5a06f8c169e5e34a8` (computed). Shape: `metadata.version: v2.1.0`, `groups[].controls[]{id: MASVS-STORAGE-1, statement, description}`. No JSON asset exists for v2 (v1.5.0 had `.json`/`.csv`). — [masvs releases](https://api.github.com/repos/OWASP/masvs/releases)
- MASWE release `v1.0.0`, 2026-08-17, tag → commit `308b82b4bbe29166934fb5a621b40471cfea61db`. Asset `OWASP_MASWE.yaml` has digest `sha256:55288b0ff60003691a877a693f28f07455a5352d5c0f9163b434b5a9e4b563d7`, and a local hash matched. It holds 78 weaknesses (MASWE-0001 to MASWE-0078). Each has `mappings.masvs-v2`, `mappings.cwe` (integers; for example MASWE-0001 → 200, 284, 312, 313, 732, 922) and `mappings.maswe-beta`. — [maswe release](https://github.com/OWASP/maswe/releases/tag/v1.0.0)
- MASWE release note: "This release renumbers every weakness". Old beta ids map through `maswe-beta`. — [maswe release](https://github.com/OWASP/maswe/releases/tag/v1.0.0); [announcement](https://mas.owasp.org/news/2026/08/17/maswe-v100-release/)
- MASTG release `v2.0.0`, 2026-06-30 ("the official completion of the MASTG v2 refactor … v2.0.0 is the first stable, non-beta release"). Tag → commit `990472dbcffe126f5556045d60270c4ffdfdde72`. No release assets. — [mastg release](https://github.com/OWASP/mastg/releases/tag/v2.0.0)
- URL patterns, verified live 200: `https://mas.owasp.org/MASVS/controls/MASVS-STORAGE-1/`, `https://mas.owasp.org/MASWE/MASVS-STORAGE/MASWE-0001/`, and the short form `https://mas.owasp.org/MASWE-0001/`. — [MASVS-STORAGE-1](https://mas.owasp.org/MASVS/controls/MASVS-STORAGE-1/); [MASWE-0001](https://mas.owasp.org/MASWE/MASVS-STORAGE/MASWE-0001/)
- Attribution wording (MASVS v2.1.0 Frontispiece): "Copyright © The OWASP Foundation. This work is licensed under a Creative Commons Attribution-ShareAlike 4.0 International License. For any reuse or distribution, you must make clear to others the license terms of this work." All three repos report `CC-BY-SA-4.0`. — [02-Frontispiece.md](https://github.com/OWASP/masvs/blob/v2.1.0/Document/02-Frontispiece.md)
- Conflict: the mas.owasp.org footer reads "© OWASP Foundation 2026. This work is licensed under CC-BY-4.0." The repos say CC-BY-SA-4.0. — [MAS site](https://mas.owasp.org/MASVS/controls/MASVS-STORAGE-1/)

## OWASP Top 10 for LLM Applications and the GenAI Security Project

### Takeaway
A 2026 edition of the LLM Top 10 exists. It was released 2 September 2026, its source is in `GenAI-Security-Project/GenAI-LLM-Top10`, and it is archived on Zenodo with a DOI. It ships a CWE 4.20 mapping file. The Top 10 for Agentic Applications 2026 was published 9 December 2025. Maturity reads differently in different places. The project README badge says flagship and the press release calls the Top 10 "the project's flagship guidance". The owasp.org project page for the old repo still says "Lab Project".

### Cited Findings
- The 2026 list: LLM01:2026 Prompt Injection; LLM02 Sensitive Information Disclosure; LLM03 Excessive Agency; LLM04 Supply Chain; LLM05 Data and Model Poisoning; LLM06 Unbounded Consumption; LLM07 Misinformation; LLM08 Hidden Context Exposure; LLM09 Vector and Embedding Weaknesses; LLM10 Improper Output Handling. — [LLM Top 10 2026](https://genai.owasp.org/top-10-for-llm-applications-2026/)
- Release: "WILMINGTON, Del. — Sept. 2, 2026 — The OWASP GenAI Security Project … today announced … the 2026 Top 10 for LLM Applications". It "expands mappings to other leading frameworks, including NIST, MITRE ATLAS, CWE". — [press release](https://genai.owasp.org/2026/09/01/owasp-genai-security-project-unveils-2026-top-10-for-llm-applications-new-agent-control-standard-and-sponsors-as-community-tops-30000-members/)
- Source repo `GenAI-Security-Project/GenAI-LLM-Top10` has no tags or releases. HEAD is `9253e38ade58e959b531c0c5c9a4842272c9cd0e` (2026-08-26). It contains `2026/final/LLM0n_*.md` and `2026/final/mappings/{cwe-4.20.json, asi-2026.json, mitre-atlas-2026.06.json, mitre-attack-v19.1.json, nist-ai-600-1.json, nist-ai-rmf-1.0.json, csa-aicm-v1.1.json, dsgai-v1.0.json, owasp-aivss-v0.8.json}`. Checksum: compute at build time over the tarball of the commit. — [repo tree](https://github.com/GenAI-Security-Project/GenAI-LLM-Top10/tree/9253e38ade58e959b531c0c5c9a4842272c9cd0e)
- `cwe-4.20.json` keys: `framework`, `version` "4.20", `accessed` "2026-07-11", `element_type`, `coarse_level` "pillars+base-weaknesses", `elements[]{id,title}` (29 entries), `verification`, `notes`. It lists the CWE elements used. The per-risk mapping appears to live in `Appendix_A_Related_Framework_Mappings.md`; that structure was not parsed (unverified). — [cwe-4.20.json](https://github.com/GenAI-Security-Project/GenAI-LLM-Top10/blob/9253e38ade58e959b531c0c5c9a4842272c9cd0e/2026/final/mappings/cwe-4.20.json)
- How to cite (README), verbatim: "OWASP GenAI Security Project. (2026). *OWASP Top 10 for Large Language Model Applications* (Version 2026). OWASP Foundation. <https://doi.org/10.5281/zenodo.22109014>". The README adds: "To cite the 2026 edition specifically rather than the newest, use its version DOI, 10.5281/zenodo.22109015." The concept DOI resolved to `zenodo.org/records/22109015` (200). Licence: "Creative Commons Attribution-ShareAlike 4.0 International License". — [README](https://github.com/GenAI-Security-Project/GenAI-LLM-Top10/blob/main/README.md); [DOI](https://doi.org/10.5281/zenodo.22109014)
- Site-wide notice on genai.owasp.org: "Unless otherwise specified, all content on the site is Creative Commons Attribution-ShareAlike v4.0 and provided without warranty of service or accuracy." Footer: "Copyright © 2025 OWASP Foundation, Inc." — [genai.owasp.org](https://genai.owasp.org/llm-top-10/)
- 2025 edition: the old repo `OWASP/www-project-top-10-for-large-language-model-applications` has release `2024` (2024-11-18), asset `OWASP-Top-10-for-LLMs-v2025.pdf` with no digest, tag → commit `015452af4fff135ed4d6f07f6f3de8cfcb46c38f`. Per-item URLs mix two slug styles: `https://genai.owasp.org/llmrisk/llm01-prompt-injection/` (200), then `…/llmrisk/llm022025-sensitive-information-disclosure/` and onward. — [release](https://github.com/OWASP/www-project-top-10-for-large-language-model-applications/releases/tag/2024); [LLM01:2025](https://genai.owasp.org/llmrisk/llm01-prompt-injection/)
- 2026 per-item URL pattern: `https://genai.owasp.org/llm2026/llm<nn>2026-<slug>/`, for example `https://genai.owasp.org/llm2026/llm012026-prompt-injection/` (200). — [LLM01:2026](https://genai.owasp.org/llm2026/llm012026-prompt-injection/)
- Top 10 for Agentic Applications 2026: resource page dated "December 9, 2025". Items: ASI01 Agent Goal Hijack; ASI02 Tool Misuse and Exploitation; ASI03 Identity and Privilege Abuse; ASI04 Agentic Supply Chain Vulnerabilities; ASI05 Unexpected Code Execution (RCE); ASI06 Memory & Context Poisoning; ASI07 Insecure Inter-Agent Communication; ASI08 Cascading Failures; ASI09 Human-Agent Trust Exploitation; ASI10 Rogue Agents. URL pattern: `https://genai.owasp.org/agentic-applications-2026/asi01-agent-goal-hijack/` (200). No released machine-readable list was found. `GenAI-Agent-Security-Initiative` holds only `agentic-top-10/2026/0.5-initial-candidates` drafts. — [resource](https://genai.owasp.org/resource/owasp-top-10-for-agentic-applications-for-2026/); [list](https://genai.owasp.org/top-10-for-agentic-applications-2026/); [repo](https://github.com/GenAI-Security-Project/GenAI-Agent-Security-Initiative)
- owasp.org maturity for the old repo's project page: "Lab Project". — [project page](https://owasp.org/projects/top-10-for-large-language-model-applications)

## OWASP AIBOM

### Takeaway
AIBOM is an initiative of the GenAI Security Project, not a standalone OWASP project with a page. Its output is the AIBOM Generator, a tool that writes CycloneDX 1.6 JSON for Hugging Face models. It has no releases, and it is not a guidance source to cite.

### Cited Findings
- Home: `https://genai.owasp.org/initiatives/ai-sbom-initiative/` (the old `/ai-sbom-initiative/` 301s here). Quote: "The OWASP AIBOM Initiative advances open, standardized approaches to AI supply chain transparency … Led under the OWASP GenAI Security Project". `owasp.org/www-project-aibom/` ends at a 404. — [initiative](https://genai.owasp.org/initiatives/ai-sbom-initiative/)
- Generator repo `GenAI-Security-Project/aibom-generator`: created 2025-04-02, no tags or releases, main HEAD `45851cb96dbe16209f29c88fc3f5b9d9d19ecf7e` (2026-10-17). The LICENSE is the Apache License 2.0 text, but GitHub classifies it as "Other". README: "Generates an **AIBOM** (AI Bill of Materials) in CycloneDX 1.6 JSON format"; live tool at `https://owasp-genai-aibom.org`. — [repo](https://github.com/GenAI-Security-Project/aibom-generator)
- `OWASP/owasp-aibom` is an OWASP web-page repository, last pushed 2026-09-11. Its LICENSE.md is still the template ("Please update this file with the license of your project"). — [repo](https://github.com/OWASP/owasp-aibom)

## CycloneDX

### Takeaway
The current spec is CycloneDX 1.7 (2025-10-21), standardised as ECMA-424 2nd edition (December 2025). The latest schema patch tag is 1.7.2 (2026-09-17). Use it only as an explainer reference: what an SBOM, a VEX or an ML-BOM is.

### Cited Findings
- Ecma: "ECMA-424 CycloneDX Bill of materials specification 2nd edition, December 2025. This Standard defines the CycloneDX v1.7 Bill of materials specification". The same page notes "supporting domain-specific modelling for cryptographic artefacts and machine learning models" and "ISO/IEC number DIS 27055"; the 1st edition was June 2024. — [ECMA-424](https://ecma-international.org/publications-and-standards/standards/ecma-424/)
- cyclonedx.org: "Current Version 1.7 … Release Date 2025-10-21 … ECMA-424 Published On 2025-12-10". — [specification overview](https://cyclonedx.org/specification/overview/)
- VEX: "CycloneDX supports this need by representing exploitability data through VEX … VEX focuses on whether a vulnerability in a component can actually be exploited in its specific context." The capability list includes ML-BOM, VDR, VEX, BOV and CBOM. — [VEX capability](https://cyclonedx.org/capabilities/vex/)
- Repo `CycloneDX/specification`, licence `Apache-2.0`. Tag `1.7.2` (release 2026-09-17; "XML: added the optional, repeated node …relatedCryptographicAsset") → commit `349314a9d7671d7d2ca5b711a725f49a73979da6`. Tag `1.7` → `4b3f59453366e27c8073fd24e98bf21ef8892c8e` (2025-10-21). No release assets. — [release 1.7.2](https://github.com/CycloneDX/specification/releases/tag/1.7.2)
- Maturity: "Flagship Project", "Standards", "Apache-2.0", "Compliance Standards ECMA-424". — [project page](https://owasp.org/projects/cyclonedx)

## OWASP SCVS

### Cited Findings
- Version 1.0, "Version 1.0, 25 June 2020". Release `1.0` (2020-06-25) with assets `OWASP_SCVS-1.0.json`, `.csv`, `.xml`, `.pdf`, `.docx` (no digests). Lightweight tag `1.0` → commit `c4e5bc8d15f85a82c02f343467c44bd2c28d7bf9`. The JSON hashed to sha256 `5434c4f78bdbc9042856414acf8a8dd04c9744e01859358fee11577d6632cf63` (computed). Shape: `[{"id":"1.1","text":…,"l1":true,"l2":true,"l3":true,"file":"0x10-V1-Inventory.md"}…]`. — [releases](https://github.com/OWASP/Software-Component-Verification-Standard/releases); [Frontispiece](https://github.com/OWASP/Software-Component-Verification-Standard/blob/master/en/0x01-Frontispiece.md)
- Licence `CC-BY-SA-4.0`. Attribution: "Copyright © 2020 The OWASP Foundation. This document is released under the Creative Commons Attribution ShareAlike 4.0 license. For any reuse or distribution, you must make clear to others the license terms of this work." — [Frontispiece](https://github.com/OWASP/Software-Component-Verification-Standard/blob/master/en/0x01-Frontispiece.md)
- Maturity: "Lab Project"; the site footer says "SCVS is a OWASP Labs Project". URL pattern: `https://scvs.owasp.org/scvs/v1-inventory/` (200). — [project page](https://owasp.org/projects/software-component-verification-standard); [scvs.owasp.org](https://scvs.owasp.org/)

## Dependency-Track and Dependency-Check

- Dependency-Track: a Flagship, self-hosted platform. Its project page lists requirements "Docker environment PostgreSQL database Network connectivity for vulnerability feeds". It ingests SBOMs and monitors component risk. Latest releases: `5.2.3` (2026-12-09; assets carry digests, for example `dependency-track-apiserver-dist.tar.gz` `sha256:fdd5ff6f…10e0`) and `4.14.8` (2026-12-09). Apache-2.0. — [project page](https://owasp.org/projects/dependency-track); [releases](https://github.com/DependencyTrack/dependency-track/releases)
- Dependency-Check: a Flagship software composition analysis CLI and build plugin. Latest `v13.0.0` (2026-08-03). Apache-2.0. — [project page](https://owasp.org/projects/dependency-check); [releases](https://github.com/dependency-check/DependencyCheck/releases)
- Why neither fits: both analyse a specific software inventory, one you own or an SBOM you are given. PacketWeather ingests public advisory feeds and has no third-party SBOMs to evaluate, so these tools would add a service without adding guidance to cite.

## OpenCRE

### Takeaway
The REST API is real, public and unauthenticated, and its data is CC0. CWE → CRE → Cheat Sheet links work for CWE-79 and CWE-89. The links point at ASVS 4.0.3, the Top 10 2021 and Proactive Controls 2018, and OpenCRE has no Top 10:2025 standard. Use it at build time as a reviewed cross-walk, not as a run-time dependency.

### Cited Findings
- Licence: repo `OWASP/OpenCRE` LICENSE is "CC0 1.0 Universal" (GitHub `CC0-1.0`). The owasp.org project page shows "Production Project", "License Creative Commons Zero v1.0 Universal". Repo HEAD `2402133d177e7a86a88ef5862cb87882b55e8606` (2026-11-24). The newest tag, `v3.0.4` (`95ace6b9…`, 2024-08-14), is stale. — [LICENSE](https://github.com/OWASP/OpenCRE/blob/main/LICENSE); [project page](https://owasp.org/projects/opencre)
- The OpenAPI spec is published at `/rest/v1/openapi.yaml` (200) and in the repo at `docs/api/openapi.yaml`. Paths include `/rest/v1/all_cres`, `/id/{creid}`, `/name/{crename}`, `/root_cres`, `/standard/{name}`, `/standards`, `/ga_standards`, `/text_search` (with `format` json|md|csv|oscal), `/map_analysis`, `/map_analysis_weak_links`, `/deeplink/{name}`, `/{ntype}/{name}/sectionid/{sectionID}`. — [openapi.yaml](https://github.com/OWASP/OpenCRE/blob/main/docs/api/openapi.yaml); [live spec](https://opencre.org/rest/v1/openapi.yaml)
- Rate limits: none are documented in the README or OpenAPI spec. Responses come through Cloudflare with `cache-control: max-age=300` and no rate-limit headers. — [README](https://github.com/OWASP/OpenCRE/blob/main/README.md)
- Endpoint probes (all verified live, with HTTP status):

| Endpoint | Status | Response shape |
|---|---|---|
| `GET /rest/v1/standard/CWE?sectionID=79` | 200, 1,005 B | `{"page":1,"standards":[{"doctype":"Standard","name":"CWE","sectionID":"79","hyperlink":"https://cwe.mitre.org/data/definitions/79.html","links":[{"document":{"doctype":"CRE","id":"366-835","name":"Escape output against XSS",…},"ltype":"Linked To"},{"document":{"id":"782-234",…},"ltype":"Automatically linked to"}],…}],"total_pages":1}` |
| `GET /rest/v1/standard/CWE/sectionid/79` | 200 | same as above |
| `GET /rest/v1/standard/CWE?section=79` | 404 | `section` is the name, not the number |
| `GET /rest/v1/standard/CWE?sectionID=89` | 200 | links CRE 064-808 "Encode output context-specifically", 732-873 "Lock/precompile queries (parameterization)…", 782-234 |
| `GET /rest/v1/id/366-835` | 200 | `{"data":{"doctype":"CRE","id":…,"name":…,"links":[{"document":{"doctype":"Standard","name":"OWASP Cheat Sheets","section":"Cross Site Scripting Prevention Cheat Sheet","hyperlink":"https://cheatsheetseries.owasp.org/cheatsheets/…html"},"ltype":"Linked To"},…,{"document":{"doctype":"CRE","id":"161-451"},"ltype":"Is Part Of"}]}}` |
| `GET /rest/v1/name/Escape%20output%20against%20XSS` | 200 | same shape as `/id` |
| `GET /rest/v1/root_cres` | 200 | `{"data":[…5 CREs…]}` (546-564 Cross-cutting concerns, 616-305, 567-755, 862-452, …) |
| `GET /rest/v1/all_cres?page=1&per_page=5` | 200 | `{"data":[…],"page":1,"total_pages":105}` |
| `GET /rest/v1/text_search?text=xss` | 200 | JSON list of 66 documents (Standards and CREs) |
| `GET /rest/v1/text_search?text=CWE-79` | 404 | — |
| `GET /rest/v1/standards` | 200 | `["Cloud Controls Matrix","OWASP Cheat Sheets","ENISA","MITRE ATLAS","ASVS",…,"OWASP Top 10 2021",…,"CWE",…,"OWASP Top10 for LLM",…,"SAMM",…]` (25 names) |
| `GET /rest/v1/standard/OWASP%20Top%2010%202025` | 404 | not present |
| `GET /rest/v1/map_analysis?standard=CWE&standard=OWASP%20Cheat%20Sheets` | 200, 5.2 MB | `{"result":{"CWE:<id>:<name>":{"start":…,"paths":{"OWASP Cheat Sheets:<name>":{"end":…,"path":[…],"score":0}},"extra":0}}}`, 563 CWE keys |
| `GET /rest/v1/health` | 404 | — |

- CWE-79 → Cheat Sheets. Directly via CRE 366-835: Cross Site Scripting Prevention, DOM based XSS Prevention, Injection Prevention. `map_analysis` also returns Abuse Case and Deserialization, through the auto-linked CRE 782-234. — [CWE 79 standard](https://opencre.org/rest/v1/standard/CWE?sectionID=79); [CRE 366-835](https://opencre.org/rest/v1/id/366-835); [map_analysis](https://opencre.org/rest/v1/map_analysis?standard=CWE&standard=OWASP%20Cheat%20Sheets)
- CWE-89 → Cheat Sheets. Via CREs 064-808 and 732-873: SQL Injection Prevention, Query Parameterization, Injection Prevention, Injection Prevention in Java, Input Validation, OS Command Injection Defense, LDAP Injection Prevention, Cross Site Scripting Prevention, DOM based XSS Prevention, HTML5 Security, XML Security, XML External Entity Prevention, File Upload, Bean Validation, Unvalidated Redirects and Forwards. Via 782-234: Abuse Case, Deserialization. That is 17 in total. Many are only loosely relevant, which is why the mapping needs a human review at build time. — [CWE 89 standard](https://opencre.org/rest/v1/standard/CWE?sectionID=89); [CRE 064-808](https://opencre.org/rest/v1/id/064-808); [CRE 732-873](https://opencre.org/rest/v1/id/732-873)
- Stale editions: ASVS links point to `github.com/OWASP/ASVS/blob/v4.0.3/…` (for example V5.3.3 and V5.3.4), Top 10 links to `owasp.org/Top10/A03_2021-Injection/`, and Proactive Controls links to the 2018 readthedocs. — [CRE 366-835](https://opencre.org/rest/v1/id/366-835); [ASVS standard](https://opencre.org/rest/v1/standard/ASVS?page=1)

## MITRE CWE and CWE Top 25

### Cited Findings
- REST API root `https://cwe-api.mitre.org/api/v1/`, documented by MITRE's REST API working group. — [Quick Start](https://github.com/CWE-CAPEC/REST-API-wg/blob/main/Quick%20Start.md)
- `GET /cwe/version` → 200: `{"ContentVersion":"4.21","ContentDate":"2026-10-28","TotalWeaknesses":984,"TotalCategories":431,"TotalViews":62}`. — [version](https://cwe-api.mitre.org/api/v1/cwe/version)
- `GET /cwe/weakness/79` → 200 (58 KB) `{"Weaknesses":[{ "ID":"79","Name":"Improper Neutralization of Input During Web Page Generation","Abstraction":"Base","Status":"Stable",…,"PotentialMitigations",…,"RelatedAttackPatterns":["209","588","591","592","63","85"],"MappingNotes",…}]}`. The API `Name` omits the "('Cross-site Scripting')" suffix shown on the Top 25 page. — [weakness 79](https://cwe-api.mitre.org/api/v1/cwe/weakness/79)
- `GET /cwe/79/parents?view=1003` → 200 `[{"Type":"class_weakness","ID":"74","ViewID":"1003","Primary_Parent":true}]`. `GET /cwe/79,89` → `[{"Type":"base_weakness","ID":"79"},{"Type":"base_weakness","ID":"89"}]`. `GET /cwe/view/1003` → 200, "Weaknesses for Simplified Mapping of Published Vulnerabilities", 37 members. — [parents](https://cwe-api.mitre.org/api/v1/cwe/79/parents?view=1003); [view 1003](https://cwe-api.mitre.org/api/v1/cwe/view/1003)
- CAPEC links: use `RelatedAttackPatterns` ids, with item URLs `https://capec.mitre.org/data/definitions/<id>.html` (63 → 200). — [CAPEC-63](https://capec.mitre.org/data/definitions/63.html)
- Bulk download: `https://cwe.mitre.org/data/xml/cwec_v4.21.xml.zip` (200). `cwec_latest.xml.zip` has `Last-Modified: Tue, 27 Oct 2026 19:46:06 GMT`. — [downloads](https://cwe.mitre.org/data/downloads.html)
- Terms of Use, verbatim: "CWE™ is free to use by any organization or individual for any research, development, and/or commercial purposes, per these CWE Terms of Use. Accordingly, The MITRE Corporation hereby grants you a non-exclusive, royalty-free license to use CWE for research, development, and commercial purposes. Any copy you make for such purposes is authorized on the condition that you reproduce MITRE's copyright designation and this license in any such copy. CWE is a trademark of The MITRE Corporation." Footer: "Copyright © 2006–2026, The MITRE Corporation." — [CWE Terms of Use](https://cwe.mitre.org/about/termsofuse.html)
- Top 25: the landing page still says "Welcome to the 2025 Common Weakness Enumeration (CWE™) Top 25 …" (page last updated January 29, 2026), and no 2026 list exists. The 2025 list page was last updated December 15, 2025; the dataset is 39,080 CVE records. — [Top 25](https://cwe.mitre.org/top25/); [2025 list](https://cwe.mitre.org/top25/archive/2025/2025_cwe_top25.html)
- 2025 Top 25 in rank order: 1 CWE-79, 2 CWE-89, 3 CWE-352, 4 CWE-862, 5 CWE-787, 6 CWE-22, 7 CWE-416, 8 CWE-125, 9 CWE-78, 10 CWE-94, 11 CWE-120, 12 CWE-434, 13 CWE-476, 14 CWE-121, 15 CWE-502, 16 CWE-122, 17 CWE-863, 18 CWE-20, 19 CWE-284, 20 CWE-200, 21 CWE-306, 22 CWE-918, 23 CWE-77, 24 CWE-639, 25 CWE-770. — [2025 list](https://cwe.mitre.org/top25/archive/2025/2025_cwe_top25.html)
- Machine-readable form: view 1435, "Weaknesses in the 2025 CWE Top 25 Most Dangerous Software Weaknesses" (status Draft). `GET /cwe/view/1435` returns 25 `Members` in the same order as the ranks. The view does not carry the scores; scrape those from the list page if needed. A CSV download is also available: `https://cwe.mitre.org/data/csv/1435.csv.zip` (200). The 2024 list is view 1430. — [view 1435](https://cwe-api.mitre.org/api/v1/cwe/view/1435); [CSV](https://cwe.mitre.org/data/csv/1435.csv.zip)

## Other OWASP projects worth citing

| Project | Version | Maturity | Licence | URL | Relevance |
|---|---|---|---|---|---|
| Top 10 Proactive Controls | 2024 (repo `v4.0.0`, 2024-10-20; "Future Top 10 (WIP)" in progress) | Lab | CC BY-SA 4.0 | [top10proactive.owasp.org](https://top10proactive.owasp.org/) · [project](https://owasp.org/projects/proactive-controls) | Developer: positive "do this" framing; the Cheat Sheet index already maps to it |
| SAMM | v2.2.0 (2026-07-06, `owaspsamm/core` → `21352e0f…`) | Flagship | CC-BY-SA-4.0 | [owaspsamm.org](https://owaspsamm.org/) · [project](https://owasp.org/projects/samm) | Enterprise: maturity and programme advice |
| Top 10 CI/CD Security Risks | CICD-SEC-1..10, first edition; no version on page (2022 date unverified) | Lab | CC-BY-SA-4.0 (repo) | [project](https://owasp.org/projects/top-10-cicd-security-risks) | Developer/enterprise: supply-chain and pipeline incidents |
| Non-Human Identities Top 10 | 2025 (NHI1:2025 Improper Offboarding, NHI2:2025 Secret Leakage, …) | Incubator | not stated on page; GitHub `NOASSERTION` | [project](https://owasp.org/projects/non-human-identities-top-10) | Enterprise: leaked tokens and service-account incidents |
| Mobile Top 10 | 2024 ("Final Release") | Lab | not stated on page; repo has no licence | [project](https://owasp.org/projects/mobile-top-10) | Consumer: mobile app advisories |
| IoT Top 10 | 2018 | Lab | MIT (page) | [project](https://owasp.org/projects/internet-of-things) | Consumer and critical infrastructure: device advisories; dated |
| Kubernetes Top 10 | 2022 list; 2025 update "in process" | Incubator | CC BY-SA 4.0 (site text) | [kubernetes-top10.owasp.org](https://kubernetes-top10.owasp.org/) | Enterprise: cloud-native incidents |
| Web Security Testing Guide | v4.2 stable (2020-12-03, tag → `dd33419e…`) | Flagship | CC-BY-SA-4.0 | [project](https://owasp.org/projects/web-security-testing-guide) | Developer/tester; little broadcast value |
| Secure Headers Project | monthly dataset tags (latest `statistics-dataset-2026-12-01`) | Production (Tool) | Apache-2.0 | [project](https://owasp.org/projects/secure-headers-project) | Developer: concrete header settings |
| Agentic Security Initiative (GenAI) | Agentic Top 10 2026 (see above) | GenAI initiative | CC BY-SA 4.0 (site) | [initiative](https://genai.owasp.org/initiatives/agentic-security-initiative/) | Enterprise/developer: AI-agent incidents |

Sources for the maturity and licence columns are the owasp.org project pages linked in the table. Release data comes from the GitHub releases API ([wstg](https://api.github.com/repos/OWASP/wstg/releases), [samm core](https://api.github.com/repos/owaspsamm/core/releases), [proactive controls](https://api.github.com/repos/OWASP/www-project-proactive-controls/releases), [secure headers](https://api.github.com/repos/OWASP/www-project-secure-headers/releases)).

## Build-time use

### What the snapshot generator should pin
Record every pin in the snapshot manifest. Verify each one by SHA at build time, and fail the build on mismatch; never fall back to another value.

| Source | Pin | Verify with |
|---|---|---|
| Cheat Sheet Series | `OWASP/CheatSheetSeries@d2c42cf6e5f92ff1dc0921d2e2f01eabd966e85d` | sha256 of the commit tarball, computed at build time; parse `IndexASVS.md`, `IndexProactiveControls.md` and the cheat-sheet file names |
| Top 10:2025 | `OWASP/Top10@3a31f35346c3f4e90f350395124382fa53af2afe`, files `2025/docs/en/A*_2025-*.md` | sha256 of the commit tarball; parse "List of Mapped CWEs" |
| API Security Top 10 2023 | `OWASP/API-Security` tag `v2.7.0` → `c697e4d031b7a4966863a4923f46d9c666c4b449` | sha256 of the commit tarball |
| LLM Top 10 2026 | `GenAI-Security-Project/GenAI-LLM-Top10@9253e38ade58e959b531c0c5c9a4842272c9cd0e` (`2026/final/`), cite DOI 10.5281/zenodo.22109015 | sha256 of the commit tarball |
| LLM Top 10 2025 (if still cited) | `OWASP/www-project-top-10-for-large-language-model-applications` tag `2024` → `015452af4fff135ed4d6f07f6f3de8cfcb46c38f` | no digest; compute over the PDF or tarball |
| MASVS | tag `v2.1.0` → `8e133d09f4140518ed04cc254b18be9ff4990ffc`, asset `OWASP_MASVS.yaml` | sha256 `1175fe92ddb846c327b48f8efbd3fcb0148397cfb1ae0bb5a06f8c169e5e34a8` (computed; no GitHub digest) |
| MASWE | tag `v1.0.0` → `308b82b4bbe29166934fb5a621b40471cfea61db`, asset `OWASP_MASWE.yaml` | GitHub digest `sha256:55288b0ff60003691a877a693f28f07455a5352d5c0f9163b434b5a9e4b563d7` |
| ASVS | tag `v5.0.0_release` → `5cf9b032440be53ce345ab3c130fda46ba1ce7a2`, asset `…5.0.0_en.flat.json` | sha256 `8201b20eec2908c3380ac600c91c8ba746346fbb808859366abb232027532311` (computed; no GitHub digest). Never use the `latest` release. |
| SCVS | tag `1.0` → `c4e5bc8d15f85a82c02f343467c44bd2c28d7bf9`, asset `OWASP_SCVS-1.0.json` | sha256 `5434c4f78bdbc9042856414acf8a8dd04c9744e01859358fee11577d6632cf63` (computed) |
| CWE | `ContentVersion` 4.21 (2026-10-28), `cwec_v4.21.xml.zip` | sha256 of the zip, computed at build time; check that `/cwe/version` matches |
| CWE Top 25 | 2025 list = view 1435 at CWE 4.21 | the 25 ids above, in order |
| OpenCRE (optional cross-walk) | JSON from `/rest/v1/standard/CWE?sectionID=<id>` and `/rest/v1/id/<cre>`, fetched once at build time | sha256 of the stored JSON; human review, because the links point at ASVS 4.0.3 and Top 10 2021 |

The CycloneDX spec (tag `1.7.2` → `349314a9d7671d7d2ca5b711a725f49a73979da6`) is an explainer reference only. It feeds no mapping, so pin it only if a forecast template links to it.

### Credit line
Each document asks for the same things: name the OWASP Foundation, state CC BY-SA 4.0, and make the licence terms clear. CWE additionally requires MITRE's copyright designation and licence. A credit line that meets all of them:

> Protective guidance adapted from OWASP Cheat Sheet Series (Cheat Sheets Series Team), OWASP Top 10:2025, OWASP API Security Top 10 2023, OWASP ASVS 5.0.0, OWASP MASVS 2.1.0 / MASWE 1.0.0, OWASP SCVS 1.0 and OWASP Top 10 for LLM Applications 2026 (OWASP GenAI Security Project, doi:10.5281/zenodo.22109015). Copyright © The OWASP Foundation, licensed CC BY-SA 4.0 (creativecommons.org/licenses/by-sa/4.0). CWE™ and the CWE Top 25 are Copyright © 2006–2026 The MITRE Corporation, used under the CWE Terms of Use (cwe.mitre.org/about/termsofuse.html). OWASP mappings via OpenCRE (CC0).

Per-project wording, verbatim, for the credits page:
- Cheat Sheet Series: "©Copyright - Cheat Sheets Series Team - This work is licensed under Creative Commons Attribution-ShareAlike 4.0 International." — [site](https://cheatsheetseries.owasp.org/cheatsheets/Cross_Site_Scripting_Prevention_Cheat_Sheet.html)
- ASVS: "Copyright © 2008-2025 The OWASP Foundation. This document is released under the Creative Commons Attribution-ShareAlike 4.0 International License. For any reuse or distribution, you must clearly communicate the license terms of this work to others." — [Frontispiece](https://github.com/OWASP/ASVS/blob/master/5.0/en/0x01-Frontispiece.md)
- Top 10:2025: "Copyright © 2003-2025 The OWASP® Foundation, Inc. This document is released under the Creative Commons Attribution Share-Alike 4.0 license. For any reuse or distribution, you must make it clear to others the license terms of this work." — [About OWASP](https://github.com/OWASP/Top10/blob/master/2025/docs/en/0x01_2025-About_OWASP.md)
- API Security Top 10 2023: "Copyright © 2003-2023 The OWASP Foundation. This document is released under the Creative Commons Attribution Share-Alike 4.0 license. For any reuse or distribution, you must make it clear to others the license terms of this work." — [About OWASP](https://github.com/OWASP/API-Security/blob/master/editions/2023/en/0x01-about-owasp.md)
- MASVS/MAS: "Copyright © The OWASP Foundation. This work is licensed under a Creative Commons Attribution-ShareAlike 4.0 International License. For any reuse or distribution, you must make clear to others the license terms of this work." — [Frontispiece](https://github.com/OWASP/masvs/blob/v2.1.0/Document/02-Frontispiece.md)
- LLM Top 10 2026: "OWASP GenAI Security Project. (2026). *OWASP Top 10 for Large Language Model Applications* (Version 2026). OWASP Foundation. <https://doi.org/10.5281/zenodo.22109014>" — [README](https://github.com/GenAI-Security-Project/GenAI-LLM-Top10/blob/main/README.md)
- GenAI site (Agentic Top 10): "Unless otherwise specified, all content on the site is Creative Commons Attribution-ShareAlike v4.0 and provided without warranty of service or accuracy." — [genai.owasp.org](https://genai.owasp.org/top-10-for-agentic-applications-2026/)
- SCVS: "Copyright © 2020 The OWASP Foundation. This document is released under the Creative Commons Attribution ShareAlike 4.0 license. For any reuse or distribution, you must make clear to others the license terms of this work." — [Frontispiece](https://github.com/OWASP/Software-Component-Verification-Standard/blob/master/en/0x01-Frontispiece.md)
- CWE: "Any copy you make for such purposes is authorized on the condition that you reproduce MITRE's copyright designation and this license in any such copy." — [Terms of Use](https://cwe.mitre.org/about/termsofuse.html)
- OpenCRE: CC0 1.0 Universal, so no attribution is required. Crediting it is a courtesy. — [LICENSE](https://github.com/OWASP/OpenCRE/blob/main/LICENSE)

### Unverified
- The exact public announcement date of the final Top 10:2025. Only the commit dates (2025-12-24) were checked.
- The structure of the per-risk CWE mapping in the LLM Top 10 2026 (`Appendix_A_Related_Framework_Mappings.md`). It was not parsed.
- The release year of the Top 10 CI/CD Security Risks, and the licence of the NHI Top 10 and Mobile Top 10.
- A machine-readable release of the Agentic Top 10 2026.
