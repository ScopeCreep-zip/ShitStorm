# Media, playout, renderer, speech and transport choices for PacketWeather on the Qotom i7-7500U host (as of 2026-12-09)

Scope: recheck of the v0.21 design selections (GStreamer Rust 0.24.2 + PWV1 socket, tiny-skia 0.11.4, fontdue 0.9.3, Piper 1.9.0) against the implemented repo (in-process Rust renderer and mixer feeding an `ffmpeg` child, own BS.1770 meter and true-peak limiter, SpiritStream planned as relay). Builds on `research_notes/Cyber weather station external research/host_and_tts_feasibility.md` and `twitch_policy_and_ingest.md` (both written 2026-12-09); findings from those files are cited to their original URLs and not repeated in full.

Labels: **[measured]** = a number someone measured and published, with the hardware named; **[claimed]** = vendor/maintainer statement without a published method; **[repo-measured]** = measured in this repository and recorded in `docs/08-runtime-layout.md`. Version data from crates.io, GitHub and code.videolan.org APIs was read on 2026-12-09.

**Headline: no published measurement exists for the i7-7500U (or any Kaby Lake-U 2C/4T part) for x264 veryfast 1080p30, VA-API H.264 encode on HD 620, tiny-skia frame times, Kokoro or Piper.** Everything about this CPU below is extrapolation and is labelled as such.

## 1. GStreamer Rust (appsrc, VA, clocking) versus ffmpeg/libav for playout; which suits a working ffmpeg pipeline plus a separate relay?

### Takeaway
The design's GStreamer versions are stale: gstreamer-rs is at 0.25.4 (0.25 series since 2026-02-20; 0.24 ended at 0.24.5) against GStreamer 1.28.9, and gstreamer-vaapi (`vaapih264enc`) was removed in 1.28, so `vah264enc`/`vah264lpenc` from the `va` plugin is the only GStreamer VA path. FFmpeg 9.1 "Gauss" (2026-11-20) is current. Nothing found makes GStreamer materially better than the already-working ffmpeg child for a single fixed 1080p30 CBR output; the secret-in-argv problem is a relay problem (SpiritStream), not a playout problem, because the repo's ffmpeg child gets no URL.

