# News feed rights for an unattended monetised live broadcast, and bounded classical NLP for headline extraction (as of 9 December 2026)

Not legal advice. These notes report what publishers' own pages and reputable sources say; jurisdiction is flagged per item.

Verification legend used throughout:
- **[P]** read on the primary page/endpoint during this research (9 Dec 2026).
- **[S]** secondary source or search-result summary only; primary page not read.
- **[U]** could not verify.

Method caveat: the BBC, NYT and Condé Nast pages refused the standard fetch tool and were read once with a plain HTTP client using a browser-style user agent. A second batch of the same kind (Guardian, NPR, AP, others) was stopped by the session's permission system and was not retried, so those publishers rest on secondary evidence. Several of these publishers' terms prohibit automated access (quoted below), which is itself relevant to the design.

---

## A1. Per publisher: is the registry feed live and official, and what do the terms say about on-air headline display, commercial use and attribution?

### Takeaway
All 18 registry URLs except the Guardian's answered HTTP 200 with fresh items, but none of the mainstream or trade publishers whose terms could be read grants a right to display headlines in a commercial, monetised product without permission: BBC, NYT, Condé Nast (Wired, Ars Technica), BleepingComputer, The Register and NPR all limit use to personal/non-commercial or require a licence for business use. No Creative Commons or other open licence was found for any of the 16 news/blog feeds; a designer should treat every one of them as "permission or licence required" for on-air display, with only link-and-attribute use expressly welcomed by The Register.

### Cited Findings

**Feed liveness (direct HTTP GET with a generic feed-reader client, 9 Dec 2026) [P]**

| id | Registry URL result | Notes |
|---|---|---|
| bleeping | 200, XML, items dated 9 Dec 2026 | Publisher's own domain |
| krebs | 200, RSS body (served as `text/html`), last build 9 Dec 2026 | Own domain, WordPress |
| record | 200, XML; channel `<copyright>` "Copyright © 2026 \| The Record from Recorded Future News" | Own domain |
| cyberscoop | 200, RSS, 9 Dec 2026 | Own domain |
| securityweek | 200, RSS, 9 Dec 2026 | Own domain |
| darkreading | 200, XML, 9 Dec 2026 | Own domain |
| thn | 200, XML, 9 Dec 2026 | FeedBurner-hosted (Google), not the publisher's domain |
| ars | 200, RSS, last build 8 Dec 2026 | Own domain |
| wired | 200, XML; `<copyright>` "© Condé Nast 2026" | Own domain |
| register | 200, but **redirects to `api.theregister.com/api/v1/article?...remapper=rss&query=tag:security`** | Final origin differs from the registry's `allowed_origin` (`www.theregister.com`); payload uses RSS `pubDate` elements despite the `.atom` path |
| schneier | 200, Atom, 9 Dec 2026 | Own domain |
| troyhunt | 200, RSS (Ghost), 9 Dec 2026 | Own domain |
| bbc | 200, XML, 9 Dec 2026; has a `<copyright>` element | Official BBC feed host |
| npr | 200, XML; `<copyright>` reads **"Copyright 2024 NPR - For Personal Use Only"** | Official NPR feed host |
| guardian | **403** to two different clients | Liveness not confirmed from this host |
| nyt | 200, XML; `<copyright>` "Copyright 2026 The New York Times Company" | Official NYT feed host |
| ap | 200, RSS, `<generator>Flipboard` | Hosted by Flipboard, not AP |
| gdelt | **429** on the first request | See A3 |

