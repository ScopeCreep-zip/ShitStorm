# Name the product, the action and the source

PacketWeather's pages already have the right frame. Keep the WeatherSTAR 4000 grid of 32 characters × 7 lines in R08 lettering, one item a page, the R02/R03/R04 forms, the credits band and the evidence-limited weather words. The seven faults the user saw are not layout faults. Each one comes from a **text form that replaced a specific fact with a category, a count or a raw string**: "HOME ROUTER" instead of the SDMC NME5410_MESH, "2 OUTLETS" instead of two names, a CVSS vector instead of a score, a bare "* CYBER WATCH *" instead of who and until when, and a media bar scaled to fill the panel instead of "48 of 8,031 articles". The warning research is consistent here. A message works when it carries **source, hazard, location (who is affected), time and protective action, in full words** ([Carlson et al. 2024](https://pmc.ncbi.nlm.nih.gov/articles/PMC11424238/); [Mileti & Sorensen 1990](https://digital.library.unt.edu/ark:/67531/metadc1114590/m2/1/high_res_d/6137387.pdf)). A complete short message works as well as a long one, but **under 3% of 90-character alerts are complete** ([Olson et al. 2024](https://onlinelibrary.wiley.com/doi/10.1111/1468-5973.12518)). Incomplete messages send people off to confirm before they act ([Wood et al. 2018](https://pure.psu.edu/en/publications/milling-and-public-warnings/)). A 32×7 page holds about 224 characters, enough for all five elements in full words. So the spec below is a delta, not a redesign: same pages, same order, same grid. The changes are fields, wording, ordering inside a page, and two policies: what does not fit **pages instead of moving to speech only**, and **nothing raw or counted stands where a name fits**.

## What stays as it is

Most of what airs is right and stays:

- **The frame**: orange heading with two-line titles, clock, blue body, credits band, caption band and lower display line (LDL).
- **The type**: R08 lettering on the 32×7 grid.
- **Cuts** between pages.
- **The conditions board**: six audiences, sky-over-computer blends, fog for unknown.
- **The two Local Forecast parts** and their R08 period fragments ("CALM...CONSUMERS").
- **The Extended Forecast**: three panels, figures only for scheduled facts.
- **The vulnerability board**: R04 rows with CVE, product, KEV due and CVSS.
- **The defensive action page's split of obligations**: "US AGENCIES: REQUIRED BY…" against "ALL ORGANIZATIONS: RECOMMENDED".
- **The news desk's fact form** for CVE stories, introduced in the latest fixes.
- **The red bulletin**, with "NOT AN OFFICIAL EMERGENCY ALERT.".
- **Whole-statement correction parts.**
- **The one-line caption band.**
- **The forecast lexicon**, where no "safe", "clear" or "global" ever airs.

Every change below edits a field or a line inside one of these pages.

| User fault | Resolved by |
|---|---|
| 1. Lost information (headlines, audiences, radar outage, row severity/chance) | News kicker and facts form; whole board first (kept from the latest fixes); radar draws measured outages; board rows carry CVSS plus "EXPLOITED" in the chance slot |
| 2. Clashing text (caption vs credits and ticker; strip fragments) | Reserved bands (kept); correction as one old→new sentence held still; LDL stays still while narration speaks |
| 3. Raw CVSS vectors | Vectors never air on any surface; a guard refuses any aired string that matches `CVSS:\d` |
| 4. "REPORTED BY 2 OUTLETS" | Outlets named in the kicker, up to two; more go to credits and speech, never as a count in the body |
| 5. Watch page vs R08 | R08 banner with event, audience and expiry, 28-character inner field, asterisks in columns 1 and 32, then a blank row, then the period label flowing inline in body colour, with no repeat of the banner |
| 6. Vague consumer advisory | Model named in the title line; the full reviewed action wrapped over up to 4 lines |
| 7. Media outlook is a bare bar | Share with count, window in words, change only when a prior bin exists, the design's caveat on screen; no bar scaled to its own maximum |

## Four rules decide every page

### Keep the 32×7 grid, and page what does not fit

The design budgets in pixels. Body type is 42 px, measured glyph advances, with "no shrink below role". When a claim does not fit, the design removes the whole claim, shows an approved shorter variant, or falls back ([layouts.json:157,173](../design/PacketWeather-v0.21/production/layouts.json)). Long text "paginates at word boundaries; do not silently truncate CVE IDs, qualifiers, affected versions, source names or warning scope… Overflow eligible items rotate to subsequent blocks, not squeezed into tiny type" ([04-production.md:43](../design/PacketWeather-v0.21/04-production.md)).

The station's 32×7 grid comes from R08 itself. The R08 rows are at most 32 characters, with 7 rows to a page, and "THIS AFTERNOON...RAIN...HEAVY AT" is exactly 32 ([TWC Classics R08](https://twcclassics.com/view.php?file=4k-36-hour-forecast92)). docs/08 C12 records the station's lettering: 78 px cell, 54 px capitals, 45 px pitch.

**Recommendation: keep 32×7.** Larger lettering never breaks the design's rule, because 42 px is a floor ("no shrink below role"), not a cap. The legibility evidence favours the larger size for a stream watched on phones:

