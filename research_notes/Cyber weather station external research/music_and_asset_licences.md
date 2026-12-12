# Music and Asset Licences for an Unattended, Monetizable 24/7 Twitch Stream (as of 9 December 2026)

Not legal advice. These notes report what primary pages stated when fetched on 2026-12-09. Each finding is tagged:

- **[V]** read directly on the primary page/file in this session.
- **[S]** secondary source or search-result summary only; not confirmed on the primary page.
- **[U]** could not verify (page blocked, not found, or not checked).

No audio files were downloaded; only HTML/JSON/text metadata was read.

---

## 1. Kevin MacLeod / Incompetech: do the five tracks exist, what licence applies, what credit is required, and are they fingerprinted?

### Takeaway
All five tracks exist with the ISRCs in the catalog, and Incompetech's FAQ states CC BY 4.0 and explicitly permits streaming-site and monetized YouTube use with credit. The main risk is that Incompetech says its music is now "pre-registered" with YouTube Content ID, so automated claims are expected when credit is not machine-readable; whether the tracks sit in Twitch's audio-recognition database was not verifiable.

### Cited Findings

Track metadata, from Incompetech's own catalogue feed (`pieces.json`, the data behind the JS-rendered track pages; the track pages themselves render nothing without JavaScript):

| Title as listed by Incompetech | ISRC | Length | BPM | Uploaded | Catalog match |
|---|---|---|---|---|---|
| Local Forecast | USUAN1300010 | 00:02:45 (165 s) | 93 | 2013-02-02 | ISRC, duration, BPM all match |
| Local Forecast - Slower | USUAN1300011 | 00:03:20 (200 s) | 77 | 2013-02-02 | match |
| Local Forecast - Elevator | USUAN1300012 | 00:03:09 (189 s) | 82 | 2013-02-02 | match |
| Airport Lounge | USUAN1100806 | 00:05:08 (308 s) | 129 | 2011-03-07 | ISRC matches; catalog has no duration/BPM |
| George Street Shuffle | USUAN1300035 | 00:04:28 (268 s) | 153 | 2013-08-21 | ISRC matches; catalog has no duration/BPM |