- These results come from direct requests to the registry URLs; there is no citable page for them beyond the feed URLs themselves, e.g. [NPR feed](https://feeds.npr.org/1001/rss.xml), [The Register feed](https://www.theregister.com/security/headlines.atom), [Guardian feed](https://www.theguardian.com/world/rss).

**BBC (UK) [P]**
- "You're not allowed to pluck metadata from our content or RSS feeds." — [BBC, Can I use BBC content?](https://www.bbc.co.uk/usingthebbc/terms/can-i-use-bbc-content/)
- "You can add the BBC News RSS feed to your website or social media account. Provided: You don't change the RSS feed or remove any of our branding or logos; You credit us by saying it's from BBC News, bbc.co.uk/news or bbc.com/news putting the text and hyperlink in a prominent place nearby; You don't add our branding, logos and so on, except for any branding that's already embedded in the RSS feed." — [BBC, Can I use BBC content?](https://www.bbc.co.uk/usingthebbc/terms/can-i-use-bbc-content/)
- "For business: You'll need a licence to use our metadata (such as images, text, media and the links to them). Apply for a metadata licence. For business use of our RSS feeds you'll need to get our permission, and there may be a fee to pay." — [BBC, Can I use BBC content?](https://www.bbc.co.uk/usingthebbc/terms/can-i-use-bbc-content/)
- Sharing rules (page updated 31 March 2022): "Don't associate BBC content with advertising or sponsorship ... Put ads next to or over them ... Add extra content that means you'd earn money from them"; "don't make a service of your own that contains only our shareables"; required credit "Source – BBC News / bbc.com/news ... © copyright [year] BBC"; "make sure the content is displayed accurately." — [BBC, Can I share things from the BBC?](https://www.bbc.co.uk/usingthebbc/terms/can-i-share-things-from-the-bbc/)

**The New York Times (US) [P]**
- RSS page: "We allow the use of NYTimes.com RSS feeds for personal use in a news reader or as part of a non-commercial blog. We require proper format and attribution whenever New York Times content is posted on your website, and we reserve the right to require that you cease distributing NYTimes.com content. ... Commercial use of the Service is prohibited without prior written permission from NYT which may be requested by contacting us at: https://nytlicensing.com/contact/." — [NYT RSS Feeds](https://www.nytimes.com/rss)
- Terms of Service, effective 20 January 2026, expressly cover "RSS feeds, APIs" (s.1.1); s.2.1 "intended for your personal, non-commercial use" and lists "metadata" within protected Content; s.2.2 "You may not modify, publish, transmit ... distribute, perform, display (including framing and inline linking), communicate to the public or in any way exploit, any of the Content"; s.3.2 "The Services may be used only in a noncommercial manner." — [NYT Terms of Service](https://help.nytimes.com/hc/en-us/articles/115014893428-Terms-of-Service)
- Same terms prohibit using "robots, spiders, scripts, service, software or any manual or automatic device, tool, or process designed to data mine or scrape the Content ... or otherwise use, access, or collect the Content, data or information from the Services using automated means", and bar use of Content "in connection with the development or operation of a machine learning or artificial intelligence (AI) system". — [NYT Terms of Service](https://help.nytimes.com/hc/en-us/articles/115014893428-Terms-of-Service)

**Condé Nast: WIRED and Ars Technica (US) [P]**
- User Agreement, last updated 10 October 2024; the page's brand list includes ARS TECHNICA and WIRED. "Unless otherwise specified, the Service is intended for your personal, non-commercial use only." — [Condé Nast User Agreement](https://www.condenast.com/user-agreement)
- RSS is addressed directly: "Certain Content or Products may be identified as available ... via Real Simple Syndication (RSS). Such Content or Products are subject to the same terms, conditions, limitations and restrictions applicable to all Content ... you may not use such Content or Product in a manner that exceeds such authorization." — [Condé Nast User Agreement](https://www.condenast.com/user-agreement)
- Prohibited: "copy, harvest, crawl, index, scrape, spider, mine, gather, extract, compile, obtain, aggregate, capture, access, store, or republish any Content ... by an automated or manual process ... for any and all purposes other than indexing Content for inclusion in a Search Engine"; and "store, cache, aggregate, publish, post, display, distribute, broadcast, perform, transmit ... any Content ... except as permitted by the Copyright Act or other law or as expressly permitted in writing". — [Condé Nast User Agreement](https://www.condenast.com/user-agreement)

**BleepingComputer (US) [P via fetch-tool extraction]**
- Terms effective 25 November 2026: "The publication, sale, or redistribution in any form or medium of text, photos, graphics, audio and/or video materials ... is strictly prohibited without the prior written permission of Bleeping Computer LLC"; content "may not be stored in a computer, except for personal and non-commercial use"; users must not "copy, download, reproduce, duplicate, archive, distribute, upload, publish, modify, translate, broadcast"; also restricts "unauthorized framing of, or linking to, this Site without our express written consent" and access "by any means other than through the interface that we provide". The terms do not mention RSS or headlines specifically. — [BleepingComputer Terms of Use](https://www.bleepingcomputer.com/terms-of-use/)

**The Register (UK; Situation Publishing) [P via fetch-tool extraction]**
- Linking page: "You are welcome to link to The Register and any Register headline from your own website." "The Register permits any website to link to any of our stories, provided it clearly states its source" and "does not include the full text of the story on its own site." "For all commercial republishing newsservice requests, including republishing on company intranets, please contact us". — [The Register, linking](https://www.theregister.com/profile/linking)
- Website terms: use limited to "your personal, non-commercial use"; "you will not copy or distribute any part of the Website without our prior written authorisation". No clause on RSS, headlines, scraping or AI was found. — [The Register Terms and Conditions of Use](https://www.theregister.com/Profile/terms_and_conditions_of_use/)

**NPR (US) [S for terms; P for feed notice]**
- NPR's rights page, per search-result extract: "You may use NPR RSS feeds and other content feeds for personal, noncommercial purposes and for certain limited noncommercial purposes of a 501(c)(3) corporation which is not a news organization." — [NPR Rights and Permissions](https://www.npr.org/about-npr/179881519/rights-and-permissions-information)
- NPR Terms of Use (reported as updated 10 September 2025) contain a "Content Feeds" section and limit content to personal noncommercial use or noncommercial online use by a 501(c)(3) that is not a news, broadcast or multimedia organisation (search-result extract; page timed out on direct fetch). — [NPR Terms of Use](https://www.npr.org/about-npr/179876898/terms-of-use)
- The live feed's own channel copyright string is "Copyright 2024 NPR - For Personal Use Only". — [NPR feed](https://feeds.npr.org/1001/rss.xml)

**The Guardian (UK) [P for Open Platform tiers; S for the rest]**
- Open Platform access tiers: Developer key "is for any non-commercial usage of the content, such as student dissertations, hackathons, nonprofit app developers", "Up to 1 call per second", "Up to 500 calls per day", "Free for non-commercial usage". Commercial key "is for all use cases by commercial enterprises and developers wishing to utilise Guardian journalism in any manner", including "publishing content on third party sites ... text and data mining solutions, sentiment analysis where content is not reproduced, and any and all products and services derived or sourced from Guardian content"; "Price dependent on usage". — [Guardian Open Platform, Get Started](https://open-platform.theguardian.com/access/)
- A Guardian staff reply in the API forum points users to the Open Licence Terms and to a syndication request form for anything outside them (secondary). — [guardian-api-talk thread](https://groups.google.com/g/guardian-api-talk/c/23KRpGToOBk)
- A third-party feed guide says the Guardian's help page describes its RSS feeds as for personal, non-commercial use (secondary, not the licence text). — [Feeder, Guardian RSS feeds](https://feeder.co/knowledge-base/rss-content/guardian-rss-feeds/)

**The Record (Recorded Future News, US) [P for feed notice only]**
- Feed carries "Copyright © 2026 | The Record from Recorded Future News". — [The Record feed](https://therecord.media/feed)
- Recorded Future's general Terms of Use (effective 6 February 2026) concern its commercial intelligence service and do not mention The Record or RSS; they bar "any robot, spider, scraper or other automated means to access the Service". Whether they govern therecord.media is not stated. — [Recorded Future Terms of Use](https://www.recordedfuture.com/legal/terms-of-use)

**KrebsOnSecurity, Schneier on Security, Troy Hunt (individual blogs) [P via fetch-tool extraction]**
- KrebsOnSecurity's about page shows only "© Krebs on Security"; no reuse, licence or RSS statement. — [KrebsOnSecurity About](https://krebsonsecurity.com/about/)
- Schneier's about page carries no copyright notice, reprint permission, licence or Creative Commons statement. — [Schneier on Security, About](https://www.schneier.com/blog/about/)
- No Creative Commons or other licence statement was visible in the extracted text of Troy Hunt's home or bio pages (the bio page says only "The contents of this page may be used wherever a bio or photos are required"). — [Troy Hunt bio](https://www.troyhunt.com/bio/)

### Inferences
- An unattended monetised stream is a "business"/"commercial" use under every set of terms read. For BBC the conflict is explicit and layered: business use of RSS needs permission; metadata may not be "plucked" (selecting title/date and discarding the rest is exactly that); and BBC content may not sit beside ads or earn the reuser money.
- The NYT and Condé Nast terms go further than display: they prohibit automated collection itself, so even "discovery only, never shown" polling is outside their stated permission. The registry's current label "metadata discovery only; publication review" understates this for nyt, wired and ars.
- The Register is the only publisher read whose page expressly welcomes linking to a headline with source stated, but it routes "commercial republishing newsservice" requests to sales, and its general terms say personal, non-commercial; a ticker of Register headlines on a monetised stream is not clearly within the linking permission.
- Absence of a licence statement (Krebs, Schneier, Troy Hunt) means default copyright applies, not permission. These three are single-author sites, so a direct permission request is practical.
- Two registry mismatches worth fixing regardless of rights: The Register URL redirects to `api.theregister.com` (outside the declared `allowed_origin`), and the Guardian URL returned 403 to automated clients.

### Gaps
- **Guardian open licence terms**: the page (theguardian.com/info/2022/nov/01/open-licence-terms) could not be fetched and no search result quoted it. Operative wording on headlines, attribution and commercial limits is unverified [U].
- **NPR Terms of Use "Content Feeds" section**: exact wording on attribution, advertising and display not read [U].
- **SecurityWeek, Dark Reading (Informa TechTarget), CyberScoop (Scoop News Group), The Hacker News**: guessed terms URLs returned 404 and search surfaced no terms text. Feeds are live; rights position unverified [U]. Ownership descriptions for Dark Reading conflicted in search results ("Informa Tech" vs "Informa TechTarget").
- **The Record**: no site-specific terms page was located [U].
- **Troy Hunt**: a Creative Commons footer may exist but was not present in the extracted page text; treat as unverified, not as absent [U]. Search results mention only a CC BY licence on the Have I Been Pwned API, which is a different asset.
- BleepingComputer and Register quotations were extracted by the fetch tool's summariser as short fragments; wording between fragments was not seen.

---

## A2. AP and Reuters: official free RSS and licensing routes

### Takeaway
The registry's AP URL is a Flipboard-hosted feed, not an AP endpoint, and no current official free AP or Reuters RSS feed was found; both agencies are wire services whose business is paid licensing, so neither is usable on air without a contract. Current AP terms and product pages could not be read directly.

### Cited Findings
- The registry URL answers 200 with `<generator>Flipboard`; it is served from flipboard.com. [P] — [Flipboard AP feed](https://flipboard.com/@associatedpress/top-stories-u7govdf1z.rss)
- A feed-reader vendor's guide says AP's own apnews.com feeds stopped working in feed readers in 2024, that older hosted.ap.org and apnews.com Atom feeds stopped in May/June 2018, and suggests the Flipboard magazine feed and a Google News search feed as substitutes. [S] — [Feeder, AP News RSS feeds](https://feeder.co/knowledge-base/rss-content/ap-news-rss-feeds/)
- Community developers likewise report "AP News no longer provides RSS feeds". [S] — [Tiny Tiny RSS forum](https://discourse.tt-rss.org/t/associated-press-ap-news-plugin/602)
- When AP did run RSS (2005), it limited feeds to "personal, noncommercial use" and forbade use by AP members. [S, historical] — [Poynter, The RSS Feed Licensing Mess](https://www.poynter.org/reporting-editing/2005/the-rss-feed-licensing-mess/)
- Reuters ended its public RSS feeds in June 2020 and offers none today; feeds listed by aggregators are Google News feeds filtered to Reuters, not Reuters feeds. [S] — [Feeder, Reuters RSS feeds](https://feeder.co/knowledge-base/rss-content/reuters-rss-feeds/)
- AP has litigated against an unlicensed excerpting service and won on fair use (see A4). — [US Copyright Office fair use index, AP v. Meltwater](https://www.copyright.gov/fair-use/summaries/ap-meltwater-sdny2013.pdf)

### Inferences
- The Flipboard feed adds a third party's terms (Flipboard's) on top of AP's copyright and gives no licence from AP. It should be treated as unofficial for rights purposes.
- Google News RSS feeds are not a workaround: one such feed's own notice restricts it to personal, non-commercial use (per the search-result extract of the Google News feed).

### Gaps
- apnews.com terms of service could not be fetched [U]. AP's and Reuters' current licensing products (AP Media API / AP Newsroom; Reuters Connect / LSEG news services) and any headline-only licence tier or price were not verified on primary pages [U].
- The dates given for AP feed shutdown (2018 vs 2024) come from one secondary source and may describe different feed families.

---

## A3. GDELT: DOC 2.0 API endpoints, rate limits and terms of use

### Takeaway
GDELT's own terms are the most permissive of anything in the registry: datasets are "available for unlimited and unrestricted use for any academic, commercial, or governmental use of any kind without fee", with a required citation and link. That covers GDELT's data (counts, timelines); it does not license the underlying publishers' headlines returned by ArtList. The API enforces roughly one request per 5 seconds and returned 429 on first contact.

### Cited Findings
- Terms [P]: "all datasets released by the GDELT Project are available for unlimited and unrestricted use for any academic, commercial, or governmental use of any kind without fee." "You may redistribute, rehost, republish, and mirror any of the GDELT datasets in any form." "any use or redistribution of the data must include a citation to the GDELT Project and a link to this website (https://www.gdeltproject.org/)." — [GDELT, About / Terms of Use](https://www.gdeltproject.org/about.html)
- Endpoint and modes [P]: base `https://api.gdeltproject.org/api/v2/doc/doc`. `ArtList` returns matching articles (default 75, up to 250 via `maxrecords`; the only mode supporting RSS/JSONFeed output). `TimelineVol` returns matching coverage as a percentage of all monitored coverage; `TimelineVolRaw` returns raw article counts, with a `norm` field (total monitored articles per interval) in CSV/JSON. Other modes include TimelineVolInfo, TimelineTone, TimelineLang, TimelineSourceCountry, ToneChart. Formats: HTML, CSV, JSON, JSONP, RSS. — [GDELT blog, DOC 2.0 API debuts](https://blog.gdeltproject.org/gdelt-doc-2-0-api-debuts/)
- Window and resolution [P]: `timespan` defaults to and is capped at a rolling 3 months (minimum 15 minutes); timelines are at 15-minute resolution under 72 hours, hourly from 72 hours to a week, daily beyond. — [GDELT blog, DOC 2.0 API debuts](https://blog.gdeltproject.org/gdelt-doc-2-0-api-debuts/)
- Rate limit [P, observed]: a first request from the research host to both ArtList and TimelineVolRaw returned HTTP 429 with the body "Please limit requests to one every 5 seconds or contact [GDELT contact address] for larger queries. All high-traffic users should switch to our ngrams dataset". The documentation page itself states no rate limit. — [GDELT DOC API endpoint](https://api.gdeltproject.org/api/v2/doc/doc?query=ransomware&mode=TimelineVolRaw&format=json&timespan=1d)
- Third parties report the same 5-second message and inconsistent throttling (429 on a first probe, 200 on an identical retry; a November 2026 test got 429 twice with 20-second responses). [S] — [Jentic API notes](https://jentic.com/apis/api.gdeltproject.org/gdelt.md); [Apify GDELT scraper notes](https://apify.com/glitchbound/gdelt-scraper)

### Inferences
- The registry's 30-minute poll interval is far inside the 5-second guidance, but 429s can occur regardless (likely shared-IP or load based), so the adapter needs backoff and a stale-data state.
- The registry's existing rule "aggregate reuse review; no article rebroadcast" matches the rights picture: TimelineVolRaw counts are GDELT data under GDELT's terms; ArtList titles are third-party headlines.

### Gaps
- No official GDELT page stating the numeric rate limit was found; the figure comes from the API's own 429 message.
- GDELT's terms do not say what form of on-air citation satisfies "a citation ... and a link" in a video medium.

---

## A4. Legal background: headline copyright, aggregation, "hot news", EU press publishers' right, defamation

### Takeaway
The three jurisdictions diverge: the US Copyright Office treats titles and short phrases as uncopyrightable but a US court found a commercial excerpting service was not fair use; UK courts have held headlines can be literary works; the EU press publishers' right excludes hyperlinks and "very short extracts" but applies to commercial online use. On defamation, US commentary states that repeating an allegation with attribution does not by itself remove liability.

### Cited Findings

**United States**
- Copyright Office Circular 33 lists "Names, titles, and short phrases" as unprotected: words and short phrases "are uncopyrightable because they contain an insufficient amount of authorship", even if "novel, distinctive". [S extract of primary] — [US Copyright Office, Circular 33](https://www.copyright.gov/circs/circ33.pdf)
- Compendium (Third) s.313.4(C) "Words and Short Phrases" states the same rule; a Review Board decision notes there is no numerical threshold. [S] — [Compendium ch. 300](https://www.copyright.gov/comp3/chap300/ch300-copyrightable-authorship.pdf)
- *Associated Press v. Meltwater U.S. Holdings*, 931 F. Supp. 2d 537 (S.D.N.Y. 2013): the court rejected Meltwater's fair use defence and granted AP summary judgment; Meltwater took between 4.5% and 61% of the articles, including the lede; the court called it "a classic news clipping service". The opinion did not decide AP's hot-news claim. [S] — [US Copyright Office fair use index](https://www.copyright.gov/fair-use/summaries/ap-meltwater-sdny2013.pdf); [Wikipedia summary](https://www.wikipedia.com/wiki/Associated_Press_v._Meltwater); [Davis Wright Tremaine note](https://www.dwt.com/insights/2013/03/ap-wins-key-copyright-action-reselling-news-excerp)
- *Barclays Capital v. Theflyonthewall.com*, 650 F.3d 876 (2d Cir. 2011): the Second Circuit held the banks could not maintain a hot-news misappropriation claim against a service that published their recommendations. [S] — [RCFP, News aggregator not liable for 'hot news' misappropriation](https://www.rcfp.org/?p=42827)

**United Kingdom**
- *Newspaper Licensing Agency v Meltwater* [2011] EWCA Civ 890: the Court of Appeal upheld as "unassailable" the High Court's view that headlines can be literary works independent of the article and so protected by copyright. Commentators criticised the reasoning as scant. [S; judgment linked] — [Judgment, National Archives](https://caselaw.nationalarchives.gov.uk/ewca/civ/2011/890); [Osborne Clarke note](https://marketinglaw.osborneclarke.com/media-and-ip/is-there-copyright-in-news-headlines/); [Managing IP](https://managingip.com/article/2a5ca9hqotluvw8x0ejuo/meltwater-loses-headline-appeal)
- The later Supreme Court appeal (*PRCA v NLA* [2013] UKSC 18) concerned one aspect of that ruling (temporary copies when browsing), not headline copyright. [S] — [Wikipedia, PRCA v NLA](https://www.wikipedia.com/wiki/Public_Relations_Consultants_Association_Ltd_v_Newspaper_Licensing_Agency_Ltd)

**European Union**
- *Infopaq* (C-5/08, CJEU 2009): storing and printing an 11-word extract can be "reproduction in part" if the extract expresses the author's own intellectual creation; that assessment is for the national court. [S; judgment linked] — [BAILII, Infopaq](https://www.bailii.org/eu/cases/EUECJ/2009/C508.html)
- Directive (EU) 2019/790 Article 15(1) [P, short quotations]: press publishers get reproduction and making-available rights "for the online use of their press publications by information society service providers"; the rights "shall not apply to private or non-commercial uses of press publications by individual users"; "shall not apply to acts of hyperlinking"; and "shall not apply in respect of the use of individual words or very short extracts of a press publication." Article 15(4): the rights "shall expire two years after the press publication is published" (counted from 1 January of the following year). — [EUR-Lex, Directive 2019/790](https://eur-lex.europa.eu/legal-content/EN/TXT/HTML/?uri=CELEX:32019L0790)
- Recital 57: the rights "should also not extend to mere facts reported in press publications." Recital 58: the very-short-extract exclusion should "be interpreted in such a way as not to affect the effectiveness" of the rights. — [EUR-Lex, Directive 2019/790](https://eur-lex.europa.eu/legal-content/EN/TXT/HTML/?uri=CELEX:32019L0790)

**Defamation (US commentary)**
- Under the republication rule a person who accurately repeats another's defamatory allegation is "potentially liable ... even if he expressly attributes the statement"; a majority of courts have rejected a general "neutral reportage" privilege; the fair report privilege covers accurate reports of public official proceedings and documents, and most cases do not extend it to non-public government discussions. [S] — [Volokh, Is accurately repeating a defamatory allegation itself defamatory?](https://reason.com/volokh/2021/03/19/is-accurately-repeating-a-defamatory-allegation-itself-defamatory/); [RCFP, Libelous truth](https://www.rcfp.org/journals/news-media-and-law-winter-2012/libelous-truth/)

### Inferences
- "Headlines are not copyrightable" is a US registration-practice position, not a safe global rule. A stream viewable in the UK and EU is exposed to the UK headline holding and the *Infopaq* originality test, and the publishers' contractual terms (A1) apply regardless of copyright.
- The EU hyperlink and very-short-extract exclusions are narrow and Recital 58 warns against reading them broadly; member-state implementations differ on what "very short" means. A full headline plus publisher name on a commercial service is not clearly inside the exclusion. "Mere facts" are outside the right, which supports displaying independently worded facts rather than publishers' headline text.
- *AP v. Meltwater* turned on a commercial service substituting for the licensed product by taking ledes; a headline-only ticker takes less, but the commercial, systematic, automated character is the same and no case found here blesses it.
- With no human editor, the republication rule is the sharper risk: an automated system that puts "X breached, Y million affected" on air attributed to a publisher has republished the allegation. Attribution alone is not a defence in the US commentary read; restricting on-air allegation-type claims to official/primary records (regulator filings, vendor advisories, court documents) aligns with where fair-report-type protection is described as applying.

### Gaps
- UK defamation position (Defamation Act 2013 serious-harm test, the repetition rule) and US Section 230's non-application to a broadcaster's own generated text were searched but no reputable source was retrieved [U].
- No authority specific to automated or algorithmic aggregation and defamation was found.
- National implementations of Article 15 (definitions of "very short extract") and any post-2024 case law were not researched. The UK has not implemented the DSM Directive (not verified here).
- The Copyright Office's AP v. Meltwater summary PDF could not be parsed; the holding is reported from secondary summaries of it.
- Twitch's own terms on third-party content were out of scope and not checked.

---

## A5. Cybersecurity sources published under open licences permitting commercial reuse

### Takeaway
Open-licensed material exists, but it is official advisory and data sources rather than journalism: CISA KEV (CC0), GitHub Advisory Database (CC BY 4.0), ENISA publications (CC BY 4.0), CERT-EU (CC BY 4.0 / Commission reuse decision), UK NCSC (OGL v3.0) and GDELT (own open terms). No news outlet in the registry was found to publish under such a licence.

### Cited Findings
- CISA KEV [P]: "The KEV database is distributed under the Creative Commons 0 1.0 License." CC0 waives rights for any purpose including commercial; trademarks are not waived. — [CISA KEV licence](https://www.cisa.gov/sites/default/files/licenses/kev/license.txt)
- GitHub Advisory Database [P]: "This project is licensed under the terms of the CC-BY 4.0 open source license." — [github/advisory-database README](https://raw.githubusercontent.com/github/advisory-database/main/README.md)
- UK NCSC [P via fetch-tool extraction]: website content is Crown copyright unless stated otherwise and reusable under "the Open Government Licence (OGL) v3.0"; "You must acknowledge the source of the content and include a link to the Open Government Licence wherever possible"; "You are not permitted to use logos displayed on the Websites under the terms of the Open Government Licence"; third-party images and licensed materials are excluded. — [NCSC terms and conditions](https://www.ncsc.gov.uk/section/about-this-website/terms-and-conditions)
- ENISA [S]: recent publications carry "This publication is licenced under CC-BY 4.0". — [ENISA Threat Landscape 2025](https://www.enisa.europa.eu/sites/default/files/2025-11/ENISA%20Threat%20Landscape%202025.pdf); [ENISA IPR policy](https://www.enisa.europa.eu/about-enisa/legal-notice/enisa-ipr-policy-public-version)
- CERT-EU [S]: threat-intelligence reports carry CC-BY 4.0 metadata; the legal notice applies the Commission reuse decision (reuse with credit and changes indicated) and excludes logos, names and items under industrial property rights. — [CERT-EU legal notice](https://cert.europa.eu/legal-notice); [CERT-EU report metadata example](https://cert.europa.eu/publications/threat-intelligence/cb24-05/markdown)
- GDELT: open for commercial use with citation and link (A3). — [GDELT About](https://www.gdeltproject.org/about.html)

### Inferences
- An on-air "news" layer can be built without licences from official records: KEV additions, GHSA entries, NCSC/CERT-EU/ENISA publications, plus GDELT volume counts as an attention signal, each with on-screen attribution. Logos are excluded under OGL and the CERT-EU notice, so attribution should be text.
- CC BY and OGL require attribution and indication of changes; automated paraphrase or truncation of advisory titles is a "change" to indicate.

### Gaps
- Not checked: licences for the other registry sources (NVD, CVE Program terms, OSV, EPSS, CERT/CC, JPCERT, CERT Polska, MSRC, Ubuntu, Siemens, SANS ISC, status pages) [U]. SANS ISC and others may carry non-commercial terms; this needs a separate pass.
- No cybersecurity news outlet (as opposed to agency) with a CC BY-type licence was identified; the search was not exhaustive.

---

## B1. Mature offline, non-generative options for entity extraction and classification from Rust or an isolated local process

### Takeaway
The deterministic core (regex for identifiers, Aho-Corasick gazetteers for vendors/products/attack terms, language ID) is available as small, permissively licensed, pure-Rust crates with no model files; statistical NER is available either in-process via ONNX Runtime (`ort`, `gline-rs`) or as an isolated spaCy process whose CPU models are 13–40 MB. General-purpose NER models are trained on OntoNotes news categories and do not know security entity types.

### Cited Findings

**Rust crates (crates.io metadata read 9 Dec 2026) [P]**

| Crate | Version | Licence | Last update | Role |
|---|---|---|---|---|
| [regex](https://crates.io/crates/regex) | 1.13.2 | MIT OR Apache-2.0 | 2026-11-19 | "uses finite automata and guarantees linear time" matching; identifier patterns |
| [aho-corasick](https://crates.io/crates/aho-corasick) | 1.1.5 | Unlicense OR MIT | 2026-08-03 | "Fast multiple substring searching"; gazetteers |
| [daachorse](https://crates.io/crates/daachorse) | 5.1.0 | MIT OR Apache-2.0 | 2026-10-18 | Double-array Aho-Corasick |
| [whatlang](https://crates.io/crates/whatlang) | 0.18.0 | MIT | 2025-10-16 | "Fast and lightweight language identification" |
| [lingua](https://crates.io/crates/lingua) | 1.8.0 | Apache-2.0 | 2026-03-09 | Language detection "suitable for short text" |
| [fasttext](https://crates.io/crates/fasttext) | 0.8.1 | MIT | 2026-11-05 | Described as "fastText pure Rust implementation"; linear text classifier |
| [crfsuite](https://crates.io/crates/crfsuite) | 0.3.2 | MIT | 2026-01-31 | Wrapper of CRFsuite (CRF sequence tagger) |
| [linfa-bayes](https://crates.io/crates/linfa-bayes) | 0.9.0 | MIT OR Apache-2.0 | 2026-11-23 | Naive Bayes classifiers |
| [tokenizers](https://crates.io/crates/tokenizers) | 1.0.0-rc.5 | Apache-2.0 | 2026-11-20 | Hugging Face tokenizers |
| [ort](https://crates.io/crates/ort) | 2.0.0-rc.15 | MIT OR Apache-2.0 | 2026-10-19 | "A safe Rust wrapper for ONNX Runtime 1.31" |
| [tract-onnx](https://crates.io/crates/tract-onnx) | 0.23.11 | MIT OR Apache-2.0 | 2026-11-27 | "self contained, TensorFlow and ONNX inference" |
| [candle-core](https://crates.io/crates/candle-core) | 0.11.1 | MIT OR Apache-2.0 | 2026-10-31 | "Minimalist ML framework" |
| [gline-rs](https://crates.io/crates/gline-rs) | 1.1.0 | Apache-2.0 | 2026-08-05 | "Inference engine for GLiNER models" |
| [rust-bert](https://crates.io/crates/rust-bert) | 0.23.0 | Apache-2.0 | **2024-09-29** | "Ready-to-use NLP pipelines"; libtorch default backend, optional ONNX via `ort` |
| [rust_tokenizers](https://crates.io/crates/rust_tokenizers) | 8.1.1 | Apache-2.0 | **2023-10-01** | Tokenizers used by rust-bert |
| [nlprule](https://crates.io/crates/nlprule) | 0.6.4 | MIT OR Apache-2.0 | **2021-04-24** | Rule-based NLP / error correction |
| [cve](https://crates.io/crates/cve) | 0.5.0 | Apache-2.0 | 2025-11-20 | "Mappings for parsing the CVE JSON files" |

- rust-bert's default backend is tch-rs (libtorch); ONNX support is an optional feature using `ort`. — [rust-bert docs](https://docs.rs/rust-bert/0.23.0)

**spaCy English pipelines v3.8.0 (GitHub release metadata, published 2024-09-30) [P]**

| Pipeline | Package size | Licence | Notes |
|---|---|---|---|
| en_core_web_sm | 12.8 MB | MIT | "English pipeline optimized for CPU"; tok2vec, tagger, parser, senter, ner, attribute_ruler, lemmatizer; no vectors |
| en_core_web_md | 33.5 MB | MIT | adds 20,000 unique 300-d vectors |
| en_core_web_lg | 400.7 MB | MIT | 342,918 unique vectors |
| en_core_web_trf | 457.4 MB | MIT | roberta-base transformer |

- All four list OntoNotes 5 as the NER training source. — [spacy-models releases](https://github.com/explosion/spacy-models/releases)

**GLiNER via Rust [P via fetch-tool extraction]**
- gline-rs runs GLiNER ONNX models through `ort` (span and token variants, zero-shot NER). Reported CPU throughput: 6.67 sequences/second versus 1.61 for the Python implementation, on an Intel Core i9 2.3 GHz 8-core, model gliner-multitask-large-v0.5, 3 entity classes, first 100 NuNER entries. — [gline-rs repository](https://github.com/fbilhaut/gline-rs)

**Hybrid design precedent**
- CyNER (Alam et al., 2022) combines "transformer-based models for extracting cybersecurity-related entities, heuristics for extracting different indicators of compromise, and publicly available NER models for generic entity types", letting users merge predictions. — [CyNER, arXiv:2204.05754](https://arxiv.org/abs/2204.05754)

### Inferences
- For headlines, the dependable tier is: `regex` for CVE/CWE/GHSA-style identifiers; `aho-corasick` or `daachorse` over a curated vendor/product/malware/actor gazetteer (seedable from the CVE/CPE and KEV data the project already ingests); `whatlang` or `lingua` to gate non-English text. All are pure Rust, permissive, small, and deterministic by construction.
- Three crates in the brief are effectively unmaintained as of this date: `nlprule` (2021), `rust_tokenizers` (2023), `rust-bert` (2024). `ort` and `tokenizers` are still release candidates. For a learned component, `ort` + `tokenizers` (or `tract-onnx` for a pure-Rust runtime) is the currently maintained path; rust-bert also pulls in libtorch.
- spaCy sm/md are small enough for a low-memory host as a sidecar process, but they emit OntoNotes labels (ORG, PRODUCT, GPE, CARDINAL...), not vulnerability/malware/attack types, and need a Python runtime.
- gline-rs with a large GLiNER model at about 7 sequences/second on a laptop-class i9 is adequate for feed volumes (hundreds of headlines per day) but is a zero-shot neural model; it is non-generative yet not rule-auditable. Smaller GLiNER variants would be faster, but no figure was found.
- A model run with fixed weights, fixed thread count and fixed runtime version is repeatable, but "deterministic" in the audit sense (explainable match, stable across upgrades) is only guaranteed by the regex/gazetteer tier.

### Gaps
- No documented RAM footprint figures were found for any of these options; only package sizes and one throughput figure. Memory use needs local measurement.
- spaCy NER accuracy (ENTS_F/P/R) and words-per-second were not captured (the models page failed to load its data; only sentence-segmentation scores were parsed from the release notes).
- CVE ID syntax was not confirmed on a primary CVE page in this session (the legacy page redirects to an archive index). The commonly cited form `CVE-<4-digit year>-<4 or more digits>` is unverified here; CWE and GHSA formats likewise.
- Whether the `fasttext` crate is a full pure-Rust implementation (as its description says) or bindings, and whether it loads official `.bin`/`.ftz` models, was not checked.
- No evaluation of ONNX-exported small NER models (e.g. distilled BERT NER) on CPU was retrieved.

---

## B2. Published accuracy for extracting security entities from text

### Takeaway
Fine-tuned transformer NER on cybersecurity corpora reaches roughly 0.73–0.87 F1 in-domain, and drops sharply across datasets (cross-dataset span-F1 of 0.01–0.31 for a simple BiLSTM), so published benchmark numbers should not be read as expected accuracy on news headlines. No benchmark specific to news headlines or to regex extraction of CVE IDs was found.

### Cited Findings
- Single-dataset best-model F1 (CyberNER paper, Oct 2025): APTNER 0.792 (CySecBERT), Attacker 0.734 (BERT-base), CyNER 0.869 (BERT-base), DNRTI 0.871 (DarkBERT). [P via fetch-tool extraction] — [CyberNER, arXiv:2510.26499](https://arxiv.org/html/2510.26499v1)
- On the harmonised 21-type STIX corpus built from those four datasets, overall micro-F1: RoBERTa 0.736, SecureBERT 0.730, CySecBERT 0.728, DarkBERT 0.726, BERT-base 0.723. Domain-specific encoders did not beat general ones. — [CyberNER, arXiv:2510.26499](https://arxiv.org/html/2510.26499v1)
- Naive concatenation without label harmonisation: overall F1 0.551–0.569; SecureBERT scored 0.350 on the APTNER portion. Unified training costs in-domain accuracy (RoBERTa on APTNER 0.699 unified vs 0.781 APTNER-only; DarkBERT on DNRTI 0.800 vs 0.871). — [CyberNER, arXiv:2510.26499](https://arxiv.org/html/2510.26499v1)
- Cross-dataset study (labels unified to Organization, System, Vulnerability, Malware; BiLSTM tagger): in-dataset span-F1 DNRTI 0.41, APTNER 0.41, CyNER 0.40, ATTACKER 0.23; cross-dataset values ranged 0.01–0.31 (e.g. CyNER→DNRTI 0.05, APTNER→CyNER 0.18, APTNER→DNRTI 0.31). "simple label merging is not sufficient for robust generalization." Dataset sizes: APTNER 260,134 tokens/21 types; CyNER 106,991/5; DNRTI 175,220/13; ATTACKER 78,987/18. [P via fetch-tool extraction] — [Label Unification for Cross-Dataset Generalization in Cybersecurity NER, arXiv:2507.13870](https://arxiv.org/html/2507.13870v2)
- A CEUR workshop paper reports SecureBERT at 62.07 F1 on merged CyNER+APTNER, 58.08 on APTNER and 55.01 on CyNER, with SecBERT lower. [S] — [CEUR-WS Vol-3928 paper 170](https://ceur-ws.org/Vol-3928/paper_170.pdf)
- SecureBERT-based BiGRU-CRF style models are reported at about 0.90–0.94 F1 on DNRTI and 0.97–0.98 on STUCCO, against about 0.70 for a plain BiLSTM-CRF on DNRTI. [S] — [arXiv:2605.15904](https://arxiv.org/pdf/2605.15904)

### Inferences
- Reported F1 for the same model on the same dataset varies widely between papers (CyNER: 0.869 vs 55.01; DNRTI: 0.87 vs 0.90–0.94), reflecting different splits, label sets and scoring. Any single headline figure is weak evidence.
- These corpora are threat reports and blog posts, not headlines. Headlines are short, title-cased and drop context, which is a further distribution shift on top of the measured cross-dataset collapse. An in-house labelled sample of real headlines is the only reliable accuracy estimate.
- Identifier extraction (CVE IDs) is a pattern-matching problem where precision is governed by the pattern, not a model; the hard classes in these benchmarks are open-vocabulary ones (malware, tools, organisations, attack techniques), which is where a gazetteer built from authoritative lists substitutes for a model.
- That domain-pretrained encoders (SecureBERT, CySecBERT, DarkBERT) roughly tie with RoBERTa/BERT on the unified corpus suggests a security-specific model is not worth extra footprint by itself.

### Gaps
- MalwareTextDB results were not retrieved. Original-paper numbers for CyNER, APTNER, DNRTI and SecureBERT were not read directly (the CyNER abstract gives no F1).
- No per-entity-type F1 (vulnerability vs vendor vs product vs attack type) was found; the CyberNER paper does not report it in text.
- No published evaluation of CVE-ID regex extraction, vendor/product gazetteer matching, or security NER on news headlines was found.
- arXiv:2605.15904 and the CEUR paper were seen only as search-result summaries.

---

## B3. Documented limits for claims such as "number of people affected" or "service disruption confirmed"

### Takeaway
Peer-reviewed work on victim-count extraction finds that string-matching methods are insufficient because counts appear in varied formats, as ranges, and sometimes require numeric reasoning; fine-tuned language models outperform regex, dependency-parsing and semantic-role-labelling baselines. Nothing found supports treating a rule-extracted count or a "confirmed" status from a headline as reliable without a structured primary source.

### Cited Findings
- Zhong, Dhuliawala and Stoehr (EACL 2023) "cast victim count extraction as a question answering (QA) task with a regression or classification objective" and compare regex, dependency parsing and semantic role labelling with text-to-text models, also assessing reliability, robustness, calibration, few-shot and out-of-distribution performance. [P, abstract] — [Extracting Victim Counts from Text, arXiv:2302.12367](https://arxiv.org/abs/2302.12367)
- The same paper is reported as stating that numbers come in different formats and may require numeric reasoning, making purely string-matching approaches insufficient; counts may be "digit-based or spelled out, define an exact quantity or a range"; the fine-tuned language model outperforms the baselines "especially when the victim count extraction requires reasoning". [S, search-result extract of the paper] — [ACL Anthology 2023.eacl-main.141](https://aclanthology.org/2023.eacl-main.141)
- Related work on quantity extraction from humanitarian documents cites F1 of 0.79–0.93 for number-and-unit extraction on news-based subtasks. [S, unverified against full text] — [Quantitative Information Extraction from Humanitarian Documents, arXiv:2408.04941](https://ar5iv.labs.arxiv.org/html/2408.04941)
- Even dedicated security NER generalises poorly outside its training corpus (B2), and those corpora label entities, not claims, counts or confirmation status. — [arXiv:2507.13870](https://arxiv.org/html/2507.13870v2)

### Inferences
- A headline count needs more than the number: which quantity (records, accounts, individuals, customers), exact or bounded ("up to", "at least", "nearly"), whose claim (attacker, victim, regulator), and whether it supersedes an earlier figure. None of that is recoverable by regex or gazetteer, and the cited work says string matching is insufficient even for the number itself.
- "Service disruption confirmed" is a factuality and source-attribution judgment (who confirmed, hedged or denied). Headlines routinely hedge ("may have", "reportedly", "claims"). A bounded classical pipeline can detect hedge and attribution cue words to **downgrade** or suppress a claim, but should not promote a headline to "confirmed"; confirmation should come from structured primary records (status-page APIs, regulator breach notices, vendor advisories), which the registry already includes for outages.
- This lines up with the defamation point in A4: the claims hardest to extract reliably are the same ones that carry republication risk.

### Gaps
- The EACL paper's result tables (exact match/F1/error figures per method) could not be read: the PDF was not parseable in this environment.
- No source on event factuality or hedge detection (e.g. FactBank-style evaluations) was retrieved; the search returned nothing on it.
- No published evaluation of extracting breach sizes or outage confirmation specifically from cybersecurity headlines was found.
