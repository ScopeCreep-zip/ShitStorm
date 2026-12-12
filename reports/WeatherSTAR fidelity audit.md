# WeatherSTAR fidelity audit

Audit date: 2026-12-10. Read-only: nothing in the repository was changed except this report.

## Summary

PacketWeather gets the WeatherSTAR 4000 frame right at a glance: the orange heading field with the bug at the left, the slant into the clock field, the deep blue bevelled body, the three-panel Extended Forecast and the all-caps Local Forecast text. It also has a smooth-jazz bed, short narrated lines and a persistent lower line. Where it falls short is the 1990s *pacing* and some of the *texture*:

- Pages hold for 20 to 60 s. The real 4000 cut every 8 to 15 s.
- The block is ten minutes of continuous "local forecast". The real Local Forecast was a 0:30 to 5:00 insert.
- The lower line is a thin, always-on, mixed-case crawl. The 4000 showed a taller band cycling current-observation lines.
- Spleen reads as a wide terminal face beside the narrow Star4000 lettering.
- The text is much smaller relative to the screen than the original, so pages look denser.
- The sky icons are chunky outlined game-style sprites, not the 4000's shaded, outline-free illustrations.
- The clock is a 24-hour UTC clock, not a 12-hour clock with AM/PM.
- Several on-air strings break the illusion: title-case drift, internal rule IDs in credits, "Station continuity" as a programme name, a grammar error, and a recap line with no verb.

Some departures are deliberate and justified: credits band, caption band, page numbers, "AS OF" stamps, evidence-limited wording, the alert strip and slower ticker. They should stay, but some can be drawn closer to period style.

Two facts in the station's own record need correcting:

1. **Page wipes.** The 4000 used page wipes only in 1990. From 20 Feb 1991 pages simply cut, so the 15-frame wipe is anachronistic for the 1991–93 target.
2. **Vocal Local's start date.** TWCClassics' XL timeline dates it to March 2000. Wikipedia and docs/08 say 1998.

## Evidence and method

**What actually airs.** I looked at 78 frames from the live pod, one every 8 s from 13:01:07 to 13:11:23 UTC on 10 Dec 2026, in a local capture folder (`live3/`). I read these individually: f001, f009, f016, f019, f023, f031, f042, f049, f053, f054, f062, f064, f068 and f073. The rest I read on `sheet.png`.

**Reference captures.** I downloaded TWCClassics-hosted captures R02, R03, R04 and R08, as listed in `design/PacketWeather-v0.21/references/visual/README.md`, into a local folder (`refimg/`) and viewed them. These are off-air recordings, so they are primary visual evidence, but the hosting and dating are a fan archive's.

**Evidence tags used below:**
- **[P]**: primary (a dated recording, contemporary press or an NWS document).
- **[F]**: fan archive, fan wiki, Wikipedia or emulator.
- **[RE]**: fan hardware reverse-engineering.

There is almost no primary documentation. TWC's "WeatherSTAR 4000 Product Guide" PDF exists (mirror: https://cg-wiki.org/_media/twc/star4000_prod_gde.pdf), but it was unreachable (HTTP 521) and has not been read. It is the best route to official timings and colours.

**Main external sources:**
- TWCClassics flavor archive: https://twcclassics.com/information/weatherstar-4000-flavors.html [F]
- TWCClassics 4000 timeline: https://twcclassics.com/information/weatherstar-4000-timeline.html [F]
- TWCClassics XL timeline: https://twcclassics.com/information/weatherstar-xl-timeline.html [F]
- Trammell Starks article: https://twcclassics.com/articles/trammell-starks.html [F]
- TWCClassics video notes: https://twcclassics.com/video/random.html [F, describing dated clips]
- TWCClassics downloads (font terms): https://twcclassics.com/downloads.html [F]
- Wikipedia, WeatherStar: https://en.wikipedia.org/wiki/WeatherStar [F]
- Wikipedia, Local on the 8s: https://en.wikipedia.org/wiki/Local_on_the_8s [F]
- Hackaday.io WeatherSTAR Jr./4000 reverse-engineering logs [RE]:
  - https://hackaday.io/project/178144/log/190906 (fonts)
  - https://hackaday.io/project/178144/log/192249 (framebuffer)
  - https://hackaday.io/project/178144/log/207757 (palette cycling)
- ws4kp v8.2.4, commit e213d01: https://github.com/netbymatt/ws4kp [F]. CSS, background PNG and display timings were read from a local clone in the scratchpad `ws4k/` folder.

## 1. Page set and order

**The real thing**, from the TWCClassics flavor archive [F], compiled from recordings:

- **1990–93 page vocabulary:**
  - Current Conditions
  - Latest Observations (a list of regional cities)
  - Regional Observations (a map from 2 Dec 1991)
  - Local Forecast (the 36-hour NWS zone text, 3 pages)
  - Extended Forecast (graphical 3-day from 20 Feb 1991)
  - Almanac (sunrise/sunset and moon phases from Feb 1991)
  - Regional Forecast map
  - Travel Cities Forecast
  - 30 Day Outlook
  - Current/Local Radar (from Apr 1990; a 6-image loop from Nov 1992)
- **Typical flavors** (Feb 1991 – Nov 1992):
  - L 2:00: CC, LatestObs, RegObs, Local Forecast, Extended, RegFcst, Radar
  - K 1:30: CC, Almanac, RegFcst, Local Forecast, Extended, Radar
  - I 0:30: CC, Radar, RegFcst
- **Every lineup from Jul 1990 ends on radar.** Current Conditions usually opens.
- The segment was called "Local Forecast" in 1990–93. The "Local on the 8s" name debuted on 21 Apr 1996 (Wikipedia, Local on the 8s [F]).

**PacketWeather**, from `production/flavors.json` and the frames:

- **Block order:**
  - Station ID (8 s)
  - Conditions slot (52 s): Local Forecast pages, then the Current conditions board
  - Internet radar (60 s)
  - Vulnerability board (60 s)
  - Patch slot (60 s): Extended Forecast, then Patch outlook rows and detail pages
  - Consumer advisory (60 s)
  - News desk (90 s)
  - Rotating feature (60 s; Weekly trends in this block)
  - Up next (30 s)
  - Security on the 8s (90 s): intro, Local Forecast, Vulnerability board, Defensive action, Recap
  - Station continuity (30 s)
- **What the frames show:**
  - Station ID: f068
  - Local Forecast: f069–f072
  - Current conditions: f073–f075
  - Radar: f001–f007 and f076–f078
  - Extended Forecast: one frame only (f016)

**Comparison:**

- **Match.**
  - Local Forecast leads the conditions slot, and Current conditions sits with it. The forecast pages map onto real product names.
  - Extended Forecast is a real 4000 page with the right three-panel form.
  - The Red Screen is mapped to the bulletin.
  - The "Up next" page has no 4000 equivalent; its R11 reference is Weatherscan [F].
- **Order gap.**
  - The 4000 *ends* on radar. We put radar second.
  - The 4000 *opens* on Current Conditions. Ours opens on Local Forecast, with Current conditions last in the slot (f069 → f073).
  - Swapping these two, so that conditions lead and the forecast text follows, would match flavors D, F, I, J, K and L.
  - In this block radar has no geocoded items, so it airs as a near-empty one-row table for the whole 60 s (f001–f007). The real radar page was never a table.