- The UK broadcast text standard sets a hard minimum of 26 HD lines of letter height and prefers 30 ([BCAP/ASA guidance](https://www.asa.org.uk/asset/20ED7615-F053-4165-91A180D8F2CE8E0C)).
- Practitioners report that lower thirds sized for TV are "just about impossible to read on a mobile device" ([Creative Cow](https://creativecow.net/?p=928132)).
- On small screens, clutter becomes a problem "at a much earlier point than on traditional TV" ([Knoche & Sasse](https://discovery.ucl.ac.uk/id/eprint/10060423/1/Sasse_sp66-knoche-prepub.pdf)).
- The station's 54 px capitals sit well clear of the BCAP floor. Capitals at 42 px type are estimated at about 30 px, at the floor; this depends on the face, and v0.21 leaves the final font unapproved.

What the station must stop doing is a different thing. docs/08 C12 sends overflow to the voice: "The description, the scores' issuers, the publication time and the recommendations' actions are spoken, not drawn." That conflicts with the design twice. The bindings say narration follows the "atomic visible claim group; never read undisplayed evidence as new claim" ([bindings.json:27](../design/PacketWeather-v0.21/production/narration/bindings.json)), and the design says "keep source and action visible" ([04-production.md:131](../design/PacketWeather-v0.21/04-production.md)).

The fix is the 4000's own mechanism. The Local Forecast ran over at least three pages with no page counter ([TWC Archive](https://www.twcarchive.com/wiki/Weather_Star_4000)). The design allows several pages of at least 10 s each within a slot. So:

- **Short form on screen, whole sentence in the voice.** That is the WeatherSTAR split, and it is design-legal because display text and spoken text are separate fields ([05-assets-audio.md:122](../design/PacketWeather-v0.21/05-assets-audio.md)).
- **No claim that is only in the voice.** Every spoken claim has a short form on the page.
- **A required field that does not fit takes a continuation page, never speech only.** Required fields are the action, the obligation and the affected product.

### Attribution: name the source; name the issuer inline only for instructions

There is a real conflict to settle. The design requires a credit on every sourced page: "one or two sources with dates per page… never suppress essential attribution" ([layouts.json:192](../design/PacketWeather-v0.21/production/layouts.json)). The 4000's routine pages carried no source line; the NWS was credited by a logo and by narration ([TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)).

The station already holds the right compromise. The credits band carries the page's sources, and narration opens once per page with "PacketWeather's forecast, based on observations from…" (D11). This spec keeps that and adds two rules from the warning research.

**First, the source is one of the five elements, and an instruction without its issuer invites milling.** The issuer therefore goes on the same line as any action or deadline ("CISA: APPLY VENDOR MITIGATIONS"). For news, the outlets go in the kicker, which is the design's own place for them: "source/date in heading or persistent lower strip" ([visual README:133](../design/PacketWeather-v0.21/references/visual/README.md)).

**Second, names, not counts.** The design counts only defined metrics, and "Independent corroboration is the number of known distinct origin families, not article count" ([02-intelligence.md:160](../design/PacketWeather-v0.21/02-intelligence.md)). The legibility research suggests naming the primary source and moving the rest to a place that is not time-bound; that is an inference, untested on TV ([broadcast legibility notes](https://www.asa.org.uk/asset/20ED7615-F053-4165-91A180D8F2CE8E0C)). The rule that follows:

- Name up to two sources on the body or kicker.
- A third or later source is named in the credits band and in speech.
- No "2 OUTLETS", "2 PROVIDERS" or "AND 1 MORE" in a body line.
- Credits list only the sources of claims drawn on that page. Today the vulnerability board credits "Guidance: OWASP Cheat Sheet Series" while drawing no OWASP line.

Source cues raise credibility whether a claim is true or false ([Vaccari et al. 2025](https://orca.cardiff.ac.uk/id/eprint/179734/7/vaccari-et-al-2025-credibility-as-a-double-edged-sword-the-effects-of-deceptive-source-misattribution-on-disinformation.pdf)). So the credit names the origin of the claim (CISA for a KEV date), not the outlet that repeated it.

### Product and impact first; CVE as reference; scores only on the organisational pages

Agency advisories share one order:

1. named vendor and product;
2. exploitation status;
3. the issue in plain words;
4. the action;
5. versions and reference.

CISA's alert title has the form "CVE-2023-26369 Adobe Acrobat and Reader Out-of-Bounds Write Vulnerability" ([CISA alert](https://www.cisa.gov/news-events/alerts/2023/09/14/cisa-adds-one-known-vulnerability-catalog)). CERT Polska wrote "Critical vulnerabilities in MikroTik RouterOS are being actively exploited. Immediate update recommended" ([CERT Polska](https://cert.pl/en/news/)).

Jargon and abbreviations measurably cut comprehension:

- under 25% of security advice is easy to understand ([ASIA CCS 2020](https://xin-xia.github.io/publication/asiaccs20.pdf));
- users struggle with information overload and technical jargon ([arXiv 2504.02109](https://arxiv.org/html/2504.02109v1));
- short messages "often rely on acronyms and shortcuts that reduce clarity" ([Carlson et al. 2024](https://pmc.ncbi.nlm.nih.gov/articles/PMC11424238/));
- hazard *impact* moved response most of all the content types tested ([PreventionWeb summary](https://www.preventionweb.net/news/hazard-impact-information-has-greatest-effect-how-people-respond-alerts)).

No study tests CVSS on lay viewers. This rule is carried over from hazard-warning and security-advice research.

Settled policy by page tier:

| Tier | Pages | CVE ID | CVSS | Vector |
|---|---|---|---|---|
| General | consumer, Local Forecast, Extended Forecast, LDL still lines, bulletin | reference line at the foot, or omitted | never | never |
| Organisational | vulnerability board and detail, defensive action, patch outlook, news fact form | on screen | "CVSS 9.8" with its issuer in credits or inline | never |
| Correction | strip and page | on screen | only a changed base score, in words | never |

The design wants the vector preserved in the record ([02-intelligence.md:143](../design/PacketWeather-v0.21/02-intelligence.md)). It does not ask for the vector on air. docs/08 records that the vector never aired as a claim; it reached the screen only through a correction.

### Federal deadlines carry their audience; the public gets "now"

CISA says KEV due dates bind federal civilian agencies only, and urges every organisation to "immediately address" KEV entries ([CISA KEV](https://www.cisa.gov/known-exploited-vulnerabilities)). BOD 26-04 replaced BOD 22-01 in 2026, with deadlines that vary by exposure and impact ([CISA bulletin](https://content.govdelivery.com/accounts/USDHSCISA/bulletins/41b445a)). A bare "DUE 2026-12-10" at the top of a page tells every viewer they may wait until then.

Rule: **every on-screen deadline is prefixed "US AGENCIES" or "US"**. That covers the board column heading, the news fact line and the defensive action header. Dates use one form on every page, "10 DEC", with the year shown only when it is not the current year. Consistency is one of the five warning-style attributes ([Mileti & Sorensen 1990](https://digital.library.unt.edu/ark:/67531/metadc1114590/m2/1/high_res_d/6137387.pdf)). Today's defensive action page shows "DUE 2026-12-10" and "REQUIRED BY 10 DEC" on the same screen.

## Page by page: keeps, changes and screens

Every example is set on the 32-column grid. Seven lines is the maximum; six under a correction strip. Products are drawn as published. Bracketed values are the live record's or illustrative.

### Current conditions board

**Keeps.**

- Six audience panels, three to a page. Each panel shows the audience, the blend icon, NOW, OUTLOOK and AS OF.
- The single-audience R02 page for an audience that stands out.
- The whole board airs before any forecast line (docs/08 "Conditions board", which fixed the three missing audiences).
- "NO NEW REPORTS" only with a fresh required-source set.

This is the design's scoped, separate-axis assessment ([04-production.md:137](../design/PacketWeather-v0.21/04-production.md)). R02's label-and-value columns ([R02](https://twcclassics.com/view.php?file=100sm)) are the right form.

**Changes.**

1. **Every UNKNOWN shows its reason figure, and an unknown audience never shows "0".** This replaces the R02 page's "EVENTS NOW 0" under "UNKNOWN", and the bare UNKNOWN panels for enterprise and internet infrastructure. "0" beside "unknown" reads as "nothing happening", and "Missing values are explicit… Do not infer safety from no report" ([04-production.md:31](../design/PacketWeather-v0.21/04-production.md)). The lexicon already holds short reason figures ("NOT COVERED", "OUT OF DATE", "NO RECENT UPDATE", "SOURCES DISAGREE"). Owner: products (panel row values), renderer `pages/conditions.rs` (the reason line, as the emerging-technology panel already draws it).
2. **The REPORTS row names the providers or takes the next row; no "2 PROVIDERS".** This applies the attribution rule above. Owner: renderer `pages/conditions.rs`.

R02 page, after:
```
UNKNOWN          EVENTS NOW
                 NOT COVERED
                 OUTLOOK  WATCH
                 ACTION
                    RECOMMENDED
                 AS OF 17:25
```
**Never airs:** "calm", "clear" or "safe" without a fresh required set; a global index; media volume moving a panel.

### Local Forecast and its watch banner

These are station pages. The design defines neither a Local Forecast nor a banner ([design intent notes](../design/PacketWeather-v0.21/references/visual/README.md), R08 rows 61–67). docs/08 records that the station maps them onto the conditions and patch products. Settle this by designing them from R08 and from CAP, not from v0.21 alone.

**Keeps.**

- Two parts: now-lines lead the conditions slot, ahead-lines the patch slot.
- R08 fragments built from the lexicon: "CALM...CONSUMERS, DEVELOPERS", "VISIBILITY POOR...EMERGING TECHNOLOGY", "CLEARING...GITHUB". The nested ellipsis is period-correct before September 1993 ([TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)).
- One spoken opener naming the page's sources.
- Refusals by name.

**Changes (fault 5).**

1. **The banner states event, who and until when.** It replaces the bare "* CYBER WATCH *".
   - R08's banner gives the event and its window ("URBAN AND SMALL STREAM FLOOD WATCH THIS AFTERNOON AND EVENING"). The area is implicit because the page is local ([R08](https://twcclassics.com/view.php?file=4k-36-hour-forecast92)). A cyber station has no implicit area: the audience is the area.
   - CAP pairs `event` with `areaDesc` and `expires` ([OASIS CAP 1.2](https://docs.oasis-open.org/emergency/cap/v1.2/CAP-v1.2.html)).
   - The design says "Scope and as-of time accompany every warning" ([04-production.md:31](../design/PacketWeather-v0.21/04-production.md)).
   - Form: lexicon phrase + "FOR" + audience names + "UNTIL" + the outlook's valid-until date (`outlook_valid_until_unix`). The date is never "THIS EVENING" unless the evidence ends this evening.
   - Wrap to a 28-character inner field, centred, with `*` in columns 1 and 32 on every row, at most 3 rows.
   - Owner: contracts (`LocalForecast::alert` gains the scope list and valid-until), products `forecast.rs` (banner text), renderer `pages/forecast.rs` (asterisk frame, centring).
2. **A blank row follows the banner** (R08). Owner: renderer.
3. **The period label flows inline, in body colour.** It replaces the gold label alone on its row. R08 sets the label and its text in one colour on one row, wrapping at 32. Today the label stands alone because the first fragment did not fit after it. Text now flows word by word after the label; fragments stay atomic for packing (a fragment never splits across pages). Owner: renderer `pages/forecast.rs`.
4. **The body never repeats the banner.** It replaces "CYBER WATCH...ENTERPRISE, DEVELOPERS, INTERNET INFRASTRUCTURE" directly under the banner. Audiences named in the banner leave the body. What remains is the rest of the outlook, the deadlines and the chance lines. Owner: products `forecast.rs`.

Watch page (patch slot), after:
```
* CYBER WATCH FOR ENTERPRISE,  *
*   DEVELOPERS AND INTERNET    *
* INFRASTRUCTURE UNTIL 17 DEC  *

TONIGHT...DISTURBANCE ON THE
HORIZON...CONSUMERS, CRITICAL
INFRASTRUCTURE.
```
Now page (conditions slot), after:
```
THIS EVENING...CALM...CONSUMERS,
DEVELOPERS. VISIBILITY POOR...
EMERGING TECHNOLOGY. CLEARING...
GITHUB.
```
**Fallback:** with no watch or warning there is no banner. With nothing to say, the page is refused by name, as today. **Never airs:** a banner without audience or expiry; an official-alert look or tone ([layouts.json:174](../design/PacketWeather-v0.21/production/layouts.json)); "storm" before the severe gate is calibrated.

### Extended Forecast

**Keeps everything.** Three R03 panels show day, blend, condition and up to two figures ("1 US FEDERAL DEADLINE", "NO DEADLINES SET"). R03 is "for comparable outlooks, not an invented multi-day prediction" ([visual README:21-27](../design/PacketWeather-v0.21/references/visual/README.md)), and the panels show only scheduled facts. The panel foot is R03's "Lo Hi" slot, where a count is the period form ([R03](https://twcclassics.com/view.php?file=4k-extended-forecast91)). The names belong to the banner and lines the viewer has just seen.

**One change: the audience line names one or two audiences** ("OVER ENTERPRISE"), and uses the count only for three or more. Owner: products `forecast.rs`.

**Owner override (2026-12-10).** On review the owner judged counts on these panels not descriptive ("a number of audiences with advisories"). This overrides the keep above: the panels name what they count. Audiences use short forms ("ENTERPRISE, DEVELOPERS, INTERNET INFRA"), deadlines name their products ("US DUE: EXCHANGE SERVER"), and a count appears only beside names when they do not all fit ("US DUE: SECURE EMAIL GATEWAY +3"), never alone. Recorded in docs/08 "Names, not counts".

### Internet radar

**Keeps.**

- The map.
- The legend (OUTAGE, PART, ENDED, INCOMPLETE / NO DATA).
- The provider incident table with "NO LOCATION", status, the provider's own severity and the update time.
- The credits note "PROVIDER REPORTS: NO PLACE TO MARK ON THE MAP".

All of this matches "coverage, interval, attribution; unknown regions hatched; no attack arrows" ([02-intelligence.md:90](../design/PacketWeather-v0.21/02-intelligence.md)).

**Changes (fault 1).**

1. **Measured outages are drawn and listed.** Live revision 2034 held "IODA measures a connectivity drop in Tunisia (TN)", ongoing, yet the radar showed only two GitHub rows. The design's radar *is* measured connectivity: "Reduced connectivity has been observed in {region}, according to {source}" ([catalog.json:95](../design/PacketWeather-v0.21/production/narration/catalog.json)). Shade the country, and add a table row: country, "CONNECTIVITY DROP", ongoing or ended, the start of the window, with the measurer named in credits. The raw IODA magnitudes stay out, as docs/08 already rules. Owner: newsroom (publish typed country, ongoing flag and window, which it already holds), products views, renderer `pages/radar.rs` and `radar_map.rs`.
2. **Two rows for one provider name their components.** Two "GitHub RESOLVED" rows cannot be told apart. Use the component as the provider names it ("COPILOT"). Owner: newsroom (component field), renderer.

Table, after:
```
MEASURED      STATUS    SINCE
TUNISIA       DROP      18:30
PROVIDER      STATUS    UPDATED
GITHUB        RESOLVED  19:00
 COPILOT
GITHUB        RESOLVED  17:32
```
**Never airs:** cause or attribution of an outage ([02-intelligence.md:95](../design/PacketWeather-v0.21/02-intelligence.md)); simulated attack paths; raw scores.

### Vulnerability board

**Keeps.**

- R04 rows: CVE in yellow, KEV mark and due date on the right, the product as published under the CVE, and the CVSS score right-aligned.
- Three entries a page.
- The footer "A CATALOG LISTING IS NOT A NEW ATTACK.".

R04 is "aligned plain text rows… no modern cards" ([visual README:35](../design/PacketWeather-v0.21/references/visual/README.md)).

**Changes (faults 1, 3).**

1. **Severity on every row.** "CVSS 9.1" on the product's last row, as added on 2026-12-10. Lock it with the existing test.
2. **The chance slot says "EXPLOITED", not blank.** The design's row includes `epss_claim_id` ([layouts.json:329-334](../design/PacketWeather-v0.21/production/layouts.json)). D12 keeps EPSS off a KEV-listed card, because a listing is observed exploitation. The viewer should see the stronger fact, not a gap. A card that is not on the KEV list shows "31% CHANCE IN 30 DAYS" with the model date in credits, as FIRST states it. Owner: renderer `pages/vulnerabilities.rs`.
3. **The column heading reads "US DUE", not "KEV DUE".** This follows the deadline rule above. Owner: renderer.
4. **One date form.** "13 DEC" replaces "2026-12-13". Owner: renderer `cg`.

Board, after:
```
CVE AND PRODUCT  ■EXPLOITED US DUE
CVE-2026-136858 ■       13 DEC
JetBrains TeamCity    CVSS 9.1
CVE-2026-147577 ■       13 DEC
FORTINET FortiAnalyzer AND
FortiManager          CVSS 9.6
```
(The first line is the small metadata heading, not a 32-cell row.)

### Vulnerability detail

**Keeps.** The CVE, then the product on up to 2 lines, then label-and-value rows: KEV listing, KEV due, CVSS with its version, fix. "KNOWN RANSOMWARE USE" is drawn beside the identifier.

**Changes.**

1. **An impact line.** The KEV `vulnerabilityName` carries the class ("Authorization Bypass Through User-Controlled Key"). A reviewed table maps the class to a short form ("AUTHORIZATION BYPASS"), the way `KEV_ACTION_SCREEN` already maps actions. A class not in the table gets no line; nothing is cut from prose. Owner: newsroom `rules.rs` / `vulns`.
2. **The action, drawn with its issuer.** "CISA: APPLY VENDOR MITIGATIONS" replaces "spoken, not drawn". The design says to "keep source and action visible". Owner: renderer `pages/vulnerabilities.rs`, using `display_action`.
3. **"KEV□" goes, and the dates read "US DUE 13 DEC"**, as on the board.

Detail, after:
```
CVE-2026-136858
JetBrains TeamCity
AUTHORIZATION BYPASS
LISTED 10 DEC    US DUE 13 DEC
CVSS 9.1 V3.1     BY JETBRAINS
FIX       NOT ESTABLISHED
CISA: APPLY VENDOR MITIGATIONS
```
Under a correction strip, the FIX row moves to a continuation page, never into speech only. **Never airs:** the vector; EPSS beside a KEV listing; a KEV addition read as a new attack ([05-assets-audio.md:113](../design/PacketWeather-v0.21/05-assets-audio.md)).

### Defensive action (patch detail)

**Keeps.** The two obligations on separate lines, "US AGENCIES: REQUIRED BY 10 DEC" and "ALL ORGANIZATIONS: RECOMMENDED". This matches the design's "distinguish recommendations from mandatory obligations" ([03-impact.md:11](../design/PacketWeather-v0.21/03-impact.md)) and CISA's own framing.

**Changes.**

1. **Product first, then status.** The CVE moves to the second line with "EXPLOITED". This is the agency order (product → status → action).
2. **The action line is drawn.** It is missing from the after-fix frame. Add the catalog's "or discontinue use" clause when the action contains it and the reviewed table has a screen form for it.
3. **Drop the top-right "DUE 2026-12-10".** It repeats the federal date as if it were general.

Owner: renderer `pages/patches.rs`; newsroom `rules::KEV_ACTION_SCREEN` (second clause).

After:
```
MICROSOFT EXCHANGE SERVER
CVE-2026-145693 · EXPLOITED
CISA: APPLY VENDOR MITIGATIONS
OR STOP USING THE PRODUCT
US AGENCIES: REQUIRED BY 10 DEC
ALL ORGANIZATIONS: RECOMMENDED
```
The patch outlook table (vendor and product · fixed version · deadline, "NONE STATED") keeps its form. Its deadline column heading becomes "US DUE" when the date is a KEV date. **Never airs:** universal update availability ([02-intelligence.md:89](../design/PacketWeather-v0.21/02-intelligence.md)); "ACTION REQUIRED" for the public; "overdue".

### Consumer advisory

**Keeps.** One advisory a page, the issuing source visible, the reviewed action library and "PacketWeather advice" in credits. This is the design's "plain-language guidance with… visible issuing source" ([visual README:132](../design/PacketWeather-v0.21/references/visual/README.md)).

**Changes (fault 6).**

1. **Name the model when the advisory names one.** It replaces "HOME ROUTER ADVISORY". The live title is "Vulnerabilities in SDMC NME5410_MESH router software", and `name_model` already extracts the model for speech. Personalisation, the viewer recognising "that is my router", is the strongest predictor of compliance ([Carlson et al. 2024](https://pmc.ncbi.nlm.nih.gov/articles/PMC11424238/)). Extend the same title rule to other categories with a product in the title ("ADOBE ACROBAT AND READER"). Without a product, fall back to the category title as today.
2. **Draw the full reviewed action, wrapped on up to 4 lines.** It replaces the one-line `display_action` ("CHECK FOR ROUTER FIRMWARE"). The research asks for "clear protective actions" in full spelling ([Carlson et al. 2024](https://pmc.ncbi.nlm.nih.gov/articles/PMC11424238/)), and NCSC's consumer style is a full imperative ([NCSC](https://ncsc.gov.uk/collection/top-tips-for-staying-secure-online/install-the-latest-software-and-app-updates)). Use `model_action` when a model is named. The one-line form remains the fallback when the full action does not fit.
3. **Merge issuer and date into one kicker line** to make room.

Owner: products `consumer.rs` / `display.rs` (form and lines), `production/consumer-actions.json` (a product rule per category), renderer `pages/item.rs` (allow 4 action lines).

After (6 lines, so it also fits under the strip):
```
SDMC NME5410_MESH ROUTER
CERT POLSKA ADVISORY · 8 DEC
CHECK THE MAKER'S WEBSITE OR
APP FOR A FIRMWARE UPDATE FOR
THE SDMC NME5410_MESH AND
INSTALL IT.
```
**Never airs:** a CVE count or score; a category action when the advisory names a model; invented impact ("attackers can take over") that is not in the record.

### News desk

**Keeps.** One story a page with the fact form (product, CVE, CVSS, exploited and due dates) from the latest fixes. Stories with no form are refused by name. "ATTRIBUTED REPORTING, NOT STATION FINDINGS" stays in credits. Journalism stays attributed reporting ([02-intelligence.md:27](../design/PacketWeather-v0.21/02-intelligence.md)).

**Changes (faults 1, 4).**

1. **The outlets and date go in the kicker, named, up to two.** This replaces the kicker "10 DEC" and the body line "BY THE HACKER NEWS AND 1 MORE". Owner: products `headlines.rs` / `display.rs`.
2. **"KNOWN EXPLOITED" sits with the product,** and the dates become "LISTED 10 DEC · US DUE 13 DEC".
3. **Stories without a CVE keep their headline whole, wrapped.** Example: "PATCH NEWS FOR MICROSOFT: NEW SECURITY UPDATES". The headline never drops to outlet-only (the sheet-1 fault).

After (6 lines):
```
THE HACKER NEWS AND
BLEEPINGCOMPUTER · 10 DEC
FORTINET FORTIANALYZER AND
FORTIMANAGER: KNOWN EXPLOITED
CVE-2026-147577 · CVSS 9.6
LISTED 10 DEC · US DUE 13 DEC
```
Spoken: "The Hacker News and BleepingComputer report that CISA listed CVE-2026-147577…", the design's "Reuters reports…" pattern ([02-intelligence.md:174](../design/PacketWeather-v0.21/02-intelligence.md)). **Never airs:** outlet-only pages; counts of outlets in the body; article photographs.

### Media outlook (fault 7)

**What it showed before.** The first station golden (commit a205b90, `crates/renderer/tests/golden/media.png`) drew each topic with "2.07% (1,204 OF 58,210)", the heading "SHARE OF INDEXED ARTICLES (%)" and a window line. The C12 period-fidelity change made matched counts "spoken, not drawn" (`pages/trends.rs`: "matched counts are spoken, not drawn"). It also kept "bars scaled to the largest". With the design's single topic, the largest bar is always the only bar, so a 0.6% share fills the whole panel. The page now says less than before, and what it draws misleads.

**What the design and data support.** The design's media item is one topic with `metric_claim_id` and up to 96 `points[]` on a `chart_and_legend`, computed as "sum matched / sum monitored × 100 over same fixed query and bins… denominator > 0… not public opinion or incidence" ([layouts.json:596-630](../design/PacketWeather-v0.21/production/layouts.json); [02-intelligence.md:92](../design/PacketWeather-v0.21/02-intelligence.md)). The required caveat is "News coverage is not a measure of technical severity" ([catalog.json:369-370](../design/PacketWeather-v0.21/production/narration/catalog.json)). Legibility research says the screen should show the values the voice reads ([Bergen et al. 2005](https://www.sciencedaily.com/releases/2005/04/050429130701.htm)). The live `views.media` holds one query: matched 48, total 8,031, window 23:45 UTC 9 Dec to 15:15 UTC 10 Dec.

**Keeps.**

- One topic (the design's single fixed query).
- The share at one decimal.
- The base and window in the footer.

**Changes.**

1. **Show the count beside the share.** This reverses "spoken, not drawn" for the denominator: "48 OF 8,031 ARTICLES". BCAP counts numbers as spoken words, so the line adds about 1 s of hold time ([BCAP](https://www.asa.org.uk/asset/20ED7615-F053-4165-91A180D8F2CE8E0C)), well inside the 60 s slot.
2. **State the window in words, on the body** ("23:45 9 DEC TO 15:15 10 DEC UTC").
3. **No bar scaled to its own maximum.** With one topic, draw text rows. Draw the design's time series only when two or more bins exist, with an explicit axis.
4. **Change against the prior window only when the data has it.** The GDELT adapter keeps each reported bin (docs/08 "GDELT"), but the published view aggregates them. Publish the bins as `points[]`, as the design asks. The page then shows "EARLIER: 0.4% (16:00–23:45)" when a prior bin exists, and "CHANGE: NOT MEASURED" otherwise. A missing bin is unreported, never zero.
5. **No "what drives it" line.** TimelineVolRaw returns volumes, not stories, and the design keeps media coverage separate from impact ([visual README:138](../design/PacketWeather-v0.21/references/visual/README.md)). Naming news-desk stories here would invent a causal link.
6. **The caveat on screen as the last lines.**

Owner: newsroom (publish per-bin points), products (`MediaItem` points, display lines), renderer `pages/trends.rs` (text rows, drop self-scaled bar).

After:
```
CYBERSECURITY IN THE NEWS
0.6% OF MONITORED ARTICLES
48 OF 8,031 ARTICLES
23:45 9 DEC TO 15:15 10 DEC UTC
CHANGE: NOT MEASURED
NEWS COVERAGE IS NOT A MEASURE
OF TECHNICAL SEVERITY.
```
**Never airs:** a share without its denominator; a bar implying scale it does not have; media volume as a weather or severity claim.

### Weekly trends

**Keeps.** Stepped KEV-addition bars per day, labelled units and dates, and the catalog total. This matches "stepped bars with labeled units, dates and source" ([visual README:139](../design/PacketWeather-v0.21/references/visual/README.md)).

**Changes.**

1. **The comparison carries both counts.** The design says "report counts, percent only when prior > 0, comparison periods labeled" ([02-intelligence.md:85-86](../design/PacketWeather-v0.21/02-intelligence.md)). So "11 THIS WEEK · [N] LAST WEEK", not "up from last week".
2. **The required caveat as the footer note:** "CATALOG ADDITIONS ARE NOT ATTACKS." (35 characters, inside the 43-character note limit).

Owner: products (trend sentence), renderer `pages/trends.rs`.

### Urgent bulletin

**Keeps.** The R06 red field and its line order: "<STATION> CYBER BULLETIN", "FOR <AUDIENCE>", headline, "ACTION:", expiry, "NOT AN OFFICIAL EMERGENCY ALERT.". The issuer is the credit; the issue time is the as-of. This matches "actual issuer, audience, expiry and action; no official branding" ([visual README:142](../design/PacketWeather-v0.21/references/visual/README.md)).

**Changes.**

1. **Page instead of refusing.** A headline and action longer than one screen continue on a second 10 s page inside the 30 s budget ([04-production.md:43,111](../design/PacketWeather-v0.21/04-production.md)). Today the bulletin is refused, so the most urgent item is the one most likely to be lost.
2. **The headline in the Weatherscan R12 form,** one plain sentence naming issuer, event and product ([R12](https://twccfiles.com/updates/2020/01/16/wls%20weather%20bulletin.jpg)).

Owner: products `bulletin.rs` (pages), renderer `pages/bulletin.rs`.

After (page 1 of 2):
```
PACKETWEATHER CYBER BULLETIN
FOR ENTERPRISE ORGANIZATIONS
CISA EMERGENCY DIRECTIVE:
[PRODUCT] UNDER ATTACK
ACTION: [ISSUER'S SCREEN FORM]
UNTIL 12 DEC 18:00 UTC
NOT AN OFFICIAL EMERGENCY ALERT.
```

### Correction strip and correction page

**Keeps.**

- The strip at the body foot, persistent for the block (the design's "persistent correction strip with explicit old/new claim", [visual README:143](../design/PacketWeather-v0.21/references/visual/README.md)).
- The correction page with the earlier and corrected statements, the issue time and "THIS REPLACES THE EARLIER STATEMENT".
- Only a changed base score is a correction, and vectors are stripped from stored ones (docs/08, 2026-12-10).

**Changes (faults 2, 3).**

1. **The strip shows one sentence holding old and new, still.** This replaces the cycling "WAS:" and "NOW:" parts. Example: "CVE-2026-0001 CVSS 3.1 base score corrected from 9.8 to 7.2 (CVE Program)". The design's "explicit old/new claim" is met by one sentence. Updating text beats scrolling text for recall ([Brechman et al. 2015](https://researchportal.murdoch.edu.au/esploro/outputs/journalArticle/Which-ticker-format-works-best-Effects/991005542419807891)). Scroll only if the one sentence exceeds the strip. Owner: contracts `CorrectionItem::aired_form`, renderer overlays.
2. **The page is set in R08 lettering, in words.**

Correction page, after:
```
CORRECTION · ISSUED 15:35 UTC
CVE-2026-0001 SEVERITY SCORE
WAS: CVSS 3.1 BASE 9.8
NOW: CVSS 3.1 BASE 7.2
FROM: CVE PROGRAM
THE EARLIER REPORT IS WITHDRAWN.
```
**Never airs:** vectors; a correction where nothing a viewer saw changed; history rewritten without the old claim.

### Ticker / lower display line

> **Declined by the user (10 Dec 2026): "i like the crawl".** The crawl stays as it airs. The cycle of still facts below is not implemented; checklist item 8 is withdrawn. The vector and count guard still applies to every ticker entry.

The design specifies no ticker content. It says only that entries are approved, revision-bound and invalidated by a correction ([layouts.json:1031-1036](../design/PacketWeather-v0.21/production/layouts.json)). Settle the gap from the 4000 and the ticker research:

- The 4000 LDL showed **one current fact a line**: "LIGHT RAIN AND FOG", "WIND: SE 5 MPH" ([R04](https://twcclassics.com/view.php?file=hkyfu)).
- Updating tickers beat scrolling ones for recall ([Brechman et al. 2015](https://researchportal.murdoch.edu.au/esploro/outputs/journalArticle/Which-ticker-format-works-best-Effects/991005542419807891)).
- Extra unrelated elements cost about 10% of recalled facts ([Bergen et al. 2005](https://www.sciencedaily.com/releases/2005/04/050429130701.htm)).
- Recall was "noticeably better for non-scrolling tickers" ([ANZCA 2010](https://www.snurb.info/node/1352)).

**Keeps.** The tall band, the five still lines alternating with the crawl, statements that end with their own sources, and the calm-day line "No report is not the same as no risk.".

**Changes.**

1. **A fixed still cycle of station facts, each one whole line** of at most about 57 cells at the 52 px role, never a continuation. This replaces lines such as "Clearing at GitHub, with its incident resolved:" ending on a colon with the rest on the next line. A statement longer than one line goes to the crawl. The cycle is the cyber analogue of "Conditions at…":
   1. the strongest active watch, with audience and expiry;
   2. the next US federal deadline, with product;
   3. this week's KEV count;
   4. provider and measured outages, by name;
   5. the latest consumer action, by product.
2. **Still lines while narration speaks; the crawl only in gaps.** The crawl then carries only low-stakes items: the music credit and the source-coverage notes.
3. **Every ticker string passes the same vector and count guard** as the pages.

Owner: products `ticker.rs` (cycle, whole-line forms), renderer `ticker.rs` (mode by speech state).

Still lines, after (52 px role, not the 32-cell grid):
```
Cyber watch: enterprise, developers, until 17 Dec - CISA
Next US deadline: Exchange Server, 10 Dec - CISA
Exploited this week: 11 catalog listings - CISA
Connectivity drop in Tunisia, ongoing - IODA
Home users: update Adobe Acrobat Reader - JPCERT/CC
```

### Captions

**Keeps.**

- One 36 px line in the reserved band.
- Text derived from the approved narration, mixed case.
- Splitting at the band's real width, about 150 words a minute.
- At least 12 px clearance from the credits and the LDL.

This meets FCC 79.1(j)(2)(iv): captions "shall not block… featured text (e.g., weather or other news updates, graphics and credits)" ([47 CFR 79.1](https://www.law.cornell.edu/cfr/text/47/79.1)). It also stays under the 160–180 wpm ceiling ([Clevercast/BBC](https://clevercast.com/bbc-subtitling-guidelines)), and mixed case is preferred ([DCMP](https://dcmp.org/learn/captioningkey)).

**Change: none to the band.** The clash the user saw is resolved by the strip and LDL changes. With both held still during speech, the bottom of the screen shows at most one moving text element (none, in fact) instead of three. The band also takes a full-width box while a cue is up, so the box does not change size between cues. Owner: renderer.

### Credits band

**Keeps.** Two lines: SOURCES, the note, AS OF and PAGE; the 36 px role; station attribution for assessments ("PACKETWEATHER ASSESSMENT BASED ON…").

**Changes.**

1. **Credit only claims drawn on the page.** This drops OWASP on a board without an OWASP line.
2. **Names, never internal IDs** (kept).
3. **Two names, then the overflow page or the ledger, as the design rules.** This replaces the 30 px long-list fallback. With issuers inline on action lines, the band rarely needs more.

Owner: products `sources.rs`.

### Station ID and Up next

No change. They carry no sourced claims, and their forms match R10/R11.

## The order of work follows what viewers lose today

| # | Change | Fault | Owner (text form vs layout) |
|---|---|---|---|
| 1 | Consumer: model named, full action on up to 4 lines | 6 | products `consumer.rs`/`display.rs`, `consumer-actions.json`; renderer `pages/item.rs` |
| 2 | Watch banner: event + audiences + until, R08 frame, blank row, inline label, no repeat | 5 | contracts `LocalForecast::alert`; products `forecast.rs`; renderer `pages/forecast.rs` |
| 3 | Vector and count guard on every aired string (pages, strip, ticker, speech) | 3, 4 | products (`Presenter::check` refusal); newsroom `corrections.rs` (kept) |
| 4 | News: outlets named in the kicker, no counts, headline whole for non-CVE stories | 1, 4 | products `headlines.rs`/`display.rs` |
| 5 | Defensive action: product first, action drawn, no general DUE | 1 | renderer `pages/patches.rs`; newsroom `rules::KEV_ACTION_SCREEN` |
| 6 | Media: count, window, caveat, no self-scaled bar; publish bins | 7 | newsroom (points); products; renderer `pages/trends.rs` |
| 7 | Radar: draw and list measured outages; component names | 1 | newsroom (typed outage fields); products views; renderer `pages/radar.rs`, `radar_map.rs` |
| 8 | LDL: fixed whole-line still cycle; still while speaking | 2 | products `ticker.rs`; renderer `ticker.rs` |
| 9 | Correction strip: one old→new sentence, held still | 2 | contracts `CorrectionItem::aired_form`; renderer overlays |
| 10 | Vulnerability board and detail: "US DUE", EXPLOITED/EPSS slot, impact line, action line | 1 | newsroom (impact class table); renderer `pages/vulnerabilities.rs` |
| 11 | Conditions: unknown reason figure, no "0" beside UNKNOWN, providers named | 1 | products; renderer `pages/conditions.rs` |
| 12 | Continuation pages for required fields instead of "spoken, not drawn"; bulletin pages | 1 | products `pack.rs`, `bulletin.rs`; renderer `pages/item.rs`, `pages/bulletin.rs` |
| 13 | One date form ("10 DEC") everywhere | consistency | renderer `pages/cg.rs` |
| 14 | Credits only for drawn claims | 4 | products `sources.rs` |
| 15 | Trends: both counts and the caveat note | — | products; renderer `pages/trends.rs` |

Each departure from v0.21 needs its docs/08 entry with the reason:

- the Local Forecast banner as a station page;
- "spoken, not drawn" retired;
- the LDL content cycle;
- the media counts drawn again.

The owner files listed come from docs/08 and the crate layout. The code was not traced change by change.

## Conclusion

This review says the station's look was never the problem. Its information was thinned by three habits:

- **fitting by substitution**: a count for names, a category for a model, a stock phrase for an action;
- **moving required facts into the voice**;
- **letting machine strings through**: vectors, unscaled bars.

The cure is the same on every page, and it is both period-faithful and design-faithful. On the 4000's grid, name the specific thing, say who it binds, and give the action with its issuer. Let time, meaning more pages, absorb what does not fit, as the 4000 and v0.21 both did.

What remains uncertain:

- No study tests CVE IDs or CVSS on lay cyber audiences. The tiering above is carried over from hazard-warning research.
- The banner's "UNTIL" date depends on the outlook's validity window being right.
- The media change line waits on the newsroom publishing the bins GDELT already returns.
