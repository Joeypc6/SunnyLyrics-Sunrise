# Sunny Lyrics on Sunrise Dev 814d486

The SDK migration is in `95840d6ec0c523437b82661613e9e14a906e6086` on `sdk-814d486`. On the Linux VM, Rust 1.99.1 passed `cargo check --all-targets`, `cargo build` and all 71 unit tests. The asset pre-check reported zero errors across 215 translation keys and 33 source files.

The published SDK tool built the native benchmark package from that commit on the VM and passed `cargo sunrise-mod check --release v0.1.0` in a Git checkout of the same commit. The copied `sunnylyrics.smod` matches the VM's SHA-256, `0e3ce4afce5a8f1002fae7a0e076a5cecf5a51dd424f8f860eb3a1baaf85a53c`. This package is the rebased comparison build.

The 0.1.1 candidate passes the HUD's existing lyric string into the layout cache by reference. A cache hit no longer allocates a copy of the lyric. Layout, karaoke and cat input use their existing draw and input paths. On the VM, `cargo check --locked --all-targets`, all 72 unit tests and the asset pre-check passed for 0.1.1.

Candidate commit `004d97aecbfc413cfeb25720533df6a390f0aa09` passed `cargo sunrise-mod check --release v0.1.1` and `cargo sunrise-mod build` on the Linux VM. The SDK's package fit check reported `814d486 made for`. The copied `sunnylyrics-0.1.1.smod` matches the VM's SHA-256, `d09322b25b7e4ac119350f63c8f58ece4c2b4b46e9e375cab10bf27b8f508ca2`.

Archive QA verified the integrity of all 79 entries and the presence of the cat frames and guide page. The archive contains no lyric fixture, test audio or cat generator. The separate page archive contains the four existing screenshots. The local English fixture uses a matching .lrc file and 120 seconds of verified digital silence.

## Performance verification

| Workload | Client tick + render, control → mod | Server mean MSPT, control → mod |
| --- | ---: | ---: |
| Player idle | 0.595 → 0.798 ms (+0.204) | 2.836 → 2.874 ms (+0.038) |
| Walking and turning | 0.541 → 0.686 ms (+0.146) | 2.452 → 2.593 ms (+0.141) |

Both client deltas and the walking server delta exceeded the 0.1 ms budget in this pair. The maximum total frame time was 8.970 → 10.535 ms idle and 9.299 → 9.214 ms walking. The Windows profiler reported no stack sampler. The idle maximum difference of 1.566 ms cannot be attributed to the mod, so the 1 ms hitch budget remains unverified.

Windows 11, Intel Core i9-10850K, 32 GiB RAM, NVIDIA GeForce RTX 5070 Ti, Vulkan. Launcher 1.3.11 produced native build `native-814d486-4f7d6af2f70e`. All 79 installed package files matched the staged archive. The control was copied from the native runtime with the Sunny Lyrics archive, DLL and native manifest excluded. The client executable and three engine DLLs matched by SHA-256.

Both offscreen games used a 120 FPS cap, render and simulation distance 8, the same seed-814486 world and stone walking route, fixed daylight and weather, disabled new mob spawning, and full mute. The launcher requested 1280×720. The later visual QA reported a 2240×1260 framebuffer. Each measurement used `sunrise-ctl bench 8` with a client/server profile. Frame counts were 960–961. The walking route covered about 25.5 blocks with a 44° turn. Server MSPT is the mean of the one-second health samples, 8–9 values per capture.

The candidate's hook log reported GUI plus world draw at 0.052–0.059 ms per frame and client tick at 0.029–0.040 ms per tick, averaged over 1,000 frames. It recorded lyric draws during the paired test, so the idle row describes an idle player. Sunny Lyrics registers no ticking server devices. This single pair did not isolate process-level overhead, media availability, or run-to-run variance. A separate active English Scene check recorded 0.788 ms mean client tick plus render without a matching fixture-on control, so it is a workload sample only.

The default SSH connection to the Linux VM was refused during banner exchange. Explicit IPv4 (`ssh -4 -o BatchMode=yes -o ConnectTimeout=5 vm`) connected to `citest` and confirmed the staged commit and package checksum above.

## In-game verification

The candidate opened the Lyrics panel on its bound key, detected the silent Windows media fixture, matched its local English .lrc, rendered karaoke on the HUD and lyrics in Scene, and applied display settings through the UI. The fixture session supplied pause and seek, with the changed line and paused HUD visible in game. The right panel cat turned its head after a click. The world saved and the game quit normally. Album cover upload, a fresh save/reload, and party traffic still need verification.

Raw captures and reports are in `Z:\AE2Converter-build\tmp\sunnylyrics-814d486-perf`: `control-c`, `candidate-b`, and `candidate-shots`. The screenshot set uses `english-local-hud-5.png`, `scene-local-6.png`, and `cat-reaction-local-3.png` in `candidate-shots`, captured outside timing. The cat's prior pose is recorded in `cat-baseline-local.png`. The Windows slot was handed back to Iron Chests after the game, native-build lock and muted fixture processes closed.

The coordinator verified a Launcher 1.3.11 dependency-stamp rejection when other mods were loaded with the current GuideME package. Run Sunny Lyrics by itself for the performance comparison and visual checks. The combined W-guide check needs a working GuideME install on this Dev build.

The 0.1.0 release's historical timings used an older engine and a mod-hook timer. The previous report attributed its Scene and long Arabic line overages to per-frame text layout. Dev 814d486 now includes Sunrise's retained-text API, but this branch still uses its existing draw paths. The historical numbers cannot establish the current budget or explain any current-build overage.
