# PacketWeather artwork, map, font, music and voice resources: current versions, provenance and non-commercial licence obligations (checked 2026-12-09)

Scope: every third-party resource named in `design/PacketWeather-v0.21/assets/selection.json`, `references/resource-pins.json` and `production/music/catalog.json`, rechecked against primary sources on 2026-12-09 with a generic User-Agent. No large binaries were downloaded; checksums are the ones the publisher exposes (GitHub asset digest, Hugging Face LFS oid, Wikimedia SHA-1, Debian `.dsc`). Licensing is settled; this records which obligations apply (attribution, share-alike, notices) and how authentic each resource looks for a WeatherSTAR 4000 (1991–1993) style.

Markers: **[V]** fetched and read in this pass; **[C]** carried over from the 2026-12-09 note `research_notes/Cyber weather station external research/music_and_asset_licences.md` and not refetched here.

---

## 1. Fonts: Spleen, Doc D, Bedstead and the Star4000/TWC Classics fonts

### Takeaway
Spleen **2.3.0** (2026-11-17) is the newest release, and its GitHub-published SHA-256 matches what the repo already pins. Doc D still has **no downloadable file** on itch.io. **Bedstead 3.261** (2026-02-07) is the only openly licensed font copied from a real broadcast character generator (SAA5050 teletext), but it looks European teletext, not American cable CG. The Star4000 fonts are personal-use only.

