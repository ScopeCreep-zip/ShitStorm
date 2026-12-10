# WeatherSTAR 4000 (1990–2000) and Weatherscan: information architecture of each local product screen

Method note. The 4000's original software is reported lost ([TWC Archive search snippet](https://www.twcarchive.com/wiki/Weather_Star_4000)). So the strongest evidence is (a) broadcast frames archived by TWC Classics, transcribed here character by character, and (b) TWC Classics' dated change log, which records layout edits made during the 4000's service life. Fan wikis (twcarchive.com, weatherchannel.fandom.com) refused automated fetches (HTTP 403/402), so only their search snippets are used. The ws4kp simulator is a modern recreation. Its README says it is "by no means intended to be a perfect emulation", so it is cited only as one reading of the conventions, never as ground truth.

Frames transcribed (all 640x480 captures from twcclassics.com, the design package's R-series):
- R02 Current Conditions 1992 — [source](https://twcclassics.com/view.php?file=100sm)
- R03 Extended Forecast 1991 — [source](https://twcclassics.com/view.php?file=4k-extended-forecast91)
- R04 Latest Observations 1991 — [source](https://twcclassics.com/view.php?file=hkyfu)
- R06 Red screen 1993 — [source](https://twcclassics.com/view.php?file=4k-warning-screen93)
- R07 Regional Forecast 1992 — [source](https://twcclassics.com/view.php?file=hot92)
- R08 Local Forecast 1992 — [source](https://twcclassics.com/view.php?file=4k-36-hour-forecast92)
- R09 30 Day Outlook 1991 — [source](https://twcclassics.com/view.php?file=4k-30-day-outlook91)
- R11 Weatherscan Currently 2005 — [source](https://twccfiles.com/updates/2020/01/16/wls%20cc.jpg)
- R12 Weatherscan Weather Bulletin 2005 — [source](https://twccfiles.com/updates/2020/01/16/wls%20weather%20bulletin.jpg)

Shared shell of every 4000 page, verified from R02–R09: the TWC logo is top left. The page title sits beside it in yellow mixed case, on one or two lines ("Current Conditions", "Local Forecast", "Latest Observations", "SE Pennsylvania / Extended Forecast", "Forecast for / Tuesday", "Outlook"). The clock sits top right on two lines: "12:46:50 PM" above "FRI JUN  5". A recessed blue content box fills the middle. A full-width blue LDL band runs along the bottom.

## Local Forecast: watch/warning banners, period wording, lines and pages

### Takeaway
The 4000 Local Forecast was a fixed-pitch, all-caps text page with 32 columns and 7 visible rows. An active watch or warning was set as a centred banner, wrapped to 28 characters between asterisks in columns 1 and 32, at the top of the forecast text. Below it came a blank row, then the NWS zone text, written as "PERIOD...TEXT" with ellipses until September 1993.

### Cited Findings
- R08 transcription (Local Forecast, Fri Jun 5 1992). Rows, with spaces preserved as broadcast:
  ```
  * URBAN AND SMALL STREAM FLOOD *
  *  WATCH THIS AFTERNOON AND    *
  *           EVENING          *
  
  THIS AFTERNOON...RAIN...HEAVY AT
  TIMES. THUNDERSTORMS ARE LIKELY
  APPROACHING THE EVENING HOURS
  ```
  LDL below the box: `LIGHT RAIN AND FOG`. Title "Local Forecast"; clock "12:46:50 PM / FRI JUN 5". — [TWC Classics R08](https://twcclassics.com/view.php?file=4k-36-hour-forecast92)
- The banner states the event and the time window ("URBAN AND SMALL STREAM FLOOD WATCH THIS AFTERNOON AND EVENING"). It names no area and no issuing office: the area is implicit, because the page is the local zone. — [R08](https://twcclassics.com/view.php?file=4k-36-hour-forecast92)
- The descriptive forecast covers the next 12 to 36 hours. It originally came from NWS zone products, with the NOAA logo shown pixelated on the 3000 and 4000. — [Wikipedia: WeatherStar](https://en.wikipedia.org/wiki/WeatherStar)
- The product was internally the "36 hour forecast". Dated changes: on 8 Sep 1990 the text wipe changed from top-to-bottom to left-to-right. On 20 Feb 1991 the wipe was removed. On 10 Aug 1992 "From the National Weather Service" was added to the narration. On 31 Aug 1992 the "Local Forecast title is compressed to make room for the NOAA logo". On 11 Nov 1992 the "NOAA logo added to the 36 hour forecast". — [TWC Classics WeatherSTAR 4000 timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)
- On 8 Sep 1993: "Ellipsis (...) replaced with commas in zone forecasts, except for the day". After this date the period name keeps its ellipsis ("TONIGHT...") but the internal "RAIN...HEAVY AT TIMES" separators become commas. — [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)
- Paging: the Local Forecast ran over at least three pages. A fan archive notes that an ad crawl would abruptly switch to the LDL "at the third page of the Local Forecast segment", and that the third page was "typically the 36-hour forecast description page". — [TWC Archive via search snippet](https://www.twcarchive.com/wiki/Weather_Star_4000)
- Source period format (NWS ZFP): periods may be combined after the first period, which must stand alone. POP in the zone text is an area average. Zones are separated by `$$`. — [NWS ZFP Specifications](https://www.weather.gov/media/notification/dir/ZFP_Specifications.pdf); [NWS directive archive](https://www.nws.noaa.gov/directives/010/archive/pd01005003a.pdf)
- Simulator reading: ws4kp joins periods as `${name}...${text}`, takes the first 6 periods, and puts a blank line between periods. It packs a period onto the current page only if the whole period fits, and otherwise starts a new screen. It falls back to 7 lines per page and holds each screen 1.5 s per line, with a 5 s minimum. — [ws4kp localforecast.mjs](https://github.com/netbymatt/ws4kp/blob/main/server/scripts/modules/localforecast.mjs)

### Inferences
- Grid: every R08 row is 32 characters or fewer ("THIS AFTERNOON...RAIN...HEAVY AT" is exactly 32, and so is the first banner row). The banner therefore uses a 28-character inner field, centred, with `*` fixed in columns 1 and 32 on every banner row, including rows that hold only one word ("EVENING").
- Seven rows per page, matching ws4kp's 7-line fallback. A three-row banner plus its blank row uses 4 of the 7 rows, so the forecast proper is pushed onto later pages. The page break falls mid-sentence ("...APPROACHING THE EVENING HOURS" continues on the next page). No "PAGE 1 OF 2" marker is visible in any frame, so continuation was implicit.
- Typical NWS period grammar of the era (inference from the frame plus ZFP conventions; no 1990s ZFP text was retrieved): `TONIGHT...MOSTLY CLOUDY. LOW 45. NORTH WIND 5 TO 10 MPH.` then `SATURDAY...CHANCE OF RAIN. HIGH 58. CHANCE OF RAIN 40 PERCENT.` The sentence order was sky/weather, then temperature, then wind, then POP.
- Ordering: banner first (the most urgent item), then periods in time order. The headline was not repeated on later pages; no frame shows it repeating.

### Gaps
- No frame of a second or third Local Forecast page was retrieved, so whether the banner repeats on later pages is unverified.
- How several simultaneous headlines were stacked is not documented.
- No 1990s ZFP text with "...FLOOD WATCH IN EFFECT..." headline wording was retrieved, so the exact mapping from NWS headline to 4000 banner is inferred.

## Current Conditions, Regional/Latest Observations, Regional/Travel Forecast, Extended, Almanac, Air Quality, Marine, Outlook, bulletins, crawl and LDL

### Takeaway
Each product was one subject on one page. Labels and values were set in aligned columns, with fixed abbreviations ("Visibility: 100mi.", "Pressure: 29.82↑", "CALM", "GRNVLL-SPTNBRG"). Bulletins took over the whole screen as a red (warning) or brown (advisory) vertical scroll, with an NWS-style header block. The LDL cycled one observation fact per line.

### Cited Findings
**Current Conditions (R02, Tue Jan 14 1992, Hickory)**, transcribed:
```
36°                         Hickory
Partly Cloudy               Humidity:     50%
   [icon]                   Dewpoint:     19°
                            Ceiling:Unlimited
                            Visibility:  100mi.
Wind  WNW   9               Pressure:   29.82↑
Gusts to  17                Wind Chill:   25°
```
The bottom band carries a mixed-case ad crawl ("...E at Cedar Creek...Now Open the Unifour's..."). — [R02](https://twcclassics.com/view.php?file=100sm)
- Left column: temperature, sky condition, icon, wind (16-point direction plus speed), gusts. Right column: station name, then label/value pairs, with values right-aligned. Wind Chill appears in winter and Heat Index in summer. — [R02](https://twcclassics.com/view.php?file=100sm); [Wikipedia](https://en.wikipedia.org/wiki/WeatherStar)
- Dated changes: on 17 Apr 1991 the title changed from "Now at (City)" to "Current Conditions" and a large icon was added. On 11 Jul 1991 "icons are reduced and more data is added". On 1 Aug 1992 the ticker wind went from an 8-point to a 16-point compass, "Colon is removed from 'Ceiling:Unlimited'", and visibility went from 2 decimals to 1 in the ticker. On 24 Oct 1992 "Pressure tendency added to the current conditions ticker text". — [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)
- Simulator conventions: the condition is limited to 15 characters, wind is padded as `DIR(3)+SPD(2)`, 0 wind shows as "Calm", 0 ceiling shows as "Unlimited", gusts show as "Gusts to N", and Heat Index or Wind Chill appears only when it differs from the temperature. — [ws4kp currentweather.mjs](https://github.com/netbymatt/ws4kp/blob/main/server/scripts/modules/currentweather.mjs)

**Latest Observations (R04, Tue Nov 5 1991)**, transcribed:
```
                     °F WEATHER   WIND
BRISTOL              46 CLEAR     W  6
WINSTON-SALEM        46 CLEAR     SW 6
GREENSBORO           46 CLEAR     SE 3
HICKORY              46 SMOKE     SE 5
ASHEVILLE            47 CLEAR     SE 8
CHARLOTTE            49 CLEAR     CALM
GRNVLL-SPTNBRG       49 SMOKE     SE 5
```
LDL: `WIND: SE  5 MPH`. — [R04](https://twcclassics.com/view.php?file=hkyfu)
- 7 rows and 4 columns: city (up to 14 characters, vowels dropped to fit, as in "GRNVLL-SPTNBRG"), temperature, one-word weather, and wind as "DIR SPD" or "CALM". The unit sits in the column header (°F), not in the cells. — [R04](https://twcclassics.com/view.php?file=hkyfu)
- Rows are sorted by temperature ascending in R04 (46, 46, 46, 46, 47, 49, 49); this is an inference from the frame. The change log says the cities were "changed to alphabetical order (previously in order by latitude)" on 1 Oct 1993, and that city names went to mixed case in Aug and Dec 1993. — [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)
- The "Regional Observations page is change[d] from text only to a map" on 2 Dec 1991. — [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)

**Regional Forecast (R07, Mon Jul 13 1992)**: title "Forecast for / Tuesday". On a grey map with blue water, each city has a mixed-case name, a large yellow high temperature and an animated icon: "Pittsburgh 89", "Harrisburg 92", "NY City 88", "ATL City 94", "Washington DC 96", "Charleston 92", "Richmond 101 HOT!". LDL: `JULY PRECIPITATION: 0.75 IN`. — [R07](https://twcclassics.com/view.php?file=hot92)
- The title "Forecast For (Day)" and per-STAR city sets date from 2 Dec 1991. "ATL City" became "Atl City" on 12 Dec 1993. — [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)

**Travel Cities Forecast**: covered 24 U.S. cities from 1988 to 1998. It was renamed "Travel Forecast For (day)" when it became icon-based in late 1992. — [HandWiki copy of Wikipedia](https://handwiki.org/wiki/Engineering:WeatherStar). The change log records a banner added on 15 Aug 1990, a city list change on 2 Apr 1991 with state abbreviations removed, icons on a dark-blue gradient from 18 Nov 1992, and "NY City" changed to "New York" on 4 Dec 1992. — [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)

**Extended Forecast (R03, Tue Nov 5 1991, "SE Pennsylvania / Extended Forecast")**: three tall panels, each reading top to bottom as day (THU/FRI/SAT), icon, condition in 1–2 mixed-case words ("Showers"; "Partly / Cloudy"), then a "Lo  Hi" label row over the two values ("35 46"). The low is shown before the high. LDL: `CLEAR`. — [R03](https://twcclassics.com/view.php?file=4k-extended-forecast91)
- It was originally a three-day forecast, beginning after the descriptive period ends. — [Wikipedia](https://en.wikipedia.org/wiki/WeatherStar). It became a three-day graphical format on 20 Feb 1991, and "T'storms" became "T'Storms" on 30 Oct 1992. — [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)
- ws4kp limits each condition line to 10 characters and uses two lines. — [ws4kp extendedforecast.mjs](https://github.com/netbymatt/ws4kp/blob/main/server/scripts/modules/extendedforecast.mjs)

**Almanac**: sunrise and sunset for today and tomorrow, plus moon phases, all computed on the unit, so it "never expired". — [Wikipedia](https://en.wikipedia.org/wiki/WeatherStar). It replaced "Regional Information" on 20 Feb 1991. "AM and PM on the Almanac changed to lowercase" on 29 Dec 1993. — [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html). (A search snippet dated the Almanac change 2 Feb 1990; the fetched page says 20 Feb 1991, so the page wins.) ws4kp shows 2 days x (sunrise, sunset) plus 4 moon phases and formats times as `h:mm a`. — [ws4kp almanac.mjs](https://github.com/netbymatt/ws4kp/blob/main/server/scripts/modules/almanac.mjs)

**Air Quality**: Southern California only. It was a colour-coded bar graph with yellow Good, light orange "Mod. Risk", dark orange Unhealthy and red Very Unhealthy. — [HandWiki](https://handwiki.org/wiki/Engineering:WeatherStar)

**Marine Forecast / Tides**: coastal systems only. It gave wind speed in knots, wave heights, and marine warnings for waters up to 5 miles offshore. — [HandWiki](https://handwiki.org/wiki/Engineering:WeatherStar)

**30 Day Outlook (R09, Tue Nov 5 1991)**, transcribed:
```
            NOVEMBER

TEMPERATURES ARE EXPECTED TO BE
NEAR NORMAL AND PRECIPITATION
IS EXPECTED TO BE NEAR NORMAL.
```
The title is "Outlook". The period is centred, then a blank row, then a 32-column body. LDL: `WIND: NW  7 MPH`. — [R09](https://twcclassics.com/view.php?file=4k-30-day-outlook91). It went mixed case "except for the period covered" on 4 Oct 1993, and was removed when the NWS discontinued it in 1995. — [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html); [Wikipedia](https://en.wikipedia.org/wiki/WeatherStar)

**Severe weather / bulletins (R06, red screen, Fri Jan 8 1993)**, transcribed:
```
SPECIAL WEATHER STATEMENT
NATIONAL WEATHER SERVICE
WILMINGTON DE
1213 PM EST FRI JAN 8 1993

...WINTERY MIX OF WEATHER ON TAP
FOR THE FIRST STATE...

AN ARCTIC COLD FRONT MOVING FROM
```
The text keeps scrolling up. The LDL stays at the bottom, with a top line of `FRI JAN  8          12:20:06 PM` and below it `BAROMETRIC PRESSURE: 30.05 F` (F = falling). — [R06](https://twcclassics.com/view.php?file=4k-warning-screen93)
- The header block, in order, is: product type, issuer, office city plus state, issue time (with zone and date). Then comes the `...HEADLINE...` in ellipses, then the body. The NWS bulletin is reproduced verbatim and in all caps. The page has no logo, no title bar and no clock in the header: the whole frame is the bulletin, and date and time move to the LDL. — [R06](https://twcclassics.com/view.php?file=4k-warning-screen93)
- Units up to the 4000 showed bulletins as a "full-screen vertical scroll", "brown for advisories and red for warnings". The 4000 introduced a horizontal ticker in the bottom third. All STAR systems play a tone as an audible leader for watches, warnings and advisories. — [Wikipedia](https://en.wikipedia.org/wiki/WeatherStar); [HandWiki](https://handwiki.org/wiki/Engineering:WeatherStar)
- 17 Sep 1993: "Warning format changed: After the full screen red scroll, the local radar loops", and the warning then appears in place of the current conditions ticker. Ellipses were replaced with commas in vertical scrolls and crawls. — [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)
- When a severe-warning crawl is present, a special lineup plays only "Current Conditions" and "Latest Observations". — [TWC Archive flavors, via search snippet](https://www.twcarchive.com/wiki/Weather_Star_4000_flavors)
- Local Update (1995–1999) carried NWS short-term forecasts and special weather statements in up to five pages. Its variable length often pushed segments into national programming and suspended narration. — [Wikipedia](https://en.wikipedia.org/wiki/WeatherStar)

**LDL and crawl**
- The text-only LDL, over the bottom third of the video, showed only current observations and month-to-date precipitation. It was discontinued on 4000-era units on 11 Mar 2010. — [Wikipedia](https://en.wikipedia.org/wiki/WeatherStar)
- LDL lines seen in frames, each a single fact in all caps: `LIGHT RAIN AND FOG`, `CLEAR`, `WIND: SE  5 MPH`, `WIND: NW  7 MPH`, `BAROMETRIC PRESSURE: 30.05 F`, `JULY PRECIPITATION: 0.75 IN`. — R08, R03, R04, R09, R06, R07 (links above)
- ws4kp reconstructs the LDL cycle as: `Conditions at {City}` → `{condition}` → `Temp: 36°F    Wind Chill: 25°F` → `Humidity: 50%   Dewpoint: 19°F` → `Barometric Pressure: 29.82 R` → `Wind: WNW 9 MPH  Gusts to 17` → `Visib: 10 mi.  Ceiling: Unlimited`. On a hazard, the LDL becomes a horizontal scroll of `{event} {description}`. — [ws4kp currentweatherscroll.mjs](https://github.com/netbymatt/ws4kp/blob/main/server/scripts/modules/currentweatherscroll.mjs)
- The ad crawl (mixed case, provider text) took over the LDL band during the segment. From a later timing change, it showed in full after page 3 of the Local Forecast. — [R02](https://twcclassics.com/view.php?file=100sm); [TWC Archive via search snippet](https://www.twcarchive.com/wiki/Weather_Star_4000)

**Sources and times on screen**
- Routine pages carry no source line. Freshness comes from the live clock top right (seconds ticking). The NWS was credited by the NOAA logo on the Local Forecast (from Nov 1992) and by narration ("From the National Weather Service", from Aug 1992). — [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)
- Bulletins carry the full issuer, office and issue-time block (R06). The time and date moved to the top right on 20 Feb 1991, before which they sat in the LDL. — [R06](https://twcclassics.com/view.php?file=4k-warning-screen93); [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)

### Inferences
- Observation pages show no observation time. The implicit contract was "current as of the clock", which hides staleness. A cyber station should add an as-of time where the 4000 had none.
- Abbreviation grammar: drop vowels to fit fixed columns ("GRNVLL-SPTNBRG"). Put units once, in headers or after the value ("mi.", "%", "°", "IN", "MPH"). Show tendency as one glyph or letter (↑, F/R/S). Use words for zero states ("CALM", "Unlimited", Weatherscan's "None").
- Warning severity was encoded by the whole-screen background (red or brown), not by an icon.

### Gaps
- No 4000 frames of the Almanac, Air Quality, Marine, Travel or Local Update pages were retrieved, so their row layouts are unverified beyond the wiki descriptions.
- The exact LDL cycle order and dwell time on 1990s hardware are unverified (ws4kp's order is a recreation).
- The full flavor lineups and order (the twcarchive flavors page) could not be fetched. Known sets: L = Current Conditions, Local Observations, Regional Conditions, 36 Hour Forecast, Extended Forecast, Regional Forecast, Current Radar. J also adds Almanac and Travel Cities Forecast. — [TWC Archive flavors, via search snippet](https://www.twcarchive.com/wiki/Weather_Star_4000_flavors)

## Over-long items: paging, truncation, abbreviation

### Takeaway
The 4000 had three mechanisms for overflow: page-flip continuation without page counters (Local Forecast, Local Update up to 5 pages), a continuous vertical scroll for bulletins of any length (red/brown screens), and fixed-width truncation with vowel-dropping abbreviation for table cells.

### Cited Findings
- Local Update ran "up to five pages", and its variable length caused overruns. — [Wikipedia](https://en.wikipedia.org/wiki/WeatherStar)
- Bulletins were shown as a "full-screen vertical scroll". — [Wikipedia](https://en.wikipedia.org/wiki/WeatherStar)
- R08's text breaks mid-sentence at the bottom of the box, with no "continued" marker and no "PAGE x OF y". — [R08](https://twcclassics.com/view.php?file=4k-36-hour-forecast92)
- Table cells were abbreviated ("GRNVLL-SPTNBRG"). — [R04](https://twcclassics.com/view.php?file=hkyfu). ws4kp truncates by `substring(0, limit)` on city and weather. — [ws4kp latestobservations.mjs](https://github.com/netbymatt/ws4kp/blob/main/server/scripts/modules/latestobservations.mjs)

### Inferences
- The 4000 overflowed in time rather than shrinking type: the font size never changed. Bulletins were the one exception to fixed pages, because the length of a warning cannot be capped.

### Gaps
- No source confirms or rules out a "PAGE 1 OF 2" indicator on any 4000 product; none is visible in the frames examined.

## How Weatherscan (1998+) differed

### Takeaway
Weatherscan kept the 4000's grammar (titled panel, label/value rows, persistent bottom band) but added a persistent "Currently / Tomorrow" top line, an "Up Next..." cue, a provider logo and mixed-case proportional type. From 2005 it moved to a dense L-bar with several always-on panels around a smaller main window.

### Cited Findings
- 1999–2003: an LDL along the bottom showed current conditions plus local business and cable-provider adverts (about 90 characters), and its observation summary was removed in May 2000. A UDL of observation and forecast summaries was added in February 2003. On 27 Sep 2005 both were replaced by an L-bar "datascreen" holding the network ID, date and time, current observations, a compact radar loop and a 48-hour forecast panel, and the main window shrank to the upper middle. — [Wikipedia: Weatherscan](https://en.wikipedia.org/wiki/Weatherscan)
- Alert colours: "red for warnings, yellow for watches and orange for advisories and special weather statements". Tornado, severe thunderstorm and flash flood warnings triggered a Severe Weather Update playlist that opened with a "Severe Weather Message" screen. A full local segment ran every two minutes at launch (1999), in 1- and 2-minute segments. — [Wikipedia: Weatherscan](https://en.wikipedia.org/wiki/Weatherscan)
- R11 transcription (Weatherscan "Currently", 2005, Philadelphia). Top line: `Currently  Mostly Cloudy`, with the provider logo. Panel title `▶ Currently`, with the city at right. Left table: `Humidity 37%` / `Dew Point 11` / `Pressure 30.23 S` / `Wind S 3` / `Gusts None` / `Wind Chill 35`. Right panel: icon, `Mostly Cloudy`, a large `35`. The bottom shows `Feb 27  5:52 pm`, `Up Next...Your Local Forecast`, and the weatherscan wordmark. — [R11](https://twccfiles.com/updates/2020/01/16/wls%20cc.jpg)
- R12 transcription (Weatherscan bulletin). Top line: `Tomorrow  Heavy Snow / Wind`. Title bar: `WEATHER BULLETIN  FROM THE NATIONAL WEATHER SERVICE`. Area line in yellow: `Philadelphia Area`. Body in white mixed case: `The National Weather Service has issued a Winter Storm Warning for Monday and Monday night.` The background is red-orange. — [R12](https://twccfiles.com/updates/2020/01/16/wls%20weather%20bulletin.jpg)

### Inferences
- Weatherscan bulletins were paraphrased into one plain sentence: issuer, event, time window, with the area as a separate label. The 4000 instead reproduced the NWS text verbatim. For a cyber station, the Weatherscan form (area, then one sentence naming issuer, event and window, with the source in the title bar) is the more legible pattern, and the 4000 form suits a "full text" follow-up page.
- Density rose through three stages: the 4000 had one product page plus a one-fact LDL; 2003 Weatherscan added a UDL and LDL; the 2005 L-bar showed four or five simultaneous panels. The single-subject main window survived in every stage.

### Gaps
- No 1999–2003 Weatherscan frames were retrieved; R10–R12 are 2005 L-bar-era captures.

## What made the screens readable at a glance

### Takeaway
Readability came from strict constraints: one subject per page; a fixed 32-column monospaced grid of about 7 rows; labels left and values right-aligned in columns; units in headers; a single-fact LDL; and colour used structurally (yellow titles, blue content field, red or brown full-screen bulletins). All caps was used for NWS-sourced text, while titles moved to mixed case in 1991 and table text in 1993.

### Cited Findings
- "Page titles are changed to mixed case on all pages" and "'Your' was removed from all page titles" (20 Feb 1991). Latest Observations and the ticker went to "all mixed case" on 16 Dec 1993. — [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)
- The visual layout of each frame is described above (R02–R09). The Current Radar had a "compact legend", and from 1 Aug 1994 it showed eight intensity levels with modified banners. — [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)
- The time and date were aligned to the top right of the blue box on 31 Oct 1993. — [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)

### Inferences
- Rules that carry over to a cyber station:
  - Each row carries one fact.
  - Values sit in a fixed column, so the eye scans down rather than across.
  - Zero and unknown states get words ("CALM", "None", "Unlimited").
  - Severity is shown by the colour of the whole screen.
  - Banners are centred and boxed in asterisks, sit above the body, and give the event plus the window only.
  - Text overflows into time (pages or scroll), never into smaller type.
  - The live clock is always visible.
- Even the small 1991–1993 changes in the log (removing "Your" from titles, deleting colons, reordering cities) show TWC editing for scan speed. The log is good evidence that micro-typography was treated as product design.

### Gaps
- Exact RGB values and font metrics of the 4000 are not documented in the retrieved sources.
