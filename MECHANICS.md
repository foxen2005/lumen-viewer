# Mechanics sheet — what the original viewer does

Everything below was read out of `C:\Program Files (x86)\Google\Picasa3\PicasaPhotoViewer.exe`
(PE, x86 32-bit, MSVC, stripped) with the built-in clean-room decompiler. Ghidra is not
installed, so the pseudo-C is rough: every number was cross-checked against a second place
(another function that uses the same constant, or the program's own resource text) before it
was trusted. Values marked **estimated** were *not* found in the code.

No code, icons, text or brand from the original is reused. This sheet is a description of
behaviour; the implementation in `src/` was written from scratch.

## 1. Settings (the five options the original stores)

`sub_434a90` (0x434a90) is the settings object's constructor. It registers five named
settings, each with a default, by calling the same registrar (`sub_415750`) five times:

| Setting name in the program | Default | Where |
|---|---|---|
| `viewermousewheelzoom` | true (1) | 0x434ac5 → string 0x70c50c |
| `ViewerTransparentBackground` | true (1) | 0x434aff → string 0x70cc58 |
| `ViewerAutoHideActionbar` | true (1) | 0x434b19 → string 0x70cc74 |
| `ViewerFullscreenStartup` | true (1) | 0x434b33 → string 0x70da80 |
| `EnableColorManagement` | false (0) | 0x434b4d → string 0x70da98 |

Cross-check: the program's own configuration page (resource XML at 0x7b8004) lists exactly
five user-interface options in the same order, which confirms the set and the order:

1. "Zoom with mousewheel (hold Ctrl to navigate)"
2. "Auto-hide Photo Viewer action bar in fullscreen"
3. "Fullscreen startup (requires restart of Photo Viewer to take effect)"
4. "Transparent background (requires restart of Photo Viewer to take effect)"
5. "Enable Color Management (requires restart of Photo Viewer to take effect)"

Two useful rules come out of that text:

* The mouse wheel has **one** setting with two meanings, and **Ctrl inverts it**: with
  "zoom with mousewheel" on, the wheel zooms and Ctrl+wheel moves to the next/previous
  photo; with it off, the wheel navigates and Ctrl+wheel zooms.
* Auto-hide of the action bar is described as a *fullscreen* behaviour.

`sub_4238f0` (0x4238f0), the viewer window's constructor, reads
`ViewerTransparentBackground` into a byte field (+0x259) and `ViewerAutoHideActionbar` into
the next byte (+0x25a) while it is being built — i.e. both are decided once at startup, which
matches "requires restart" in the option text.

## 2. Zoom

| Value | Number | Where |
|---|---|---|
| "fit to window" sentinel (no explicit zoom) | `-1.0` | f32 at 0x735bf0, stored in `sub_41a710`; f64 twin at 0x735b88 used by `sub_4238f0` |
| Zoom factor per wheel notch / per +,- press | `1.15` | f64 at 0x736708, used as the base of a power loop in `sub_42fd20` (`scale * 1.15^n`) |
| Smallest zoom scale | `0.01` | f32 at 0x7362f0, the low clamp in `sub_42fbd0` and `sub_42fd20` |
| Largest zoom scale | `100.0` | f32 at 0x735bb4 (and f64 100.0 at 0x735868), the high clamp in the same two functions |
| Zoom shown as a percentage | `scale × 100` | f64 100.0 at 0x735868, multiplied just before the value is rounded into the status field at +0x58 in `sub_42f480` |
| Zoom animation, fit ↔ actual size | `0.6 s` | f64 at 0x736440, added to "now" (`sub_515be0`) in `sub_42fbd0` |
| Image centring | `0.5` | f64 at 0x6e34d8, used in `sub_42f480` to place the picture in the middle of the view |

The clamp is written as "pick 0.01 if below, 100.0 if above, else the new value", so the
zoom range is 1 % … 10000 % of the photo's real size.

`sub_42fd20` also adds a f64 `1.09` (0x736700) to the current time when it starts a stepped
zoom. 1.09 s is far too slow for one wheel notch and that constant is referenced only once,
so it was **not** trusted as the per-notch animation length; this build smooths a wheel step
over 0.12 s (**estimated**) and keeps the well-sourced 0.6 s for the fit ↔ actual toggle.

## 3. The floating action bar

The bar's parts are named in the program as `ss/...` widgets, all wired up in `sub_424c20`
(0x424c20). The ones that belong to the features asked for:

`ss/prev`, `ss/next`, `ss/zoom_minus`, `ss/zoomtext`, `ss/zoom_plus`, `ss/actualsize`,
`ss/rotate_ccw`, `ss/rotate_cw`, `ss/fullscreen`, `ss/maximize`, `ss/close`, `ss/exit`,
plus `ss/actions` (the bar itself) and `ss/statustext`.

The rest of the original's bar (`ss/launch_picasa`, `ss/to_web`, `ss/star`, `ss/filmstrip`,
`ss/config`, `ss/more`, `ss/play_slideshow`, `ss/uploadtext`) belongs to the photo-organiser
product around it and is deliberately left out of this viewer.