### Cited Findings
Versions
- crates.io: `gstreamer` 0.25.4 (2026-09-21), `gstreamer-video` 0.25.4 (2026-09-21), `gstreamer-app` 0.25.2 (2026-05-11); 0.25.0 released 2026-02-20 with `rust_version` 1.92; the 0.24 line ended at 0.24.5 (2026-02-28, MSRV 1.83). The design's 0.24.2 dates from 2025-09-18. — [crates.io gstreamer](https://crates.io/crates/gstreamer), [crates.io gstreamer-app](https://crates.io/crates/gstreamer-app)
- Latest stable GStreamer is 1.28.9 (2026-11-06); 1.28 is the stable series, 1.26/1.24 old-stable, 1.29.x development; no 1.30 yet. — [GStreamer releases](https://gstreamer.freedesktop.org/releases/)
- GStreamer 1.28.0 was released 2026-01-27. Its notes say: "gstreamer-vaapi has been removed and is no longer updated going forward" and advise migrating "to the `va` plugin's elements at the earliest opportunity"; old RTMP elements are deprecated in favour of `rtmp2src`/`rtmp2sink`; a new `eflvmux` element adds H.265 and multitrack FLV (Enhanced RTMP); appsrc/appsink gained a "simple callbacks" API usable instead of GObject signals; "The latest release of the bindings (0.24) has already been updated for the new GStreamer 1.28 APIs" (the notes predate 0.25). — [GStreamer 1.28 release notes](https://gstreamer.freedesktop.org/releases/1.28/)
- Debian removed the `gstreamer-vaapi` package from unstable (1.26.8-2, February 2026); Debian's 1.26.2 source prints that GStreamer VA-API is deprecated in favour of GstVA in gst-plugins-bad. — [Debian tracker](https://tracker.debian.org/pkg/gstreamer-vaapi), [gstvaapi.c 1.26.2](https://sources.debian.org/src/gstreamer-vaapi/1.26.2-1/gst/vaapi/gstvaapi.c)
- `vah264enc` (va plugin, gst-plugins-bad): rate-control cbr/vbr/vcm/cqp/icq/qvbr (offered modes depend on the driver), `bitrate`, `key-int-max`, `b-frames` default 0, `target-usage` default 4, `cpb-size`; sink accepts NV12 in VAMemory or system memory. — [vah264enc docs](https://gstreamer.freedesktop.org/documentation/va/vah264enc.html)
- `vah264lpenc` (the low-power/VDEnc entry point) exists in the same plugin, rank none, default rate-control `cqp`, b-frames 0, NV12 only. — [vah264lpenc docs](https://gstreamer.freedesktop.org/documentation/va/vah264lpenc.html)
- At GStreamer 1.20 the GstVA elements were ranked NONE while gstreamer-vaapi elements were mostly PRIMARY+1 (history of why older guides use `vaapih264enc`). — [Igalia blog](https://blogs.igalia.com/vjaquez/gstva-h-264-encoder-compositor-and-jpeg-decoder/)
- The design itself cites GStreamer's clock/synchronisation chapter as the reason for choosing GStreamer (pipeline clock, running time, live sources). — [GStreamer clocks](https://gstreamer.freedesktop.org/documentation/application-development/advanced/clocks.html)

FFmpeg
- Latest stable FFmpeg is 9.1 "Gauss", released 2026-11-20 (branch cut 2026-10-24); maintained branches include 9.0.3 (2026-11-28) and 8.1.4 (2026-11-30). — [ffmpeg.org download](https://ffmpeg.org/download.html)
- FFmpeg 9.1 changelog lists an "extensively improved AAC encoder" and a new libcurl protocol; 8.0 lists "Enhanced FLV v2: Multitrack audio/video, modern codec support" and "Enable TLS peer certificate verification by default (on next major version bump)". — [FFmpeg 9.1 Changelog](https://raw.githubusercontent.com/FFmpeg/FFmpeg/release/9.1/Changelog)
- FFmpeg's TLS protocol docs (9.1 branch) still say of `tls_verify`: "if using OpenSSL, this currently only makes sure that the peer certificate is signed by one of the root certificates in the CA database, but it does not validate that the certificate actually matches the host name" (other backends validate the host name). — [FFmpeg protocols.texi, release/9.1](https://raw.githubusercontent.com/FFmpeg/FFmpeg/release/9.1/doc/protocols.texi)
- x264 has no numbered releases: latest `stable` branch commit b35605ac (2025-06-08), `master` 0480cb05 (2025-09-10). — [x264 on code.videolan.org](https://code.videolan.org/videolan/x264)

Repo state (for comparison)
- The repo's playout runs an `ffmpeg` child with raw RGBA on fd 3, f32le PCM on fd 4 and FLV on stdout, a cleared environment, no URL in its arguments, a restart budget of 5 in 5 minutes, and self-test probe encode before going live; ffmpeg already implements RGBA→NV12 BT.709 limited, H.264 CBR 4500 kb/s, 60-frame GOP, no B-frames, AAC-LC 160 kb/s, streamable FLV. — `docs/08-runtime-layout.md` (C-decisions "Media", "Playout notes")
- SpiritStream at commit `ea1c6ceb` builds the Twitch URL with the key embedded into ffmpeg's tee argv and falls back to the literal `${VAR}` when the env var is missing, and passes no `tls_verify`/`ca_file`. — `docs/handoff-spiritstream.md` (repo review, not a web source)
- The local development machine has FFmpeg 9.0.1. — local `ffmpeg -version`

### Inferences
- A/V sync: the repo derives video and audio PTS from integer frame/sample indices (04:47, 1,600 samples per frame), which is the same thing GStreamer's appsrc with `do-timestamp=false` and explicit PTS would do. With an ffmpeg child reading two pipes, timestamps come from rawvideo/f32le input rates, so sync holds as long as both pipes are fed in lockstep and never drop; a stall on one pipe is a sync risk that GStreamer's live clock would surface as late buffers. The repo's lockstep writer plus restart budget covers this in practice; no source compares long-run drift of the two approaches.
- Robustness: the ffmpeg-child model fails as a whole process (restartable by systemd/`Restart=on-failure`); GStreamer in-process failures are bus errors inside the playout binary and share its address space with untrusted-free but large C plugin code. For an unattended appliance the process boundary is an advantage. GStreamer's advantages (dynamic pipelines, a pipeline clock, per-element error recovery) matter little for one fixed output.
- Migration cost: moving to GStreamer now means 0.25 bindings, MSRV 1.92 (repo minimum rustc is 1.96.1, so fine), the `va` plugin, and new C dependencies in the playout binary, to replace a pipeline that already passes decoded-peak and encode-chain tests. No benefit found that justifies that.
- Secrets: neither GStreamer nor ffmpeg is the problem in playout (the repo's child sees no URL). The design's `rtmp2sink` "set in-process from protected credential" is one fix for egress; for SpiritStream the equivalent is an in-process RTMP(S) client or a key-adding relay, and explicit `tls_verify=1` plus `ca_file` (and a non-OpenSSL TLS backend, or an in-process rustls client, if host-name verification is required).

### Gaps
- Whether FFmpeg 9.0/9.1 actually flipped TLS verification on by default (the 8.0 changelog promised it "on next major version bump") was not confirmed from the TLS section of the 9.1 docs, which do not state a default.
- No published comparison of GStreamer vs ffmpeg for multi-week unattended RTMP output (memory growth, drift) was found.
- Which GStreamer and FFmpeg versions nixpkgs 26.11 at the locked rev ships was not checked.

## 2. VA-API H.264 encode on HD 620 (Kaby Lake GT2): iHD vs i965 in 2026, CBR, quality; x264 veryfast on an i7-7500U

### Takeaway
iHD (intel-media-driver 26.3.5, 2026-09-30) still lists Kaby Lake as supported with AVC "D/E/Es" in the full-feature build (both VDEnc low-power and PAK+VME paths); the i965 driver repository is archived (last release 2.4.1, 2020). Low-power CBR on KBL still needs HuC (`i915.enable_guc=2`). There is still no published HD 620 encode fps/quality figure, and no published x264 veryfast 1080p30 figure for this CPU; only proxies exist.

### Cited Findings
- intel-media-driver latest release `intel-media-26.3.5` (2026-09-30; earlier 26.2.4 2026-07-30, 26.1.5 2026-04-22); release notes list KBLx (Kaby/Coffee/Whiskey/Comet/Amber Lake) under "Supported Platforms"; dependencies gmmlib 22.10.2, libva 2.24.1. — [media-driver releases](https://github.com/intel/media-driver/releases/tag/intel-media-26.3.5)
- README codec table (master, read 2026-12-09): AVC on KBLx = **D/E/Es** full-feature, **D/E** free-kernel; HEVC 8-bit on KBLx = D/Es (no low-power HEVC). E = VDEnc/HuC low-power encode; Es = PAK + shader (VME) encode. — [media-driver README](https://github.com/intel/media-driver/blob/master/README.md)
- README: "HuC firmware is necessary for AVC/HEVC/VP9/AV1 low power encoding bitrate control, including CBR, VBR"; "APL/KBL: starting from kernel 4.11, HuC loading is disabled as default, so set `i915.enable_guc=2`". — [media-driver README](https://github.com/intel/media-driver/blob/master/README.md)
- `intel/intel-vaapi-driver` (i965): GitHub reports it archived (last push 2024-10-29); last release 2.4.1 (2020-06-08). — [intel-vaapi-driver](https://github.com/intel/intel-vaapi-driver)
- NixOS wiki: `intel-media-driver` (iHD) for Broadwell and newer; `vpl-gpu-rt` (oneVPL QSV) is Tiger Lake and newer. — [NixOS wiki](https://wiki.nixos.org/wiki/Accelerated_Video_Playback)
- FFmpeg `h264_vaapi` (older wiki revision): no two-pass or lookahead, only local rate control; CBR/VBR output "varies significantly by driver and device"; gen9 low-power mode is more restricted. — [FFmpeg wiki VAAPI (old revision)](https://trac.ffmpeg.org/wiki/Hardware/VAAPI?version=6)
- [claimed/measured, hardware unnamed] Quick Sync H.264 matched x264 `veryfast` at a 16.07% lower data rate (BD-rate on PSNR) in a 2019 test. — [Streaming Media 2019](https://www.streamingmedia.com/Articles/Editorial/Featured-Articles/Hardware-Based-Transcoding-Solutions-Roundup-Testing-Performance-134039.aspx?pageNum=2)
- [measured] x264 HD Benchmark 4.0 on i7-7500U (fan-cooled MSI laptop, Windows 10, 2016): pass 1 133.2 fps, pass 2 23.95 fps; the chip settles to 3.0–3.3 GHz at 15 W under all-core load after ~30 s. — [Notebookcheck](https://www.notebookcheck.net/Kaby-Lake-Core-i7-7500U-Review-Skylake-on-Steroids.172692.0.html)
- [measured] i7-8550U (4C/8T Kaby Lake-R, 15 W) averages 35.28 fps on x264 HD 4.0 pass 2 — a 4-core part, not comparable on core count. — [Notebookcheck i7-8550U](https://www.notebookcheck.net/Intel-Core-i7-8550U-SoC-Benchmarks-and-Specs.242108.0.html)
- [measured] Desktop i7-8700K (6C/12T), x264 veryfast, 10 s 1080p30 action clip at 6000k: encoded in 8.88 s (~34 fps by arithmetic). — [cmoore1776/x264-benchmark](https://github.com/cmoore1776/x264-benchmark)
- The QuickSync benchmark site has a Kaby Lake page, but its data loads client-side and could not be read. — [quicksync.ktz.me gen 7](https://quicksync.ktz.me/cpu/gen/7)

### Inferences
- Use iHD, not i965: i965 is archived and unmaintained; iHD still lists KBL in every 2026 release. Prefer `h264_vaapi` with the VME path (`VAEntrypointEncSlice`) if HuC cannot be loaded, or low-power (`-low_power 1`) with `enable_guc=2`; verify with `vainfo -a` which rate-control modes each entry point offers.
- x264 veryfast 1080p30 on this CPU is uncertain. The i7-8700K proxy (~34 fps on a 6-core desktop with hard game footage) suggests a 2-core 15 W part cannot do veryfast on high-motion content in real time; PacketWeather's mostly static synthetic graphics are far cheaper per frame, so veryfast may fit, but this must be measured with real rendered frames under sustained thermals. The repo's own default (`x264` first, `vaapi`/`auto` after on-host confirmation, `docs/09-deployment.md`) is the right order of operations; for headroom, VA-API is the expected production path.
- Quality: for low-motion graphics at 4.5 Mbps both encoders should be comfortably transparent; VA-API's weakness (no lookahead, driver-variable CBR) matters more for CBR compliance than for picture quality. Measure bitrate variance per second against Twitch's CBR expectation.

### Gaps
- No published fps, VMAF or CBR-accuracy figures for H.264 encode on HD 620 under Linux iHD, and none for x264 veryfast/superfast on any Kaby Lake-U 2C/4T.
- Whether `enable_guc=2` is stable on KBL with current kernels was not confirmed from a 2026 source.
- Whether nixpkgs builds `intel-media-driver` full-feature (needed for the Es/VME path) was not checked.

## 3. Renderers: tiny-skia, fontdue, vello; CPU cost at 1080p30; exact bitmap-font (BDF/Spleen 2.3.0) rendering

### Takeaway
tiny-skia 0.12.0 (2026-02-02) is the latest and has a breaking `RadialGradient::new` signature and a panic fix; fontdue 0.9.4 fixed a soundness issue, so the design's 0.9.3 pin is unsafe and the repo's 0.9.5 is correct. vello_cpu 0.5.0 / vello 0.12.1 are current but self-describe x86 performance as unfinished. Spleen 2.3.0 (2026-11-17) ships BDF; exact rendering means blitting BDF bitmaps 1:1 (the repo has its own `bdf.rs`), not rasterising outlines with fontdue.

### Cited Findings
- crates.io: `tiny-skia` 0.12.0 (2026-02-02; previous 0.11.4 2024-02-04); `fontdue` 0.9.5 (2026-10-19), 0.9.4 (2026-07-29), 0.9.3 (2025-02-12); `vello_cpu` 0.5.0 (2026-12-07); `vello` 0.12.1 (2026-12-07); `swash` 0.2.10; `ab_glyph` 0.2.32; `bdf-parser` 0.1.0 (2021). — [crates.io tiny-skia](https://crates.io/crates/tiny-skia), [crates.io fontdue](https://crates.io/crates/fontdue), [crates.io vello_cpu](https://crates.io/crates/vello_cpu)
- tiny-skia 0.12.0 changelog: fixed "a panic when drawing small anti-aliased rectangles"; added two-point conical and sweep gradients, a small number of colour spaces, `Pixmap::take_demultiplied`; **changed** "`RadialGradient::new` requires a start radius now". — [tiny-skia CHANGELOG](https://github.com/linebender/tiny-skia/blob/main/CHANGELOG.md)
- fontdue changelog: 0.9.4 (2026-07-29) "Fix soundness issue #172"; 0.9.5 (2026-10-18) removes deprecated/undocumented std usage. — [fontdue CHANGELOG](https://github.com/mooman219/fontdue/blob/master/CHANGELOG.md)
- [claimed, Ryzen 3700X micro-benchmarks] tiny-skia "is 20-100% slower than Skia on x86-64"; no runtime CPU dispatch, so build with `-Ctarget-cpu=haswell` for AVX; no text rendering or caching. — [tiny-skia README](https://github.com/linebender/tiny-skia/blob/main/README.md)
- [claimed] vello_cpu: "performance has more room for improvement, particularly on x86 systems and in multi-threaded rendering". — [vello_cpu README](https://docs.rs/crate/vello_cpu/latest/source/README.md)
- [measured, CPU unnamed] libyuv ABGRToI420 with AVX2 ≈ 0.25 ms per 720p frame. — [libyuv commit](https://chromium.googlesource.com/libyuv/libyuv/+/c5e45dcae58f5cb3eb893f8000c1de88a8fe3c4e)
- Spleen 2.3.0 released 2026-11-17 (2.2.0 2026-02-01); six sizes 5x8, 6x12, 8x16, 12x24, 16x32, 32x64; "Each size is provided in the Glyph Bitmap Distribution Format (BDF)", release tarballs add PCF, PSF, OTB, OTF, WOFF/WOFF2. — [Spleen releases](https://github.com/fcambus/spleen/releases), [Spleen README](https://github.com/fcambus/spleen)
- Repo: renderer depends on tiny-skia 0.11.4 and has its own `crates/renderer/src/bdf.rs`; `docs/08` lists tiny-skia 0.12.0 and fontdue 0.9.5 (already adopted) as the follow-up/current versions. — `crates/renderer/Cargo.toml`, `docs/08-runtime-layout.md`

### Inferences
- Arithmetic: a 1080p RGBA frame is 8.29 MB; 30 fps is ~249 MB/s per full pass. The design's dirty-region approach (static chrome cached, clock 1 Hz, ticker per frame) is what makes tiny-skia viable on two cores; a full-frame redraw with gradients every tick is the main renderer risk. No published frame times exist to quantify it.
- Bump tiny-skia to 0.12.0 (only the radial-gradient call sites change; small-AA-rect panic fix is relevant to a 24/7 renderer). Keep fontdue ≥0.9.4. vello_cpu offers nothing decisive on a 2C/4T x86 part already running an encoder and TTS.
- Exact bitmap fonts: an OTF/TTF conversion of Spleen rasterised by fontdue will anti-alias and may shift by subpixels; parsing BDF and blitting at integer positions with integer scale is the only way to get the designer's pixels. The repo's own BDF parser is the right choice; `bdf-parser` on crates.io is stale (2021).

### Gaps
- No full-frame 1080p tiny-skia or vello_cpu timings on any CPU, none for Kaby Lake-U.

## 4. TTS: Piper (piper1-gpl), Kokoro and other offline CPU options; RTF; voice licences; `piper_tts` module vs CLI

### Takeaway
Piper 1.9.0 (2026-12-03) is the latest; its main change renames the Python package to `piper_tts`, adds a `piper-tts` command and deprecates `import piper` and the `piper` command (removal in 2.0), which matters for the repo's CLI invocation. Piper medium remains several times cheaper than Kokoro: on one modern core it measures ~6% RTF vs Kokoro ~52%. Norman and Kristin remain the only candidate voices with a single public-domain LibriVox training step.

### Cited Findings
Piper
- `OHF-Voice/piper1-gpl` releases: v1.9.0 (2026-12-03), v1.8.0 (2026-09-04), v1.7.0 (2026-08-15); PyPI `piper-tts` 1.9.0, GPL-3.0-or-later, Python ≥3.9, abi3 wheels for manylinux x86_64. — [piper1-gpl releases](https://github.com/OHF-Voice/piper1-gpl/releases), [PyPI piper-tts](https://pypi.org/project/piper-tts/)
- v1.9.0 notes: "Rename the Python package from `piper` to `piper_tts`" because libratbag's `piper` also installs `site-packages/piper/` and `/usr/bin/piper`; "New `piper-tts` command, the same as `piper`"; `import piper` still works with a `DeprecationWarning` and "will be removed in 2.0"; "system packages can leave out `site-packages/piper/` and the `piper` command"; adds `SynthesisConfig.sentence_silence` so `synthesize_wav`, the CLI and the HTTP server share one silence implementation; adds `--extra-models-dir`. — [piper1-gpl v1.9.0](https://github.com/OHF-Voice/piper1-gpl/releases/tag/v1.9.0)
- README: "embeds espeak-ng for phonemization"; offers CLI, HTTP server, Python API and C/C++ API (libpiper); OHF "is looking for maintainers for Piper". — [piper1-gpl README](https://github.com/OHF-Voice/piper1-gpl)
- Old `rhasspy/piper` (MIT) is archived and points to piper1-gpl. — [rhasspy/piper](https://github.com/rhasspy/piper)

Speed
- [measured] Intel i9-13900K, Linux (WSL2), published 2026-11-05, piper-tts 1.8.0, kokoro-onnx 0.6.1 fp32, pocket-tts 4.0.1, linnet-tts 0.1.1; RTF = wall time / audio over three texts (2.6, 5.4, 17 s of speech), median of three after warm-up: Piper en_US-ljspeech-medium **5.8% (1 thread) / 2.1% (4 threads)**; Piper ljspeech-high 42.5% / 12.4%; **Kokoro-82M fp32 51.7% / 17.2%**; pocket-tts 23.8% (2 cores) / 24.1%; Linnet 35M fp16 10.6% / 3.4%. Author makes Linnet; quality not measured. — [Hugging Face blog, VoxRT](https://huggingface.co/blog/VoxRT/small-cpu-text-to-speech-models-compared-piper-kok)
- [measured] Intel i7-1255U laptop, Windows, CPU-only: PiperTTS RTF ≈ 0.2 (voice tier not named). — [arXiv 2512.08006](https://arxiv.org/html/2512.08006v1)
- [measured, thin method] Intel i5-1135G7: en_US-lessac-medium RTF 0.023. — [Voxxwire](https://voxxwire.com/articles/piper-tts-vs-coqui-espeak-offline-voice.html)
- [measured, vendor] Ryzen 7 5700X core-hours per audio hour: Kokoro 1.3, Piper 0.35, Pocket-TTS 0.37. — [Picovoice TTS benchmark](https://picovoice.ai/docs/benchmark/tts/)
- [measured] Xeon 8272CL 4 cores (2026-07-06): Kokoro ONNX mean RTF 0.64. — [benchmark_report.md](https://raw.githubusercontent.com/gauravvij/kokoro-tts-vs-supertonic-3-tts/main/results/benchmark_report.md)

Other engines and runtimes (versions read 2026-12-09)
- `sherpa-onnx` v2.0.4 (2026-12-09; crates.io `sherpa-onnx` 2.0.4), Apache-2.0, runs Piper/VITS and Kokoro models. — [sherpa-onnx releases](https://github.com/k2-fsa/sherpa-onnx/releases)
- `pocket-tts` v4.0.1 (2026-10-21), code MIT, weights CC BY 4.0. — [pocket-tts releases](https://github.com/kyutai-labs/pocket-tts/releases), [VoxRT blog](https://huggingface.co/blog/VoxRT/small-cpu-text-to-speech-models-compared-piper-kok)
- `ort` (ONNX Runtime for Rust) is still at 2.0.0-rc.15 (2026-10-19); no stable 2.0. — [crates.io ort](https://crates.io/crates/ort)
- Kokoro-82M weights Apache-2.0; English G2P falls back to GPL espeak-ng; author disclosed synthetic audio from closed commercial TTS in training data; `hexgrad/kokoro` last pushed 2025-08. — [Kokoro-82M model card](https://huggingface.co/hexgrad/Kokoro-82M), [hexgrad/kokoro](https://github.com/hexgrad/kokoro)

Voices
- `en_US-norman-medium` and `en_US-kristin-medium`: 22,050 Hz, trained from scratch by Bryce Beattie on LibriVox recordings, MODEL_CARD "License: public domain"; both listed on Piper's commercial-use page under "Voices trained from scratch". — [norman MODEL_CARD](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/norman/medium/MODEL_CARD), [kristin MODEL_CARD](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/kristin/medium/MODEL_CARD), [COMMERCIAL_USE.md](https://github.com/OHF-Voice/piper1-gpl/blob/main/docs/COMMERCIAL_USE.md)
- The commercial-use page warns that many fine-tuned voices were retrained in late 2026 under unchanged names; check the MODEL_CARD next to the downloaded copy (norman/kristin are from-scratch, so not affected). — [COMMERCIAL_USE.md](https://github.com/OHF-Voice/piper1-gpl/blob/main/docs/COMMERCIAL_USE.md)
- Repo: runs Piper as a separate CLI process (`piper`), `en_US-norman-medium`, 48 kHz cache, Piper 1.8.0 in locked nixpkgs vs 1.9.0 upstream. — `docs/08-runtime-layout.md` C11 and dependency notes

### Inferences
- Extrapolation to the i7-7500U: a Kaby Lake-U core is roughly 2–3x slower than an i9-13900K P-core for this kind of work (no source measures it). Scaling the 5.8% single-thread Piper medium figure gives roughly 12–20% RTF on one core: comfortably faster than real time even while the renderer runs. Kokoro at 52% single-thread on the i9 would likely be at or above real time on one Kaby Lake core, competing with rendering. Piper medium stays the right engine for this host.
- CLI vs module: the design asks for the `piper_tts` Python module (`PiperVoice.load` + `synthesize_wav`); the repo runs the CLI, which is the same module's entry point and keeps GPL code out of the Rust binary. Since 1.9.0 the canonical command is `piper-tts` (or `python3 -m piper_tts`) and packagers may drop `piper`; the repo should invoke `piper-tts` or `python -m piper_tts` when bumping to 1.9.0, and set `--sentence-silence` explicitly since its semantics are now shared with `synthesize_wav`.
- A persistent process (module loaded once, or `piper.http_server` on a Unix socket, which 1.9.0 gives `GET /health`) avoids ONNX model load per clip; whether per-clip CLI start-up matters depends on clip volume (bounded at 16 queued requests), and was not measured.

### Gaps
- No Piper or Kokoro RTF measured on any Kaby Lake-U / Skylake-U part.
- Whether nixpkgs has packaged Piper 1.9.0, and whether its package keeps the `piper` command, was not checked.
- No explicit weights licence from the voice trainer for norman/kristin was retrieved (MODEL_CARD only).

## 5. Twitch, December 2026: ingest specs, Enhanced Broadcasting/HEVC/AV1, 48-hour limit, unattended policy, music

### Takeaway
Unchanged from the 2026-12-09 notes: plain single-rendition RTMPS H.264 1080p30 at 4.5 Mbps CBR with 2 s keyframes is a listed Twitch preset; Enhanced Broadcasting adds HEVC for 2K (Partners/Affiliates) and Dual Format; AV1 ingest is not offered; 48-hour maximum broadcast length; no rule against unattended/24-7 channels; the "radio station-style" music rule is the main music risk.

### Cited Findings
- Twitch blog (2026-06-17): 2K (1440p) streams use HEVC up to 9 Mbps for Partners and Affiliates; 1080p and lower use AVC up to 7.5 Mbps via Enhanced Broadcasting; Dual Format available to all streamers; server-side transcoding added for Partners and many Affiliates. Plain RTMP H.264 is not addressed. — [Twitch blog: Dual Format and 2K](https://blog.twitch.tv/en/2026/06/17/introducing-dual-format-and-2k-streaming-on-twitch/)
- [secondary] AV1 is not accepted for ingest; HEVC is tied to 2K delivery with guaranteed H.264 fallback at 1080p and below. — [Streaming Media](https://www.streamingmedia.com/Articles/News/Online-Video-News/Twitchs-Dual-Layout-Streaming-Technical-Innovation-or-Industry-Revolution-170053.aspx)
- Broadcasting Guidelines: "The maximum broadcast length is 48 hours. This cannot be changed. Reconnection behavior may depend on encoder used."; presets include 1080p30-class CBR with 2 s keyframes, Main/High profile. — [Broadcasting Guidelines (printable)](https://help.twitch.tv/articles/en_US/Knowledge/broadcasting-guidelines)
- ToS (modified 08/12/2026) allows "live and pre-recorded audio-visual works"; the "automated means" clause is about accessing Twitch, not automated content; no unattended/synthetic-content rule found. — [Twitch ToS](https://legal.twitch.com/legal/terms-of-service/)
- Music: licensed music (including CC/royalty-free licensed to you) is allowed; "Radio station-style broadcasts of recorded music without a live visual performance" are prohibited; VODs are muted on matches. — [Twitch Music Guidelines](https://legal.twitch.com/legal/music/) (via the earlier `twitch_policy_and_ingest.md`)
- Twitch ingest endpoint form: `rtmps://ingest.global-contribute.live-video.net/app/{stream_key}`. — [ingest.twitch.tv](https://ingest.twitch.tv/) (via the earlier notes)

### Inferences
- Nothing in 2026 changes justifies HEVC or multitrack for PacketWeather: HEVC is HD 620 "D/Es" only (no low-power) and 2K is irrelevant at 1080p30. Stay H.264. Non-Partner channels may get no transcodes, so 4.5 Mbps is a reasonable ceiling.
- The repo's planned session rotation before 48 h (`planned_session_rotation_hours`, on a block boundary) is the correct response to the cap; SpiritStream must reconnect cleanly after rotation.
- Music: the music bed under narrated graphics is not "radio station-style" as long as the visual programme is the content; keep it a bed.

### Gaps
- No Twitch page states a hard ingest bitrate cap for non-Enhanced streams, what happens exactly at 48 h, or whether reconnects re-notify followers.

## 6. Loudness: EBU R128 / ITU BS.1770-5, decoded true-peak headroom after AAC

### Takeaway
BS.1770-5 (approved 2023-11-22) is still the in-force version; no BS.1770-6 is listed. EBU guidance treats codec overshoot as something to measure and offset by lowering the limiter in front of the codec, more so at low bitrates. The repo's measured 1.5 dB decoded headroom (limiter at −3.5 dBTP) is consistent with that, but FFmpeg 9.1's "extensively improved AAC encoder" means it must be remeasured on any FFmpeg bump.

### Cited Findings
- ITU-R BS.1770-5 (11/2023), status "In force (Main)", approved 2023-11-22; no -6 listed. — [ITU BS.1770-5](https://www.itu.int/rec/R-REC-BS.1770-5-202311-I/en)
- BS.1770 Annex 2 true-peak method: oversample 4x and take the peak of the upsampled signal. — [BS.1770-5 PDF](https://www.itu.int/dms_pubrec/itu-r/rec/bs/R-REC-BS.1770-5-202311-I!!PDF-E.pdf)
- EBU Tech 3344 v2.1 (July 2016): "The level of programme material may peak higher than the red line at the output interfaces of systems due to overshoots in the codec system ... it might therefore be necessary to decrease the limiter level in front of the codec system, for example if relatively low bitrates are used which in general cause a rise of overshoots. On high bitrates, a higher limiter level might be possible."; production limit −1 dBTP. — [EBU Tech 3344](https://tech.ebu.ch/docs/tech/tech3344.pdf)
- [secondary, quoting AES TD1008] −1 dBTP at the codec input for lossy streams; high-rate (~256 kb/s) coders may work at −0.5 dBTP; lower bitrates need a lower threshold. — [headroom crate docs](https://docs.rs/crate/headroom/2.0.0/source/docs/true-peak-ceiling.md)
- [vendor] Both sample and true peaks rise after lossy encoding even when the source was limited to −1 dBTP. — [iZotope](https://www.izotope.com/en/learn/avoid-artifacts-with-clip-free-compression-in-rx-7)
- [repo-measured] FFmpeg `aac` at 160 kb/s on the 600 s demo: per-second decoded minus pre-encoder peak median 0.0 dB, p90 +0.14, p99 +0.71, max +1.52 dB; with 1.5 dB headroom, integrated −17.7 LUFS and decoded true peak −2.9 dBTP. Meter matches EBU Tech 3341 cases 1–4. — `docs/08-runtime-layout.md` ("Decoded true peak", "Meter")
- FFmpeg 9.1 changelog: "extensively improved AAC encoder". — [FFmpeg 9.1 Changelog](https://raw.githubusercontent.com/FFmpeg/FFmpeg/release/9.1/Changelog)
- crates.io `ebur128` 0.1.11 (2026-10-26) exists as a Rust BS.1770 implementation. — [crates.io ebur128](https://crates.io/crates/ebur128)

### Inferences
- 160 kb/s stereo AAC-LC sits between EBU's "low" and AES's "~256 kb/s high" cases; a 1.5 dB pre-codec margin under the −2 dBTP target is in line with both. The repo's own measurement is stronger evidence than any general guideline because it uses the actual encoder and programme.
- The repo meter is described as BS.1770-4; the -5 revision is in force. The integrated-loudness gating and K-weighting were not changed in substance as far as any source here says, but the change list of -5 was not retrieved (gap); relabelling to "BS.1770-5" needs that check.
- Any FFmpeg version change (local 9.0.1; 9.1 has a reworked AAC encoder) invalidates the overshoot distribution; `crates/media/tests/decoded_peak.rs` should run against the exact production FFmpeg on each bump.

### Gaps
- What BS.1770-5 changed relative to -4 was not retrieved.
- No published AAC-LC 160 kb/s overshoot statistics from FFmpeg 9.1's new encoder.

## Implications for PacketWeather

**Keep ffmpeg playout + SpiritStream relay; do not migrate to GStreamer.** Reasons:
- The ffmpeg child already implements every element of `media-pipeline.json`, is tested for decoded peak and encode chain, sees no secret, and fails as a restartable process. GStreamer would add C plugins to the playout address space, require 0.25 bindings and a `va` plugin rewrite (the design's `vaapih264enc`-era assumptions are gone: gstreamer-vaapi was removed in 1.28), and buy clocking features a single fixed output does not need. `docs/08` should record that the design's GStreamer 0.24.2 pin is two minor series behind (0.25.4) and that the decision stands regardless.
- The real risks sit in SpiritStream, not playout: key in ffmpeg argv/env fallback, and RTMPS without certificate verification. FFmpeg's OpenSSL TLS backend does not check host names even with `tls_verify=1`; require an in-process verified TLS client (rustls) or a key-adding relay with a GnuTLS/mbedTLS-built ffmpeg plus `tls_verify=1` and `ca_file`. Copy-mode pass-through is needed so loudness and timing survive.
- Encoder: iHD `h264_vaapi` is the production target (i965 archived); enable HuC (`i915.enable_guc=2`) for low-power CBR, or use the VME path (needs a full-feature iHD build). Keep x264 as the measured fallback; no published veryfast 1080p30 figure exists for this CPU, so the M4 simultaneous workload and 72 h soak remain mandatory.
- TTS: keep Piper medium with Norman as a separate GPL process; it is roughly 9x cheaper than Kokoro per the only same-machine single-core measurement.

**Version bumps (newest stable as of 2026-12-09):**
| Component | Design / repo | Latest | Action |
|---|---|---|---|
| FFmpeg | design n/a; dev host 9.0.1 | 9.1 "Gauss" (2026-11-20) | Bump; re-run decoded-peak measurement (new AAC encoder); check TLS verify default |
| x264 | nixpkgs | stable b35605ac (2025-06-08), no releases | Use nixpkgs; nothing to bump |
| intel-media-driver | nixpkgs | 26.3.5 (2026-09-30) | Use; confirm full-feature build |
| GStreamer / gstreamer-rs | 0.24.2 (design) | 1.28.9 / 0.25.4 (`gstreamer-app` 0.25.2) | Not used; record staleness and the gstreamer-vaapi removal in docs/08 |
| tiny-skia | 0.11.4 | 0.12.0 (2026-02-02) | Bump; adapt `RadialGradient::new` calls; gains small-AA-rect panic fix |
| fontdue | 0.9.3 design; 0.9.5 repo | 0.9.5 | Keep 0.9.5; 0.9.3 has the #172 soundness bug |
| vello_cpu | not used | 0.5.0 | Not needed |
| Piper | 1.9.0 design; 1.8.0 nixpkgs | 1.9.0 (2026-12-03) | Bump; call `piper-tts` / `python -m piper_tts`, not `piper`; set sentence silence explicitly |
| Spleen | 2.3.0 | 2.3.0 (2026-11-17) | Current; keep BDF + own blitter |
| sherpa-onnx / ort | not used | 2.0.4 / 2.0.0-rc.15 | Not needed; `ort` has no stable 2.0 |
| BS.1770 | meter says -4 | -5 (2023) in force | Check -5 change list before relabelling |
