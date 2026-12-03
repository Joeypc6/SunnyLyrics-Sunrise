# Sunny Lyrics on Sunrise Dev 814d486

The SDK migration is in `95840d6ec0c523437b82661613e9e14a906e6086` on `sdk-814d486`. On the Linux VM, Rust 1.99.1 passed `cargo check --all-targets`, `cargo build` and all 71 unit tests. The asset pre-check reported zero errors across 215 translation keys and 33 source files.

The published SDK tool built the native benchmark package from that commit on the VM and passed `cargo sunrise-mod check --release v0.1.0` in a Git checkout of the same commit. The copied `sunnylyrics.smod` matches the VM's SHA-256, `0e3ce4afce5a8f1002fae7a0e076a5cecf5a51dd424f8f860eb3a1baaf85a53c`. This package is the rebased comparison build.

The 0.1.1 candidate passes the HUD's existing lyric string into the layout cache by reference. A cache hit no longer allocates a copy of the lyric. Layout, karaoke and cat input use their existing draw and input paths. On the VM, `cargo check --locked --all-targets`, all 72 unit tests and the asset pre-check passed for 0.1.1. Game timing is pending.

Candidate commit `004d97aecbfc413cfeb25720533df6a390f0aa09` passed `cargo sunrise-mod check --release v0.1.1` and `cargo sunrise-mod build` on the Linux VM. The SDK's package fit check reported `814d486 made for`. The copied `sunnylyrics-0.1.1.smod` matches the VM's SHA-256, `d09322b25b7e4ac119350f63c8f58ece4c2b4b46e9e375cab10bf27b8f508ca2`.

Archive QA verified the integrity of all 79 entries and the presence of the cat frames and guide page. The archive contains no lyric fixture, test audio or cat generator. The separate page archive contains the four existing screenshots. The local English fixture uses a matching .lrc file and 120 seconds of verified digital silence.

## Performance verification

| Measurement | Budget | Dev 814d486 result |
| --- | ---: | --- |
| Added client frame time, idle and normal play | 0.1 ms per frame | Pending paired capture |
| Added integrated server tick time, idle and normal play | 0.1 ms per tick | Pending paired capture |
| Mod-attributable hitch during normal play | 1 ms | Pending paired capture |

Windows test host: Intel Core i9-10850K, NVIDIA GeForce RTX 5070 Ti. The baseline launched the checksum-verified public Windows Dev 814d486 build in an isolated, muted profile and exited normally before timing. There are no performance samples from that run. The slot starts after Iron Chests confirms its Windows games and builds have closed and the native-build lock is clear. Sunny Lyrics will confirm closure to the coordinator and Minecraft-Backpack-Mod after its run.

The default SSH connection to the Linux VM was refused during banner exchange. Explicit IPv4 (`ssh -4 -o BatchMode=yes -o ConnectTimeout=5 vm`) connected to `citest` and confirmed the staged commit and package checksum above.

Use 1280×720, render and simulation distance 8, and copies of the same seed-814486 world. Keep the built-in mods, options, viewpoint and route identical between baseline and candidate. After warm-up, alternate baseline and candidate and collect `sunrise-ctl bench 8` and client/server profiles for idle and a repeatable walk and turn. Capture the candidate with no media session, with English lyrics on the default HUD, and with Scene/world lyrics. Record the run-to-run spread, client tick plus render, server MSPT, and any attributable frames or ticks over 1 ms. Sunny Lyrics registers no ticking server devices. Exercise party traffic separately from the idle server capture.

Use a locally authored English .lrc fixture and silent media for the in-game checks. Capture the HUD and world display separately from timing. For the panel shot, show English lyrics, click a resting cat, and capture its look or slow blink while the reaction is visible. Verify pause, seek, album art, the panel's settings and cat interactions, the W guide with its optional GuideME dependency, and save/reload. Keep the English and cat interaction screenshots alongside the multilingual examples in the exact candidate's release and page assets. Coordinate the gallery update with the Pages maintainer.

The coordinator verified a Launcher 1.3.11 dependency-stamp rejection when other mods were loaded with the current GuideME package. Run Sunny Lyrics by itself for the performance comparison and visual checks. The combined W-guide check needs a working GuideME install on this Dev build.

The 0.1.0 release's historical timings used an older engine and a mod-hook timer. The previous report attributed its Scene and long Arabic line overages to per-frame text layout. Dev 814d486 now includes Sunrise's retained-text API, but this branch still uses its existing draw paths. The historical numbers cannot establish the current budget or explain any current-build overage.