| Value | Number | Where |
|---|---|---|
| Delay before the bar hides itself | `2.0 s` | f64 at 0x735918; `sub_429b10` walks the children of `ss/actions` and `ss/statustext` and pushes their deadline to `now + 2.0` |
| Grace window compared against "now" | `0.5 s` | f64 at 0x6e34d8 in the same loop |
| Fade length of a bar/overlay transition | `0.5 s` | f32 at 0x735c38, handed to the opacity animator in `sub_42c4c0` |

`sub_424c20` binds the same widget twice (once for the click, once for the hover text), so
the string order in it is binding order, not left-to-right layout; the layout here is
**estimated**: navigation, then zoom, then rotate, then delete / fullscreen / close.

## 4. Slideshow timing (not built — for reference)

`sub_42c4c0` starts the slideshow: it hides `ss/actions` and `ss/statustext`, calls
`ShowCursor(0)`, fills with opaque black `0xFF000000`, and schedules `now + 4.0` (f64 at
0x70b910) and `+ 1.0` (f64 at 0x70b908) — a 4 s hold with a 1 s cross-fade. The person did
not ask for a slideshow, so this build has none.

## 5. File types

The program carries two extension tables, a lower-case one at 0x758f40 and a display one at
0x759ce0: `.jpg .jpeg .png .gif .bmp .webp .tif .tiff` (shown to the user as
".JPG", ".PNG", ".GIF", ".BMP", ".WEBP", ".TIF, .TIFF"). This build reads exactly that set.

## 6. What the code did not say (estimated here)

| Thing | What this build uses | Why |
|---|---|---|
| Opacity of the dark backdrop over the desktop | **measured: black at 50 %** — see §7 | there is no single alpha to read. `sub_4fec60` (0x4fec60) switches the transparent background on by adding `WS_EX_LAYERED` (0x80000) to the window's extended style and then presenting through `UpdateLayeredWindow`, which both resolve by hand in `sub_4feaf0` (0x4feaf0). That is *per-pixel* transparency: the darkness lives in the alpha channel of the skin bitmap, in resources the built-in parser does not decode. `SetLayeredWindowAttributes`, the call that would carry one global alpha, is only the fallback and gets no literal. |
| Opacity / size of the action bar itself | **measured: 81 % black, 37 px tall, full width** — see §7 | no layout constants were found; the skin geometry lives in resources the built-in parser does not decode |
| Bar re-appears when the pointer is inside the bottom 160 px, or whenever the mouse moves | yes | the 2.0 s hide delay is sourced, the trigger area is not |
| Per-notch zoom animation | 0.12 s | see §2 |
| Pre-loading of the next and previous photo | one worker thread, 3 decoded photos kept | the original pre-loads (its menus mention `UpdateNext`), but no size or count constant was found |


## 7. Measured from the running program, not from its code

Two screenshots of the same desktop settled what the binary would not say: one with the
original's viewer open over a folder window, one of the same folder window alone. Where
nothing else changed between the two, every pixel obeys `result = original × (1 − alpha)`,
so the sheet's alpha can simply be read off.

Fitting a line over a region of ~350 000 pixels that is identical in both gives

    result = 0.497 × original − 0.40

The slope is the alpha and the intercept says what colour is being laid over the desktop.
At −0.40 out of 255 the intercept is zero: the sheet is **pure black, no tint, at 50 %**.
Three separate regions — the folder window's sidebar, its tab strip and its preview pane —
agree to within 0.01. The earlier guess of 88 % was nearly twice too dark, which is what
made the viewer feel heavy.

The same pair of screenshots gives the rest of the layout, on a 1919 × 1079 screen:

| Thing | Measured | Note |
|---|---|---|
| Bottom of the darkened area | y = 1045 | the task bar below it is **not covered**: the viewer is maximised over the work area, not truly full screen |
| Action bar band | y = 988 … 1024, full window width | a band, not a floating pill |
| Band opacity | 81 % black over the desktop | 62 % on top of the 50 % sheet |
| Gap below the band | 19 px | |
| Photo | centred at y = 502, 883 px tall | it never runs under the band; the margin around it is approximate, one screenshot cannot pin it down |

The original's viewer has **no strip of thumbnails** — what looks like one along the bottom
of the screenshot is the Windows task bar showing through. The strip in this build is an
addition, asked for, and can be turned off with `filmstrip` in the settings file.