### Cited Findings
- **[V] Spleen releases.**
  - 2.3.0 published 2026-11-17T13:01:42Z. Asset `spleen-2.3.0.tar.gz`, 693,236 bytes, GitHub digest `sha256:7b5729aaa8378e9987eccdb98c644180a875dcc22ee7258d8be3791238b87a02`, URL https://github.com/fcambus/spleen/releases/download/2.3.0/spleen-2.3.0.tar.gz — [GitHub API, fcambus/spleen releases](https://api.github.com/repos/fcambus/spleen/releases)
  - Earlier releases: 2.2.0 (2026-02-01, `sha256:ec42925c6b56d2138c862b2f97147c872e472f674bf03423417d827a08d69a89`, 660,902 bytes) and 2.1.0 (2024-03-22, no published digest). The release bodies are empty, so there are no inline release notes — [GitHub API, fcambus/spleen releases](https://api.github.com/repos/fcambus/spleen/releases)
- **[V] Spleen in the repo.** `assets/fonts/manifest.json` already records Spleen 2.3.0 with the same tarball SHA-256, plus `spleen-6x12.bdf`, `spleen-12x24.bdf`, `spleen-16x32.bdf` and LICENSE (BSD-2-Clause, Frederic Cambus). The design register is stale: `resource-pins.json` still pins `spleen.archive` at 2.0.0 (NetBSD SHA-512) and `selection.json` names "Spleen 2.0.0" — local files `assets/fonts/manifest.json` and `design/PacketWeather-v0.21/references/resource-pins.json`
- **[V] Doc D page.**
  - Title "Doc D – Old-School Bitmap/Pixel Font" by virtualritz, "A hand-made bitmap font from 1993, repackaged as ready-to-use PNG tilesets". DOCD is monospaced 6×13; DOCDP is proportional, 2–11 px wide and 13 px tall. Code points 32–255.
  - Licence text: "Creative Commons Attribution-ShareAlike 4.0 (CC BY-SA 4.0). Free to use, including in commercial projects – just credit the original and keep any derivatives under the same license. Credit: DOCD/DOCDP fonts by Moritz Moeller (virtualritz@protonmail.com)."
  - Status "Released". The page has no upload or file list and no download button markup.
  - [Doc D on itch.io](https://virtualritz.itch.io/doc-d-pixel-fonts)
- **[V] Doc D itch metadata.** The data endpoint shows `"price":"$0.00"`, `"suggested_price":"$1.00"`, id 4625360 and tags including "no-ai". It exposes no file name, version or checksum — [itch.io data.json](https://virtualritz.itch.io/doc-d-pixel-fonts/data.json)
- **[V] Bedstead.**
  - What it is: "a family of outline fonts based on the characters produced by the Mullard SAA5050 series of Teletext Character Generators". The chip generates a 5×9 matrix, smoothed to 10×18.
  - Styles: six widths (Ultra Condensed and Extra Condensed simulate teletext double height), each with a bold variant.
  - Formats: OTF; BDF at 10 and 20 px, plus a 20 px bold.
  - Download: full distribution `bedstead-3.261.zip`. No checksum is published on the page.
  - [Bedstead](https://bjh21.me.uk/bedstead/)
- **[V] Bedstead copyright.** "The program that generates Bedstead and all of the newly-designed glyphs have been released into the public domain. I believe that the original SAA5050 bitmap font is essentially in the public domain in the United Kingdom as a result of Section 55 of the Copyright, Designs and Patents Act 1988…" — [Bedstead](https://bjh21.me.uk/bedstead/)
- **[V] Bedstead 3.261 release notes (2026-02-07).** "Manufacturer name, vendor URL, licensing URL, and sample text were added. Copyright notice removed"; 13 glyphs redesigned; 321 new characters — [Bedstead NEWS](https://bjh21.me.uk/bedstead/NEWS)
- **[C] WS4000 lettering.** It was a proprietary raster font in firmware. Cells were 18×36 and 18×18 with a fixed 18 px advance (techknight's WeatherSTAR Jr. ROM dump, "almost 100% identical" to the 4000's) — [Hackaday.io log](https://hackaday.io/project/178144/log/190906)
- **[C] TWC Classics terms.** "All of them items below are free to download and use for any personal project. You may not use them for anything that you plan to release to the public." The fonts are Nick Smith's "replication of the original font used on the local forecast" — [TWC Classics Downloads](https://twcclassics.com/downloads.html)
- **[V] ws4kp fonts.** ws4kp still ships `server/fonts/Star4000.woff`, `Star4000 Large.woff`, `Star4000 Small.woff` and `Star4000 Extended.woff` at HEAD `e213d01b4623db43bf45dfc449a6d090a4c4604c` (2026-11-22). Its README credits TWC Classics for "A font set used on the original WeatherStar 4000" — [GitHub tree API, netbymatt/ws4kp](https://api.github.com/repos/netbymatt/ws4kp/git/trees/main?recursive=1); [ws4kp README](https://raw.githubusercontent.com/netbymatt/ws4kp/main/README.md)
- **[C] VileR's Ultimate Oldschool PC Font Pack** v2.2 is CC BY-SA 4.0. It contains PC and video-card ROM fonts, not broadcast CG fonts — [int10h.org](https://int10h.org/oldschool-pc-fonts/readme/)

### Inferences
- **Spleen obligations.** BSD-2-Clause asks for the copyright notice, conditions and disclaimer to travel with any redistributed copy of the font files: in the repo, the Nix closure or a release image. Rendered video frames are not a redistribution of the font. An on-screen credit is optional.
- **Spleen authenticity: moderate.** The 1:2 monospaced cell (12×24, 16×32) matches the WS4000's 18×36 raster. The letterforms are a 2018 terminal design. Draw it the WS4000 way (white or yellow fill, black outline, hard lower-right shadow) to close most of the gap.
- **Bedstead authenticity: moderate-to-high as a real broadcast CG.** Bedstead Bold Ultra Condensed or Extra Condensed would give tall double-height broadcast lettering. Its character shapes are the SAA5050's rounded diagonals, which read as UK teletext/Ceefax rather than US cable.
- **Bedstead obligations.** None (public domain). A courtesy credit is reasonable. Because 3.261 added a "licensing URL" to the font metadata, read the OTF `name` table after acquisition to record exactly which public-domain instrument it cites.
- **Doc D.** It cannot be pinned (no file, revision or digest). It is also a light 1 px, 13 px GUI face that does not resemble WS4000 broadcast lettering. If it ever becomes available: credit "DOCD/DOCDP fonts by Moritz Moeller", CC BY-SA 4.0, and share any modified font files under CC BY-SA 4.0.
- **Star4000.** Excluded on the archive's own terms (no public release). It also replicates TWC's proprietary font.

### Gaps
- No publisher checksum exists for Bedstead 3.261. The zip's bytes and the licence string in its metadata were not inspected.
- I found no openly licensed recreation of a 1990s US cable CG font (Chyron, Vert, Dubner, or the WS4000 ROM face).
- The Spleen 2.3.0 changes against 2.2.0 are undocumented on the release page.

---

## 2. Icons and art: Tango, Mosaic/NCSA icons, ws4kp backgrounds

### Takeaway
- **Tango.** The newest Tango is **0.9.0** (2025-02-20), a revival by Matteo Bini packaged in Debian trixie, forky and sid under **CC0-1.0**, except three PDF icon files under LGPL-2.1. The original freedesktop 0.8.90 (2009) stays public domain.
- **Mosaic icons.** Their public-domain status rests on the upstream httpd README, mirrored at help.hawaii.gov. Debian's copyright file still has no icon stanza.
- **ws4kp backgrounds.** They are mixed authorship: Battaglia's originals plus 2025–2026 additions by Matt Walsh. The repository's MIT licence covers them; no file-level exclusions are documented apart from the TWC-derived fonts and icons.

### Cited Findings
- **[V] freedesktop Tango directory.** The last release is `tango-icon-theme-0.8.90.tar.gz` / `.tar.bz2`, dated 2009-02-26 — [tango.freedesktop.org/releases](https://tango.freedesktop.org/releases/)
- **[C] 0.8.90 digest.** The `resource-pins.json` SHA-256 for the 0.8.90 tar.gz is `6e98d8032d57d818acc907ec47e6a718851ff251ae7c29aafb868743eb65c88e`, corroborated by PureOS — [PureOS tango-icon-theme](https://software.pureos.net/package/src/pureos/amber/tango-icon-theme)
- **[V] Tango 0.9.0 upstream.**
  - Release `0.9.0`, created 2025-02-20T19:40:07Z by Matteo Bini.
  - Tag commit `3e4490bc2d50c589157e67e8f4ebca77887d8f40`, tag message "First!".
  - Tarball https://git.golem.linux.it/matteobin/tango-icon-theme/archive/0.9.0.tar.gz. No release assets and no published digest.
  - [Gitea API, matteobin/tango-icon-theme releases](https://git.golem.linux.it/api/v1/repos/matteobin/tango-icon-theme/releases?limit=3); [tags](https://git.golem.linux.it/api/v1/repos/matteobin/tango-icon-theme/tags?limit=3)
- **[V] Debian Tango versions.** `tango-icon-theme` is 0.8.90-8 in bullseye, 0.8.90-11 in bookworm, and 0.9.0-1 in trixie, forky and sid — [Debian madison](https://qa.debian.org/madison.php?package=tango-icon-theme&text=on)
- **[V] Debian 0.9.0-1 `.dsc`.** `tango-icon-theme_0.9.0.orig.tar.xz` has SHA-256 `82c5c17fe905961c099fa4100192335e7d376478e8b806ed8465f4d861ed4b92` and is 1,618,248 bytes — [Debian pool .dsc](https://deb.debian.org/debian/pool/main/t/tango-icon-theme/tango-icon-theme_0.9.0-1.dsc)
- **[V] Debian (trixie) copyright file.**
  - `Files: *` is `License: CC0-1.0`. Copyright 2005–2009 Ulisse Perusin, Steven Garrity, Lapo Calamandrei, Ryan Collier, Rodney Dawes, Andreas Nilsson, Tuomas Kuosmanen, Garrett LeSage and Jakub Steiner; © 2025 Matteo Bini and Elena Mosca.
  - Exception: `32x32/mimetypes/application-pdf.png`, `32x32/mimetypes/application-pdf.svg` and `scalable/mimetypes/application-pdf.svg` are `LGPL-2.1` (David Vignoni, Link Dupont).
  - Source: https://git.golem.linux.it/matteobin/tango-icon-theme
  - [Debian stable tango-icon-theme copyright](https://metadata.ftp-master.debian.org/changelogs/main/t/tango-icon-theme/stable_copyright)
- **[C] 0.8.90 public-domain basis.** Debian's 0.8.90-11 copyright says Novell tracked down contributors to relicense "into Public Domain"; the tarball COPYING says "The icons in this repository are herefore released into the Public Domain" — [Debian 0.8.90-11 copyright](https://metadata.ftp-master.debian.org/changelogs/main/t/tango-icon-theme/tango-icon-theme_0.8.90-11_copyright)
- **[V] Mosaic icons, upstream README.** "These icons were originally made for Mosaic for X and have been included in the NCSA httpd and Apache server distributions in the past. They are in the public domain and may be freely included in any application. The originals were done by Kevin Hughes (kevinh@kevcom.com). Andy Polyakov tuned the icon colors and added a few new images." Also: "Please feel free to tweak and rename the icons as you like." — [Apache httpd docs/icons/README](https://raw.githubusercontent.com/apache/httpd/trunk/docs/icons/README)
- **[V] Mosaic icons, Hawaii mirror.** help.hawaii.gov/icons is an Apache directory index of GIF (2004-11-20) and PNG (2007-08/09) icons. It carries the same "Public Domain Icons" text and lists `apache_pb.gif` among the files — [help.hawaii.gov/icons](https://help.hawaii.gov/icons/)
- **[V] apache2-data versions.**

  | Suite | Version |
  |---|---|
  | bullseye | 2.4.62-1~deb11u1 |
  | bookworm | 2.4.68-1~deb12u1 |
  | bookworm-security | 2.4.72-1~deb12u1 |
  | trixie / trixie-security | 2.4.71-1~deb13u1 |
  | forky | 2.4.71-1 |
  | sid | 2.4.72-1 |

  [Debian madison](https://qa.debian.org/madison.php?package=apache2-data&text=on)
- **[V] Debian apache2 copyright file.** It contains no stanza for the icons: a search for "icons" returned nothing. The [C] note records `Files: *` as Apache-2.0 — [Debian apache2 copyright](https://metadata.ftp-master.debian.org/changelogs/main/a/apache2/stable_copyright)
- **[V] ws4kp acknowledgements.** "Mike Battaglia for the original project… He's also responsible for all of the background graphics including the maps used in the application." The project "was forked from his work in August 2020" — [ws4kp README](https://raw.githubusercontent.com/netbymatt/ws4kp/main/README.md)
- **[V] Battaglia's disclaimer.** "All of the back ground graphics of this web site were created from scratch. The icons were created by Charles Abel and Nick Smith (http://twcclassics.com/downloads/icons.html) as well as by Malek Masoud. The fonts were originally created by Nick Smith… The music is copyrighted by the respective artists and/or label companies." — [vbguyny/ws4kp README](https://raw.githubusercontent.com/vbguyny/ws4kp/master/README.md)
- **[V] ws4kp background history.** All 13 commits touching `server/images/backgrounds` are by Matt Walsh, 2025-05-14 to 2026-09-24. They include "portrait current conditions", "local forecast enhanced-wide", "hourly enhanced" and "better background and wide screen for hazard displays" — [GitHub API, commits on server/images/backgrounds](https://api.github.com/repos/netbymatt/ws4kp/commits?path=server/images/backgrounds&per_page=100)
- **[V] ws4kp tree at HEAD `e213d01b4623db43bf45dfc449a6d090a4c4604c` (latest tag v8.2.4).**
  - `server/images/backgrounds/` holds 1–7.png plus portrait, wide and wide-enhanced variants.
  - `image-templates/*.xcf` are GIMP masters, including "Radar Basemap" 1–5.
  - `server/images/maps/` holds forecast-conus/alaska/hawaii and radar-conus tiles.
  - TWC-derived icons are in `server/images/icons/{current-conditions,regional-maps,moon-phases}`. `server/images/logos/noaa.gif` is also present.
  - [GitHub tree API](https://api.github.com/repos/netbymatt/ws4kp/git/trees/main?recursive=1); [tags](https://api.github.com/repos/netbymatt/ws4kp/tags?per_page=3)
- **[V] Battaglia's own background files.** `vbguyny/ws4kp` at tree `bb6a9aee9485b114cec0b7b834f84803151782ad` holds `Images/BackGround1.png` … `BackGround9_2.png` — [GitHub tree API, vbguyny/ws4kp](https://api.github.com/repos/vbguyny/ws4kp/git/trees/master?recursive=1)
- **[C] Licences.** netbymatt/ws4kp: "MIT License / Copyright (c) 2020-2026 Matt Walsh". vbguyny/ws4kp: "MIT License / Copyright (c) 2016-2024 Michael Battaglia" — [netbymatt LICENSE](https://raw.githubusercontent.com/netbymatt/ws4kp/main/LICENSE); [vbguyny LICENSE](https://raw.githubusercontent.com/vbguyny/ws4kp/master/LICENSE)

### Inferences
- **Tango version choice.**
  - 0.9.0 is the newest. Its licence is cleaner and machine-readable (CC0-1.0); it needs the three PDF mimetype icons excluded, which are LGPL.
  - Its art is the 2005–2009 Tango look, and the 2025 revival appears to be a maintenance repackaging ("First!" tag, Debian `Source:`). I did not diff the artwork against 0.8.90.
  - Either version needs no attribution.
  - Authenticity: **low-to-moderate**. Tango is glossy 2000s desktop art, not early-1990s shaded broadcast illustration. The design itself calls it "later 2000s aesthetic".
- **Mosaic icons.**
  - Obligations: none, since they are public domain. A provenance record and a courtesy credit to Kevin Hughes and Andy Polyakov are good practice.
  - Exclude `apache_pb*` and any Apache, PDF or ODF logos.
  - Authenticity: **moderate**. They are genuine 1993–94 artwork (Mosaic era), but small 20×22 UI icons rather than weather illustrations.
- **ws4kp backgrounds.**
  - Obligations: MIT requires the copyright and permission notice in any copy, so keep both MIT notices (Walsh 2020–2026, Battaglia 2016–2024) with the files.
  - "Battaglia authorship" is accurate only for files that came from the fork. Many current `server/images/backgrounds/*` files (portrait, wide-enhanced, hazard) were reworked or added by Walsh.
  - To claim Battaglia-only provenance, take files from `vbguyny/ws4kp` `Images/BackGround*.png` instead.
  - Exclude `icons/` (TWC Classics), `fonts/` (TWC Classics), `logos/noaa.gif` (NOAA mark) and the radar-conus base tiles (the README says Battaglia made the maps, but their source cartography is undocumented).
  - Authenticity: **highest of any option**. They are deliberate pixel-faithful recreations of the WS4000 gradient panels. The design's choice of original procedural gradients is the lower-resemblance option.

### Gaps
- No published checksum exists for the Tango 0.9.0 upstream tarball; only Debian's `orig.tar.xz` digest exists. I did not verify that Debian's orig equals the Gitea archive.
- Per-file git authorship of every ws4kp background before the 2025-05-14 path move was not traced.
- I did not compare the 20 local Mosaic PNGs byte for byte with the Hawaii mirror's PNGs.

---

## 3. Maps: Natural Earth

### Takeaway
The newest release is **v5.1.2** (tag commit `f1890d9f152c896d250a77557a5751a93d494776`, 2022-05-13). The repo map is built from the **v5.1.1** commit `9380cca…`. The v5.1.2 changes touch only 50m disputed areas and a populated-place spelling, not the 1:110m Admin-0 countries. The data is public domain; credit is optional.

### Cited Findings
- **[V] Releases and tags.** v5.1.2 published 2022-05-13T23:24:34Z; v5.1.1 published 2022-05-13T05:40:17Z.

  | Tag | Commit |
  |---|---|
  | v5.1.2 | `f1890d9f152c896d250a77557a5751a93d494776` |
  | v5.1.1 | `9380cca83db5f9aef52d5e762765100745f84b27` |
  | v5.1.0 | `6a9da465f6f05b9936e34340d6a81a00f79ac1a2` |

  [GitHub API releases](https://api.github.com/repos/nvkelso/natural-earth-vector/releases); [tags](https://api.github.com/repos/nvkelso/natural-earth-vector/tags)
- **[V] v5.1.2 summary.** "Add missing TLC point-of-view to `ne_50m_admin_0_boundary_lines_disputed_areas` theme" and "Spelling of Londonderry/Derry populated place" — [v5.1.2 release](https://github.com/nvkelso/natural-earth-vector/releases/tag/v5.1.2)
- **[V] Default branch.** `master` HEAD is `ca96624a56bd078437bca8184e78163e5039ad19` (2022-06-02, "marine for both #697 and #735"), after "bump to v5.2.0-pre" on 2022-05-21. Repo `pushed_at` is 2024-04-22, not archived. No v5.2.0 release exists — [GitHub API commits](https://api.github.com/repos/nvkelso/natural-earth-vector/commits?per_page=5); [repo](https://api.github.com/repos/nvkelso/natural-earth-vector)
- **[V] Terms of use.** "All versions of Natural Earth raster + vector map data found on this website are in the public domain… No permission is needed to use Natural Earth. Crediting the authors is unnecessary. However, if you wish to cite the map data… Short text: Made with Natural Earth. Long text: Made with Natural Earth. Free vector and raster map data @ naturalearthdata.com." — [Natural Earth Terms of Use](https://www.naturalearthdata.com/about/terms-of-use/)
- **[V] Repo map record.** `assets/maps/manifest.json` records source `…/9380cca83db5f9aef52d5e762765100745f84b27/geojson/ne_110m_admin_0_countries.geojson`, source SHA-256 `6866c877d39cba9c357620878839b336d569f8c662d3cfab4cb1dbe2d39c977f`, labelled "v5.x" — local file `assets/maps/manifest.json`

### Inferences
- Commit `9380cca` is exactly tag v5.1.1, so the repo label can be made precise ("v5.1.1"). Moving to v5.1.2 (`f1890d9`) is the "newest" pin. The 110m countries GeoJSON is probably byte-identical, but confirm by fetching it at `f1890d9` and comparing SHA-256 before relabelling.
- Obligations: none. Use "Made with Natural Earth." as a courtesy credit.
- Authenticity: neutral. The WS4000 used its own stylised gray-land/blue-water basemaps; Natural Earth 110m generalised outlines styled flat give a comparable look.

### Gaps
- The 110m admin-0 GeoJSON at v5.1.2 was not hashed in this pass.
- The naturalearthdata.com downloads page exposes no version string in its HTML.

---

## 4. Music: the 14 catalog candidates and Twitch's music rules

### Takeaway
- **Licences.** All 14 are still available under the stated licences. Incompetech and Audionautix now state **CC BY 4.0** on their own sites; the Wikimedia Commons copies are CC BY 3.0. All three OpenGameArt tracks are **CC0**.
- **Commons pins.** The 10 page revisions and SHA-1 values in `production/music/catalog.json` match the live Commons files exactly.
- **Smooth Sailing.** Its Commons archive pin is the "Full Track" file, while its `download_url` is the short version.
- **Twitch.** The guidelines (last modified 07/31/2023) allow licensed music. They ban radio-station-style broadcasts "without a live visual performance" and say nothing about CC.

### Cited Findings
- **[V] Incompetech (`pieces.json`).**

  | Title | ISRC | Length | BPM | Uploaded | Notes |
  |---|---|---|---|---|---|
  | Local Forecast | USUAN1300010 | 2:45 | 93 | 2013-02-02 | "Spritely little jazz hybrid piece… This version cleanly loops"; Piano, Bass, Drum Kit, Electric Piano, Flute, Trumpet, Percussion, Guitar |
  | Local Forecast - Slower | USUAN1300011 | 3:20 | 77 | 2013-02-02 | "Super laid-back chillin jazz hybrid… tiki, spacey vibe… cleanly loops" |
  | Local Forecast - Elevator | USUAN1300012 | 3:09 | 82 | 2013-02-02 | "processed it and mixed it to sound like crappy elevator speakers" |
  | Airport Lounge | USUAN1100806 | 5:08 | 129 | 2011-03-07 | "guaranteed not to steal focus"; Bass, Drum Kit, Electric Piano, Vibraphone |
  | George Street Shuffle | USUAN1300035 | 4:28 | 153 | 2013-08-21 | "Nice little non-offending light jazz piece for vibes" |

  [Incompetech pieces.json](https://incompetech.com/music/royalty-free/pieces.json)
- **[V] Incompetech credit template.** "Title Kevin MacLeod (incompetech.com) / Licensed under Creative Commons: By Attribution 4.0 / https://creativecommons.org/licenses/by/4.0/". On streaming sites: "Yes. Be sure to credit me." Also: "Is this music Copyright Free? No. All of this music is copyrighted." — [Incompetech FAQ](https://incompetech.com/music/royalty-free/faq.html)
- **[V] Incompetech livestream credits.** "Credits must be placed so that a person with reasonable effort can find out about the music." Required: "My name ("Kevin MacLeod")", "The titles", "A link to the source of the music (incompetech.com)", "The license you are using (Creative Commons 4.0: By)". A profile "Music" section, an on-stream overlay, or a live announcement "will satisfy the terms" — [Incompetech Twitch and Livestreaming FAQ](https://incompetech.com/music/royalty-free/twitchFAQ.html)
- **[V] Audionautix licence.** "All music produced by Jason Shaw on AudionautiX is released under Creative Commons Attribution 4.0 International License… You are free to use the music (even for commercial purposes) as long as you provide a link to this website from yours OR credit us with, "music by audionautix.com"." — [Audionautix Creative Commons Music](https://audionautix.com/creative-commons-music)
- **[V] Audionautix listings.**
  - Jazz page: "Standard Jazz Bars(3:02)" (Genre: jazz), "Sideways Samba" (JAZZ), "Closer To Jazz" (JAZZ).
  - Jazz + Funk page: "Smooth Jazz Night", "Smooth Sailing", a separate "Smooth Sailing Full Track", and "Thorns Of Omar V2 (3:23)", all JAZZ+FUNK.
  - [Audionautix Jazz](https://audionautix.com/free-music/jazz); [Audionautix Jazz + Funk](https://audionautix.com/free-music/jazz-funk)
- **[V] OpenGameArt "Elevator Music".** Author "Pro Sensory", Saturday, February 4, 2017, License CC0, `ElevatorMusic.wav` 16.9 Mb. Notice: "Just include my name Alex McCulloch. Attribution appreciated but not required." — [OGA Elevator Music](https://opengameart.org/content/elevator-music)
- **[V] OpenGameArt "Elevator Music 2".** Pro Sensory, Sunday, February 5, 2017, CC0, `ElevatorMusic2.wav` 19.8 Mb. Notice: "Just state my name Alex McCulloch in your game. Attribution appreciated but not required." — [OGA Elevator Music 2](https://opengameart.org/content/elevator-music-2)
- **[V] OpenGameArt "Bossa Nova".** Joth, Sunday, August 28, 2016, CC0, `8bit Bossa.mp3` 1.2 Mb — [OGA Bossa Nova](https://opengameart.org/content/bossa-nova). **[C]** It is tagged chiptune/"129bpm"/"loop"
- **[V] Commons file identities.** Each file page states `LicenseShortName` "CC BY 3.0". The Audionautix pages state 'Required credit: "music by audionautix.com"'. All match the repo catalog.

  | File | Current revision (timestamp) | SHA-1 | Bytes |
  |---|---|---|---|
  | Local Forecast (ISRC USUAN1300010).mp3 | 1187436262 (2026-03-27) | `6ccf087443e1cd73ad5c8b27cfafb79fd4779d0c` | 6,611,177 |
  | Local Forecast - Slower (ISRC USUAN1300011).mp3 | 1290436859 (2026-10-22) | `4ae0b65f691b2afd3873544a511b2c2a1eeded42` | 7,984,182 |
  | Local Forecast - Elevator (ISRC USUAN1300012).mp3 | 1308066143 (2026-11-28) | `b59d23c7d2c18d35b417362d3e89b24bcb40c24a` | 7,570,404 |
  | Airport Lounge (ISRC USUAN1100806).mp3 | 1086676308 (2025-09-16) | `50237d5ab83be42614b657e9572a96360de6564e` | 12,309,016 |
  | George Street Shuffle (ISRC USUAN1300035).mp3 | 1086677879 (2025-09-16) | `689d891a77f001fd587c89694a6045b36e9436ef` | 10,734,389 |
  | Audionautix-com-ccby-smoothjazznight.mp3 | 932352917 | `7611b0b60c9d35663719c7f8261982c63c474542` | 1,760,211 |
  | Audionautix-com-ccby-standardjazzbars.mp3 | 932353966 | `c0a810e858191b370b91b4cd9ed17ad70b7ff3fc` | 2,921,697 |
  | Audionautix-com-ccby-sidewayssamba.mp3 | 932352646 | `172279c00e0e3dd5788adda8e9ae4f59f45fa65b` | 7,642,428 |
  | Audionautix-com-ccby-closertojazz.mp3 | 926003363 | `dd72e6a31101467952f644f3f0afb5f5295c7de9` | 2,863,065 |
  | Audionautix-com-ccby-smoothsailingfulltrack.mp3 | 932353010 | `96f4f8c3bf7906244bf49e54be8cc2a161b8bf4f` | 13,446,597 |

  [Commons API imageinfo query](https://commons.wikimedia.org/w/api.php?action=query&prop=imageinfo|revisions&iiprop=sha1|size|url|timestamp|extmetadata&titles=File:Local_Forecast_(ISRC_USUAN1300010).mp3)
- **[V] Repo catalog.** All 14 tracks have `status: acquired` with a local SHA-256 taken from the author-site downloads (incompetech.com, audionautix.com, opengameart.org). Smooth Sailing's `download_url` is `https://audionautix.com/Music/SmoothSailing.mp3`, but its `archive_recording` is the Commons **Full Track** file. Thorns Of Omar V2 has no Commons archive record — local file `production/music/catalog.json`
- **[V] Twitch Music Guidelines** ("Last modified on 07/31/2023").
  - Permitted: "Music Licensed to You – Copyrighted music owned in whole or in part by someone other than you, if you have secured a license to share it on Twitch from all of the relevant copyright holder(s)."
  - Not permitted: "Radio Station-Style Broadcast – Radio station-style broadcasts of recorded music without a live visual performance, unless you own the necessary rights… and have received prior written authorization from Twitch…"
  - Detection: "We may mute VODs and delete Clips where our audio recognition system detects copyrighted audio in them", with an appeal route.
  - The page does not mention Creative Commons or royalty-free music.
  - [Twitch Music Guidelines](https://legal.twitch.com/legal/music/)
- **[C] CC and sync.** The CC BY 4.0 legal code treats syncing music "in timed relation with a moving image" as Adapted Material. Section 3(a) attribution may be satisfied "in any reasonable manner", including a link to a page holding the information — [CC BY 4.0 legal code](https://creativecommons.org/licenses/by/4.0/legalcode.en)
- **[C] Incompetech Content ID.** Incompetech says its music is "pre-registered" with Content ID and offers a dispute and release process — [Incompetech Content ID](https://incompetech.com/music/royalty-free/youtube-contentid.html)
- **[V] Period music.** ws4kp: "The WeatherStar had wonderful background music from the smooth jazz and new age genres by artists of the time… it's all copyrighted music" — [ws4kp README](https://raw.githubusercontent.com/netbymatt/ws4kp/main/README.md)

### Inferences
- **Which CC version governs.** The repo's bytes came from the author sites, so CC BY 4.0 governs them and the 4.0 credit is the correct one. The Commons CC BY 3.0 records stay valid as an independent archive identity: the licence is irrevocable, and the same work is offered under both.
- **CC BY obligations** for the 10 MacLeod and Shaw tracks:
  - creator, title, source link and licence name with URI, all findable "with reasonable effort";
  - indicate modifications. Loudness normalisation, trims, loop edits and the syncing itself make the stream Adapted Material, so say "edited" or "mixed for broadcast";
  - no implied endorsement.
- **CC0 tracks.** No obligation. The authors ask for "Alex McCulloch"; give it as a courtesy.
- **Twitch.** The station shows live data graphics with music as a bed, so it is not a "radio station-style broadcast without a live visual performance". Music must stay incidental. VOD muting from audio recognition remains possible for Incompetech tracks; keep the credits in the channel description to support an appeal.
- **Authenticity against WS4000 smooth jazz and new age:**

  | Track | Fit |
  |---|---|
  | Local Forecast; Local Forecast - Slower | **High**: electric piano, flute and trumpet jazz hybrid; loops cleanly; the title alone evokes the segment |
  | Airport Lounge | **High**: electric piano and vibes, unobtrusive |
  | George Street Shuffle | **Moderate-high**: vibes light jazz, brisk at 153 BPM |
  | Smooth Jazz Night, Smooth Sailing (prefer the Full Track to match the archive pin) | **High** in genre (jazz-funk), per the listing; not auditioned |
  | Standard Jazz Bars, Closer To Jazz, Sideways Samba | **Moderate**: straight jazz and samba, less "smooth" |
  | Thorns Of Omar V2 | **Unknown**: jazz-funk listing; title suggests a world-fusion feel |
  | Elevator Music 1/2 | **Moderate**: lounge and elevator style |
  | Local Forecast - Elevator | **Low** for a main bed: deliberately degraded "crappy elevator speakers" processing; a novelty or transition cue at most |
  | Bossa Nova (Joth) | **Low**: 8-bit chiptune timbre, off-period for 1991–93 cable |

### Gaps
- No audio was auditioned in this pass. The fit ratings use publisher descriptions and instrument lists.
- Thorns Of Omar V2 has no archival (Commons) identity, so only the local SHA-256 exists.
- OGA publishes no checksums.
- Whether Twitch's audio-recognition database includes Incompetech or Audionautix recordings is not documented by Twitch.

---

## 5. Voices: Piper Norman and Kristin, Kokoro-82M

### Takeaway
- **Piper.** The Norman and Kristin ONNX files at piper-voices `main` (revision `3aa81dc…`, 2026-12-09) have **the same SHA-256 as the pinned introduction commits**: unchanged despite December 2026 retraining activity on other voices. Both model cards list a LibriVox **public-domain** dataset, and Piper's COMMERCIAL_USE list includes both. The Piper engine is now **v1.9.0** (2026-12-03).
- **Kokoro.** Kokoro-82M is still at `f3ff357…` (last modified 2025-04-10), Apache-2.0 weights. All seven voice SHA-256 values match the pins. Its training data includes CC BY corpora and synthetic audio from closed TTS models.

### Cited Findings
- **[V] piper-voices repository.** sha `3aa81dc90fa03bbac332095ba85e1f705d495d13`, lastModified 2026-12-09T16:52:43Z, card licence `mit` — [HF API rhasspy/piper-voices](https://huggingface.co/api/models/rhasspy/piper-voices)
- **[V] Recent piper-voices commits.** They retrain other voices, e.g. "Retrain ru_RU-ruslan and ar_JO-kareem medium from the rdh base" (2026-12-09) and "Retrain en_US-hfc_male medium from the rdh base" (2026-12-06) — [HF API commits](https://huggingface.co/api/models/rhasspy/piper-voices/commits/main)
- **[V] Norman files at `main`.** `en_US-norman-medium.onnx` is 63,531,379 bytes with LFS SHA-256 `b9739443232a80a59c7d18810dd856899bf16a7964725f5ab81ea49b1351cb71`. Git oids: `.onnx.json` 4,968 bytes, `64985a9c6620d5522c500dd42224be7998f83f39`; `MODEL_CARD` 528 bytes, `0c932c8a92562aab6bb0373eb502babc6275d290` — [HF tree API, norman/medium](https://huggingface.co/api/models/rhasspy/piper-voices/tree/main/en/en_US/norman/medium)
- **[V] Kristin files at `main`.** `en_US-kristin-medium.onnx` is 63,531,379 bytes with LFS SHA-256 `5849957f929cbf720c258f8458692d6103fff2f0e3d3b19c8259474bb06a18d4`. Git oids: `.onnx.json` 4,968 bytes, `e94be84ab0dc3532b4b2b48cbb1f5d4a8746bedd`; `MODEL_CARD` 479 bytes, `40000a8e64cf5deb284a999cda92af78cdae783a` — [HF tree API, kristin/medium](https://huggingface.co/api/models/rhasspy/piper-voices/tree/main/en/en_US/kristin/medium)
- **[V] Norman model card.** 22,050 Hz; Dataset URL https://librivox.org, "License: public domain". "US English male voice… Trained from scratch on medium quality settings for 1200 epochs… about 15.5 hours of recordings. All recordings came from LibriVox.org. I forgot to save the ckpt file on this one." Training reference: https://brycebeattie.com/files/tts/ — [Norman MODEL_CARD](https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/norman/medium/MODEL_CARD)
- **[V] Kristin model card.** "US English female voice… Trained from scratch… 2000 epochs… about 11.5 hours… All recordings came from LibriVox.org"; dataset licence "public domain" — [Kristin MODEL_CARD](https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/kristin/medium/MODEL_CARD)
- **[V] Piper COMMERCIAL_USE.md.**
  - "The Piper project grants no license over voice models. A voice's rights come from its training data and from the person who trained it."
  - "Whether a trained model is a derivative work of its recordings is unsettled. Piper takes no position on it."
  - The table lists `en_US-kristin-medium` and `en_US-norman-medium` as "Public domain", and `en_US-john-medium` as "Public domain (fine-tuned from en_US-kristin-medium)". For CC0 and public domain the obligation is "Nothing."
  - "When you ship a voice, ship its MODEL_CARD with it."
  - [Piper COMMERCIAL_USE.md](https://raw.githubusercontent.com/OHF-Voice/piper1-gpl/main/docs/COMMERCIAL_USE.md)
- **[V] Piper engine releases.** v1.9.0 published 2026-12-03, v1.8.0 2026-09-04, v1.7.0 2026-08-15 — [GitHub API, OHF-Voice/piper1-gpl releases](https://api.github.com/repos/OHF-Voice/piper1-gpl/releases?per_page=3)
- **[V] Kokoro-82M repository.** sha `f3ff3571791e39611d31c381e3a41a3af07b4987`, lastModified 2025-04-10T18:12:48Z, licence `apache-2.0`. `kokoro-v1_0.pth` is 327,212,226 bytes, SHA-256 `496dba118d1a58f5f3db2efc88dbdc216e0483fc89fe6e47ee1f2c53f18ad1e4` — [HF API hexgrad/Kokoro-82M](https://huggingface.co/api/models/hexgrad/Kokoro-82M); [tree](https://huggingface.co/api/models/hexgrad/Kokoro-82M/tree/main)
- **[V] Kokoro voice files at `main`.** All equal the `resource-pins.json` values.

  | Voice | Bytes | SHA-256 |
  |---|---|---|
  | af_bella | 523,425 | `8cb64e02…8e48d6` |
  | af_heart | 523,425 | `0ab5709b…cb4ff` |
  | af_nicole | 523,430 | `c5561808…4c5da` |
  | af_sarah | 523,425 | `49bd364e…8cef9` |
  | am_fenrir | 523,430 | `98e507ec…c3c37a` |
  | am_michael | 523,435 | `9a443b79…bd37` |
  | am_puck | 523,420 | `dd1d8973…f36223` |

  [HF tree API, voices](https://huggingface.co/api/models/hexgrad/Kokoro-82M/tree/main/voices)
- **[V] Kokoro model card, licence and data.**
  - "With Apache-licensed weights, Kokoro can be deployed anywhere."
  - Data: "trained exclusively on permissive/non-copyrighted audio data… Audio licensed under Apache, MIT, etc; Synthetic audio generated by closed TTS models from large providers… No synthetic audio from open TTS models or 'custom voice clones'"; "A few hundred hours of audio".
  - CC BY data in v1.0: Koniwa `tnc` (<1h, CC BY 3.0) and SIWIS (<11h, CC BY 4.0).
  - Trained by `@rzvzn`.
  - [Kokoro-82M README](https://huggingface.co/hexgrad/Kokoro-82M/resolve/main/README.md)
- **[V] Repo engine config.** `production/narration/tts-engine.json` selects `en_US-norman-medium` with `model_sha256` `b9739443…1cb71`, which equals the current upstream LFS digest — local file `production/narration/tts-engine.json`

### Inferences
- **Piper Norman/Kristin obligations.** No attribution is legally required (public-domain chain). Two steps follow from Piper's guidance: ship `MODEL_CARD` with the voice, and keep the GPL-3.0 notice and source availability for the piper1-gpl engine if the station image is distributed. Broadcasting synthesised audio alone is not a GPL distribution.
- **Newest pins.**
  - Pin the files at piper-voices `3aa81dc90fa03bbac332095ba85e1f705d495d13`. They are byte-identical to the introduction commits, so either revision works.
  - Record the config and MODEL_CARD git blob oids above. Hugging Face publishes no SHA-256 for non-LFS files.
- **Piper authenticity.** Norman is a medium-quality 22 kHz LibriVox read voice, adequate for a calm "Vocal Local"-style narrator. The design treats Dan Chandler and Allan Jackson as cadence references only.
- **Kokoro obligations and caveats.** Apache-2.0 asks for the licence and NOTICE with redistributed weights. The CC BY corpora (Japanese Koniwa, French SIWIS) are not in the English voices' data path as far as the card states, so English output needs no credit; a courtesy model credit is reasonable. Provenance caveat: part of the training set is synthetic output of unnamed closed commercial TTS models, whose terms are not documented.
- **Kokoro format caveat.** `.pth`/`.pt` artefacts are pickles; the design already requires audited conversion.

### Gaps
- The `piper1-gpl` v1.9.0 tag commit was not re-resolved in this pass. The design pins commit `6383ff2…` as v1.9.0.
- I did not check whether brycebeattie.com documents the specific LibriVox titles and readers used. LibriVox recordings are public-domain dedications by volunteer readers.
- Kokoro: no newer upstream release than v1.0 (2025-04-10) was found in the hexgrad repository.

---

## Implications for PacketWeather

### Takeaway
Pin the newest versions where they exist: Spleen 2.3.0 (already done), Tango 0.9.0 (or 0.8.90 if the original freedesktop bytes are preferred), Natural Earth v5.1.2, piper-voices `3aa81dc…`, Piper engine v1.9.0 and Kokoro `f3ff357…`. Update the design-side `resource-pins.json`/`selection.json` mismatches through `docs/08`, since the design folder is read-only. Generate one credits list from the manifests.

### Cited Findings (pins; sources in sections 1–5)

| Resource | Pin | Published digest | Licence / obligation |
|---|---|---|---|
| Spleen | 2.3.0, 2026-11-17, `spleen-2.3.0.tar.gz` | sha256 `7b5729aa…87a02` (GitHub) | BSD-2-Clause; ship LICENSE with font files |
| Bedstead (optional alternative) | 3.261, 2026-02-07, `bedstead-3.261.zip` | none published | Public domain; none |
| Doc D | not pinnable (no download) | — | CC BY-SA 4.0 if ever used |
| Tango | 0.9.0 (tag `3e4490bc…`, 2025-02-20); Debian orig.tar.xz | sha256 `82c5c17f…d4b92` (Debian .dsc) | CC0-1.0; exclude 3 LGPL PDF icons. Alternative: 0.8.90 tar.gz sha256 `6e98d803…c65c88e`, public domain |
| Mosaic/NCSA icons | Debian apache2-data 2.4.71-1~deb13u1 (trixie) | local SHA-256 per file (existing manifest) | Public domain; none; exclude `apache_pb*` |
| ws4kp backgrounds (if ever adopted) | netbymatt `e213d01b…` (v8.2.4) or vbguyny `bb6a9aee…` | none | MIT; keep both copyright notices; exclude TWC icons/fonts and NOAA logo |
| Natural Earth 110m Admin-0 | v5.1.2 `f1890d9f…` (current build uses v5.1.1 `9380cca8…`) | none (repo hash `6866c877…` for v5.1.1 file) | Public domain; optional credit |
| Piper Norman | piper-voices `3aa81dc9…` | onnx sha256 `b9739443…1cb71` | Public-domain data; ship MODEL_CARD |
| Piper Kristin | piper-voices `3aa81dc9…` | onnx sha256 `5849957f…a18d4` | Public-domain data; ship MODEL_CARD |
| Piper engine | v1.9.0 (2026-12-03) | — | GPL-3.0 (engine) |
| Kokoro-82M (audition) | `f3ff3571…` | pth sha256 `496dba11…ad1e4`; voices as in section 5 | Apache-2.0 |
| Music, 14 tracks | as in `production/music/catalog.json`; Commons pins verified unchanged | Commons SHA-1 (10 tracks) | CC BY 4.0 (10), CC0 (3+1 OGA) |

### Inferences

**Fixes to record in `docs/08`. These are design-register drift, not code bugs.**
1. `resource-pins.json` pins `spleen.archive` at 2.0.0 and `selection.json` names Spleen 2.0.0. The repo correctly uses 2.3.0.
2. `natural-earth.target` commit `9380cca` is labelled v5.1.1 correctly. The newest is v5.1.2 `f1890d9`.
3. `tango.archive` 0.8.90 is not the newest; 0.9.0 (CC0) exists.
4. Smooth Sailing: the catalog's `download_url` (short `SmoothSailing.mp3`) and `archive_recording` (Commons "Full Track") point at different recordings. Either switch the download to `https://audionautix.com/Music/SmoothSailingFullTrack.mp3` or drop the archive pin.
5. Consider demoting "Bossa Nova" (chiptune) and "Local Forecast - Elevator" (lo-fi processed) to transition or novelty roles for period fidelity.

**Most authentic legal look**
- Lettering: Spleen 12×24/16×32 with WS4000-style outline and shadow. Bedstead Bold Ultra Condensed is the alternative for a genuine broadcast-CG feel.
- Panels: original procedural gradients. ws4kp/Battaglia backgrounds are the more faithful MIT-licensed option, with notices.
- Icons: Mosaic for computer motifs; Tango for weather.
- Music: Local Forecast, Local Forecast - Slower and Airport Lounge as signatures.

**Credits text** (channel "Music & Credits" panel plus a periodic on-air credits page; trailing courtesy lines are optional):

```
MUSIC
"Local Forecast", "Local Forecast - Slower", "Local Forecast - Elevator",
"Airport Lounge", "George Street Shuffle"
  Kevin MacLeod (incompetech.com)
  Licensed under Creative Commons: By Attribution 4.0
  https://creativecommons.org/licenses/by/4.0/
"Smooth Jazz Night", "Standard Jazz Bars", "Sideways Samba",
"Closer To Jazz", "Smooth Sailing", "Thorns Of Omar V2"
  Jason Shaw — music by audionautix.com
  Licensed under CC BY 4.0  https://creativecommons.org/licenses/by/4.0/
Music edited and mixed for broadcast by PacketWeather.
"Elevator Music", "Elevator Music 2" — Alex McCulloch (Pro Sensory), CC0 (opengameart.org)
"Bossa Nova" — Joth, CC0 (opengameart.org)

TYPE, ART AND MAPS
Spleen font © Frederic Cambus, BSD 2-Clause License
Icons: NCSA Mosaic icons by Kevin Hughes, colours by Andy Polyakov (public domain);
       Tango Desktop Project icons (CC0 / public domain)
Made with Natural Earth. Free vector and raster map data @ naturalearthdata.com.

VOICE
Narration synthesised with Piper (Open Home Foundation), voice
en_US-norman-medium by Bryce Beattie, trained on LibriVox public-domain recordings.
```

- If Bedstead is used, add: "Bedstead font by Ben Harris (public domain)".
- If ws4kp backgrounds are used, add: "Background artwork from WeatherSTAR 4000+ © 2016-2024 Michael Battaglia, © 2020-2026 Matt Walsh, MIT License". Ship both MIT texts in the image.

### Gaps
- Not auditioned or rendered: music fit and font look are judged from publisher metadata and earlier glyph renders, not side-by-side listening or viewing.
- The Natural Earth v5.1.2 110m file hash, the Bedstead zip contents and the Tango 0.9.0 artwork diff against 0.8.90 remain unchecked.