- **Missing analogues.**
  - There is no "Latest Observations" style list. The vulnerability board plays that role (R04 is cited for it), which is reasonable.
  - There is no Almanac analogue. A "station almanac" (patch calendar, next KEV due dates, the block's sunrise-equivalent "catalog version / last update times") would be a natural fit for data the station already holds.
- **No real equivalent.** News desk, Consumer advisory, Weekly trends, Station continuity and Security on the 8s are station inventions. That is justified by the subject matter (see section 12c).

## 2. Durations, slots and the block

**The real thing:**

- Flavors ran 0:30 to 5:00. The 5:00 flavor existed only in Jan–Jul 1990; 1:00 to 2:00 was typical (TWCClassics flavor archive [F]; Wikipedia, Local on the 8s [F]).
- There is no primary per-page figure. The lineups imply about 8 to 15 s per screen: a 1:00 flavor holds 4 products, one of them a 3-page text product.
- ws4kp uses 9 s per screen (`baseDelay: 9000`). Its local-forecast text uses 1.5 s per line with a 5 s minimum [F].
- The Local Forecast was an insert into national programming, roughly every 10 minutes, not a continuous channel.

**PacketWeather:**

- The minimum page is 10 s, and docs/08 C12 records the reason (reading time at 150 wpm).
- Observed dwell times are far longer:

| Page | Frames | Dwell |
|---|---|---|
| Internet radar | f001–f007 | one page for about 60 s |
| Weekly trends | f042–f048 | one page for about 50 s |
| Up next | f049–f052 | one page for 30 s |
| Station continuity | f064–f067 | one page for 30 s |
| News desk pages | | about 30 s each |
| Vulnerability board pages | | about 16 to 24 s |
| Extended Forecast | f016 | at most about 10 s |

**Assessment:**

- The 10 s floor is a fair modern stand-in for the 4000's ~9 to 10 s dwell.
- The problem is the *ceiling*. When a slot has fewer pages than its duration allows, the page is held. A single static page for 60 s is the biggest pacing break in the station: on the 4000 nothing stood still for a minute except radar loops, which moved.
- The ten-minute block itself is a justified departure. There is no national programme to return to, so the station is closer to Weatherscan's continuous loop (Wikipedia, Weatherscan [F]).
- Within the block, the Weatherscan model also cycles pages at a steady short cadence.

## 3. Transitions, scroll and wipe

**The real thing** (TWCClassics timeline [F]):

- The 36-hour text page began with a top-to-bottom wipe, changed to left-to-right on 8 Sep 1990, and **the wipe was removed on 20 Feb 1991**. After that, pages appear as cuts.
- Extended Forecast icons were animated: right-to-left until 26 Sep 1991, then left-to-right.
- NWS bulletins ran as a full-screen vertical scroll (Wikipedia [F]).
- The Local Radar was a 6-image loop from Nov 1992.

**PacketWeather:**

- Every page of a `wipe` recipe opens with an opaque 15-frame close/open blue wipe. It covers the title, body and credits, and swaps at frame 7 (docs/08 C12; f019 caught one mid-wipe).
- There are no animated icons.
- Radar is a static map or table.

**Assessment:**

- The opaque wipe is well reasoned for truthfulness: it never composites old and new facts. But for the stated 1991–93 target it is a 1990 behaviour.
- A cut is both period-correct and simpler. 04:131 already allows "cut".
- The missing *motion* that the 4000 did have (icon animation, the radar loop) is a larger gap than the wipe.

## 4. Lower display line and crawl

**The real thing:**

- During a Local Forecast the bottom band showed current observations, with the ad crawl operator-programmed as separate messages (Wikipedia [F]).
- R02 shows a mixed-case crawl ("…Now Open the Unifour's"). R03 and R08 show a single static condition line ("CLEAR", "LIGHT RAIN AND FOG") [P captures, hosted by TWCClassics].
- ws4kp cycles "Conditions at {city}", "Temp:", "Humidity/Dewpoint", "Barometric Pressure", "Wind" and "Visib/Ceiling", holding each 4 s, then crawls at 100 px/s on a 640 px canvas in a 77/480 px band [F]. The real crawl speed and colours are not documented anywhere I could reach.

**PacketWeather:**

- A 54 px blue strip (y972–1026) with a continuous left crawl at 90 px/s and a 96 px gap. It never cycles static lines.
- Entries are mixed case with " – Source" tails and gold square separators (f001, f016, f054).

**Assessment:**

- **Proportion.** The real band was about 16 % of picture height. Ours is 5 %, with the caption band (y874–960) taking the space above it. Visually ours reads as a modern news ticker, not an LDL.
- **Behaviour.** The 4000's signature was a static, cycling "Conditions at …" readout. Ours is always a crawl.
- **Speed.** Scaled to 1920 px wide, ws4kp's 100 px/s on 640 is about 300 px/s, so ours is about a third of that. Docs/08 records 90 px/s as a deliberate readability choice. It is defensible but slow against period practice, and ws4kp's figure is itself unverified.
- **Case.** Mixed-case crawl text is period-correct (R02). Upper-case static lines would also be period-correct (R03, R08).

## 5. Typography

**The real thing:**

- A proprietary firmware bitmap face with 18×36 and 18×18 cells, recovered from a WeatherSTAR Jr ROM that is "almost 100% identical" to the 4000's (Hackaday log 190906 [RE]).
- Framebuffer 768×480, 8-bit palette (log 192249 [RE]).
- Page titles went mixed case on 20 Feb 1991 and were upper case before that. Zone forecast text stayed ALL CAPS. Current Conditions, Extended Forecast and the LDL used mixed case ("Partly Cloudy", "Humidity:", "Showers", "Lo/Hi" in R02 and R03) [P captures; timeline F].
- Titles are yellow, the clock and date white. Every glyph has a black outline and a hard lower-right shadow. ws4kp uses a 1.5 px outline and a 3 px shadow at 640×480 [F].
- The letterforms are *narrow*. Title lettering is two lines ("Current / Conditions", "SE Pennsylvania / Extended Forecast").
- At 32 px on 480 lines the body text is about 6.7 % of picture height. R08 sets about 30 characters × 7 lines in the text box.

**PacketWeather:**

- Spleen 2.3.0 bitmap strikes at whole-number scale, with outline and shadow per strike pixel. The outline is narrowed deliberately (docs/08 C12).
- Body text is 42 px, which is 3.9 % of picture height. About 57 characters × 9 rows per text page (f054, f023).
- Titles are a single line at 96 px.
- Rows and text are forced to upper case, with identifiers kept as published.

**Assessment:**

- **What matches.** The outline, shadow, yellow titles, white body text, all-caps forecast text, mixed-case titles and fixed leading are right.
- **Width.** Spleen's 1:2 cell matches the ROM's cell *ratio*, but Spleen is a wide-bodied terminal design. Beside R03 our lettering looks broader and more "DOS". The Star4000 typeface is condensed, with tall x-height and narrow round letters.
- **Size.** At 60 % of the original relative size, our text pages carry almost twice as many characters per line. That density is the second-largest "this is not 1992" cue after pacing.
- **Case.** Upper-casing the Current conditions board, the Extended Forecast condition words ("WATCH", "VISIBILITY POOR") and the Up next rows departs from the mixed-case data pages of R02 and R03. Docs/08 records the upper-casing generally, but not this distinction.
- **Title style.**
  - Our single large title is an acknowledged station choice (docs/08 C12).
  - The real two-line title (a context line plus the product name) would fit the station: "Enterprise / Current Conditions", "Cyber / Extended Forecast".
  - Our titles drift between Title Case ("Local Forecast", "Extended Forecast") and sentence case ("Current conditions", "Internet radar", "News desk", "Up next"). The 4000 used Title Case consistently after 1991.

## 6. Colour

**The real thing:**

- ws4kp's background was sampled from a recreation, not a broadcast [F]:
  - Top band and clock area: deep indigo-purple #1C0A57.
  - Header: orange gradient #C05C03 → #833E22 → #48213F, so the orange darkens into purple at the bottom of the header.
  - Side frame: vertical gradient #2E1251 (top) → #92451B → #C15C02 (bottom).
  - Blue box: bevel #2652B2 → #243A83 into a flat #21285A interior.
  - Thin #141414 and #AFAFAF rules above an LDL band of #233270.
- The R02, R03 and R08 captures agree on the impression: purple top, orange header fading to purple, orange sides brightening downward, and a blue box. The Extended Forecast day panels are bright light-blue gradients [P captures].

**PacketWeather** (`production/layouts.json` palette and frames):

- Top strip and clock field are navy blue.
- Header is orange-brown in hard bands.
- Side frames are flat orange-brown.
- Body is a banded blue gradient (#303CC4 → #181C68) with a light border (#858FE0).
- The ticker is mid blue.
- The 05 palette (#10254B …) is not what airs; layouts.json supersedes it, which docs/08 records.

**Assessment.** Close in hue family. The differences:

1. The top strip and clock field are *blue*, where the original is *purple-indigo*.
2. The header does not fade to purple at its foot.
3. The side frames do not run purple-to-orange from top to bottom.
4. The body gradient is brighter at the top than the 4000's mostly flat dark interior.

Point 4 helps legibility. Points 1–3 are cheap palette changes that would make the frame read more "1991".

## 7. Layout geometry

- **Real (ws4kp at 640×480, compared against the captures)** [F]:
  - Header about 60 px tall below a 30 px top band.
  - Logo at the left, about 85 px wide, a rounded box overlapping the top band.
  - Title at x≈170.
  - Clock right-aligned top-right; moved there on 20 Feb 1991 and aligned with the blue box on 31 Oct 1993 (timeline).
  - Blue box x52–583, 8 % side margins.
  - LDL 77 px.
- **Ours:** title band y54–154 with a top strip above it, bug at the left, a slant into the clock field, body x96–1824 (5 % margins), then credits band, caption band and ticker.
- **Assessment.** Header proportions, bug placement and clock placement match well (compare f016 with R03). The stack of three bottom bands (credits, captions, ticker) replaces the single tall LDL. That is the main geometric difference, and it is deliberate (section 12c).
- **Clock.**
  - The real clock is 12-hour with seconds and AM/PM, and the date reads weekday, month, day: "7:49:37 PM / TUE NOV 5".
  - Ours reads "13:01:07 UTC / THU 10 DEC", because `config/station.json` sets the timezone to UTC.
  - Seconds and the two-line layout match. The 24-hour UTC format and the day-month order do not.

## 8. Icons

- **Real:**
  - Shaded raster illustrations with multi-tone gradients and *no black outline*. In R03 the cloud is gray and white with soft shading, and the sun is yellow and orange with rays.
  - About 100–150 px across in ws4kp recreations.
  - Animated on the Extended Forecast from Feb 1991. Current Conditions gained a large icon on 17 Apr 1991, reduced on 11 Jul 1991 (timeline [F]).
  - The hardware supports palette cycling (Hackaday log 207757 [RE]). ws4kp's icon GIFs run 7 frames at 130 ms [F].
- **Ours:**
  - Station-original 24-cell sky sprites with a one-cell dark outline and three-tone flat shading (`assets/sky/`; f016, `assets/sky/sky-showers-96.png`).
  - Static.
  - The live Current conditions board still shows a Mosaic "!" document glyph (f073). The committed renderer drew Mosaic there. The working tree has an *uncommitted* change to `crates/renderer/src/pages/conditions.rs` that switches the board to sky icons, so the pod predates it.
- **Assessment.**
  - The outlined, chunky sprites read closer to 16-bit game art, which 05's art direction explicitly rejects ("no … exaggerated game pixel art").
  - The fog and watch icons are semantically good: fog is distinct from calm.
  - On the conditions board, the Mosaic document glyph next to weather words breaks the illusion. Mosaic is a 1993 web browser icon set, not weather art.

## 9. Audio: music

- **Real.**
  - Commercial smooth jazz and new age played under the 1990–93 Local Forecast. Tracks identified in dated 1991 clips include Dave Grusin, Eddie Daniels, Skywalk, Dan Siegel, Lonnie Liston Smith and Lanz & Speer (TWCClassics video notes [F, describing dated recordings]).
  - Music rights ran through TWC/BMI playlists; the 1986–1996 list is at https://twcclassics.com/audio/playlists.html [F].
  - **Trammell Starks did not score the 1990–93 Local Forecast.** His custom playlist ran from 31 Dec 1995 to about Apr 1996 and later served as a backup (Trammell Starks article [F]). The "Trammell Starks era" is therefore the mid-1990s and the XL years, not the target era.
- **Ours.**
  - Kevin MacLeod and Jason Shaw jazz tracks rotate by time of day. "Standard Jazz Bars", "Closer To Jazz" and "Local Forecast – Elevator" were credited during this block.
  - Ducking is −10 dB.
  - Signature tracks start at the ident.
- **Assessment.**
  - The genre is right.
  - "Local Forecast – Elevator" airs as a daytime bed although its processing imitates "crappy elevator speakers". The rationale refresh recommended demoting it and the chiptune "Bossa Nova" to cues. `production/music/catalog.json` still gives it the `daytime` role and gives Bossa Nova `continuity`.
  - Cutting the playing track at every ident has no 4000 precedent: the music ran on independently of screens. It is a minor departure.

## 10. Audio: narration

- **Real.**
  - The 4000 did have narration: Dan Chandler, roughly 1987 to about June 1995. It *introduced* products and did not read data. From 10 Aug 1992 the 36-hour forecast intro added "From the National Weather Service" (Wikipedia; TWCClassics timeline [F]). One fan wiki says Chandler continued on specialty segments into late 1997.
  - Data-reading narration (Vocal Local, Allen Jackson) came with the WeatherSTAR XL:
    - Wikipedia and the rationale refresh say 1998.
    - TWCClassics' XL timeline says **March 2000** [F].
    - These conflict, and docs/08 should carry both.
  - No verbatim Chandler phrases were found. "Your current conditions" / "Your local forecast" are attested for Weatherscan and IntelliStar, not the 4000.
- **Ours.**
  - Piper `en_US-norman-medium` at length scale 0.95 (`production/narration/tts-engine.json`). Docs/08 "Speech and audio notes" still says the fetch default is 0.85, a small inconsistency.
  - The 05 artistic target is 135–155 wpm. Slots are sized at 150 wpm or 14 characters per second.
  - Every page is narrated with full data sentences, plus captions.
- **Assessment.**
  - For 1991–93, full data narration is anachronistic: it is Vocal Local and Weatherscan practice from 1998/2000 onward. Docs/08 "Forecast voice" acknowledges this and keeps lines short ("each sentence is one fact").
  - It is a justified departure for accessibility, and the captions make it more so. A period touch would be a Chandler-style product intro on each page ("Here is your local forecast …"), with data sentences following.
  - Narrated product intros exist in some places already ("Now, the vulnerability board", f009 on the sheet; "Now, the outlook for home users", f023).

## 11. Editorial voice

- **Real.**
  - Local Forecast pages carried NWS zone text verbatim in ALL CAPS. Period labels used ellipses ("THIS AFTERNOON...RAIN...HEAVY AT TIMES. THUNDERSTORMS ARE LIKELY…", R08 [P capture]).
  - Ellipses inside the text were replaced by commas on 8 Sep 1993, except after the day name (timeline [F]).
  - Headline hazards were framed with asterisks ("* URBAN AND SMALL STREAM FLOOD WATCH THIS AFTERNOON AND EVENING *", R08).
  - Extended Forecast condition words were short mixed case ("Showers", "Partly Cloudy", "T'Storms").
  - The text is terse, impersonal, NWS register: no "right now" or "looking ahead" framing. Time is carried by the period label.
- **Ours** (f054):
  - "THIS AFTERNOON..." label in gold, then lines like "RIGHT NOW, SCATTERED DISRUPTIONS FOR ENTERPRISE ORGANIZATIONS AND INTERNET INFRASTRUCTURE." and "LOOKING AHEAD, A CYBER WATCH FOR …".
  - Extended Forecast: "WATCH", "VISIBILITY POOR", "1 PATCH DEADLINE".
- **Assessment.**
  - The period label with ellipsis and the all-caps text are faithful.
  - "Right now," and "Looking ahead," on every line is broadcaster patter. In NWS zone text, time sits only in the period label. Docs/08 records why the cue exists: one audience can be calm now and under a watch ahead, and without the cue the two lines contradict.
  - A period-faithful way to keep that honesty is to promote the time cue to the label level. Use two labels, "NOW..." and "OUTLOOK...", or "TONIGHT..." for the outlook where a real future exists, and write the lines bare. That keeps the disambiguation and drops the patter.
  - The R08 asterisk headline is a period device the station could use for its strongest active outlook ("* CYBER WATCH FOR ENTERPRISE ORGANIZATIONS *"). It keeps scope and does not raise word strength.
  - The evidence-limited lexicon is a deliberate, recorded departure. It actually matches the NWS habit of reserving strong words, so it fits the register.
- **On-air text defects seen in the frames** (they break the illusion):
  - f031 caption: "SecurityWeek and The Hacker News **is** reporting on CVE-…". The verb should agree with the number of publishers.
  - f062 Recap: "DEFENSIVE ACTION / MICROSOFT EXCHANGE SERVER BY 2026-12-10." has no verb, so it is not readable as an action.
  - f023 credits: "Station advice (consumer-actions-2)". An internal rule ID is on air. f009 and f062 show "Guidance: OWASP Cheat Sheet Series 2026-12-10", which is acceptable.
  - f049 Up next lists "STATION CONTINUITY" and "STATION IDENTIFICATION" as programmes. Those are internal slot names; a viewer-facing title would be "Safety Tip" or "Station ID".
  - Titles mix Title Case and sentence case (section 5).
  - f053: the "Security on the 8s" intro had an empty credits band and an empty caption band in the sampled frame. It is a 5 s page, so this may be timing, not a fault.

## 12. Findings

### (a) What we match well

1. The heading frame: orange field, bug left, title right of it, slant into a two-line clock with seconds, top-right placement (f016 vs R03).
2. The deep blue bevelled body with orange side frames and square borders. There are no modern rounded cards.
3. The Extended Forecast's three tall bordered panels with day, icon, condition and figures, plus the gray unknown panel (f016 vs R03).
4. Local Forecast: an ALL CAPS text page with a gold "THIS AFTERNOON..." label and fixed leading (f054 vs R08).
5. Outlined, hard-shadowed lettering, yellow titles, white body, mixed-case titles (post-1991 practice).
6. A persistent lower line, clock and bug that survive page changes. The z-stack mirrors keyed local graphics.
7. Smooth-jazz and new-age bed under the information, ducked under speech.
8. The flavor concept: a fixed-length block of fixed slots with same-length fallbacks, as in TWCClassics' lettered flavors.
9. The Red Screen–style full-screen bulletin with the lower line persisting (R06).
10. Weather-word register that keeps strength within evidence, much as NWS reserves its strongest terms.

### (b) Gaps, ranked by how much they break the illusion

1. **Static pages held 30 to 60 s** (radar f001–f007, trends, up next, continuity). The 4000 changed screens every ~9–15 s and moved its radar.
2. **Text density and letterform.** 42 px body (60 % of the original's relative size), about 57 characters per line, and a wide terminal face. Pages read as a terminal, not a 1992 CG.
3. **Lower display line.** A thin, always-crawling, mixed-case ticker with source tails, instead of a tall band cycling "Conditions at …" style lines with the crawl as a separate mode.
4. **Icons.** Outlined, chunky, static sprites, and the Mosaic document glyph still on air on the conditions board (f073). The real icons were shaded, outline-free and animated.
5. **On-air text defects and internal jargon:** "is reporting", the verbless recap, "consumer-actions-2", "STATION CONTINUITY", title-case drift.
6. **Order.** Radar is not last, and Current Conditions does not open the segment.
7. **Clock.** 24-hour UTC instead of 12-hour with AM/PM and "TUE NOV 5".
8. **Palette.** Blue top strip and clock field, with no purple in the header foot or side frames.
9. **Patter.** "Right now," / "Looking ahead," prefixes on every forecast line, against NWS-style bare lines under period labels.
10. **Wipe.** A 15-frame wipe on every page, where the 1991–93 4000 cut.
11. **Music.** Novelty "Elevator" and chiptune tracks in the rotation, and the bed cut at each ident.

### (c) Deliberate departures and whether each is justified

| Departure | Recorded in | Justified? |
|---|---|---|
| Continuous 10-minute block instead of a 0:30–5:00 insert | 04 clock; flavors.json | Yes. There is no national programme; this is Weatherscan's model. But the within-block cadence should still be 4000-like (gap b1). |
| Credits band, "AS OF", page numbers, provenance lines | docs/08 C12 | Yes, for truthfulness. Could be styled like the 4000's small-font footers to be less modern. |
| Caption band (y874–960) | 04 §6; docs/08 C12 | Yes, for accessibility. It is the main reason the LDL is thin. Keep it. |
| Full data narration (Vocal Local era) on a 1991–93 look | docs/08 "Forecast voice" | Yes, for accessibility. Add Chandler-style product intros for period flavour. |
| Evidence-limited weather lexicon; no "clear", "safe" or "global" | docs/08 "Forecast voice" | Yes. It matches NWS reserve and CAP Unknown. |
| "Right now," / "Looking ahead," cue on each line | docs/08 "Forecast voice" | The reason (disambiguation) is valid; the form is not period. Move the cue into period labels (fix d8). |
| Opaque 15-frame wipe instead of the station's old reveal | docs/08 C12 | Better than a reveal for fact integrity, but a cut is both period-correct and safer. Docs/08 should record that the 4000 dropped wipes in Feb 1991. |
| Ticker at 90 px/s | docs/08 C12 | Defensible for reading at 360p. Record that period crawls were likely faster. |
| Spleen instead of Star4000 | docs/08 C12; refresh | Star4000 is unavailable for public use. Spleen is a fair choice; the gap is size and width (fix d3). |
| Single 96 px title instead of a two-line title | docs/08 C12 | Weak. Two lines (context plus product) is both period-correct and informative. |
| Upper-cased data rows and condition words | docs/08 Renderer notes | Partly. Upper case is right for forecast text. R02 and R03 show mixed case on conditions and extended pages. |
| UTC clock | config/station.json; docs/08 "Station identity" | A configuration choice. 12-hour plus zone would be period-correct, but UTC suits a global audience. Record the trade-off. |
| Alert/correction strip at the body foot; bulletin "NOT AN OFFICIAL EMERGENCY ALERT" | docs/08 C12; 04 §1 | Yes, required for safety. |
| Station-original icons and no TWC marks | 05 | Yes. The issue is style, not origin. |

### (d) Specific fixes, in priority order

1. **Cap the dwell on single-page slots.** In `crates/products` (page sizing, docs/08 "Product compiler notes"), never hold one page longer than about 15–20 s:
   - Re-page content: split tables into fewer rows per page, or cycle detail pages.
   - Give radar a time-binned loop (04:131 already asks for it).
   - On trends, alternate the chart with a figures page.
   - Interleave a cycling "conditions" page.
   - Record the rule in docs/08 C12 next to the 10 s minimum.
2. **Fix the on-air text defects:**
   - Publisher-count agreement ("are reporting") in the news caption templates, `production/narration/catalog.json` and `crates/narration/src/compile/`.
   - A verb in the recap action line ("PATCH MICROSOFT EXCHANGE SERVER BY …"), `crates/renderer/src/pages/recap.rs` and the products recap builder.
   - A display name instead of "consumer-actions-2" in credits, `production/consumer-actions.json` and the credit label code.
   - Viewer titles for continuity and station-id in the Up next page, `crates/renderer/src/pages/schedule.rs` or `production/products.json` titles.
   - One consistent Title Case for product titles in `production/products.json`, with the change recorded in docs/08 since products.json is a copied design contract.
3. **Bring the text toward period proportions.** In `crates/renderer/src/pages/forecast.rs` and `cg.rs` and the `layouts.json` type roles, raise text-page body size (for example 48–54 px, from the 16×32 strike) and narrow the tracking. Or condense Spleen horizontally at the strike level (a station-drawn condensed strike from the 12×24 cell). Aim for about 35–40 characters per line on R08-style pages. More pages is acceptable, since gap b1 needs more page changes anyway.
4. **Rework the lower line into an LDL** (`crates/renderer/src/ticker.rs`, geometry in `crates/renderer/src/geometry.rs`, docs/08 C12):
   - Alternate a static cycling mode with the crawl. The static mode holds one line per 4–6 s, such as "Conditions for Enterprise: Scattered" or "Next KEV due: Dec 12". Reduced motion already has still pages, so the mechanism exists.
   - Consider letting the LDL band absorb the caption band when no speech is up.
5. **Ship the sky icons on the conditions board.** The uncommitted `crates/renderer/src/pages/conditions.rs` change does this; commit and deploy it. Then revise `assets/sky/build-sky-icons.py` toward the 4000 manner: drop the one-cell black outline, add soft multi-tone shading, use a larger drawing grid, and add a short palette-cycle animation (rain falling, haze drifting) of fixed length. 05 already allows "animation assets … fixed durations".
6. **Reorder the block** in `production/flavors.json` as a docs/08-recorded station change: Current conditions opens the conditions slot ahead of the Local Forecast page in `crates/products/src/forecast.rs` ordering, and radar moves to the last routine slot before Up next, or a radar page closes the conditions slot. `flavors.json` is a copied contract, so record the decision.
7. **Use a cut, not a wipe, for routine page changes** (`production/layouts.json` recipe transitions, mirrored in `crates/renderer/src/wipe.rs` and `geometry.rs`). Record in docs/08 C12 that the 4000 dropped wipes on 20 Feb 1991 (TWCClassics timeline). Keep the opaque wipe only if a reviewer prefers it as a 1990 touch.
8. **Move the time cue into period labels.** Use "NOW..." and "OUTLOOK..." labels in `crates/products/src/forecast.rs` and `crates/renderer/src/pages/forecast.rs`, with bare lines below them. Keep the "Right now"/"Looking ahead" frame only in narration if listeners need it. Update docs/08 "Forecast voice". Optionally add R08-style asterisk framing for the strongest active outlook line.
9. **Palette tweaks** in `crates/renderer/src/geometry.rs` palette and `layouts.json` colour checks: an indigo-purple (#1C0A57-like) top strip and clock field, the header foot fading toward purple, and side frames running purple at the top to orange at the bottom. Re-run the contrast and golden tests (`crates/renderer/tests/golden/`).
10. **Clock** (`crates/renderer/src/pages/chrome.rs`): offer a 12-hour "h:mm:ss PM / THU DEC 10" format, controlled by the existing timezone setting. Record the choice in docs/08 "Station identity". The weekday-month-day order is cheap to adopt even with UTC.
11. **Two-line titles** (context line plus product name) in `chrome.rs`, recorded against the C12 "single 96 px title" decision.
12. **Music.** In `production/music/catalog.json`, move "Local Forecast – Elevator" and "Bossa Nova" to a cue-only role. Consider letting the bed run through idents rather than cutting at each block (`crates/audio` music director; docs/08 "Playout notes").
13. **Narration intros.** Add short Chandler-style product intros ("Here is your local forecast.", "Now, the extended forecast.") to `production/narration/bindings.json` product intros where missing.
14. **docs/08 history corrections.**
    - Vocal Local: 1998 per Wikipedia versus March 2000 per the TWCClassics XL timeline.
    - Wipes dropped in Feb 1991.
    - Chandler narration about 1987 to about 1995, introductions only.
    - Trammell Starks' local-forecast playlist dates from 31 Dec 1995, so he is not part of the 1990–93 sound.
    - The segment was named "Local on the 8s" only from 1996.
    - Correct the 0.85/0.95 length-scale mismatch.

## Open evidence gaps

- The TWC WeatherSTAR 4000 Product Guide and LEG 4.12 release notes (cg-wiki mirror) are unread. They may give official page timings, LDL behaviour and colours.
- Real crawl speed, crawl colours and exact LDL cycle timings are unknown. ws4kp's 100 px/s and 4 s values are emulator choices.
- No verbatim Chandler narration text was found.
- No primary per-page dwell time was found. 8–15 s is inferred from flavor lineups.
- The manufacturer is disputed (Applied Microelectronics Institute vs Northern Telecom). It is irrelevant to the look, but should not be asserted.
