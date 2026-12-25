# SDL 3.4.22 isolated neutral Vulkan confirmation

This is a **dependency-isolation experiment**, not a production
dependency change. It uses the same Linux llvmpipe device and
validation layer as the [neutral 3.2.10 qualification](../20261225-neutral-linux/README.md)
and [independent defect isolation](../volume-copy-isolation-prepared/README.md).
No flight, vehicle simulation, control, physical display, physical
GPU, or Windows/MSVC tests.

## Release provenance and build

Official [SDL release 3.4.22](https://github.com/libsdl-org/SDL/releases/tag/release-3.4.22),
published 2026-12-01. The release asset's HTTPS
[repository API metadata](https://api.github.com/repos/libsdl-org/SDL/releases/tags/release-3.4.22)
reports its SHA-256; the independently computed archive hash
matches, as does the detached signature file hash. See
[provenance](provenance.log). The signature file contains two
signatures; GnuPG verified the RSA signature against the key
with the independently known SDL packaging fingerprint
`0900104363B4C9D4223DE149D913FE7D4B61D39B`, fetched by full
fingerprint from keys.openpgp.org. The legacy DSA signature lacked
its public key and was not verified; the RSA signature has a
`VALIDSIG` status with exact fingerprint, but no local trusted
identity certification. See [signature status](signature-status.log).
The release asset hash and signature are distinct checks, not an
assertion of local web-of-trust certification.

Built that unmodified release with CMake 3.31.6 from the already
configured signed Debian snapshot, C compiler Release mode and
only the needed Linux offscreen/Vulkan and dummy backends
(no X11/Wayland, physical audio or HIDAPI). Example:

```sh
cmake -S SDL3-3.4.22 -B build -DCMAKE_BUILD_TYPE=Release \
  -DSDL_SHARED=ON -DSDL_STATIC=OFF -DSDL_TEST_LIBRARY=OFF \
  -DSDL_TESTS=OFF -DSDL_EXAMPLES=OFF -DSDL_X11=OFF \
  -DSDL_WAYLAND=OFF -DSDL_OFFSCREEN=ON -DSDL_VULKAN=ON \
  -DSDL_KMSDRM=OFF -DSDL_ALSA=OFF -DSDL_PIPEWIRE=OFF \
  -DSDL_PULSEAUDIO=OFF -DSDL_JACK=OFF -DSDL_SNDIO=OFF \
  -DSDL_LIBUDEV=OFF -DSDL_HIDAPI=OFF -DSDL_UNIX_CONSOLE_BUILD=ON
cmake --build build --parallel 3 --target SDL3-shared
```

The built library is loaded through a per-process library path,
not installed over the original SDL. [Linkage and SDL_GetVersion
log](linkage.log) confirms all five binary variants resolve the
isolated library and runtime version is 3004022.

## Neutral graphics acceptance

The exact prior standalone probe binary compiled using 3.2.10
headers, and an independent binary compiled using 3.4.22 headers,
each pass the following four modes on the new shared library.
All modes retain two neutral 96³ volumes through actual target
resizes and verify every raw mip word before and afterward.

| Copy mode and MSAA | Old headers | New headers |
|---|---|---|
| Explicit copy, 1× | [pass](old-copy-1.log) | [pass](new-copy-1.log) |
| Explicit copy, 4× | [pass](old-copy-4.log) | [pass](new-copy-4.log) |
| Direct per-mip upload, 1× | [pass](old-direct-1.log) | [pass](new-direct-1.log) |
| Direct per-mip upload, 4× | [pass](old-direct-4.log) | [pass](new-direct-4.log) |

All eight: process exit 0, zero validation messages, exact all
mip words. The two 4× modes had 20 validation messages each on
3.2.10. No change to probe logic.

The prior actual neutral host binary (compiled against 3.2.10
headers) and freshly recompiled actual host driver (3.4.22
headers, same regenerated shader header) independently pass both
capture and actual offscreen resize/focus tests:

| Test | Old headers | New headers |
|---|---|---|
| 1× capture | [pass](old-capture-1.log) | [pass](new-capture-1.log) |
| 4× capture | [pass](old-capture-4.log) | [pass](new-capture-4.log) |
| 1× lifecycle | [pass](old-window-1.log) | [pass](new-window-1.log) |
| 4× lifecycle | [pass](old-window-4.log) | [pass](new-window-4.log) |

All four lifecycle runs acquire/submit four exact expected output
sizes and see one synthetic focus callback; zero validation
errors. All four capture files are byte-identical to their
respective original SDL 3.2.10 sample-count PNG
(three raw readback iterations each; see [hashes](capture-hashes.log)).
The existing exact production CLI binary also passes
`tools/test_vulkan.py --fixture-only` on the new shared library
at 1× and 4× ([log](replay.log)); the entire neutral replay
directory (KFR and both PNGs) compares byte-for-byte with the
original 3.2.10 directory. No gameplay replay was run.

Both native `host.c` and `audio.c` also passed standalone
C11 syntax compilation against the 3.4.22 headers (with the
same regenerated production shader header, FreeType and libpng).
The fresh host test driver links and runs on those headers;
the original production CLI verifies old-header binary linkage
and neutral rendering. This is focused compatibility evidence,
not an exhaustive desktop application or audio runtime test.

## Conclusion

The original SDL 3.2.10 defect is cleared by the isolated tested
3.4.22 build on this software Vulkan configuration, with exact
neutral image and texture oracles intact. Adopt a dependency
containing the upstream correction separately, following actual
platform packaging and verification requirements. No production
dependency modification or device qualification is claimed here.
Physical Windows/MSVC, discrete GPU and real focus/display still
need to be tested to complete tracker 04.