- **[V]** All rows above — [Incompetech pieces.json](https://incompetech.com/music/royalty-free/pieces.json)
- **[V]** Incompetech describes "Local Forecast" and "Local Forecast - Slower" as "This version cleanly loops"; "Local Forecast - Elevator" is deliberately processed "to sound like crappy elevator speakers" — [Incompetech pieces.json](https://incompetech.com/music/royalty-free/pieces.json)
- **[V]** The feed has no per-track licence field; the licence is stated site-wide. The FAQ's credit template is: "Title Kevin MacLeod (incompetech.com) / Licensed under Creative Commons: By Attribution 4.0 / https://creativecommons.org/licenses/by/4.0/", with "It is important that you replace the word Title with the Actual Title of the piece" — [Incompetech Music FAQ](https://incompetech.com/music/royalty-free/faq.html)
- **[V]** FAQ: "for YouTube videos? Yes, AND you can monetize the videos. Be sure to credit me."; "on streaming sites? Yes. Be sure to credit me."; "in live productions? Yes. Be sure to credit me." — [Incompetech Music FAQ](https://incompetech.com/music/royalty-free/faq.html)
- **[V]** FAQ: "Is this music Copyright Free? No. All of this music is copyrighted." and "Do I have to put the credit where people can see it? Yes." — [Incompetech Music FAQ](https://incompetech.com/music/royalty-free/faq.html)
- **[V]** Twitch/livestream credit page: credits "must be placed so that a person with reasonable effort can find out about the music"; must include "My name ("Kevin MacLeod")", "The titles of the pieces of music", "A link to the source of the music (incompetech.com)", "The license you are using (Creative Commons 4.0: By)". Accepted methods: a "Music" section on the profile page listing all playlist pieces "by Kevin MacLeod (incompetech.com) / Licensed under the Creative Commons 4.0: By Attribution license", an on-stream overlay, or a live announcement; "Any of these options will satisfy the terms of the Creative Commons License." — [Incompetech Twitch and Livestreaming FAQ](https://incompetech.com/music/royalty-free/twitchFAQ.html)
- **[V]** Content ID: Incompetech states the music is now "pre-registered" to stop false third-party claims ("By making this change, and having the music pre-registered, it stops the baddies and bad data from claiming my music incorrectly"). If claimed: add a credit in the text description ("the credit was placed in the video itself, and the credit could not be read automatically"), then dispute; the claim will "be released within 72 hours and likely much faster"; bulk release form and help@incompetech.com are offered — [Incompetech YouTube Content ID](https://incompetech.com/music/royalty-free/youtube-contentid.html)
- **[V]** YouTube FAQ: "Can I use this music in the YouTube partner program? Yes. Please use my music to make money on YouTube. Just make sure my name is either in the credits of the piece or in the 'more info' section" — [Incompetech YouTube FAQ](https://incompetech.com/music/royalty-free/youtubeFAQ.html)
- **[V]** ISRCs are offered as evidence: "if someone challenges your claim to use my music - claiming that they own the rights, you can respond with this number" — [Incompetech Music FAQ](https://incompetech.com/music/royalty-free/faq.html)
- **[V]** A paid "Standard License" exists "For projects where attribution is not wanted or is impossible" — [Incompetech Music Licenses](https://incompetech.com/music/royalty-free/licenses/)
- **[V]** Game-streaming note: "If you expect your game to be streamed, email me and I'll try to whitelist the title" (implies a whitelist mechanism exists on the claims side) — [Incompetech Music FAQ](https://incompetech.com/music/royalty-free/faq.html)
- **[S]** Older mirrors still show CC BY 3.0 for MacLeod tracks (a Free Music Archive "Jazz Sampler" page was summarized in search results as "Creative Commons: By Attribution 3.0") — [FMA Kevin MacLeod Jazz Sampler](https://freemusicarchive.org/music/Kevin_MacLeod/Jazz_Sampler)

### Inferences
- The catalog's `CC-BY-4.0` declaration for all five matches what Incompetech states today; copies obtained from third-party mirrors may carry a 3.0 label, so acquire from incompetech.com and record the FAQ wording plus retrieval date as rights evidence.
- Because the music is Content-ID-registered and claims are cleared by text-description credit, any YouTube export of VODs/clips should carry the full credit in the description. On Twitch, a channel-panel "Music" section in the exact FAQ format satisfies Incompetech's stated requirement.
- The site titles use a plain hyphen ("Local Forecast - Slower"); the catalog uses an en dash. Credits should use the site's exact title.
- The "whitelist" remark suggests claims are administered by a rights-management partner; the partner is not named on the pages read.

### Gaps
- **[U]** Whether these tracks are in Audible Magic's database (the system secondary sources say Twitch uses) and therefore liable to VOD muting/clip deletion. No primary statement found.
- **[U]** Which distributor/rights administrator performs the Content ID registration.
- **[U]** The rendered per-track page text (JS-only); licence per track was confirmed only via the site-wide FAQ.

---

## 2. Jason Shaw / Audionautix: do the six tracks exist, where, and under what terms?

### Takeaway
All six tracks exist on audionautix.com under a site-wide CC BY 4.0 statement that allows commercial use with credit, but three of them are on the Jazz Funk page, not the Jazz page the catalog points to. The site adds two conditions beyond the bare licence text: the music "Must be part of some other created works" and may not be re-sold as-is.

### Cited Findings

| Catalog title | Title on site | Genre page | Direct file URL shown on page (not downloaded) |
|---|---|---|---|
| Standard Jazz Bars | "Standard Jazz Bars(3:02)" | /free-music/jazz | https://audionautix.com/Music/StandardJazzBars.mp3 |
| Sideways Samba | "Sideways Samba" | /free-music/jazz | https://audionautix.com/Music/SidewaysSamba.mp3 |
| Closer to Jazz | "Closer To Jazz" | /free-music/jazz | https://audionautix.com/Music/CloserToJazz.mp3 |
| Smooth Jazz Night | "Smooth Jazz Night" | /free-music/jazz-funk | https://audionautix.com/Music/SmoothJazzNight.mp3 |
| Smooth Sailing | "Smooth Sailing" and a separate "Smooth Sailing Full Track" | /free-music/jazz-funk | https://audionautix.com/Music/SmoothSailing.mp3 and .../SmoothSailingFullTrack.mp3 |
| Thorns of Omar V2 | "Thorns Of Omar V2 (3:23)" | /free-music/jazz-funk | https://audionautix.com/Music/ThornsOfOmarV2.mp3 |

- **[V]** Jazz page rows — [Audionautix Jazz](https://audionautix.com/free-music/jazz)
- **[V]** Jazz Funk page rows — [Audionautix Jazz Funk](https://audionautix.com/free-music/jazz-funk)
- **[V]** Site footer on every page: "All free and downloadable music on audionautix.com is created by Jason Shaw. You are free to use the music (even for commercial purposes) as long as you provide appropriate credit. Must be part of some other created works. No further permission is required. If you need a signed copyright release form, click here. This creative commons music is licensed under a Creative Commons Attribution 4.0 International License." (links to https://creativecommons.org/licenses/by/4.0/legalcode) — [Audionautix home](https://audionautix.com/)
- **[V]** Credit wording: the licence page says attribution can be satisfied by linking to audionautix.com or crediting "music by audionautix.com", plus the standard CC requirements (appropriate credit, link to licence, indicate changes, no implied endorsement) — [Audionautix Creative Commons Music](https://audionautix.com/creative-commons-music)
- **[V]** FAQ: "Can I make money from it? Yes! The only restrictions on our music are: 1) You may NOT re-sell it as-is, (it MUST be used as part of some other creation like a video, audio re-mix, podcast, video game, commercial or on-hold telephone message) 2) You cannot claim the music as yours or deploy it in such a way that would prevent others from using the music as you have." — [Audionautix FAQ](https://audionautix.com/faqs.php)
- **[V]** FAQ: background music for a restaurant or business is allowed ("Absolutely!") — [Audionautix FAQ](https://audionautix.com/faqs.php)
- **[V]** FAQ on YouTube: "Through a special arrangement with YouTube, when you download and use my music in your YouTube videos, YouTube will not silence or remove your video even if some unscrupulous party claims the music as theirs." — [Audionautix FAQ](https://audionautix.com/faqs.php)
- **[V]** The licence page and FAQ contain no mention of Twitch or live streaming — [Audionautix FAQ](https://audionautix.com/faqs.php); [Audionautix Creative Commons Music](https://audionautix.com/creative-commons-music)

### Inferences
- Catalog `source_url` for Smooth Jazz Night, Smooth Sailing and Thorns of Omar V2 should point to `/free-music/jazz-funk`. "Smooth Sailing" is ambiguous between two files; the catalog should name which one.
- A weather stream with on-screen graphics is "part of some other created works", so condition (1) is met for the stream; it would not be met by re-hosting the MP3s on their own.
- Condition (2) ("deploy it in such a way that would prevent others from using the music") argues against ever letting a VOD/clip upload register the audio in any fingerprinting/Content ID system.
- A workable credit line consistent with both pages: `"<Title>" by Jason Shaw (audionautix.com), licensed under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/)`.

### Gaps
- **[U]** Durations for Sideways Samba, Closer To Jazz, Smooth Jazz Night and Smooth Sailing (not shown in the heading text read; would require the audio files or the per-track table).
- **[U]** Whether Audionautix tracks are in Content ID or Audible Magic. The FAQ's "special arrangement with YouTube" is undated and says nothing about Twitch.
- **[U]** No per-track pages with stable URLs were found; only genre listings and direct MP3 paths.

---

## 3. OpenGameArt: "Elevator Music", "Elevator Music 2", "Bossa Nova"

### Takeaway
All three item pages show CC0 as the only licence, so the catalog's licence is right. The catalog's author field needs care (the OGA account is "Pro Sensory"; "Alex McCulloch" is the name requested in the attribution notice), and "Bossa Nova" is a chiptune file ("8bit Bossa.mp3"), which may not suit a smooth-jazz bed.

### Cited Findings
- **[V]** "Elevator Music": Author field "Pro Sensory"; submitted Saturday, February 4, 2017; Licence(s): CC0; file `ElevatorMusic.wav`, 16.9 Mb; Copyright/Attribution Notice: "Just include my name Alex McCulloch. Attribution appreciated but not required."; description links to prosensory.blogspot.com — [OpenGameArt Elevator Music](https://opengameart.org/content/elevator-music)
- **[V]** "Elevator Music 2": Author "Pro Sensory"; Sunday, February 5, 2017; Licence(s): CC0; file `ElevatorMusic2.wav`, 19.8 Mb; notice: "Just state my name Alex McCulloch in your game. Attribution appreciated but not required." — [OpenGameArt Elevator Music 2](https://opengameart.org/content/elevator-music-2)
- **[V]** "Bossa Nova": Author "Joth"; Sunday, August 28, 2016; Licence(s): CC0; file `8bit Bossa.mp3`, 1.2 Mb; tags include "loop", "Jazz", "calm", "elevator", "bossa nova", "129bpm"; description "For those lengthy elevator sequences in your game!"; listed in collections such as "CC0 8-bit/Chiptune Music" and "Joth : Chiptunes" — [OpenGameArt Bossa Nova](https://opengameart.org/content/bossa-nova)
- **[V]** In comments, a user asked whether "Bossa Nova" was inspired by the Wii Mii Channel music; Joth replied "No, I have never heard it before... felt like combining bossa with some more gamey sounds." Another commenter reports using it as the main theme of a podcast — [OpenGameArt Bossa Nova](https://opengameart.org/content/bossa-nova)

### Inferences
- CC0 imposes no attribution duty; crediting "Alex McCulloch (Pro Sensory)" and "Joth" is a courtesy the uploaders ask for, and is cheap to honour in a credits panel.
- OGA licences are self-declared by uploaders with no warranty; the Mii Channel resemblance comment is the only origin question raised on any of the three pages, and the author denied it. Low but non-zero third-party-similarity risk for "Bossa Nova".
- Formats differ from the catalog's implied uniformity: two WAV files and one MP3. "Bossa Nova" is tagged as a loop and is small (1.2 Mb), so it is short.

### Gaps
- **[U]** Durations (not listed on the pages; would need the files).
- **[U]** Whether any of these has been uploaded by third parties to distributors and thus fingerprinted. No evidence either way.

---

## 4. Does CC BY (3.0/4.0) cover synchronization with video, commercial use, and how must credit be given?

### Takeaway
Yes: Creative Commons treats syncing music to moving images as making an adaptation, which CC BY permits (including commercially) and which ND licences forbid. Attribution may be given in any reasonable manner for the medium, including via a link to a page holding the credits.

### Cited Findings
- **[V]** CC FAQ: "Under CC licenses, synching music in timed relation with a moving image is always considered an adaptation, whether or not it would be considered so under applicable law." — [Creative Commons FAQ](https://creativecommons.org/faq/)
- **[V]** CC BY 4.0 legal code, definition of Adapted Material: "where the Licensed Material is a musical work, performance, or sound recording, Adapted Material is always produced where the Licensed Material is synched in timed relation with a moving image." — [CC BY 4.0 legal code](https://creativecommons.org/licenses/by/4.0/legalcode.en)
- **[V]** CC BY 4.0 s.3(a): required elements are creator identification "in any reasonable manner requested by the Licensor", a copyright notice, a licence notice, a disclaimer notice, "a URI or hyperlink to the Licensed Material to the extent reasonably practicable", an indication of modifications, and the licence name with its text or URI. "You may satisfy the conditions in Section 3(a)(1) in any reasonable manner based on the medium, means, and context... it may be reasonable to satisfy the conditions by providing a URI or hyperlink to a resource that includes the required information." — [CC BY 4.0 legal code](https://creativecommons.org/licenses/by/4.0/legalcode.en)
- **[V]** CC FAQ: "CC licenses have a flexible attribution requirement... may be implemented in any reasonable manner. Additionally, you may satisfy the attribution requirement by providing a link to a place where the attribution information may be found." Trivial alterations need not be noted — [Creative Commons FAQ](https://creativecommons.org/faq/)
- **[V]** CC FAQ: "CC licenses are not revocable." — [Creative Commons FAQ](https://creativecommons.org/faq/)
- **[V]** CC FAQ: all CC licences let the user exercise rights "in any format or medium"; format changes are not adaptations — [Creative Commons FAQ](https://creativecommons.org/faq/)
- **[V]** CC FAQ on collecting societies: members "can waive the right to collect royalties for uses allowed under the license, but only to the extent their societies allow"; in several countries societies take assignment so creators "may not be able to license their material under CC licenses" — [Creative Commons FAQ](https://creativecommons.org/faq/)
- **[V]** Free Music Archive's licence guide applies the same rule: under CC BY "You can use it for commercial purposes. You can put this song in a video or other derivative work"; under CC BY-ND "Syncing a track to video/moving images constitutes a derivative work, which is prohibited by this licence." — [FMA License Guide](https://freemusicarchive.org/License_Guide)

### Inferences
- CC BY 3.0 and 4.0 both permit use under moving graphics in a monetized stream, its VODs and clips. Any "ND" licence is unusable for this purpose; any "NC" licence is unusable for a monetized channel; "SA" would arguably oblige the stream/VOD itself to be licensed under the same terms.
- A channel panel or linked credits page listing title, artist, source URL and licence for every track is a "reasonable manner" for a live stream; viewer-made clips cannot carry a description, so an always-visible or periodically shown on-screen "now playing" credit is the more robust complement.
- If audio is normalized, trimmed or cross-faded, 4.0 requires an indication that changes were made (e.g. "edited/looped").
- The collecting-society caveat means a CC label from an artist who is a PRO member in an assignment jurisdiction may be defective; prefer artists who state their terms on their own site (as MacLeod and Shaw do).

### Gaps
- **[U]** The CC BY 3.0 legal code wording was not separately fetched; the FAQ statement is version-agnostic ("Under CC licenses").
- **[U]** No CC statement specifically about live streaming as opposed to recorded video was found.

---

## 5. Twitch (and YouTube) rules and audio-detection pitfalls relevant to a 24/7 unattended music-backed stream

### Takeaway
Twitch allows "Music Licensed to You" in streams, VODs and clips, but its Music Guidelines separately prohibit "Radio Station-Style Broadcast" of recorded music "without a live visual performance" absent rights plus prior written authorization from Twitch. Twitch also says it may mute VODs and delete clips when its audio recognition flags copyrighted audio, with an appeal route for licensed users.

### Cited Findings
- **[V]** Guidelines "Last modified on 07/31/2023" as displayed on the fetch date — [Twitch Music Guidelines](https://legal.twitch.com/legal/music/)
- **[V]** Permitted: "Music Licensed to You – Copyrighted music owned in whole or in part by someone other than you, if you have secured a license to share it on Twitch from all of the relevant copyright holder(s)." This applies to "Twitch streams and on-demand content (e.g., VODs and Clips)" — [Twitch Music Guidelines](https://legal.twitch.com/legal/music/)
- **[V]** Not permitted: "Radio Station-Style Broadcast – Radio station-style broadcasts of recorded music without a live visual performance, unless you own the necessary rights to stream the music on Twitch and have received prior written authorization from Twitch setting out an exemption for your channel from this rule." — [Twitch Music Guidelines](https://legal.twitch.com/legal/music/)
- **[V]** "Twitch also implements systems to identify copyrighted audio. We may mute VODs and delete Clips where our audio recognition system detects copyrighted audio in them. If you have the necessary rights... we want to ensure that your VODs are not muted", with a "How To Appeal Muted Content" help article — [Twitch Music Guidelines](https://legal.twitch.com/legal/music/)
- **[V]** DMCA takedown requests "can result in enforcement against your channel, up to and including account termination"; "not all musical works are copyrighted" and public-domain works are named as permitted by law — [Twitch Music Guidelines](https://legal.twitch.com/legal/music/)
- **[S]** Twitch's recognition vendor is reported as Audible Magic, scanning VODs in 30-minute blocks and muting the whole block if a match is found; Twitch's then-General Counsel is quoted as saying "Audio Recognition is not guaranteed to be 100% accurate" (2014 launch coverage, summarized from search results; may be outdated) — [PC Gamer](https://www.pcgamer.com/twitch-to-monitor-and-mute-vod-content-guilty-of-using-unauthorised-third-party-material)
- **[S]** OBS offers a "Twitch VOD Track" so music can play live but be excluded from the VOD (vendor blog, commercial interest) — [Soundstripe](https://www.soundstripe.com/blogs/twitch-vod-track)
- **[V]** YouTube: "Only music and sound effects from the Audio Library are known to YouTube to be copyright-safe"; YouTube "is not responsible for issues that arise from" other royalty-free sources — [YouTube Help: Audio Library](https://support.google.com/youtube/answer/3376882?hl=en)

### Inferences
- The radio-station rule is the most important unresolved policy question for this project. A weather-graphics channel with background music is not purely a music broadcast, but an unattended stream whose audio is 100% recorded music with no host has some of the rule's features. The rule's text turns on "without a live visual performance"; whether data-driven weather graphics avoid it is not addressed by Twitch. Treat as uncertain; written confirmation from Twitch would settle it.
- CC BY and CC0 tracks satisfy "Music Licensed to You" on their face, but a licence does not prevent fingerprint matches. Keep per-track rights evidence (source URL, licence text, retrieval date, file hash) ready for mute appeals and Content ID disputes; the catalog's `rights_evidence` and `sha256` fields are the right place.
- Highest fingerprint risk in the candidate list is Incompetech (self-declared Content ID pre-registration, wide commercial distribution, iTunes links in its feed). CC0 OGA uploads are least likely to be registered by the author but can be registered by bad-faith third parties.

### Gaps
- **[U]** No primary Twitch statement names Creative Commons music or the recognition vendor in the current guidelines.
- **[U]** No primary evidence on whether MacLeod/Shaw tracks trigger Twitch VOD mutes in 2026.
- **[U]** Twitch's DMCA Guidelines and Monetized Streamer Agreement were not read in detail.

---

## 6. Other sources for building a 60–100 track CC0 / CC BY instrumental library, and licences that will not work

### Takeaway
Incompetech (jazz genre), Audionautix (Jazz, Jazz Funk, Acid Jazz, Easy Listening, Lo-Fi, Latin pages), OpenGameArt CC0 collections, and Free Music Archive filtered to CC BY / CC0 are the usable primary pools; ccMixter and FMA require per-track licence checks. Pixabay and the YouTube Audio Library use their own platform licences rather than CC0/CC BY, and both carry Content ID or platform-scope caveats.

### Cited Findings
- **[V]** Incompetech's own "other places" list recommends Tim Kulig ("2000+ pieces"), Pixabay, Silverman Sound ("Over 200 pieces"), Brett Van Donsel ("Lots of Western and Jazz"), Andy Cohen, Josh Woodward and Jason Shaw (Audionautix, "250+ piece[s]") — [Incompetech Music FAQ](https://incompetech.com/music/royalty-free/faq.html)
- **[V]** Audionautix genre pages include Acid Jazz, Jazz, Jazz Funk, Easy Listening, Latin, Lo-Fi, Meditative, Trip Hop and Pop Funk, all under the same site-wide CC BY 4.0 footer; the Jazz page lists 14 tracks and Jazz Funk about 19 headings — [Audionautix Jazz](https://audionautix.com/free-music/jazz); [Audionautix Jazz Funk](https://audionautix.com/free-music/jazz-funk)
- **[V]** OpenGameArt hosts curated CC0 collections that the candidate tracks sit in, e.g. "CC0 - Calm / Relaxing Music", "CC0 Music", "Music - Light Jazzy" — [OpenGameArt Elevator Music](https://opengameart.org/content/elevator-music)
- **[V]** Free Music Archive: "FMA artists can upload their own music and select a specific CC licence themselves. Free Music Archive does not own the copyright... FMA cannot license original work to you"; users must "Find the specific CC licence conditions on the song page" — [FMA License Guide](https://freemusicarchive.org/License_Guide)
- **[S]** FMA examples of CC BY 4.0 jazz: Ketsa's "CC BY: Free to Use for Anything" album (tracks such as "Night Jazz", "Jazz For The Soul"); FMA reportedly says some artists use Content ID and that it "cannot address Content ID claims directly" — [FMA Ketsa Night Jazz](https://freemusicarchive.org/index.php/music/Ketsa/cc-by-free-to-use-for-anything/night-jazz)
- **[V]** ccMixter terms: "Different Creative Commons licenses may apply to different tracks... you should check the Creative Commons license that applies to each track before you use it"; the user is "solely responsible" for attribution and commercial/non-commercial compliance — [ccMixter Terms](http://ccmixter.org/terms)
- **[V]** Pixabay Content License summary: free use, no attribution required, modification allowed; but "You cannot sell or distribute Content (either in digital or physical form) on a Standalone basis", may not use content "as part of a trade-mark, design-mark, trade-name, business name or service mark", and "It is your responsibility to check whether you require the consent of a third party" — [Pixabay License Summary](https://pixabay.com/service/license-summary/)
- **[V]** Pixabay FAQ: "some contributors or their distributors may choose to register their tracks with Content ID"; "Tracks displaying a shield icon are registered with Content ID and may trigger claims"; "License certificates are available for tracks registered with YouTube's Content ID"; for others keep "the download link, file name, and the Pixabay Content License summary as proof of permitted use"; commercial video use is allowed provided "the music is part of a larger creative work and not distributed as a standalone file"; the FAQ does not mention Twitch or live streams — [Pixabay FAQ](https://pixabay.com/service/faq/)
- **[V]** YouTube Audio Library: two licence types (YouTube Audio Library License, no attribution; Creative Commons, "you must credit the artist in your video's description"). The help page speaks only of YouTube use and YouTube monetization and is silent on other platforms — [YouTube Help: Audio Library](https://support.google.com/youtube/answer/3376882?hl=en)
- **[V]** ws4kp-music (AI-generated, Suno): folders "Latest Observations", "Local on the 13s" and "Holiday travel Forecast" are offered under CC BY 4.0 with suggested credit `Music: "Track Name" from ws4kp-music by netbymatt (https://github.com/netbymatt/ws4kp-music), licensed under CC BY 4.0`; folders "Current Conditions" and "Holiday" are "Owned by Suno, non-commercial only"; the licence file warns "The copyright status of AI-generated audio is unsettled, and the training data behind these models is the subject of ongoing litigation" and disclaims non-infringement — [ws4kp-music LICENSE.md](https://raw.githubusercontent.com/netbymatt/ws4kp-music/main/LICENSE.md); [ws4kp-music README](https://raw.githubusercontent.com/netbymatt/ws4kp-music/main/README.md)

Licences that would NOT work for a monetized stream with VODs/clips:
- **[V]** CC BY-NC / BY-NC-SA / BY-NC-ND: "You cannot use it for commercial purposes" — [FMA License Guide](https://freemusicarchive.org/License_Guide)
- **[V]** CC BY-ND / BY-NC-ND: "You cannot put this song in a video or other derivative work" — [FMA License Guide](https://freemusicarchive.org/License_Guide)
- **[V]** CC BY-SA: "You must add the same licence (CC BY-SA) to your video, remix or derivative work" — [FMA License Guide](https://freemusicarchive.org/License_Guide)
- **[V]** Suno free-plan output (non-commercial only, per the repository's own licence file) — [ws4kp-music LICENSE.md](https://raw.githubusercontent.com/netbymatt/ws4kp-music/main/LICENSE.md)

### Inferences
- Realistic route to 60–100 tracks: roughly 20–30 from Incompetech's jazz/lounge catalogue, 30–40 from Audionautix's jazz-adjacent genre pages, the remainder from FMA CC BY/CC0 artists and OGA CC0 collections; each track needs its own licence capture because FMA, ccMixter and OGA licences are per-item and self-declared.
- Pixabay music is usable in a stream as part of a larger work, but it is neither CC0 nor CC BY, the licence can be changed by Pixabay, and shield-icon tracks are Content-ID-registered. If used, prefer non-shield tracks and store the proof items the FAQ lists.
- YouTube Audio Library "standard licence" tracks should be treated as YouTube-only unless YouTube's licence text says otherwise; only its Creative Commons-labelled tracks have a platform-independent licence, and those are usually obtainable from the artist's own site.
- The CC BY 4.0 ws4kp-music albums are stylistically the closest fit, but a CC licence presupposes copyright the licensor can license; if AI output is uncopyrightable the grant may be unnecessary rather than harmful, while third-party similarity risk remains unquantified. Flag as "usable with caveat".

### Gaps
- **[U]** Musopen terms (site returned HTTP 403 to automated fetch). Musopen is primarily classical and unlikely to supply smooth jazz in any case.
- **[U]** Pixabay's full Terms of Service text (403 to direct fetch; only the summary and FAQ were read).
- **[U]** The full YouTube Audio Library licence text and whether off-YouTube use is permitted.
- **[U]** FMA's own statement on Content ID (only a secondary summary was seen), and current FMA genre/licence filter behaviour.
- **[U]** Track counts for Incompetech's jazz genre and each named alternative artist; the licences of Tim Kulig, Silverman Sound, Brett Van Donsel, Josh Woodward were not checked.

---

## 7. NCSA Mosaic / Apache httpd icon set: authoritative public-domain statement and Debian treatment

### Takeaway
The Apache httpd source tree's `docs/icons/README` states the icons "are in the public domain and may be freely included in any application", credits Kevin Hughes as original author and Andy Polyakov for colour tuning and additions. Debian's apache2 copyright file has no icon-specific stanza, so it does not independently record the public-domain status.

### Cited Findings
- **[V]** README text, section "Public Domain Icons": "These icons were originally made for Mosaic for X and have been included in the NCSA httpd and Apache server distributions in the past. They are in the public domain and may be freely included in any application. The originals were done by Kevin Hughes (kevinh@kevcom.com). Andy Polyakov tuned the icon colors and added a few new images." — [Apache httpd docs/icons/README](https://raw.githubusercontent.com/apache/httpd/trunk/docs/icons/README)
- **[V]** "Almost all of these icons are 20x22 pixels in size. There are alternative icons in the "small" directory that are 16x16 in size, provided by Mike Brown (mike@hyperreal.org)." and "Please feel free to tweak and rename the icons as you like." — [Apache httpd docs/icons/README](https://raw.githubusercontent.com/apache/httpd/trunk/docs/icons/README)
- **[V]** The README's per-file list names GIF files only (e.g. `a.gif`, `alert.black.gif`, `back.gif`, `ball.gray.gif`, `binary.gif`); it contains no mention of PNG/SVG variants or of Apache-branded images — [Apache httpd docs/icons/README](https://raw.githubusercontent.com/apache/httpd/trunk/docs/icons/README)
- **[V]** Debian apache2 `copyright` (stable): `Files: *` / `Copyright: 2022 The Apache Software Foundation` / `License: Apache-2.0`; there is no `Files: docs/icons/*` stanza and no "public-domain" licence block; the only occurrence of "Kevin Hughes" is as a contributor in the imagemap module's "Haines" licence text — [Debian apache2 copyright](https://metadata.ftp-master.debian.org/changelogs/main/a/apache2/stable_copyright)

### Inferences
- The authoritative statement to cite is the upstream README, not Debian's copyright file. Under Debian's file the icons fall by default under the `Files: *` Apache-2.0 entry, which is at worst more restrictive than upstream's statement; complying with Apache-2.0 notice terms would be a conservative fallback.
- The public-domain statement clearly covers the classic 20x22 GIFs by Hughes/Polyakov and the 16x16 "small" set by Mike Brown. Files in the directory that the README does not enumerate (Apache "powered by" logos and feather, later PNG/SVG additions) should not be assumed public domain; Apache logos are also trademarks.
- "Public domain" here is a 1990s-style author declaration, not a CC0 instrument; it is widely relied on but has no formal legal text.

### Gaps
- **[U]** The exact file list in Debian's `/usr/share/apache2/icons` and which files fall outside the README's enumeration (directory contents not inspected in this session).
- **[U]** Kevin Hughes' original icon distribution page/statement outside the Apache tree.
- **[U]** Mike Brown's own dedication for the "small" icons beyond the README's general sentence.

---

## 8. netbymatt/ws4kp and vbguyny/ws4kp: repository licence, asset origins, and reusability

### Takeaway
Both repositories carry an MIT licence for the code, but their READMEs attribute fonts and icons to TWC Classics contributors, and TWC Classics' download page forbids public release. The assets are therefore not cleanly MIT-licensed and should not be reused; only the code and (with caveats) the separately licensed AI music are reusable.

### Cited Findings
- **[V]** netbymatt/ws4kp LICENSE: "MIT License / Copyright (c) 2020-2026 Matt Walsh" — [netbymatt/ws4kp LICENSE](https://raw.githubusercontent.com/netbymatt/ws4kp/main/LICENSE)
- **[V]** vbguyny/ws4kp LICENSE: "MIT License / Copyright (c) 2016-2024 Michael Battaglia" — [vbguyny/ws4kp LICENSE](https://raw.githubusercontent.com/vbguyny/ws4kp/master/LICENSE)
- **[V]** Both READMEs' disclaimer: "The WeatherSTAR 4000 unit and technology is owned by The Weather Channel. This web site is a free, non-profit work by fans. All of the back ground graphics of this web site were created from scratch. The icons were created by Charles Abel and Nick Smith (http://twcclassics.com/downloads/icons.html) as well as by Malek Masoud. The fonts were originally created by Nick Smith (http://twcclassics.com/downloads/fonts.html)." — [netbymatt/ws4kp README](https://raw.githubusercontent.com/netbymatt/ws4kp/main/README.md); [vbguyny/ws4kp README](https://raw.githubusercontent.com/vbguyny/ws4kp/master/README.md)
- **[V]** vbguyny README adds: "The music is copyrighted by the respective artists and/or label companies. The voices used by the narration is owned by the creators of the web browser" — [vbguyny/ws4kp README](https://raw.githubusercontent.com/vbguyny/ws4kp/master/README.md)
- **[V]** netbymatt README acknowledgements: Mike Battaglia is "responsible for all of the background graphics including the maps used in the application"; TWC Classics supplied "A font set used on the original WeatherStar 4000", "Icon sets", and reference photos/videos — [netbymatt/ws4kp README](https://raw.githubusercontent.com/netbymatt/ws4kp/main/README.md)
- **[V]** netbymatt README on music: "The original music has been replaced"; the originals are "all copyrighted music and would be difficult to provide as part of this repository. I've used AI tools to create WeatherStar-inspired music tracks that are unencumbered by copyright and are included in this repo... only included 4 tracks." — [netbymatt/ws4kp README](https://raw.githubusercontent.com/netbymatt/ws4kp/main/README.md)
- **[V]** netbymatt README states the project aims for "the look and feel of The Weather Channel at that time" and "is by no means intended to be a perfect emulation of the WeatherStar 4000" — [netbymatt/ws4kp README](https://raw.githubusercontent.com/netbymatt/ws4kp/main/README.md)
- **[V]** Repository tree contains `server/fonts/Star4000.woff`, `Star4000 Extended.woff`, `Star4000 Large.woff`, `Star4000 Small.woff`, and `server/music/default/` with "Catch the Sun.mp3", "Crisp day.mp3", "Rolling Clouds.mp3", "Strong Breeze.mp3"; no separate font licence or NOTICE file appears in the tree — [GitHub tree API, netbymatt/ws4kp](https://api.github.com/repos/netbymatt/ws4kp/git/trees/main?recursive=1)
- **[V]** GitHub's licence detector reports the companion ws4kp-music repository as "Other / NOASSERTION" (mixed terms; see section 6) — [GitHub API, ws4kp-music licence](https://api.github.com/repos/netbymatt/ws4kp-music/license)
- **[S]** Popular Science reported the music swap as "Given copyright laws surrounding the original WeatherStar soundtrack"; the article mentions no trademark issue or reaction from The Weather Channel — [Popular Science](https://www.popsci.com/environment/weather-channel-retro-forecast/)

### Inferences
- The MIT grant can only cover what the repository authors own. Star4000 fonts and the weather icons originate from TWC Classics contributors whose download terms (section 12) forbid public release, and they replicate original broadcast designs; neither README claims a licence for them. Treat fonts and icons as not reusable.
- Background graphics "created from scratch" by Battaglia are plausibly covered by his MIT licence, but they deliberately imitate WeatherSTAR layouts, so copyright clearance does not remove trade-dress/trademark exposure.
- The four default MP3s cannot be mapped to a licence from the files read: the music repo splits albums into CC BY 4.0 and Suno-owned non-commercial folders, and which folder the four defaults belong to was not established. Do not use them until that is confirmed.
- Code reuse under MIT requires keeping the copyright and permission notice.

### Gaps
- **[U]** Which ws4kp-music album the four default tracks belong to.
- **[U]** Any explicit licence from Nick Smith / Charles Abel / Malek Masoud for redistribution in these repositories.
- **[U]** Repository issue trackers were not searched for licence discussions or takedown notices.

---

## 9. Tango icon library (0.8.90 public-domain release)

### Takeaway
Debian's `tango-icon-theme` copyright file records the whole upstream as "public-domain", quoting the tarball's COPYING statement and the Creative Commons Public Domain Dedication. No attribution is required.

### Cited Findings
- **[V]** `Files: *` lists copyright holders 2005-2009 (Ulisse Perusin, Steven Garrity, Lapo Calamandrei, Ryan Collier, Rodney Dawes, Andreas Nilsson, Tuomas Kuosmanen, Garrett LeSage, Jakub Steiner) with `License: public-domain` — [Debian tango-icon-theme 0.8.90-11 copyright](https://metadata.ftp-master.debian.org/changelogs/main/t/tango-icon-theme/tango-icon-theme_0.8.90-11_copyright)
- **[V]** Licence block: "In the preparation of the 0.8.90 release Novell took care of tracking down all the contributors to get them to relicense their artwork into Public Domain. The COPYING file of the tarball states the following: | The icons in this repository are herefore released into the Public Domain." — [Debian tango-icon-theme 0.8.90-11 copyright](https://metadata.ftp-master.debian.org/changelogs/main/t/tango-icon-theme/tango-icon-theme_0.8.90-11_copyright)
- **[V]** The SVGs' RDF metadata links to the CC Public Domain Dedication (http://creativecommons.org/licenses/publicdomain/), reproduced in the file: "Dedicator recognizes that, once placed in the public domain, the Work may be freely reproduced, distributed, transmitted, used, modified, built upon, or otherwise exploited by anyone for any purpose, commercial or non-commercial, and in any way" — [Debian tango-icon-theme 0.8.90-11 copyright](https://metadata.ftp-master.debian.org/changelogs/main/t/tango-icon-theme/tango-icon-theme_0.8.90-11_copyright)

### Inferences
- Version matters: Tango releases before 0.8.90 were under CC BY-SA 2.5 (not verified in this session), so assets must be taken from 0.8.90 or the Debian package to rely on the public-domain statement.
- Some Tango icons depict third-party product marks in other icon themes derived from Tango; the base 0.8.90 set is generic, but any trademarked application logos would remain trademarks regardless of copyright status.

### Gaps
- **[U]** The upstream COPYING file itself was read only as quoted by Debian.
- **[U]** The pre-0.8.90 licence history was not verified on a primary page.

---

## 10. "Doc D" pixel fonts (virtualritz, itch.io): licence, what ShareAlike implies for on-screen text, and OFL alternatives

### Takeaway
The itch.io page states CC BY-SA 4.0 with a required credit to Moritz Moeller. Creative Commons publishes no guidance on fonts, so whether a video rendered with a BY-SA bitmap font is an "adaptation" that must itself be BY-SA is unsettled; SIL OFL fonts avoid the question because the OFL FAQ expressly says artwork made with a font is not bound by the font licence.

### Cited Findings
- **[V]** Page title "Doc D – Old-School Bitmap/Pixel Font" by virtualritz: "A hand-made bitmap font from 1993, repackaged as ready-to-use PNG tilesets"; DOCD is monospaced 6x13 px, DOCDP proportional 2–11 px wide and 13 px tall; code points 32–255 (ASCII + Windows Latin-1), 224 glyphs each; ships PNG tilesets, BMFont/AngelCode `.fnt` descriptors, plain-text width tables, source `.FON` files and conversion scripts — [Doc D on itch.io](https://virtualritz.itch.io/doc-d-pixel-fonts)
- **[V]** Licence statement: "Creative Commons Attribution-ShareAlike 4.0 (CC BY-SA 4.0). Free to use, including in commercial projects – just credit the original and keep any derivatives under the same license. Credit: DOCD/DOCDP fonts by Moritz Moeller (virtualritz@protonmail.com)." Also marked "No generative AI was used" — [Doc D on itch.io](https://virtualritz.itch.io/doc-d-pixel-fonts)
- **[V]** The URL in the task brief pattern (`/doc-d-fonts`) returns 404; the live slug is `/doc-d-pixel-fonts` — [Doc D on itch.io](https://virtualritz.itch.io/doc-d-pixel-fonts)
- **[V]** CC FAQ on adaptations: "Generally, a modification rises to the level of an adaptation under copyright law when the modified work is based on the prior work but manifests sufficient new creativity to be copyrightable"; and "If you make adaptations of material under a CC license (i.e. "remix"), the original CC license always applies to the material you are adapting even once adapted." The only automatic-adaptation rule is for music synced to moving images — [Creative Commons FAQ](https://creativecommons.org/faq/)
- **[V]** The CC FAQ contains no entry on fonts or typefaces; its only uses of the word "font" concern logo usage and "changing a font size" as a trivial alteration — [Creative Commons FAQ](https://creativecommons.org/faq/)
- **[S]** A 2009 Open Font Library mailing-list thread argued CC licences "are designed and used for content and not software" and fit fonts poorly (community opinion, not CC policy) — [OpenFontLibrary list archive](https://lists.freedesktop.org/archives/openfontlibrary/2009-June/002236.html)
- **[V]** SIL OFL FAQ (version 1.1-update8, November 2026) 1.1: fonts may be used "to create logos or other graphics", with examples including "video titling"; 1.1.1 "Does that restrict the license or distribution of that artwork? No. You remain the author and copyright holder of that newly derived graphic or object... It is only when you redistribute, bundle or modify the font itself that other conditions of the license have to be respected"; 1.1.2 acknowledgement is not required — [OFL FAQ](https://openfontlicense.org/ofl-faq/)

OFL (or similar) pixel/bitmap fonts with a broadcast-CG or terminal feel:
- **[S]** VT323 (glyphs of the DEC VT320 terminal; Peter Hull; SIL OFL 1.1) — [Font Squirrel VT323](https://www.fontsquirrel.com/fonts/vt323)
- **[S]** Press Start 2P (1980s Namco arcade lettering; SIL OFL) — [Fontsource Press Start 2P](https://fontsource.org/fonts/press-start-2p/about)
- **[S]** Silkscreen (Jason Kottke; SIL OFL 1.1 per its repository) — [googlefonts/silkscreen listing](https://awesome.ecosyste.ms/projects/github.com%2Fgooglefonts%2Fsilkscreen)
- **[S]** Pixelify Sans, DotGothic16, Tiny5, Geist Pixel named as OFL pixel fonts in a round-up — [fontalternatives.com](https://fontalternatives.com/blog/best-free-pixel-fonts/)

### Inferences
- Doc D is distributed as bitmap tilesets, i.e. images, so each rendered frame literally reproduces portions of the BY-SA-licensed artwork. Two readings exist: (a) the stream is a collection/mere use of glyph images and only the font files themselves stay BY-SA; (b) frames composed from the tiles are adapted material, obliging the stream/VOD graphics to be BY-SA. Creative Commons has not published a position, and the author's own gloss ("keep any derivatives under the same license") does not say whether rendered text is a derivative. Treat as uncertain.
- Lowest-risk options: ask the author for a written clarification or exemption for rendered output, or use an OFL font, where the FAQ explicitly names "video titling" and disclaims any effect on the artwork.
- If Doc D is used, the credit "DOCD/DOCDP fonts by Moritz Moeller, CC BY-SA 4.0" plus licence link should be in the channel credits, and any modified glyph sheet must be shared under BY-SA 4.0.
- None of the OFL fonts listed is a replica of a broadcast character generator; they evoke terminals/arcades. A custom-drawn font is the only way to get a CG look without inheriting someone else's replica (see sections 8 and 12).

### Gaps
- **[U]** Any Creative Commons statement on fonts; none exists in the FAQ, and the BY-SA 4.0 legal code was not separately fetched (the Adapted Material definition quoted in section 4 is from BY 4.0, which shares the definition).
- **[U]** Primary licence files for VT323, Press Start 2P, Silkscreen, Pixelify Sans, DotGothic16, Tiny5 (Google Fonts pages not fetched). Bedstead (teletext-style) and similar fonts were searched for but no licence information was retrieved.
- **[U]** Whether Doc D was itself derived from any third-party 1993 system font (the page says "hand-made").

---

## 11. Natural Earth: terms of use and recommended credit

### Takeaway
Natural Earth's terms page places all raster and vector data in the public domain for any use including commercial, with no permission or credit required. The optional credit is "Made with Natural Earth."

### Cited Findings
- **[V]** "All versions of Natural Earth raster + vector map data found on this website are in the public domain. You may use the maps in any manner, including modifying the content and design, electronic dissemination, and offset printing. The primary authors, Tom Patterson and Nathaniel Vaughn Kelso, and all other contributors renounce all financial claim to the maps and invites you to use them for personal, educational, and commercial purposes." — [Natural Earth Terms of Use](https://www.naturalearthdata.com/about/terms-of-use/)
- **[V]** "No permission is needed to use Natural Earth. Crediting the authors is unnecessary. However, if you wish to cite the map data, simply use one of the following. Short text: Made with Natural Earth. Long text: Made with Natural Earth. Free vector and raster map data @ naturalearthdata.com." Logo files are also offered — [Natural Earth Terms of Use](https://www.naturalearthdata.com/about/terms-of-use/)
- **[V]** "The authors provide Natural Earth as a public service and are not responsible for any problems relating to accuracy, content, design, and how it is used." — [Natural Earth Terms of Use](https://www.naturalearthdata.com/about/terms-of-use/)
- **[V]** The page reproduces third-party data releases (The Washington Post; European Commission JRC IES for European rivers/lakes; XNR Productions for North American roads), each granting Natural Earth "a non-exclusive license to use the data... for the sole purpose of creating a world base map" — [Natural Earth Terms of Use](https://www.naturalearthdata.com/about/terms-of-use/)

### Inferences
- No restriction applies to monetized streams, VODs or clips. A one-line courtesy credit ("Made with Natural Earth.") in the credits panel is sufficient and optional.
- The third-party releases are licences to Natural Earth, not to end users; Natural Earth nevertheless declares the resulting dataset public domain. This is a theoretical rather than practical wrinkle for basemap use.

### Gaps
- None material. Disputed-boundary depiction policy was not reviewed (editorial, not licensing).

---

## 12. TWC Classics and fan archives; trademark / trade-dress risk of imitating WeatherSTAR graphics

### Takeaway
TWC Classics states its downloadable fonts and icons are for "any personal project" and "You may not use them for anything that you plan to release to the public", and its terms forbid reposting its content without permission. No reputable legal commentary on trademark or trade-dress risk for WeatherSTAR look-alikes, and no report of enforcement against fan emulators, was found.

### Cited Findings
- **[V]** Downloads page: "All of them items below are free to download and use for any personal project. You may not use them for anything that you plan to release to the public. Thank you." — [TWC Classics Downloads](https://twcclassics.com/downloads.html)
- **[V]** Fonts: "TWC Classics contributor Nick Smith has created three sets of fonts... Each font is a replication of the original font used on the local forecast" (WeatherSTAR 3000, 4000 and Jr. sets). Icons: by Charles A. and Nick S., "replicas of the icons used during the local forecast in the early to mid 90s" — [TWC Classics Downloads](https://twcclassics.com/downloads.html)
- **[V]** Terms of Use: users agree "Not to post any content found here on another website without my permission, unless it's an image or video clip with "twcclassics.com" in the bottom right-hand corner"; last update April 5, 2020 — [TWC Classics Privacy and Terms](https://twcclassics.com/privacy-and-terms.html)
- **[V]** Footer: "© 1997-2026 TWC Classics. This is not an official site." — [TWC Classics](https://twcclassics.com/)
- **[V]** Fan projects acknowledge ownership: "The WeatherSTAR 4000 unit and technology is owned by The Weather Channel. This web site is a free, non-profit work by fans." — [netbymatt/ws4kp README](https://raw.githubusercontent.com/netbymatt/ws4kp/main/README.md)
- **[V]** The original broadcast music is treated by the fan projects as copyrighted and unusable ("it's all copyrighted music"); TWC Classics is cited only for playlists documentation — [netbymatt/ws4kp README](https://raw.githubusercontent.com/netbymatt/ws4kp/main/README.md)
- **[S]** A web search for cease-and-desist or trademark action against WeatherSTAR emulators returned press coverage (Popular Science, Hackaday, Gizmodo, Hackster) describing the projects with no mention of legal action or of a rights-holder response — [Popular Science](https://www.popsci.com/environment/weather-channel-retro-forecast/); [Hackaday](https://hackaday.com/tag/weather-channel/)

### Inferences
- TWC Classics fonts/icons are unusable for a public stream on the archive's own terms, independent of any underlying rights of The Weather Channel in the original designs. This also taints the Star4000 fonts and icons shipped in ws4kp.
- The fan projects that exist publicly are self-described as "free, non-profit"; a monetized channel is a materially different posture, so their tolerated existence is weak evidence about risk for commercial use.
- Absence of reported enforcement is not permission. Using the names "The Weather Channel", "WeatherSTAR", "Local on the 8s", original logos, or a near-identical screen layout and colour scheme would raise trademark/trade-dress questions that no source found here resolves; original graphics that merely evoke the era, with no TWC names or marks, are the conservative design.

### Gaps
- **[U]** No reputable legal commentary (law firm, academic, EFF-type) specific to WeatherSTAR imitation was found. General trade-dress doctrine was not researched.
- **[U]** Current trademark registrations for "WeatherSTAR", "The Weather Channel" marks and their owner in 2026 were not checked in USPTO records.
- **[U]** Other fan archives beyond TWC Classics were not reviewed; the ws4kp README references a "WS4000 Simulator" at taiganet.com whose terms were not read.

---

## 13. Is anything mislabelled or incomplete in the catalog?

### Takeaway
No licence in the catalog is wrong on the primary pages checked, but several entries have inaccurate or incomplete source/author metadata, and one track is a stylistic mismatch.

### Cited Findings
- **[V]** Incompetech entries: ISRCs, declared CC BY 4.0, and the three reported durations/BPMs all match; "Airport Lounge" (5:08, 129 BPM) and "George Street Shuffle" (4:28, 153 BPM) have null duration/BPM in the catalog though the source lists them; site titles use a hyphen, not an en dash — [Incompetech pieces.json](https://incompetech.com/music/royalty-free/pieces.json); [Incompetech Music FAQ](https://incompetech.com/music/royalty-free/faq.html)
- **[V]** Audionautix: "Smooth Jazz Night", "Smooth Sailing" and "Thorns Of Omar V2 (3:23)" are listed on the Jazz Funk page, not on the `/free-music/jazz` URL recorded in the catalog; "Smooth Sailing" exists as two files ("Smooth Sailing" and "Smooth Sailing Full Track"); site capitalisation is "Closer To Jazz" and "Thorns Of Omar V2" — [Audionautix Jazz Funk](https://audionautix.com/free-music/jazz-funk); [Audionautix Jazz](https://audionautix.com/free-music/jazz)
- **[V]** Audionautix durations available from headings: Standard Jazz Bars 3:02, Thorns Of Omar V2 3:23 (catalog has null) — [Audionautix Jazz](https://audionautix.com/free-music/jazz); [Audionautix Jazz Funk](https://audionautix.com/free-music/jazz-funk)
- **[V]** OpenGameArt: the two "Elevator Music" items are published by the account "Pro Sensory"; "Alex McCulloch" appears only in the attribution notice. Licence CC0 is correct for all three. Files are WAV (two) and MP3 (one) — [OpenGameArt Elevator Music](https://opengameart.org/content/elevator-music); [OpenGameArt Elevator Music 2](https://opengameart.org/content/elevator-music-2)
- **[V]** "Bossa Nova" by Joth is a chiptune ("8bit Bossa.mp3", in "CC0 8-bit/Chiptune Music"), tagged "loop" and "129bpm" — [OpenGameArt Bossa Nova](https://opengameart.org/content/bossa-nova)

### Inferences
- Suggested catalog corrections: fix the three Audionautix `source_url` values; disambiguate "Smooth Sailing"; record OGA artist as "Alex McCulloch (Pro Sensory)"; fill MacLeod durations/BPMs; consider dropping or re-roling "Bossa Nova" given its 8-bit timbre; add a `licence_evidence_url` distinct from `source_url` for sites with site-wide licences (Incompetech FAQ, Audionautix footer).
- The catalog's own note ("declarations require recording-level confirmation") remains apt: for Incompetech and Audionautix the licence is site-wide, not embedded per track, so evidence should capture the site statement and date.

### Gaps
- **[U]** Recording-level confirmation (file hashes, embedded tags, actual durations) was out of scope because no audio was downloaded.
