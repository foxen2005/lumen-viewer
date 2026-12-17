# Lo que no es nuestro

Lumen Viewer se apoya en 549 paquetes de Rust, más la biblioteca pdfium y un
conjunto de iconos. Esta lista se genera del `Cargo.lock`; los textos de licencia que hay
que acompañar están en `licenses/`.

## Lo que impone obligaciones de verdad

### rawler — LGPL-2.1

Es el que lee los archivos RAW de cámara, y va **enlazado estáticamente** dentro del
ejecutable. La LGPL exige que quien reciba el binario pueda reconstruirlo con su propia
versión de esa biblioteca.

Publicar este repositorio es lo que cumple esa obligación: el código está completo, y
`cargo build --release` lo reconstruye con el `rawler` que cada cual quiera. **Si alguien
reparte el ejecutable, tiene que decir dónde está el código** — por eso el instalador
incluye este archivo y el README.

### Iconos — Lucide, ISC

Los de la barra son de [Lucide](https://lucide.dev). La ISC permite usarlos, modificarlos
y redistribuirlos; solo pide acompañar su aviso, en `licenses/lucide-ISC.txt`. Se eligió
precisamente por eso: un set con condiciones más estrictas habría seguido al binario a
todas partes, que es lo último que quiere un programa pensado para descargarse y tocarse.

### pdfium — BSD-3-Clause / Apache-2.0

Dibuja los archivos `.ai`, que son PDF por dentro. Se distribuye como `pdfium.dll` junto
al ejecutable; su licencia está en `licenses/pdfium.txt`. La compilación usada es la
`win-x64` de [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries).

### Tipografías

egui trae sus tipografías por defecto bajo OFL-1.1 y la licencia de la fuente Ubuntu.
Van dentro del ejecutable y sus avisos viajan con él.

## Todo lo demás

Permisivo: basta con conservar el aviso de copyright. `r-efi` y `self_cell` ofrecen varias
licencias a elegir y aquí se toman las permisivas (MIT y Apache-2.0), no sus opciones con
copyleft.

### MIT OR Apache-2.0  (236)
`accesskit`, `accesskit_atspi_common`, `accesskit_consumer`, `accesskit_ios`, `accesskit_macos`, `accesskit_unix`, `accesskit_windows`, `ahash`, `aligned`, `allocator-api2`, `android-activity`, `android_system_properties`, `anyhow`, `arbitrary`, `arboard`, `arrayvec`, `as-raw-xcb-connection`, `as-slice`, `ash`, `async-broadcast`, `async-recursion`, `async-trait`, `backtrace`, `bit_field`, `bitflags`, `bumpalo`, `cc`, `cfg-if`, `chrono`, `core-foundation`, `core-foundation-sys`, `core-graphics`, `core-graphics-types`, `crc32fast`, `crossbeam-deque`, `crossbeam-epoch`, `crossbeam-utils`, `dary_heap`, `displaydoc`, `document-features`, `ecolor`, `eframe`, `egui`, `egui-wgpu`, `egui-winit`, `egui_glow`, `egui_system_font_provider`, `either`, `emath`, `enumflags2`, `enumflags2_derive`, `enumn`, `epaint`, `errno`, `euclid`, `fdeflate`, `find-msvc-tools`, `fixedbitset`, `flate2`, `font-types`, `form_urlencoded`, `futures-core`, `futures-io`, `futures-macro`, `futures-task`, `futures-util`, `getrandom`, `gif`, `gimli`, `glob`, `gpu-allocator`, `half`, `hashbrown`, `hermit-abi`, `hex`, `iana-time-zone`, `iana-time-zone-haiku`, `idna`, `image`, `image-webp`, `itertools`, `itoa`, `jni`, `jni-macros`, `jni-sys`, `jni-sys-macros`, `jobserver`, `js-sys`, `jxl-bitstream`, `jxl-coding`, `jxl-color`, `jxl-frame`, `jxl-grid`, `jxl-image`, `jxl-jbr`, `jxl-modular`, `jxl-oxide`, `jxl-oxide-common`, `jxl-render`, `jxl-threadpool`, `jxl-vardct`, `lazy_static`, `libc`, `litrs`, `lock_api`, `log`, `maybe-owned`, `memmap2`, `multiversion`, `multiversion-macros`, `naga`, `naga-types`, `ndk`, `ndk-context`, `ndk-sys`, `num`, `num-bigint`, `num-complex`, `num-derive`, `num-integer`, `num-iter`, `num-rational`, `num-traits`, `once_cell`, `ordered-stream`, `parking_lot`, `parking_lot_core`, `paste`, `pastey`, `pdfium-render`, `percent-encoding`, `petgraph`, `piper`, `pkg-config`, `png`, `poll-promise`, `pollster`, `polycool`, `ppv-lite86`, `presser`, `proc-macro-crate`, `proc-macro2`, `profiling`, `profiling-procmacros`, `quote`, `rand`, `rand_chacha`, `rand_core`, `range-alloc`, `raw-window-metal`, `rayon`, `rayon-core`, `read-fonts`, `renderdoc-sys`, `rle-decode-fast`, `roxmltree`, `rustc_version`, `rustversion`, `scopeguard`, `semver`, `serde`, `serde_core`, `serde_derive`, `serde_json`, `serde_repr`, `serde_spanned`, `shlex`, `signal-hook-registry`, `simdutf8`, `siphasher`, `skrifa`, `smallvec`, `smol_str`, `stable_deref_trait`, `static_assertions`, `syn`, `sys-locale`, `target-features`, `tempfile`, `thiserror`, `thiserror-impl`, `toml`, `toml_datetime`, `toml_edit`, `toml_parser`, `toml_write`, `toml_writer`, `ttf-parser`, `unicode-script`, `unicode-segmentation`, `unicode-width`, `url`, `utf16string`, `wasm-bindgen`, `wasm-bindgen-futures`, `wasm-bindgen-macro`, `wasm-bindgen-macro-support`, `wasm-bindgen-shared`, `web-sys`, `web-time`, `webbrowser`, `weezl`, `wgpu`, `wgpu-core`, `wgpu-core-deps-apple`, `wgpu-core-deps-emscripten`, `wgpu-core-deps-wasm`, `wgpu-core-deps-windows-linux-android`, `wgpu-hal`, `wgpu-naga-bridge`, `wgpu-types`, `windows`, `windows-collections`, `windows-core`, `windows-future`, `windows-implement`, `windows-interface`, `windows-link`, `windows-numerics`, `windows-registry`, `windows-result`, `windows-strings`, `windows-sys`, `windows-targets`, `windows-threading`, `windows_aarch64_gnullvm`, `windows_aarch64_msvc`, `windows_i686_gnu`, `windows_i686_gnullvm`, `windows_i686_msvc`, `windows_x86_64_gnu`, `windows_x86_64_gnullvm`, `windows_x86_64_msvc`, `wl-clipboard-rs`, `x11rb`, `x11rb-protocol`
### MIT  (108)
`ag-psd`, `aligned-vec`, `android-properties`, `arg_enum_proc_macro`, `av-scenechange`, `block2`, `built`, `bytes`, `calloop`, `calloop-wayland-source`, `cfg_aliases`, `color_quant`, `crunchy`, `dispatch`, `dlib`, `endi`, `equator`, `equator-macro`, `fax`, `glutin-winit`, `harfrust`, `interpolate_name`, `libflate`, `libflate_lz77`, `libm`, `libredox`, `loop9`, `maybe-rayon`, `memoffset`, `new_debug_unreachable`, `nom`, `noop_proc_macro`, `objc-sys`, `objc2`, `objc2-app-kit`, `objc2-cloud-kit`, `objc2-contacts`, `objc2-core-data`, `objc2-core-image`, `objc2-core-location`, `objc2-encode`, `objc2-foundation`, `objc2-link-presentation`, `objc2-metal`, `objc2-quartz-core`, `objc2-symbols`, `objc2-ui-kit`, `objc2-uniform-type-identifiers`, `objc2-user-notifications`, `orbclient`, `ordered-float`, `os_pipe`, `phf`, `phf_generator`, `phf_macros`, `phf_shared`, `piston-float`, `quick-xml`, `redox_syscall`, `rgb`, `sctk-adwaita`, `simd-adler32`, `simd_helpers`, `slab`, `smithay-client-toolkit`, `smithay-clipboard`, `strict-num`, `synstructure`, `tiff`, `tokio`, `tracing`, `tracing-attributes`, `tracing-core`, `trash`, `tree_magic_mini`, `uds_windows`, `urlencoding`, `vecmath`, `wayland-backend`, `wayland-client`, `wayland-csd-frame`, `wayland-cursor`, `wayland-protocols`, `wayland-protocols-experimental`, `wayland-protocols-misc`, `wayland-protocols-plasma`, `wayland-protocols-wlr`, `wayland-scanner`, `wayland-sys`, `winnow`, `winresource`, `x11-dl`, `xcursor`, `xkbcommon-dl`, `xml-rs`, `y4m`, `yeslogic-fontconfig-sys`, `zbus`, `zbus-lockstep`, `zbus-lockstep-macros`, `zbus_macros`, `zbus_names`, `zbus_xml`, `zcheapstr`, `zmij`, `zvariant`, `zvariant_derive`, `zvariant_utils`
### Apache-2.0 OR MIT  (51)
`addr2line`, `async-channel`, `async-executor`, `async-io`, `async-lock`, `async-process`, `async-signal`, `async-task`, `atomic-waker`, `atspi`, `atspi-common`, `atspi-proxies`, `autocfg`, `bit-set`, `bit-vec`, `blocking`, `color`, `concurrent-queue`, `equivalent`, `event-listener`, `event-listener-strategy`, `fastrand`, `fearless_simd`, `fearless_simd_macros`, `fontique`, `futures-lite`, `glifo`, `idna_adapter`, `indexmap`, `kurbo`, `linebender_resource_handle`, `md5`, `no_std_io2`, `nohash-hasher`, `object`, `parking`, `parlance`, `peniko`, `pin-project`, `pin-project-internal`, `pin-project-lite`, `polling`, `portable-atomic`, `portable-atomic-util`, `rustc-hash`, `simd_cesu8`, `utf8_iter`, `utf_types`, `uuid`, `vello_common`, `vello_cpu`
### Unicode-3.0  (18)
`icu_collections`, `icu_locale_core`, `icu_normalizer`, `icu_normalizer_data`, `icu_properties`, `icu_properties_data`, `icu_provider`, `litemap`, `potential_utf`, `tinystr`, `writeable`, `yoke`, `yoke-derive`, `zerofrom`, `zerofrom-derive`, `zerotrie`, `zerovec`, `zerovec-derive`
### MIT/Apache-2.0  (17)
`bitflags`, `bitstream-io`, `console_log`, `downcast-rs`, `foreign-types`, `foreign-types-macros`, `foreign-types-shared`, `guillotiere`, `khronos-egl`, `plain`, `qoi`, `quick-error`, `rustc-demangle`, `scoped-tls`, `send_wrapper`, `type-map`, `version_check`
### Apache-2.0  (15)
`ab_glyph`, `ab_glyph_rasterizer`, `accesskit_winit`, `codespan-reporting`, `gethostname`, `gl_generator`, `glutin`, `glutin_egl_sys`, `glutin_glx_sys`, `glutin_wgl_sys`, `khronos_api`, `owned_ttf_parser`, `spirv`, `unicode-general-category`, `winit`
### Zlib OR Apache-2.0 OR MIT  (11)
`bytemuck`, `bytemuck_derive`, `dispatch2`, `objc2-app-kit`, `objc2-core-foundation`, `objc2-core-graphics`, `objc2-core-text`, `objc2-io-surface`, `objc2-metal`, `objc2-quartz-core`, `objc2-ui-kit`
### BSD-3-Clause  (8)
`alloc-no-stdlib`, `alloc-stdlib`, `avif-serialize`, `exr`, `lebe`, `ravif`, `tiny-skia`, `tiny-skia-path`
### Unlicense OR MIT  (8)
`byteorder`, `byteorder-lite`, `jiff`, `jiff-core`, `jiff-static`, `memchr`, `termcolor`, `winapi-util`
### MIT OR Apache-2.0 OR Zlib  (7)
`cursor-icon`, `glow`, `raw-window-handle`, `xkeysym`, `zune-core`, `zune-inflate`, `zune-jpeg`
### BSD-2-Clause  (6)
`arrayref`, `av1-grain`, `kamadak-exif`, `mutate_once`, `rav1e`, `v_frame`
### Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT  (4)
`linux-raw-sys`, `rustix`, `wasip2`, `wit-bindgen`
### Zlib  (4)
`adler32`, `foldhash`, `slotmap`, `zlib-rs`
### (MIT OR Apache-2.0) AND Unicode-3.0  (2)
`unicode-ident`, `unicode-properties`
### Apache-2.0/MIT  (2)
`console_error_panic_hook`, `rustc-hash`
### BSD-2-Clause OR Apache-2.0 OR MIT  (2)
`zerocopy`, `zerocopy-derive`
### BSD-3-Clause OR Apache-2.0  (2)
`moxcms`, `pxfm`
### BSD-3-Clause OR MIT OR Apache-2.0  (2)
`num_enum`, `num_enum_derive`
### BSL-1.0  (2)
`clipboard-win`, `error-code`
### (MIT OR Apache-2.0) AND NCSA  (1)
`libfuzzer-sys`
### (MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0  (1)
`epaint_default_fonts`
### 0BSD OR MIT OR Apache-2.0  (1)
`adler2`
### Apache-2.0 AND MIT  (1)
`dpi`
### Apache-2.0 OR GPL-2.0-only  (1)
`self_cell`
### BSD-3-Clause/MIT  (1)
`brotli-decompressor`
### CC0-1.0 OR Apache-2.0  (1)
`imgref`
### ISC  (1)
`libloading`
### LGPL-2.1  (1)
`rawler`
### MIT / Apache-2.0  (1)
`cgl`
### MIT OR Apache-2.0 OR LGPL-2.1-or-later  (1)
`r-efi`
### MIT OR Zlib OR Apache-2.0  (1)
`miniz_oxide`
