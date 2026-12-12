# Broadcast on-screen text legibility: tickers, lower thirds, captions, attribution, data

Research date: 2026-12-10. Scope: rules for text density, reading speed, dwell time, placement and attribution on a 1080p live stream viewed on phones and TVs. Several primary sources (BBC Subtitle Guidelines site, Ofcom access-services PDF, Brechman 2015 abstract, Bergen et al. 2005 full text) refused automated fetches or moved; those points are marked as gaps or as secondary-sourced.

## Captions: reading speed, dwell, lines, placement, overlap with graphics

### Takeaway
The working envelope is: at most 2 lines, about 32-42 characters per line, about 15-20 characters per second (roughly 130-180 words per minute) depending on audience, and captions must never cover featured on-screen text. FCC rules make "do not block weather/news updates, graphics and credits" a legal quality standard for US TV, so the answer to "should a caption box ever overlap graphics?" is no. Move the caption, or lay the page out so the caption band and the graphics never share space.

### Cited Findings
- FCC 47 CFR 79.1(j)(2)(iv), placement: "Captioning shall be viewable and shall not block other important visual content on the screen", explicitly including "character faces, featured text (e.g., weather or other news updates, graphics and credits)". Also: "Lines of caption shall not overlap one another." Captions must be "adequately positioned so that they do not run off the edge of the video screen", and "Caption font shall be sized appropriately for legibility." — [eCFR via Cornell LII, 47 CFR 79.1](https://www.law.cornell.edu/cfr/text/47/79.1)
- FCC 79.1(j)(2)(ii), synchronicity: "Captions shall begin to appear at the time that the corresponding speech or sounds begin." (j)(2)(iii), completeness: run "from the beginning to the end of the program, to the fullest extent possible." — [Cornell LII, 47 CFR 79.1](https://www.law.cornell.edu/cfr/text/47/79.1)
- Netflix English (USA) Timed Text Style Guide: 42 characters per line, a maximum of two lines, reading speed up to 20 characters per second for adult programmes and 17 cps for children's. Forced narratives for on-screen text are used only when plot-pertinent, and are deleted when they duplicate on-screen text or dialogue. A forced narrative is never combined with dialogue in the same event. — [Netflix Partner Help, English (USA) Timed Text Style Guide](https://partnerhelp.netflixstudios.com/hc/en-us/articles/217350977-English-USA-Timed-Text-Style-Guide)
- DCMP Captioning Key, presentation rate: lower-level educational media "not to exceed 130 words per minute (wpm)", middle-level 140 wpm, upper-level 160 wpm. The rate is counted in words, not characters. Captioners may shift timing by about 15 frames before or after the audio, or edit while keeping meaning and essential vocabulary. — [DCMP Captioning Key: Presentation Rate](https://dcmp.org/learn/601-captioning-key---presentation-rate)
- DCMP Elements of Quality Captioning: captions "are not obscured by (nor do they obscure) the visual content" and are "displayed with enough time to be read completely". — [DCMP Elements of Quality Captioning](https://dcmp.org/learn/599-captioning-key---elements-of-quality-captioning)
- DCMP Captioning Key index: mixed case is preferred for readability, with all capitals reserved for shouting. — [DCMP Captioning Key](https://dcmp.org/learn/captioningkey)
- BBC/Ofcom speed: 160-180 wpm (0.33-0.375 s per word) is widely cited as BBC guidance. A BBC R&D blog (seen only through a mirror) says Ofcom treats it as a ceiling ("should not exceed 160 to 180 WPM") and that faster than 200 wpm is hard for many viewers. Secondary sources only: [Clevercast summary of BBC guidelines](https://clevercast.com/bbc-subtitling-guidelines); BBC R&D post "How fast should subtitles be?" (2015). The primary BBC page could not be fetched.
- BBC line length: a commercial blog reports about 37-38 characters per line (teletext 37; online "68% of 16:9 width"). Another secondary source says the BBC sets line length as a share of screen width, not a character count. Unverified against the primary BBC document. — [Clevercast](https://clevercast.com/bbc-subtitling-guidelines)

### Inferences
- A safe default for a mixed phone/TV audience is the stricter end: 2 lines, about 37 characters per line, about 15-17 cps (about 160 wpm). That covers the BBC ceiling and the Netflix children's rate, and it sits below Netflix's adult 20 cps.
- Dwell time per caption follows from the speed: chars / 15 cps. A full 2 x 37 = 74-character caption needs about 5 s. Pair that with a minimum hold of about 1-1.5 s for very short events. That minimum is common industry practice, but this research did not find a primary source for it.
- Synthetic narration (TTS) is in sync by construction, so the binding constraint is caption speed versus TTS speech rate. If the TTS runs faster than about 160-180 wpm, the caption must be condensed or the speech slowed.
- On the overlap question, FCC (j)(2)(iv) and DCMP agree. Reserve a caption zone that no data graphic enters (for example the bottom band inside title-safe), or move the captions up or to the top whenever the lower third or ticker is on air.

### Gaps
- BBC Subtitle Guidelines (bbc.github.io/subtitle-guidelines) returned 404 at the fetched URL, so its exact figures (line height as % of screen, min/max duration, the rule for moving subtitles to avoid on-screen text) are unverified.
- The Ofcom "Provision of TV access services" guideline PDF returned 403, so its date and figures are unverified.
- Netflix's separate "Subtitle Timing Guidelines" (minimum duration, frame gaps) was not fetched.
- The figures for 47 CFR 79.103 and 79.4 (decoder character size) were not retrieved.

## Tickers and crawls: speed, comprehension costs, crawl versus paged text

### Takeaway
The evidence consistently favours paged (updating, non-scrolling) tickers over scrolling crawls, and fewer simultaneous text elements over more. Extra on-screen elements cost about 10% of recalled facts unless they are semantically related to the main story. A crawl suits only low-priority, glanceable items that are unrelated to the narration. Anything the viewer is meant to remember should be paged still text that holds long enough to read.

### Cited Findings
- Bergen, Grimes & Potter, "How Attention Partitions Itself During Simultaneous Message Presentations", *Human Communication Research* (July 2005). Four experiments. Viewers "remember about 10 percent fewer facts" when extra on-screen elements (crawls, sports scores, weather) are present. People can handle parallel streams only when they are semantically related ("hang together"). Grimes: "Clean it up and get it off because it is simply making it more difficult for people to understand." Source is the university press summary, so the effect of scrolling crawls alone is not separated out. — [ScienceDaily, 29 Apr 2005](https://www.sciencedaily.com/releases/2005/04/050429130701.htm)
- Brechman et al., "Which ticker format works best? Effects of updating and scrolling news content on viewer memory and program engagement", *Journalism & Mass Communication Quarterly* (2015). Recognition of both main and ticker news content was better with updating tickers than with scrolling ones. Viewers reported no difference in perceived clutter or programme liking. Seen as an abstract-level summary only (the repository page returned 403). — [Murdoch University research portal record](https://researchportal.murdoch.edu.au/esploro/outputs/journalArticle/Which-ticker-format-works-best-Effects/991005542419807891); [University of Adelaide record](https://digital.library.adelaide.edu.au/items/2bf9e6a9-ecbd-44f0-8e1d-1896cd69ca7b)
- ANZCA 2010 lab study (Bloomberg TV case study, about 266 participants, conditions of 0/1/2/4 tickers, with eye tracking, skin conductance and heart rate). Negative effects on brand recall, ticker-content recognition and programme liking appeared mainly at the highest clutter level, and the author concludes four tickers is too many. Recall was "noticeably better for non-scrolling tickers", where one message replaces another. Programmes already dense with visual information suffered most from clutter. Viewers spent little gaze time on tickers. — [snurb.info summary of ANZCA 2010 paper](https://www.snurb.info/node/1352)
- Pavolik (2015 IUP thesis, "News Crawls and Audience Retention: A Test of Information Overload in Local Television News Programming"): the group whose crawl reinforced the story had significantly higher immediate recall. That fits Bergen et al.'s semantic-relatedness finding. Seen only through a search abstract; the full text timed out. — [IUP Knowledge Repository](https://harbor.klnpa.org/iup/islandora/object/iup%3A1213/datastream/PDF/view)

### Inferences
- Rule: one ticker at most, and it should page rather than scroll. Ticker content should either reinforce the current page or narration, or be low-stakes glanceable items.
- For paged ticker items, the BCAP hold rule (next section) gives a defensible dwell: 0.2 s per word plus 2 s, so an 8-word item holds about 3.6 s.
- If a crawl is kept, its speed should let a word stay on screen for about the paged dwell time. A 1920-px crawl moving at about 120-180 px/s shows each word for about 10-16 s. This is a derivation, not a standard.

### Gaps
- No published standard for crawl speed in characters per second was found. Network practice varies, and none was documented in the sources reached.
- The Bergen et al. full text (sample sizes, per-condition effects) was not reached.

## Lower thirds and full-screen text: size, safe areas, line count, case

### Takeaway
Keep all text inside the EBU R95 / ITU-R BT.1848 graphics-safe area: a 5% margin on each side, which at 1080p is 96 px left and right and 54 px top and bottom. The UK advertising regulator's text rules are the most concrete broadcast legibility standard available. They set a minimum cap or x-height of 26 HD lines (preferred 30) out of 1080, held for 0.2 s per word plus a 2-3 s recognition period, in lower case. Text longer than three full lines needs 16 SD (about 30+ HD) lines and a slower hold.

### Cited Findings
- EBU R95 safe areas: action-safe 3.5% and graphics-safe 5% at the top, bottom and sides, or 7% and 10% of the full image in total. ITU-R BT.1848 uses the same figures. Older SD-era guidance (a 1999 EBU Technical Review) used 10% graphics and 5% action margins, which R95 supersedes for 16:9. — [EBU R95 (PDF)](https://tech.ebu.ch/docs/r/r095.pdf); [EBU Knowledge Hub R095](https://knowledgehub.ebu.ch/publications/r095); [ITU-R BT.1848-1 (2015)](https://www.itu.int/dms_pubrec/itu-r/rec/bt/R-REC-BT.1848-1-201510-I!!PDF-E.pdf)
- BCAP/CAP "On screen text and subtitling in TV ads" (UK Advertising Guidance, broadcast; no date visible in the PDF). Text size is measured in TV lines of letter height, with ascenders and descenders excluded. The preferred minimum is 30 HDTV lines, equivalent to 16 SD lines ((16/576)*1080 = 30). The hard minimum is 26 HD lines. Heights are judged with the picture scaled to 1080 lines, whatever the production format. Ideographic scripts get +4 HD lines (standard 34, minimum 30). — [ASA/CAP guidance PDF](https://www.asa.org.uk/asset/20ED7615-F053-4165-91A180D8F2CE8E0C)
- BCAP hold duration: "Text must be held for a duration calculated at the rate of 5 words per second (i.e. 0.2 seconds per word)", plus a 3 s "recognition period" when the text has 10 or more words, or 2 s when it has 9 or fewer. Numbers count as spoken words. Common abbreviations such as "FSA" count as one word. — [ASA/CAP guidance PDF](https://www.asa.org.uk/asset/20ED7615-F053-4165-91A180D8F2CE8E0C)
- BCAP density: "Large blocks of text are likely to deter a viewer from even attempting to read". Any text over three full-length lines may need at least 16 SD lines (about 30 HD) and a hold of at least 4 words per second plus the recognition period. Sentences should be "short – contained on one line" and "simple – containing one key idea". Cut whole sections before individual words, because telegraphic text fragments and reads worse. Line endings should match phrase ends. — [ASA/CAP guidance PDF](https://www.asa.org.uk/asset/20ED7615-F053-4165-91A180D8F2CE8E0C)
- BCAP case and legibility: text "must be in lower-case with upper-case used only where normal". Contrast must be sufficient. Over moving or cutting backgrounds, use an opaque single-colour block, and do not treat edging or shadow as a substitute. Avoid ornate, heavily serifed and italic faces. Do not use fully justified text. Fades count only the time at full strength. Avoid slanted or distorted text. Avoid jargon, abbreviations, long words, unfamiliar words and proper nouns where possible, because they are processed slowly. Keep a clear margin of at least 6 lines above and below a text block. — [ASA/CAP guidance PDF](https://www.asa.org.uk/asset/20ED7615-F053-4165-91A180D8F2CE8E0C)
- Practitioner rules of thumb (unverified forum and manual sources): text at least about 4% of screen height (about 43 px at 1080p), and a US Army manual's "lettering height at least 1/15 picture height". Practitioners report that lower thirds sized for TV are "just about impossible to read on a mobile device". — [Creative Cow forums](https://creativecow.net/?p=928132); [US Army communications manual excerpt](https://armycommunications.tpub.com/SS0530/SS05300159.htm)
- Mobile TV research (Knoche & Sasse): on reduced screen sizes, clutter becomes a problem "at a much earlier point than on traditional TV". — [Knoche & Sasse, UCL prepub](https://discovery.ucl.ac.uk/id/eprint/10060423/1/Sasse_sp66-knoche-prepub.pdf); [SPIE 2006 "Breaking the news on mobile TV"](https://infoscience.epfl.ch/record/173177/files/SPIE06-Breaking%20the%20news%20on%20mobile%20TV%20prefinal-HK%2CAS.pdf)
- DCMP: mixed case is preferred, with all caps reserved for shouting. Netflix uses ALL CAPS only for short forced narratives and sentence case for long passages. — [DCMP Captioning Key](https://dcmp.org/learn/captioningkey); [Netflix TTSG](https://partnerhelp.netflixstudios.com/hc/en-us/articles/217350977-English-USA-Timed-Text-Style-Guide)

### Inferences
- At 1080p the BCAP minimum is a cap or x-height of 26-30 px. For a stream also watched on phones, where 1080 lines are shrunk to a 6-7 cm tall picture, the floor should sit well above that. Body text with a cap height of about 40-50 px (about 4-5% of height) is consistent with the practitioner 4% rule and the Army 1/15 rule (72 px) for headlines.
- Line budget: inside graphics-safe (972 px of usable height), body type with a 45 px cap height and about 1.4x leading gives about 10-12 lines at most. BCAP's three-line threshold and its "one idea per line" rule argue for far fewer, roughly 3-6 lines of body text per full-screen page plus a heading.
- Lower thirds: 1-2 lines (name plus descriptor), mixed case, on an opaque block.

### Gaps
- SMPTE ST 2046-1 (safe areas for 16:9) text was not retrieved. R95 and BT.1848 figures are used instead.
- No primary YouTube or Twitch guidance on minimum text size for mobile viewers was found within the call budget.
- BBC GEL broadcast graphics minimums were not retrieved.

## On-screen attribution: SOURCE credits, naming versus counting, credibility

### Takeaway
The evidence on credibility is mixed and context-dependent. Naming a reputable source raises perceived credibility, but it raises it for false claims too. Showing a source line can slightly lower trust ratings in some online contexts. No broadcast-specific standard for "SOURCE:" credit format was found in the sources reached.

### Cited Findings
- FCC 79.1(j)(2)(iv) treats "credits" as featured text that captions must not block. On-screen credit lines are therefore protected content in US caption rules. — [Cornell LII, 47 CFR 79.1](https://www.law.cornell.edu/cfr/text/47/79.1)
- "Video News Releases and the Public: The Impact of Source Labeling on the Perceived Credibility of Television News" (*Journal of Communication*, 2011) is an experiment on on-screen labels that identify externally supplied video. Its findings were not visible in the excerpt. — [library record](https://bvbvf1.bib-bvb.de/vufind/PrimoRecord/cdi_proquest_miscellaneous_914767884)
- Gallup/Knight online study: articles showing source attribution got a slightly lower mean trustworthiness rating in the channels tested. This is web, not TV. — [Nieman Lab](https://www.niemanlab.org/?p=160942)
- Vaccari et al. (2025), a WhatsApp experiment: attribution to BBC News significantly increased message credibility, but false messages attributed to BBC News were rated about as believable as true ones. Source cues are powerful and can be exploited. — [Cardiff ORCA PDF](https://orca.cardiff.ac.uk/id/eprint/179734/7/vaccari-et-al-2025-credibility-as-a-double-edged-sword-the-effects-of-deceptive-source-misattribution-on-disinformation.pdf)
- A survey on creators who show their sources found that doing so builds audience trust. — [Nieman Lab](https://www.niemanlab.org/?p=254599)
- BCAP: proper nouns and abbreviations are slow to process on screen, and an abbreviation counts as one word for hold time. — [ASA/CAP guidance PDF](https://www.asa.org.uk/asset/20ED7615-F053-4165-91A180D8F2CE8E0C)

### Inferences
- A short named credit ("Source: CISA KEV") fits one line and costs about 2.5-3 s of hold under BCAP (2-4 words). Listing many names exceeds the one-line, one-idea rule. Name the primary source and count the rest ("+3 others"), and put the full list somewhere not time-bound.
- Because source cues raise credibility whatever the truth, the credit should name the actual origin of the claim, not the aggregator.

### Gaps
- No network graphics standard for "SOURCE:" or courtesy lines (placement, size, wording) was found, and no study comparing named with counted sources on TV.

## Data on screen: tables, scores, what to show versus narrate, units

### Takeaway
No broadcast-specific table standard was found. The applicable rules are the general density ones: one idea per line, avoid abbreviations and jargon, count numbers as spoken words for hold time, keep tables short. Information that is semantically related to the narration costs less attention than unrelated text, so on-screen data should match what is being narrated.

### Cited Findings
- BCAP: numbers count for hold time "as though they were pronounced as words", and abbreviations are slow to process and should be avoided where possible. — [ASA/CAP guidance PDF](https://www.asa.org.uk/asset/20ED7615-F053-4165-91A180D8F2CE8E0C)
- Bergen et al. 2005: parallel streams work only when semantically related. — [ScienceDaily](https://www.sciencedaily.com/releases/2005/04/050429130701.htm)
- Pavolik 2015: crawl content that reinforced the story improved immediate recall. — [IUP Knowledge Repository](https://harbor.klnpa.org/iup/islandora/object/iup%3A1213/datastream/PDF/view)
- BCAP: proportional, fully justified text should not be used, and word spacing must exceed letter spacing. — [ASA/CAP guidance PDF](https://www.asa.org.uk/asset/20ED7615-F053-4165-91A180D8F2CE8E0C)

### Inferences
- A table page should be read as "rows times words". Five rows of 4 words each is 20 words, which under BCAP is 20 x 0.2 + 3 = 7 s minimum. Larger tables need proportionally longer holds, or should be split into pages.
- Show the values on screen and let narration supply interpretation and causes. When the screen shows exactly what is being narrated, it reinforces rather than competes.
- Write numbers with units and avoid unexplained abbreviations. Each number adds hold time as a spoken word.

### Gaps
- No primary broadcast data-graphics guide (such as a network style book for scores or tables) was retrieved.
- No research on the comprehension of on-screen tables specifically was found.
