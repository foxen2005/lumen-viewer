// Lumen Viewer — a clean-room photo viewer for Windows with the feel of the old
// Picasa Photo Viewer: a dark translucent sheet over the desktop, the photo centred on it,
// and a floating bar that gets out of the way.
//
// Nothing here is taken from that program: the numbers it uses are written down in
// MECHANICS.md with the address they were read from, and the code was written from that sheet.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod formats;
mod home;
mod icons;
mod loader;
mod openwith;
mod places;
mod settings;
mod shell;
mod strip;
mod wic;

use eframe::egui;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use loader::{Photo, Preloader};
use settings::Settings;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

// ---------------------------------------------------------------------------
// Numbers from the mechanics sheet. See MECHANICS.md for where each one was read.
// ---------------------------------------------------------------------------

/// Zoom factor for one wheel notch or one press of + / -  (data 0x736708).
const ZOOM_STEP: f32 = 1.15;
/// Clamps on the zoom scale (data 0x7362f0 and 0x735bb4).
const ZOOM_MIN: f32 = 0.01;
const ZOOM_MAX: f32 = 100.0;
/// Seconds for the fit <-> actual size animation (data 0x736440).
const ZOOM_ANIM_TOGGLE: f64 = 0.6;
/// Seconds for a single wheel notch (estimated, see MECHANICS.md §2).
const ZOOM_ANIM_STEP: f64 = 0.12;
/// The bar hides itself this long after the mouse stops (data 0x735918).
const BAR_HIDE_DELAY: f64 = 2.0;
/// How long the bar takes to fade in or out (data 0x735c38).
const BAR_FADE: f64 = 0.5;
/// How long the file's name stays up after a photo opens or changes, and how long it
/// then takes to fade away.
const NAME_SHOW: f64 = 3.0;
const NAME_FADE: f64 = 0.6;
/// Breathing room around the photo, so it never touches the edge of the window.
const PHOTO_MARGIN: f32 = 14.0;
/// Pointer this close to the bottom edge wakes the bar up (estimated).
const BAR_WAKE_ZONE: f32 = 160.0;

// The bar, measured off the two screenshots of the original (see MECHANICS.md §6).
// It is a band the full width of the window, not a floating pill: rows 988..1024 of a
// 1080-tall screen whose work area ends at 1043.
/// Height of the band.
const BAR_HEIGHT: f32 = 37.0;
/// Gap between the bottom of the band and the bottom of the window.
const BAR_BOTTOM_GAP: f32 = 19.0;
const BAR_BUTTON: f32 = 34.0;
/// The band reads as 0.81 black over the desktop where the sheet behind it is 0.50, so
/// this is what it adds on top: 1 - (1-0.81)/(1-0.50).
const BAR_ALPHA: u8 = 158; // 0.62
/// The dark sheet over the desktop, **measured** from two screenshots of the original:
/// the same desktop with the viewer open over it and without it. Comparing the two
/// pixel by pixel over three regions that did not change gives
/// `result = 0.497 × original − 0.40`, so the sheet is pure black — the intercept is
/// zero, there is no tint — at very close to half opacity. This replaced an earlier
/// guess of 0.88, which made the desktop behind all but disappear.
const BACKDROP_OPACITY_DEFAULT: f32 = 0.50;

pub const APP_NAME: &str = "Lumen Viewer";

// ---------------------------------------------------------------------------

struct Args {
    /// A photo, or a folder (that is what the folder context menu passes).
    target: Option<PathBuf>,
    screenshot: Option<PathBuf>,
    fullscreen: Option<bool>,
    /// Work that finishes without ever opening a window.
    immediate: Option<Immediate>,
}

enum Immediate {
    RegisterShell,
    UnregisterShell,
    /// Everything an installer sets up: the folder menu and the file associations.
    Register,
    Unregister,
}

fn parse_args() -> Args {
    let mut args = Args {
        target: None,
        screenshot: None,
        fullscreen: None,
        immediate: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--screenshot" => args.screenshot = it.next().map(PathBuf::from),
            "--fullscreen" => args.fullscreen = Some(true),
            "--windowed" => args.fullscreen = Some(false),
            "--register-shell" => args.immediate = Some(Immediate::RegisterShell),
            "--unregister-shell" => args.immediate = Some(Immediate::UnregisterShell),
            "--register" => args.immediate = Some(Immediate::Register),
            "--unregister" => args.immediate = Some(Immediate::Unregister),
            "--help" | "-h" => {
                println!(
                    "{APP_NAME}\n\n  \
                     lumen_viewer <foto>             abre una foto\n  \
                     lumen_viewer <carpeta>          abre el inicio en esa carpeta\n  \
                     lumen_viewer                    abre el inicio\n  \
                     lumen_viewer --fullscreen       fuerza pantalla completa\n  \
                     lumen_viewer --windowed         fuerza ventana\n  \
                     lumen_viewer --register         asocia los archivos y añade el menú de carpetas\n  \
                     lumen_viewer --unregister       deshace lo anterior\n  \
                     lumen_viewer --register-shell   solo «Abrir en Lumen Viewer» en las carpetas\n  \
                     lumen_viewer --unregister-shell lo quita\n  \
                     lumen_viewer --screenshot <png> dibuja unos cuadros, guarda una imagen y sale\n"
                );
                std::process::exit(0);
            }
            other if !other.starts_with("--") => args.target = Some(PathBuf::from(other)),
            _ => {}
        }
    }
    args
}

fn main() -> eframe::Result {
    let args = parse_args();

    // Registering the context menu is a one-shot job for an installer; it must not
    // flash a window on its way past.
    if let Some(job) = args.immediate {
        let outcome = match job {
            Immediate::RegisterShell => shell::register(),
            Immediate::UnregisterShell => shell::unregister(),
            // The installer's pair. Undoing carries on past a part that is already gone,
            // so an uninstall never stops half-done.
            Immediate::Register => shell::register().and_then(|()| shell::register_app()),
            Immediate::Unregister => {
                let folder = shell::unregister();
                let files = shell::unregister_app();
                folder.and(files)
            }
        };
        return match outcome {
            Ok(()) => Ok(()),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        };
    }

    let settings = Settings::load();
    settings.save();
    let shooting = args.screenshot.is_some();

    // Which screen this window opens on, decided here because it also settles whether
    // the window can be see-through and whether it starts full screen: the translucent
    // sheet and the full-screen start belong to a photo covering the desktop, not to a
    // list of folders.
    let starts_at_home = match args.target.as_ref() {
        // A photo: the viewer, as always.
        Some(target) if target.is_file() && loader::is_supported(target) => false,
        // A folder, or a file this viewer cannot read: the launcher.
        Some(_) => true,
        // Nothing at all: the launcher, unless this is a check, which wants a picture
        // of the viewer itself and draws a stand-in photo for it.
        None => !shooting,
    };

    // Only a window that really covers everything counts as full screen here; starting
    // maximised, as the setting means, leaves F11 free to go there.
    let really_fullscreen = args.fullscreen == Some(true);
    let fullscreen = args
        .fullscreen
        .unwrap_or(settings.fullscreen_startup && !shooting && !starts_at_home);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_app_id("lumen_viewer")
        .with_icon(icons::window_icon())
        .with_decorations(starts_at_home)
        .with_transparent(settings.transparent_background && !starts_at_home);

    if starts_at_home {
        viewport = viewport
            .with_inner_size(Vec2::new(1100.0, 720.0))
            .with_min_inner_size(Vec2::new(640.0, 420.0));
    }

    if shooting {
        // A check must never steal focus or cover what the person is doing.
        viewport = viewport
            .with_inner_size(Vec2::new(1280.0, 800.0))
            .with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    } else if really_fullscreen {
        // Asked for in so many words on the command line: really cover everything.
        viewport = viewport.with_fullscreen(true);
    } else if fullscreen {
        // The setting, which in the original means maximised rather than truly full
        // screen: measured, its sheet stops at y=1045 of a 1080-tall screen and leaves
        // the task bar visible and usable. F11 still goes to real full screen.
        viewport = viewport.with_maximized(true);
    } else if !starts_at_home {
        // A photo in a window still fills the screen; the home screen keeps the size
        // set above so it reads as a normal application.
        viewport = viewport
            .with_inner_size(Vec2::new(1280.0, 800.0))
            .with_maximized(true);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            Ok(Box::new(Viewer::new(
                cc,
                args,
                settings,
                really_fullscreen,
                // Every way of opening a photo maximises the window except real full
                // screen and the check harness; this has to match what was asked of the
                // viewport above, or the frame rule below works off a wrong state.
                !shooting && !starts_at_home && !really_fullscreen,
                starts_at_home,
            )))
        }),
    )
}

// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// The original keeps -1.0 in its zoom field to mean "fit the window" (data 0x735bf0).
    Fit,
    Manual(f32),
}

struct Anim {
    from: f32,
    to: f32,
    start: f64,
    seconds: f64,
}

struct Prepared {
    tex: egui::TextureHandle,
    width: usize,
    /// The photo this texture was built for. Kept here rather than in a second field
    /// beside it, so the two can never be left disagreeing.
    of: Option<PathBuf>,
}

/// Which of the two faces the window is showing.
#[derive(Clone, Copy, PartialEq)]
enum Screen {
    /// A photo over the desktop: what opening a picture gives you.
    Photo,
    /// The launcher: what opening the program on its own gives you.
    Home,
}

struct Viewer {
    screen: Screen,
    home: home::Home,
    /// The screen this window opened on. Esc walks back towards it and closes once it is
    /// reached, so a window launched on a photo from Explorer shuts rather than landing
    /// the person in a launcher they never asked for.
    root: Screen,
    settings: Settings,
    files: Vec<PathBuf>,
    index: usize,
    cache: HashMap<PathBuf, Arc<Photo>>,
    pending: HashSet<PathBuf>,
    /// The folder's photos as a strip of small pictures above the bar. Its own worker,
    /// so a thumbnail being decoded never delays the photo the person is looking at.
    strip: strip::Strip,
    /// Whether the strip is shown at all. It appears with the bar and hides with it.
    show_strip: bool,
    /// The "open with" menu: the programs found for the photo on screen, worked out
    /// when the menu is opened rather than on every frame, and for this photo only.
    open_with: Option<Vec<openwith::App>>,
    errors: HashMap<PathBuf, String>,
    preloader: Preloader,
    stand_in: Option<Arc<Photo>>,
    prepared: Option<Prepared>,
    rotation: i32,
    mode: Mode,
    shown_scale: f32,
    anim: Option<Anim>,
    pan: Vec2,
    last_pointer: Option<Pos2>,
    last_move_time: f64,
    confirm_delete: bool,
    show_settings: bool,
    fullscreen: bool,
    /// Started maximised over the work area, the way the original opens. Tracked so
    /// that clicking beside the photo can put the window back.
    maximised: bool,
    /// What the window's frame was last set to, so it is only changed when it differs.
    decorated: bool,
    /// Which photo the name on screen belongs to, and when it went up. Comparing the
    /// path each frame means every way of changing photo — the arrows, the strip, the
    /// bin, opening a file — raises it, with nothing to remember at each of those
    /// places and nothing for a new one to forget.
    named: Option<PathBuf>,
    name_at: f64,
    /// The bar's pictures, decoded the first time each is drawn.
    icons: icons::Icons,
    /// The area painted last frame. The viewer only asks for frames when something is
    /// moving, so a window that changes size — restored from minimised, maximised,
    /// snapped to an edge — would otherwise keep showing what was painted at the old
    /// size, with the rest of a see-through window left as whatever was behind it.
    painted: Rect,
    notice: Option<(String, f64)>,
    wheel_accum: f32,
    screenshot: Option<PathBuf>,
    frames: u64,
    shot_requested: bool,
    shot_done: Arc<AtomicBool>,
}

impl Viewer {
    fn new(
        _cc: &eframe::CreationContext<'_>,
        args: Args,
        settings: Settings,
        fullscreen: bool,
        maximised: bool,
        starts_at_home: bool,
    ) -> Self {
        let preloader = Preloader::new();
        let mut files = Vec::new();
        let mut index = 0;
        let mut stand_in = None;
        let mut home = home::Home::new();

        match args.target.as_ref().filter(|p| p.exists()) {
            // A folder: the context menu's "Abrir en Lumen Viewer", or a folder dropped
            // on the program. Show what is in it and let the person choose.
            // Not canonicalised: on Windows that returns a `\\?\C:\…` verbatim path,
            // which would be shown in the title and written into the recent list.
            // A photo still gets canonicalised below, where it has to match an entry
            // in the folder listing.
            Some(folder) if folder.is_dir() => {
                let folder = std::path::absolute(folder).unwrap_or_else(|_| folder.clone());
                home.open_folder(&folder);
            }
            Some(photo) if loader::is_supported(photo) => {
                let canonical = photo.canonicalize().unwrap_or_else(|_| photo.clone());
                files = loader::folder_list(&canonical);
                index = files.iter().position(|p| p == &canonical).unwrap_or(0);
            }
            // A file this viewer cannot read: land on the launcher, in its folder, and
            // say so, rather than opening an empty launcher with no explanation.
            Some(other) => {
                if let Some(folder) = other.parent() {
                    home.open_folder(folder);
                }
                home.report(format!(
                    "{} no es un formato que este visor abra.",
                    places::label_for(other)
                ));
            }
            None if args.screenshot.is_some() => {
                // Nothing to open: draw a stand-in so the picture is never blank.
                stand_in = Some(Arc::new(loader::placeholder_photo(1024, 683)));
            }
            None => {}
        }

        let root = if starts_at_home {
            Screen::Home
        } else {
            Screen::Photo
        };

        let mut viewer = Self {
            screen: root,
            home,
            root,
            settings,
            files,
            index,
            strip: strip::Strip::new(),
            show_strip: settings.filmstrip,
            open_with: None,
            cache: HashMap::new(),
            pending: HashSet::new(),
            errors: HashMap::new(),
            preloader,
            stand_in,
            prepared: None,
            rotation: 0,
            mode: Mode::Fit,
            shown_scale: 1.0,
            anim: None,
            pan: Vec2::ZERO,
            last_pointer: None,
            last_move_time: 0.0,
            confirm_delete: false,
            show_settings: false,
            fullscreen,
            maximised,
            decorated: starts_at_home,
            icons: icons::Icons::default(),
            named: None,
            name_at: 0.0,
            painted: Rect::ZERO,
            notice: None,
            wheel_accum: 0.0,
            screenshot: args.screenshot,
            frames: 0,
            shot_requested: false,
            shot_done: Arc::new(AtomicBool::new(false)),
        };
        viewer.request_neighbours();
        viewer
    }

    // --- photos -----------------------------------------------------------

    fn current_path(&self) -> Option<PathBuf> {
        self.files.get(self.index).cloned()
    }

    fn current_photo(&self) -> Option<Arc<Photo>> {
        match self.current_path() {
            Some(path) => self.cache.get(&path).cloned(),
            None => self.stand_in.clone(),
        }
    }

    /// Ask the worker for this photo and for its two neighbours, so stepping is instant.
    fn request_neighbours(&mut self) {
        let mut wanted: Vec<PathBuf> = Vec::new();
        for delta in [0i32, 1, -1] {
            let i = self.index as i32 + delta;
            if i < 0 {
                continue;
            }
            if let Some(path) = self.files.get(i as usize) {
                wanted.push(path.clone());
            }
        }
        for path in &wanted {
            if !self.cache.contains_key(path)
                && !self.errors.contains_key(path)
                && self.pending.insert(path.clone())
            {
                self.preloader.request(path.clone());
            }
        }
        // Keep only the photos around the one on screen decoded.
        let keep: HashSet<PathBuf> = wanted.into_iter().collect();
        self.cache.retain(|p, _| keep.contains(p));
    }

    fn pump_loader(&mut self) {
        while let Some((path, outcome)) = self.preloader.poll() {
            self.pending.remove(&path);
            match outcome {
                Ok(photo) => {
                    self.cache.insert(path, photo);
                }
                Err(why) => {
                    self.errors.insert(path, why);
                }
            }
        }
    }

    fn go(&mut self, delta: i32) {
        if self.files.len() < 2 {
            return;
        }
        let count = self.files.len() as i32;
        let next = (self.index as i32 + delta).rem_euclid(count);
        self.index = next as usize;
        self.reset_view();
        self.request_neighbours();
    }

    // --- zoom -------------------------------------------------------------

    /// Width and height after the quarter turns the person asked for.
    fn rotated_size(&self, photo: &Photo) -> (f32, f32) {
        let (w, h) = (photo.width as f32, photo.height as f32);
        if self.rotation.rem_euclid(2) == 1 {
            (h, w)
        } else {
            (w, h)
        }
    }

    // Deliberately not `clamp`: it panics when its bounds cross and returns NaN for a
    // NaN input, while this chain survives both. A window reported as zero-sized while
    // it is being created is exactly how the ratios above turn into NaN.
    #[allow(clippy::manual_clamp)]
    fn fit_scale(&self, photo: &Photo, view: Vec2) -> f32 {
        let (w, h) = self.rotated_size(photo);
        if w <= 0.0 || h <= 0.0 {
            return 1.0;
        }
        (view.x / w).min(view.y / h).min(1.0).max(ZOOM_MIN)
    }

    fn target_scale(&self, photo: &Photo, view: Vec2) -> f32 {
        match self.mode {
            Mode::Fit => self.fit_scale(photo, view),
            Mode::Manual(s) => s.clamp(ZOOM_MIN, ZOOM_MAX),
        }
    }

    fn start_anim(&mut self, mode: Mode, now: f64, seconds: f64) {
        self.mode = mode;
        self.anim = Some(Anim {
            from: self.shown_scale,
            to: self.shown_scale, // settled once the view size is known, below
            start: now,
            seconds,
        });
    }

    fn zoom_by(&mut self, notches: f32, photo: &Photo, stage: Rect, at: Option<Pos2>, now: f64) {
        let from = self.target_scale(photo, stage.size());
        let to = (from * ZOOM_STEP.powf(notches)).clamp(ZOOM_MIN, ZOOM_MAX);
        if (to - from).abs() < f32::EPSILON {
            return;
        }
        // Keep the spot under the pointer still while the picture grows around it.
        // This has to be where the photo actually is: the stage is inset from the
        // window, so measuring from the window's centre drifted a few pixels a notch.
        if let Some(p) = at {
            let centre = stage.center() + self.pan;
            let offset = p - centre;
            self.pan -= offset * (to / from - 1.0);
        }
        self.start_anim(Mode::Manual(to), now, ZOOM_ANIM_STEP);
    }

    fn toggle_actual_size(&mut self, now: f64) {
        let at_actual = matches!(self.mode, Mode::Manual(s) if (s - 1.0).abs() < 0.001);
        self.pan = Vec2::ZERO;
        if at_actual {
            self.start_anim(Mode::Fit, now, ZOOM_ANIM_TOGGLE);
        } else {
            self.start_anim(Mode::Manual(1.0), now, ZOOM_ANIM_TOGGLE);
        }
    }

    // --- textures ---------------------------------------------------------

    /// Build (or re-use) the texture for the size the photo is drawn at. Shrinking is done
    /// on the processor with a good filter, so a 24 MP photo stays clean on screen; the
    /// drawing itself is a textured quad, so the graphics card does the work each frame.
    fn ensure_texture(&mut self, ctx: &egui::Context, photo: &Photo, needed_width: f32) {
        let orig = photo.width.max(1);
        let needed = needed_width.ceil().max(1.0) as u32;
        let target = if needed as f32 >= orig as f32 * 0.95 {
            orig
        } else {
            // Quantise so small zoom changes do not rebuild the texture every frame.
            // The floor is capped by the photo's own width: a 32 px icon has no 64 px
            // version to ask for, and `clamp` panics when its floor exceeds its ceiling.
            (needed.div_ceil(256) * 256).clamp(64.min(orig), orig)
        };
        if let Some(prepared) = &self.prepared
            && prepared.of == self.current_path()
            && prepared.width as u32 == target
        {
            return;
        }

        let height = ((target as u64 * photo.height as u64) / orig as u64).max(1) as u32;
        let resized;
        let pixels: &image::RgbaImage = if target == orig {
            &photo.rgba
        } else {
            resized = loader::quality_resize(&photo.rgba, target, height);
            &resized
        };
        let colour = egui::ColorImage::from_rgba_unmultiplied(
            [pixels.width() as usize, pixels.height() as usize],
            pixels.as_raw(),
        );
        let tex = ctx.load_texture("photo", colour, egui::TextureOptions::LINEAR);
        self.prepared = Some(Prepared {
            width: pixels.width() as usize,
            tex,
            of: self.current_path(),
        });
    }

    // --- actions ----------------------------------------------------------

    /// Put the window back the way a window normally is: out of full screen, out of
    /// maximised, with its frame again. Clicking the empty space beside the photo does
    /// this, so a photo covering the screen is never a trap.
    fn restore_window(&mut self, ctx: &egui::Context) {
        if !self.fullscreen && !self.maximised {
            return;
        }
        self.fullscreen = false;
        self.maximised = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        // Leaving full screen on purpose gives back an ordinary window rather than a
        // frameless one floating in the middle of the desktop.
        if !self.fullscreen {
            self.maximised = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
    }

    /// Whether a point falls on the viewer's own controls — the action band, the strip
    /// of pictures above it, or the close button in the corner — rather than on the
    /// backdrop. Used to tell a click on "the grey" from a click on something.
    ///
    /// The whole bottom strip counts whether or not the bar happens to be visible: a
    /// click there is someone reaching for a control, and it should bring the bar back
    /// rather than resize the window.
    fn chrome_covers(&self, screen: Rect, at: Pos2) -> bool {
        let mut top = screen.bottom() - BAR_BOTTOM_GAP - BAR_HEIGHT;
        if self.show_strip && self.files.len() > 1 {
            top -= strip::STRIP_HEIGHT;
        }
        if at.y >= top {
            return true;
        }
        let size = 38.0;
        let corner = Rect::from_min_size(
            Pos2::new(screen.right() - size - 14.0, screen.top() + 14.0),
            Vec2::splat(size),
        );
        corner.contains(at)
    }

    /// One rule for the window's frame: **a photo covering the screen has no title bar;
    /// an ordinary window has one.**
    ///
    /// The state it reads is the window's own, asked of the system every frame, not what
    /// this program last asked for. Those two drift apart the moment the person uses
    /// Windows instead of the viewer — the maximise button, minimise and restore, a
    /// double click on the title bar, Win+Up, snapping to an edge. None of that goes
    /// through any code here, so a flag set when *we* changed the window is simply wrong
    /// afterwards, and the title bar stayed on a maximised photo.
    ///
    /// Observing instead of remembering also means the two fields below stay true, which
    /// is what `restore_window` and `toggle_fullscreen` work from.
    fn apply_window_frame(&mut self, ctx: &egui::Context) {
        let (minimized, maximized, fullscreen) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.minimized.unwrap_or(false),
                v.maximized.unwrap_or(self.maximised),
                v.fullscreen.unwrap_or(self.fullscreen),
            )
        });
        // Out of sight: whatever it looks like now will be settled on the way back.
        if minimized {
            return;
        }
        self.maximised = maximized;
        self.fullscreen = fullscreen;

        let wanted = match self.screen {
            Screen::Home => true,
            // A check wants a picture of the viewer, not of a title bar.
            Screen::Photo if self.screenshot.is_some() => false,
            Screen::Photo => !(fullscreen || maximized),
        };
        if self.decorated != wanted {
            self.decorated = wanted;
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(wanted));
        }
    }

    fn delete_current(&mut self, now: f64) {
        let Some(path) = self.current_path() else {
            self.confirm_delete = false;
            return;
        };
        match trash::delete(&path) {
            Ok(()) => {
                self.cache.remove(&path);
                self.files.retain(|p| p != &path);
                self.strip.clear();
                self.prepared = None;
                if self.files.is_empty() {
                    self.notice = Some(("No quedan fotos en la carpeta".into(), now));
                } else {
                    if self.index >= self.files.len() {
                        self.index = self.files.len() - 1;
                    }
                    self.reset_view();
                    self.request_neighbours();
                    self.notice = Some(("Enviada a la papelera".into(), now));
                }
            }
            Err(why) => self.notice = Some((format!("No se pudo borrar: {why}"), now)),
        }
        self.confirm_delete = false;
    }
}

// ---------------------------------------------------------------------------
// The floating bar
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Action {
    Prev,
    Next,
    ZoomOut,
    ZoomIn,
    ActualSize,
    RotateCcw,
    RotateCw,
    Delete,
    OpenWith,
    Settings,
    Fullscreen,
    Close,
    Separator,
}

impl Action {
    fn tooltip(self) -> &'static str {
        match self {
            Action::Prev => "Anterior  (←)",
            Action::Next => "Siguiente  (→)",
            Action::ZoomOut => "Alejar  (-)",
            Action::ZoomIn => "Acercar  (+)",
            Action::ActualSize => "Tamaño real / ajustar",
            Action::RotateCcw => "Girar a la izquierda",
            Action::RotateCw => "Girar a la derecha",
            Action::Delete => "Enviar a la papelera  (Supr)",
            Action::OpenWith => "Abrir con otro programa",
            Action::Fullscreen => "Pantalla completa  (F11)",
            Action::Settings => "Ajustes",
            Action::Close => "Cerrar  (Esc)",
            Action::Separator => "",
        }
    }

    fn slot_width(self) -> f32 {
        match self {
            Action::Separator => 14.0,
            _ => BAR_BUTTON,
        }
    }
}

fn draw_icon(painter: &egui::Painter, action: Action, rect: Rect, colour: Color32) {
    let c = rect.center();
    let r = rect.height() * 0.26;
    let stroke = Stroke::new(1.8, colour);
    match action {
        Action::Prev | Action::Next => {
            let dir = if action == Action::Prev { -1.0 } else { 1.0 };
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(c.x + dir * r * 0.85, c.y),
                    Pos2::new(c.x - dir * r * 0.6, c.y - r * 0.9),
                    Pos2::new(c.x - dir * r * 0.6, c.y + r * 0.9),
                ],
                colour,
                Stroke::NONE,
            ));
        }
        Action::ZoomOut | Action::ZoomIn => {
            let lens = c - Vec2::new(r * 0.15, r * 0.15);
            painter.circle_stroke(lens, r * 0.75, stroke);
            painter.line_segment(
                [
                    c + Vec2::new(r * 0.35, r * 0.35),
                    c + Vec2::new(r * 1.0, r * 1.0),
                ],
                stroke,
            );
            let k = r * 0.38;
            painter.line_segment([lens - Vec2::new(k, 0.0), lens + Vec2::new(k, 0.0)], stroke);
            if action == Action::ZoomIn {
                painter.line_segment([lens - Vec2::new(0.0, k), lens + Vec2::new(0.0, k)], stroke);
            }
        }
        Action::ActualSize => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                "1:1",
                FontId::proportional(rect.height() * 0.32),
                colour,
            );
        }
        Action::RotateCcw | Action::RotateCw => {
            let dir = if action == Action::RotateCw {
                1.0
            } else {
                -1.0
            };
            let mut pts = Vec::new();
            let steps = 20;
            for i in 0..=steps {
                let a = std::f32::consts::PI * 0.2
                    + std::f32::consts::PI * 1.4 * (i as f32 / steps as f32);
                pts.push(Pos2::new(c.x + dir * r * a.cos(), c.y - r * a.sin()));
            }
            painter.add(egui::Shape::line(pts.clone(), stroke));
            if let Some(tip) = pts.first().copied() {
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(tip.x + dir * r * 0.1, tip.y + r * 0.55),
                        Pos2::new(tip.x + dir * r * 0.55, tip.y - r * 0.15),
                        Pos2::new(tip.x - dir * r * 0.4, tip.y - r * 0.2),
                    ],
                    colour,
                    Stroke::NONE,
                ));
            }
        }
        Action::Delete => {
            let body =
                Rect::from_center_size(c + Vec2::new(0.0, r * 0.25), Vec2::new(r * 1.1, r * 1.3));
            painter.rect_stroke(body, 1.5, stroke, StrokeKind::Middle);
            painter.line_segment(
                [
                    Pos2::new(c.x - r * 0.85, c.y - r * 0.5),
                    Pos2::new(c.x + r * 0.85, c.y - r * 0.5),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x - r * 0.25, c.y - r * 0.85),
                    Pos2::new(c.x + r * 0.25, c.y - r * 0.85),
                ],
                stroke,
            );
        }
        Action::OpenWith => {
            // A window with one corner opened out: hand this photo to another program.
            let k = r * 0.8;
            let frame = Rect::from_center_size(c, Vec2::splat(k * 1.7));
            painter.rect_stroke(
                Rect::from_min_max(frame.min, frame.max - Vec2::splat(k * 0.5)),
                2.0,
                stroke,
                StrokeKind::Inside,
            );
            let tip = frame.max;
            painter.line_segment([Pos2::new(c.x + k * 0.05, c.y + k * 0.05), tip], stroke);
            painter.line_segment([tip, tip - Vec2::new(k * 0.75, 0.0)], stroke);
            painter.line_segment([tip, tip - Vec2::new(0.0, k * 0.75)], stroke);
        }
        Action::Fullscreen => {
            let k = r * 0.9;
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner = Pos2::new(c.x + sx * k, c.y + sy * k);
                painter.line_segment([corner, corner - Vec2::new(sx * k * 0.55, 0.0)], stroke);
                painter.line_segment([corner, corner - Vec2::new(0.0, sy * k * 0.55)], stroke);
            }
        }
        Action::Settings => {
            painter.circle_stroke(c, r * 0.45, stroke);
            for i in 0..8 {
                let a = std::f32::consts::TAU * (i as f32 / 8.0);
                let (sin, cos) = a.sin_cos();
                painter.line_segment(
                    [
                        Pos2::new(c.x + cos * r * 0.62, c.y + sin * r * 0.62),
                        Pos2::new(c.x + cos * r * 0.95, c.y + sin * r * 0.95),
                    ],
                    stroke,
                );
            }
        }
        Action::Close => {
            let k = r * 0.7;
            painter.line_segment([c - Vec2::new(k, k), c + Vec2::new(k, k)], stroke);
            painter.line_segment([c - Vec2::new(k, -k), c + Vec2::new(k, -k)], stroke);
        }
        Action::Separator => {
            painter.line_segment(
                [
                    Pos2::new(c.x, rect.top() + rect.height() * 0.28),
                    Pos2::new(c.x, rect.bottom() - rect.height() * 0.28),
                ],
                Stroke::new(1.0, colour.gamma_multiply(0.35)),
            );
        }
    }
}

// ---------------------------------------------------------------------------

/// Wheel movement in notches, whatever unit the system reports.
fn wheel_notches(input: &egui::InputState) -> f32 {
    let mut notches = 0.0;
    for event in &input.raw.events {
        if let egui::Event::MouseWheel { unit, delta, .. } = event {
            notches += match unit {
                egui::MouseWheelUnit::Line => delta.y,
                egui::MouseWheelUnit::Point => delta.y / 50.0,
                egui::MouseWheelUnit::Page => delta.y * 3.0,
            };
        }
    }
    notches
}

// ---------------------------------------------------------------------------

impl eframe::App for Viewer {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.settings.transparent_background {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            [0.03, 0.03, 0.03, 1.0]
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frames += 1;
        self.pump_loader();

        self.apply_window_frame(&ctx);

        let now = ctx.input(|i| i.time);
        let screen = ui.max_rect();
        // The photo lives above the bar, not behind it. Measured on the original: the
        // photo is centred at y=502 of a 1043-tall work area whose band starts at 988,
        // so the picture never runs under the controls. The margin is approximate — one
        // screenshot is not enough to pin it down — but the reserved band is not.
        let reserved = BAR_BOTTOM_GAP
            + BAR_HEIGHT
            + if self.show_strip && self.files.len() > 1 {
                strip::STRIP_HEIGHT
            } else {
                0.0
            };
        let stage = Rect::from_min_max(
            screen.min + Vec2::splat(PHOTO_MARGIN),
            Pos2::new(
                screen.right() - PHOTO_MARGIN,
                screen.bottom() - reserved - PHOTO_MARGIN,
            ),
        );
        let view = stage.size();
        let shooting = self.screenshot.is_some();

        // Paint again next frame only while something is actually moving: a zoom
        // animation, the bar fading, a photo still decoding, or a check waiting for its
        // picture. Asking unconditionally pinned a core and the graphics card for as
        // long as the window stayed open, even sitting idle on one photo.
        let bar_settling = self.settings.auto_hide_actionbar
            && now - self.last_move_time < BAR_HIDE_DELAY + BAR_FADE;
        // The name goes up whenever the photo under it is a different one.
        let showing = self.current_path();
        if showing != self.named {
            self.named = showing;
            self.name_at = now;
        }
        let name_age = now - self.name_at;
        let naming = self.named.is_some() && name_age < NAME_SHOW + NAME_FADE;

        if naming || screen != self.painted {
            self.painted = screen;
            ctx.request_repaint();
        }

        if shooting
            || self.anim.is_some()
            || !self.pending.is_empty()
            || bar_settling
            || (self.show_strip && self.strip.waiting())
        {
            ctx.request_repaint();
        }

        // ---- the picture the checks ask for, on either screen -------------
        if let Some(target) = self.screenshot.clone() {
            if self.shot_done.load(Ordering::SeqCst) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if self.frames >= 120 && !self.shot_requested {
                self.shot_requested = true;
                let done = self.shot_done.clone();
                ctx.request_screenshot(move |image| {
                    if let Some(dir) = target.parent() {
                        let _ = std::fs::create_dir_all(dir);
                    }
                    let mut bytes = Vec::with_capacity(image.width() * image.height() * 4);
                    for px in image.pixels() {
                        let [r, g, b, a] = px.to_srgba_unmultiplied();
                        bytes.extend_from_slice(&[r, g, b, a]);
                    }
                    if let Some(buffer) = image::RgbaImage::from_raw(
                        image.width() as u32,
                        image.height() as u32,
                        bytes,
                    ) {
                        let _ = buffer.save(&target);
                    }
                    done.store(true, Ordering::SeqCst);
                });
            }
        }

        // The launcher is a different screen with its own input; nothing below applies
        // to it, so it is drawn and the frame ends here.
        if self.screen == Screen::Home {
            self.draw_home(ui, &ctx);
            return;
        }

        let pointer = ctx.input(|i| i.pointer.hover_pos());
        if let Some(p) = pointer {
            if self
                .last_pointer
                .map(|q| (q - p).length() > 1.0)
                .unwrap_or(true)
            {
                self.last_move_time = now;
            }
            self.last_pointer = Some(p);
        }
        if self.frames < 3 {
            self.last_move_time = now;
        }

        let photo = self.current_photo();

        // ---- keys and wheel ----------------------------------------------
        //
        // Input is read whether or not a photo is on screen. A file that is still
        // decoding, or one that cannot be decoded at all, must not take the arrow keys
        // away: being stuck on a corrupt JPEG with no way to step past it is worse than
        // the error itself. Only zooming needs a photo, because it needs its size.
        if !shooting {
            let (left, right, escape, enter, f11, zoom_in, zoom_out, del, notches, ctrl) = ctx
                .input(|i| {
                    (
                        i.key_pressed(egui::Key::ArrowLeft),
                        i.key_pressed(egui::Key::ArrowRight),
                        i.key_pressed(egui::Key::Escape),
                        i.key_pressed(egui::Key::Enter),
                        i.key_pressed(egui::Key::F11),
                        // Up and + do the same thing, as do Down and -: the arrows are
                        // where the hand already is after walking the folder sideways.
                        i.key_pressed(egui::Key::ArrowUp)
                            || i.key_pressed(egui::Key::Plus)
                            || i.key_pressed(egui::Key::Equals),
                        i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::Minus),
                        i.key_pressed(egui::Key::Delete),
                        wheel_notches(i),
                        i.modifiers.ctrl,
                    )
                });

            if self.open_with.is_some() {
                // The menu takes the keyboard while it is up. Without this, Esc closed
                // the whole program instead of the menu, and the arrow keys moved to
                // another photo while the rows still listed programs looked up for the
                // one before it — clicking one then handed over the wrong file.
                if escape {
                    self.open_with = None;
                }
            } else if self.confirm_delete {
                // Only Enter agrees. F11 is the fullscreen key everywhere else in the
                // program, and must not double as "yes, throw the photo away".
                if enter {
                    self.delete_current(now);
                } else if escape {
                    self.confirm_delete = false;
                }
            } else {
                if left {
                    self.go(-1);
                }
                if right {
                    self.go(1);
                }
                if escape {
                    self.close_or_go_back(&ctx);
                }
                if enter || f11 {
                    self.toggle_fullscreen(&ctx);
                }
                if del && !self.files.is_empty() {
                    self.confirm_delete = true;
                }

                if let Some(photo) = photo.clone() {
                    if zoom_in {
                        self.zoom_by(1.0, &photo, stage, None, now);
                    }
                    if zoom_out {
                        self.zoom_by(-1.0, &photo, stage, None, now);
                    }
                }

                // One setting, two meanings, and Ctrl always means the other one
                // ("Zoom with mousewheel (hold Ctrl to navigate)").
                if notches.abs() > 0.0 {
                    let zooming = self.settings.mouse_wheel_zoom != ctrl;
                    match (zooming, photo.clone()) {
                        (true, Some(photo)) => self.zoom_by(notches, &photo, stage, pointer, now),
                        // Nothing to zoom yet: the wheel still walks the folder, which is
                        // the only thing that can get the person off an unreadable file.
                        _ => {
                            self.wheel_accum += notches;
                            while self.wheel_accum >= 1.0 {
                                self.wheel_accum -= 1.0;
                                self.go(-1);
                            }
                            while self.wheel_accum <= -1.0 {
                                self.wheel_accum += 1.0;
                                self.go(1);
                            }
                        }
                    }
                    self.last_move_time = now;
                }
            }
        }

        // ---- the dark sheet, the photo, the bar --------------------------
        {
            {
                let painter = ui.painter().clone();
                let backdrop = if self.settings.transparent_background {
                    Color32::from_black_alpha(self.settings.backdrop_alpha())
                } else {
                    Color32::from_rgb(8, 8, 8)
                };
                painter.rect_filled(screen, 0.0, backdrop);

                let mut zoom_percent = 100.0_f32;

                if let Some(photo) = photo.clone() {
                    let target = self.target_scale(&photo, view);
                    if let Some(anim) = &mut self.anim {
                        anim.to = target;
                        let t =
                            ((now - anim.start) / anim.seconds.max(0.0001)).clamp(0.0, 1.0) as f32;
                        let eased = 1.0 - (1.0 - t).powi(3); // settles, like the original's zoom
                        self.shown_scale = anim.from + (anim.to - anim.from) * eased;
                        if now - anim.start >= anim.seconds {
                            self.shown_scale = anim.to;
                            self.anim = None;
                        }
                    } else {
                        self.shown_scale = target;
                    }
                    zoom_percent = self.shown_scale * 100.0; // data 0x735868

                    let (rw, rh) = self.rotated_size(&photo);
                    let drawn = Vec2::new(rw * self.shown_scale, rh * self.shown_scale);

                    // Drag to move a photo that is bigger than the window.
                    let drag = ui.interact(
                        screen,
                        egui::Id::unique("lumen-canvas"),
                        Sense::click_and_drag(),
                    );
                    // A panel over the photo takes the canvas with it: dragging behind
                    // the settings panel used to pan the photo nobody could see.
                    let modal_open =
                        self.confirm_delete || self.show_settings || self.open_with.is_some();
                    if drag.dragged() && !modal_open {
                        self.pan += drag.drag_delta();
                        self.last_move_time = now;
                    }
                    if drag.double_clicked() && !modal_open {
                        self.toggle_actual_size(now);
                    }
                    // A click brings the bar back, so reaching for a control that has
                    // hidden itself always works whether or not the pointer moved first.
                    // A click on the empty space *beside* the photo also puts the window
                    // back the way it was, which is the quick way out of a photo that
                    // covers the screen.
                    if drag.clicked() && !modal_open {
                        self.last_move_time = now;
                        // "The grey" means the empty space around the photo, and nothing
                        // else. The canvas spans the whole window, so without taking the
                        // controls out the rule undid itself: clicking low down to wake
                        // the hidden bar counted as grey and un-maximised the window
                        // instead of just showing the bar.
                        let photo_rect = Rect::from_center_size(stage.center() + self.pan, drawn);
                        let on_the_grey = drag.interact_pointer_pos().is_some_and(|p| {
                            !photo_rect.contains(p) && !self.chrome_covers(screen, p)
                        });
                        if on_the_grey {
                            self.restore_window(&ctx);
                        }
                    }
                    // The photo can always be dragged, zoomed in or not: when it already
                    // fits, it may still be moved by up to half the stage, so it never
                    // goes so far that there is nothing left to grab.
                    let free = view * 0.5;
                    let slack = Vec2::new(
                        ((drawn.x - view.x) * 0.5).max(free.x),
                        ((drawn.y - view.y) * 0.5).max(free.y),
                    );
                    self.pan = Vec2::new(
                        self.pan.x.clamp(-slack.x, slack.x),
                        self.pan.y.clamp(-slack.y, slack.y),
                    );
                    // Only over the photo: the band, the strip and the corner button are
                    // not things you drag.
                    let over_photo = drag
                        .hover_pos()
                        .map(|p| {
                            Rect::from_center_size(stage.center() + self.pan, drawn).contains(p)
                        })
                        .unwrap_or(false);
                    if over_photo {
                        ui.ctx().set_cursor_icon(if drag.dragged() {
                            egui::CursorIcon::Grabbing
                        } else {
                            egui::CursorIcon::Grab
                        });
                    }

                    // The texture is built for the size the photo is painted at; the photo
                    // itself sits in the middle of the view (centre 0.5, data 0x6e34d8).
                    let unrotated_width = if self.rotation.rem_euclid(2) == 1 {
                        drawn.y
                    } else {
                        drawn.x
                    };
                    self.ensure_texture(ui.ctx(), &photo, unrotated_width);

                    if let Some(prepared) = &self.prepared {
                        let centre = stage.center() + self.pan;
                        let half = drawn * 0.5;
                        let corners = [
                            Vec2::new(-half.x, -half.y),
                            Vec2::new(half.x, -half.y),
                            Vec2::new(half.x, half.y),
                            Vec2::new(-half.x, half.y),
                        ];
                        let uvs = [
                            Pos2::new(0.0, 0.0),
                            Pos2::new(1.0, 0.0),
                            Pos2::new(1.0, 1.0),
                            Pos2::new(0.0, 1.0),
                        ];
                        // Quarter turns are drawn by turning the four corners, so the
                        // pixels are never resampled a second time.
                        let turn = self.rotation.rem_euclid(4) as usize;
                        let mut mesh = egui::Mesh::with_texture(prepared.tex.id());
                        for i in 0..4 {
                            mesh.vertices.push(egui::epaint::Vertex {
                                pos: centre + corners[i],
                                uv: uvs[(i + 4 - turn) % 4],
                                color: Color32::WHITE,
                            });
                        }
                        mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
                        painter.add(egui::Shape::mesh(mesh));
                    }
                } else if let Some(path) = self.current_path() {
                    let message = match self.errors.get(&path) {
                        Some(why) => format!("No se pudo abrir esta foto\n{why}"),
                        None => "Cargando…".to_string(),
                    };
                    painter.text(
                        screen.center(),
                        Align2::CENTER_CENTER,
                        message,
                        FontId::proportional(18.0),
                        Color32::from_white_alpha(180),
                    );
                } else {
                    painter.text(
                        screen.center(),
                        Align2::CENTER_CENTER,
                        "Abre una foto desde el Explorador",
                        FontId::proportional(20.0),
                        Color32::from_white_alpha(170),
                    );
                }

                // The name used to sit up here for as long as the photo was open. It
                // now appears over the controls for a moment when the photo changes
                // (see `naming` below), so there is nothing permanent on the picture.

                // ---- the floating bar that hides itself ------------------
                let near_bottom = pointer
                    .map(|p| p.y > screen.bottom() - BAR_WAKE_ZONE)
                    .unwrap_or(false);
                let idle = now - self.last_move_time;
                let awake = !self.settings.auto_hide_actionbar
                    || shooting
                    || self.confirm_delete
                    || self.show_settings
                    || self.open_with.is_some()
                    || near_bottom
                    || idle < BAR_HIDE_DELAY; // data 0x735918
                let fade = if awake {
                    1.0
                } else {
                    1.0 - ((idle - BAR_HIDE_DELAY) / BAR_FADE).clamp(0.0, 1.0) // data 0x735c38
                } as f32;

                // A way out in the corner where every window keeps one. It comes and
                // goes with the bar, and like the bar it is only clickable once it is
                // properly visible.
                if fade > 0.01 {
                    let size = 38.0;
                    let corner = Rect::from_min_size(
                        Pos2::new(screen.right() - size - 14.0, screen.top() + 14.0),
                        Vec2::splat(size),
                    );
                    let hot = fade > 0.9
                        && !self.confirm_delete
                        && !self.show_settings
                        && self.open_with.is_none();
                    let response = hot.then(|| {
                        ui.interact(
                            corner,
                            egui::Id::unique("lumen-corner-close"),
                            Sense::click(),
                        )
                    });
                    let hovered = response.as_ref().is_some_and(|r| r.hovered());
                    painter.circle_filled(
                        corner.center(),
                        size * 0.5,
                        if hovered {
                            Color32::from_rgba_unmultiplied(190, 40, 40, (230.0 * fade) as u8)
                        } else {
                            Color32::from_black_alpha((110.0 * fade) as u8)
                        },
                    );
                    draw_icon(
                        &painter,
                        Action::Close,
                        corner,
                        Color32::from_white_alpha((235.0 * fade) as u8),
                    );
                    if response.is_some_and(|r| r.clicked()) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }

                if fade > 0.01 {
                    // The strip sits directly on top of the band and comes and goes with
                    // it, so the photo is never permanently sharing the window.
                    if self.show_strip && self.files.len() > 1 {
                        let band_top = screen.bottom() - BAR_BOTTOM_GAP - BAR_HEIGHT;
                        let area = Rect::from_min_max(
                            Pos2::new(screen.left(), band_top - strip::STRIP_HEIGHT),
                            Pos2::new(screen.right(), band_top),
                        );
                        let files = std::mem::take(&mut self.files);
                        let picked = self.strip.draw(
                            ui,
                            &ctx,
                            area,
                            &files,
                            self.index,
                            fade,
                            fade > 0.9 && !self.confirm_delete,
                        );
                        self.files = files;
                        if let Some(i) = picked {
                            let delta = i as i32 - self.index as i32;
                            if delta != 0 {
                                self.go(delta);
                            }
                            self.last_move_time = now;
                        }
                    }
                    self.draw_bar(ui, screen, fade, zoom_percent, photo.clone(), stage, now);
                }

                // The file's name, over the controls, for a moment after it changes.
                // It sits above the strip when there is one, so it never lands on the
                // thumbnails, and it comes up whether or not the bar is awake: the point
                // is to say what you are looking at the instant it changes.
                if naming && let Some(path) = self.named.clone() {
                    let settle =
                        ((NAME_SHOW + NAME_FADE - name_age) / NAME_FADE).clamp(0.0, 1.0) as f32;
                    let mut baseline = screen.bottom() - BAR_BOTTOM_GAP - BAR_HEIGHT - 14.0;
                    if self.show_strip && self.files.len() > 1 {
                        baseline -= strip::STRIP_HEIGHT;
                    }
                    let label = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let at = Pos2::new(screen.center().x, baseline);
                    let font = FontId::proportional(16.0);
                    // The photo fills the stage, so this always lands on it. A dark
                    // pill behind the text keeps it readable over a pale picture and
                    // makes it read as a deliberate label rather than an accident.
                    let galley =
                        painter.layout_no_wrap(label.clone(), font.clone(), Color32::WHITE);
                    let pill = Rect::from_center_size(
                        Pos2::new(at.x, at.y - galley.size().y * 0.5),
                        galley.size() + Vec2::new(22.0, 10.0),
                    );
                    painter.rect_filled(
                        pill,
                        pill.height() * 0.5,
                        Color32::from_black_alpha((165.0 * settle) as u8),
                    );
                    painter.text(
                        at,
                        Align2::CENTER_BOTTOM,
                        &label,
                        font,
                        Color32::from_white_alpha((240.0 * settle) as u8),
                    );
                }

                if self.show_settings {
                    self.draw_settings(ui, screen);
                }

                if self.open_with.is_some() {
                    self.draw_open_with(ui, screen, now);
                }

                if self.confirm_delete {
                    self.draw_confirm(ui, screen, now);
                }

                if let Some((text, when)) = self.notice.clone() {
                    if now - when < 2.5 {
                        let alpha = (1.0 - (now - when) / 2.5).clamp(0.0, 1.0) as f32;
                        painter.text(
                            screen.center_bottom() - Vec2::new(0.0, BAR_HEIGHT + 64.0),
                            Align2::CENTER_BOTTOM,
                            text,
                            FontId::proportional(15.0),
                            Color32::WHITE.gamma_multiply(alpha),
                        );
                    } else {
                        self.notice = None;
                    }
                }
            }
        }
    }
}

impl Viewer {
    /// The launcher, and what it asks for.
    fn draw_home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.show_settings {
            let screen = ui.max_rect();
            self.draw_settings(ui, screen);
            return;
        }
        match self.home.draw(ui, ctx) {
            Some(home::HomeAction::OpenPhoto(path)) => self.open_from_home(&path, ctx),
            Some(home::HomeAction::ShowLoose(photo)) => self.show_loose(*photo, ctx),
            Some(home::HomeAction::OpenSettings) => self.show_settings = true,
            Some(home::HomeAction::Quit) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            None => {}
        }
    }

    /// Hand a photo picked in the launcher to the viewer proper.
    ///
    /// Whether a window can be see-through is settled when it is created, so a photo
    /// opened this way sits on an opaque window rather than over the desktop. The rest
    /// of the feel — no frame, full screen, the bar — is applied here.
    fn open_from_home(&mut self, path: &std::path::Path, ctx: &egui::Context) {
        let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        self.files = loader::folder_list(&canonical);
        self.index = self.files.iter().position(|p| p == &canonical).unwrap_or(0);
        self.stand_in = None;
        self.strip.clear();
        self.enter_photo_screen(ctx);
        self.request_neighbours();
        if self.settings.fullscreen_startup {
            self.fullscreen = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
    }

    /// Everything about *how the current photo is being looked at*: the turns, the zoom,
    /// the animation, where it has been dragged to and the texture built for it. These
    /// six belong to the photo, not to the window, so every way of arriving at a new one
    /// clears them together — a new field added here cannot be forgotten by one caller.
    fn reset_view(&mut self) {
        self.rotation = 0;
        self.mode = Mode::Fit;
        self.pan = Vec2::ZERO;
        self.anim = None;
        self.prepared = None;
    }

    /// Move to the photo screen, however the photo was chosen.
    fn enter_photo_screen(&mut self, ctx: &egui::Context) {
        self.reset_view();
        self.confirm_delete = false;
        self.screen = Screen::Photo;
        // The frame itself is settled by `apply_window_frame`, from the state.
        let _ = ctx;
    }

    /// What Esc does: shut the settings panel, else go back to the launcher this window
    /// started at, else close. One place, so every caller agrees.
    fn close_or_go_back(&mut self, ctx: &egui::Context) {
        if self.show_settings {
            self.show_settings = false;
        } else if self.root == Screen::Home {
            self.back_to_home(ctx);
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Show pixels that have no file behind them, as a pasted screenshot does.
    /// There is no folder to walk and nothing to send to the bin.
    fn show_loose(&mut self, photo: Photo, ctx: &egui::Context) {
        self.files.clear();
        self.stand_in = Some(Arc::new(photo));
        self.enter_photo_screen(ctx);
    }

    /// Back from a photo to the launcher it was opened from.
    fn back_to_home(&mut self, ctx: &egui::Context) {
        self.screen = Screen::Home;
        self.files.clear();
        self.stand_in = None;
        self.reset_view();
        self.show_settings = false;
        self.fullscreen = false;
        self.maximised = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_bar(
        &mut self,
        ui: &mut egui::Ui,
        screen: Rect,
        fade: f32,
        zoom_percent: f32,
        photo: Option<Arc<Photo>>,
        stage: Rect,
        now: f64,
    ) {
        // Navigation, then zoom, then rotate, then delete / fullscreen / close — the same
        // set of widgets the original wires up in 0x424c20, without its product buttons.
        let actions = [
            Action::Prev,
            Action::Next,
            Action::Separator,
            Action::ZoomOut,
            Action::ZoomIn,
            Action::ActualSize,
            Action::Separator,
            Action::RotateCcw,
            Action::RotateCw,
            Action::Separator,
            Action::Delete,
            Action::OpenWith,
            Action::Settings,
            Action::Fullscreen,
            Action::Close,
        ];
        let label_width = 58.0;
        let width: f32 = actions.iter().map(|a| a.slot_width()).sum::<f32>() + label_width + 24.0;

        // A band right across the window, as the original draws it — not a pill floating
        // in the middle. The controls sit centred inside it.
        let band = Rect::from_min_max(
            Pos2::new(screen.left(), screen.bottom() - BAR_BOTTOM_GAP - BAR_HEIGHT),
            Pos2::new(screen.right(), screen.bottom() - BAR_BOTTOM_GAP),
        );
        let bar = Rect::from_center_size(
            Pos2::new(screen.center().x, band.center().y),
            Vec2::new(width, BAR_HEIGHT),
        );
        let painter = ui.painter().clone();
        painter.rect_filled(
            band,
            0.0,
            Color32::from_black_alpha((BAR_ALPHA as f32 * fade) as u8),
        );

        let ink = Color32::from_white_alpha((228.0 * fade) as u8);
        let zoom_label = format!("{}%", zoom_percent.round() as i64);
        let mut x = bar.left() + 12.0;

        // A button nobody can see must not be clickable. While the bar fades out it is
        // still painted, and its slots used to stay live the whole way down: a click in
        // what looked like empty darkness landed on whichever button was underneath —
        // Cerrar and Pantalla completa sit together at the right-hand end, and the
        // wastebasket is only two along.
        let interactive = fade > 0.9;

        for (i, action) in actions.iter().copied().enumerate() {
            let slot = Rect::from_min_size(
                Pos2::new(x, bar.top()),
                Vec2::new(action.slot_width(), BAR_HEIGHT),
            );
            x += action.slot_width();

            if action == Action::Separator {
                draw_icon(&painter, action, slot, ink);
                continue;
            }

            // The original outlines each control with a thin rounded box rather than
            // leaving the glyph floating on the band.
            let key = slot.shrink2(Vec2::new(3.0, 6.0));
            let outline = Stroke::new(1.0, Color32::from_white_alpha((70.0 * fade) as u8));

            // No `continue` here: the tail of this loop also places the zoom reading and
            // advances `x` past it, so skipping it slid every control after ZoomIn 58 px
            // sideways for as long as the bar was fading.
            let response = interactive
                .then(|| ui.interact(slot, egui::Id::unique(("lumen-bar", i)), Sense::click()));
            if response.as_ref().is_some_and(|r| r.hovered()) {
                painter.rect_filled(key, 4.0, Color32::from_white_alpha((34.0 * fade) as u8));
            }
            painter.rect_stroke(key, 4.0, outline, StrokeKind::Inside);
            match self.icons.get(ui.ctx(), action) {
                Some(texture) => {
                    painter.image(
                        texture.id(),
                        Rect::from_center_size(slot.center(), Vec2::splat(21.0)),
                        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                        ink,
                    );
                }
                // No picture for this one: the separators, and anything added later.
                None => draw_icon(&painter, action, slot, ink),
            }
            if response.as_ref().is_some_and(|r| r.hovered()) && fade > 0.9 {
                painter.text(
                    Pos2::new(slot.center().x, bar.top() - 10.0),
                    Align2::CENTER_BOTTOM,
                    action.tooltip(),
                    FontId::proportional(12.0),
                    Color32::from_white_alpha(205),
                );
            }
            // While the delete confirmation is up, the bar is dimmed but its buttons
            // stayed clickable underneath: one click on Next moved the photo and the
            // pending confirmation then pointed at a different file.
            if response.as_ref().is_some_and(|r| r.clicked()) && !self.confirm_delete {
                self.last_move_time = now;
                match action {
                    Action::Prev => self.go(-1),
                    Action::Next => self.go(1),
                    Action::ZoomOut => {
                        if let Some(p) = &photo {
                            self.zoom_by(-1.0, p, stage, None, now);
                        }
                    }
                    Action::ZoomIn => {
                        if let Some(p) = &photo {
                            self.zoom_by(1.0, p, stage, None, now);
                        }
                    }
                    Action::ActualSize => self.toggle_actual_size(now),
                    Action::RotateCcw => {
                        self.rotation -= 1;
                        self.pan = Vec2::ZERO;
                    }
                    Action::RotateCw => {
                        self.rotation += 1;
                        self.pan = Vec2::ZERO;
                    }
                    Action::Delete => {
                        if !self.files.is_empty() {
                            self.confirm_delete = true;
                        }
                    }
                    Action::OpenWith => self.toggle_open_with(),
                    Action::Settings => self.show_settings = !self.show_settings,
                    Action::Fullscreen => self.toggle_fullscreen(ui.ctx()),
                    Action::Close => {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Action::Separator => {}
                }
            }

            // The zoom reading sits right after the two magnifiers, as in the original bar.
            if action == Action::ZoomIn {
                let slot = Rect::from_min_size(
                    Pos2::new(x, bar.top()),
                    Vec2::new(label_width, BAR_HEIGHT),
                );
                painter.text(
                    slot.center(),
                    Align2::CENTER_CENTER,
                    &zoom_label,
                    FontId::proportional(14.0),
                    ink,
                );
                x += label_width;
            }
        }
    }

    /// The choices the original kept, in a small panel instead of a dialog box.
    /// Open or close the "open with" menu. The list is worked out here, once, because
    /// it means reading the registry: not something to do on every frame.
    fn toggle_open_with(&mut self) {
        if self.open_with.is_some() {
            self.open_with = None;
            return;
        }
        let Some(path) = self.current_path() else {
            self.open_with = None;
            return;
        };
        self.open_with = Some(openwith::suggestions(&path));
    }

    /// The menu: the programs this computer has for this kind of file, and Windows'
    /// own picker at the end for anything else.
    fn draw_open_with(&mut self, ui: &mut egui::Ui, screen: Rect, now: f64) {
        let Some(apps) = self.open_with.take() else {
            return;
        };
        let Some(path) = self.current_path() else {
            return;
        };

        // The "Elegir otro programa…" row always, plus either the programs found or the
        // one line saying there are none: with an empty list the panel used to be sized
        // for one row and drew two, leaving the last one outside its own background.
        let rows = apps.len().max(1) + 1;
        let row_height = 36.0;
        let panel = Rect::from_center_size(
            screen.center(),
            Vec2::new(460.0, 78.0 + rows as f32 * row_height),
        );
        let painter = ui.painter().clone();
        painter.rect_filled(screen, 0.0, Color32::from_black_alpha(120));
        painter.rect_filled(panel, 10.0, Color32::from_rgb(26, 26, 28));
        painter.rect_stroke(
            panel,
            10.0,
            Stroke::new(1.0, Color32::from_white_alpha(44)),
            StrokeKind::Inside,
        );
        painter.text(
            panel.center_top() + Vec2::new(0.0, 22.0),
            Align2::CENTER_TOP,
            "Abrir con",
            FontId::proportional(18.0),
            Color32::WHITE,
        );

        // One row of the menu. A plain function rather than a closure, so it does not
        // hold a borrow on `y` for the whole block.
        #[allow(clippy::too_many_arguments)]
        fn row_at(
            ui: &mut egui::Ui,
            painter: &egui::Painter,
            panel: Rect,
            y: &mut f32,
            height: f32,
            label: &str,
            key: usize,
            dim: bool,
        ) -> bool {
            let row = Rect::from_min_size(
                Pos2::new(panel.left() + 18.0, *y),
                Vec2::new(panel.width() - 36.0, height),
            );
            *y += height;
            let response = ui.interact(row, egui::Id::unique(("lumen-open", key)), Sense::click());
            if response.hovered() {
                painter.rect_filled(row, 6.0, Color32::from_white_alpha(20));
            }
            painter.text(
                Pos2::new(row.left() + 14.0, row.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(14.0),
                if dim {
                    Color32::from_white_alpha(150)
                } else {
                    Color32::from_white_alpha(225)
                },
            );
            response.clicked()
        }

        let mut keep_open = true;
        let mut y = panel.top() + 58.0;

        if apps.is_empty() {
            painter.text(
                Pos2::new(panel.left() + 32.0, y + row_height * 0.5),
                Align2::LEFT_CENTER,
                "Windows no tiene otro programa anotado para este tipo.",
                FontId::proportional(13.0),
                Color32::from_white_alpha(140),
            );
            y += row_height;
        }

        for (i, app) in apps.iter().enumerate() {
            if row_at(ui, &painter, panel, &mut y, row_height, &app.name, i, false) {
                match openwith::open_with(app, &path) {
                    Ok(()) => keep_open = false,
                    Err(why) => {
                        self.notice = Some((why, now));
                        keep_open = false;
                    }
                }
            }
        }

        if row_at(
            ui,
            &painter,
            panel,
            &mut y,
            row_height,
            "Elegir otro programa…",
            usize::MAX,
            true,
        ) {
            if let Err(why) = openwith::choose_other(&path) {
                self.notice = Some((why, now));
            }
            keep_open = false;
        }

        if keep_open {
            self.open_with = Some(apps);
        }
    }

    fn draw_settings(&mut self, ui: &mut egui::Ui, screen: Rect) {
        let painter = ui.painter().clone();
        let panel = Rect::from_center_size(screen.center(), Vec2::new(500.0, 250.0));
        painter.rect_filled(panel, 10.0, Color32::from_rgb(26, 26, 28));
        painter.rect_stroke(
            panel,
            10.0,
            Stroke::new(1.0, Color32::from_white_alpha(44)),
            StrokeKind::Inside,
        );
        painter.text(
            panel.center_top() + Vec2::new(0.0, 22.0),
            Align2::CENTER_TOP,
            "Ajustes",
            FontId::proportional(18.0),
            Color32::WHITE,
        );

        let rows: [(&str, bool, &str); 4] = [
            (
                "Zoom con la rueda (con Ctrl, pasa de foto)",
                self.settings.mouse_wheel_zoom,
                "wheel",
            ),
            (
                "Ocultar sola la barra de acciones",
                self.settings.auto_hide_actionbar,
                "autohide",
            ),
            (
                "Fondo translucido  (al reiniciar)",
                self.settings.transparent_background,
                "transparent",
            ),
            (
                "Abrir en pantalla completa  (al reiniciar)",
                self.settings.fullscreen_startup,
                "startup",
            ),
        ];

        let mut y = panel.top() + 62.0;
        for (label, value, key) in rows {
            let row = Rect::from_min_size(
                Pos2::new(panel.left() + 22.0, y),
                Vec2::new(panel.width() - 44.0, 34.0),
            );
            let response = ui.interact(row, egui::Id::unique(("lumen-set", key)), Sense::click());
            if response.hovered() {
                painter.rect_filled(row, 6.0, Color32::from_white_alpha(18));
            }
            let box_rect = Rect::from_center_size(
                Pos2::new(row.left() + 14.0, row.center().y),
                Vec2::splat(16.0),
            );
            painter.rect_stroke(
                box_rect,
                3.0,
                Stroke::new(1.4, Color32::from_white_alpha(170)),
                StrokeKind::Inside,
            );
            if value {
                let tick = Stroke::new(2.0, Color32::WHITE);
                let low = box_rect.center_bottom() + Vec2::new(-1.0, -4.0);
                painter.line_segment([box_rect.left_center() + Vec2::new(3.0, 1.0), low], tick);
                painter.line_segment([low, box_rect.right_top() + Vec2::new(-3.0, 4.0)], tick);
            }
            painter.text(
                Pos2::new(row.left() + 34.0, row.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(14.0),
                Color32::from_white_alpha(225),
            );
            if response.clicked() {
                match key {
                    "wheel" => self.settings.mouse_wheel_zoom = !self.settings.mouse_wheel_zoom,
                    "autohide" => {
                        self.settings.auto_hide_actionbar = !self.settings.auto_hide_actionbar;
                    }
                    "transparent" => {
                        self.settings.transparent_background =
                            !self.settings.transparent_background;
                    }
                    _ => self.settings.fullscreen_startup = !self.settings.fullscreen_startup,
                }
                self.settings.save();
            }
            y += 38.0;
        }

        let close = Rect::from_center_size(
            panel.center_bottom() + Vec2::new(0.0, -26.0),
            Vec2::new(130.0, 30.0),
        );
        let response = ui.interact(close, egui::Id::unique("lumen-set-close"), Sense::click());
        painter.rect_filled(
            close,
            6.0,
            Color32::from_white_alpha(if response.hovered() { 66 } else { 40 }),
        );
        painter.text(
            close.center(),
            Align2::CENTER_CENTER,
            "Listo",
            FontId::proportional(14.0),
            Color32::WHITE,
        );
        if response.clicked() {
            self.show_settings = false;
        }
    }

    fn draw_confirm(&mut self, ui: &mut egui::Ui, screen: Rect, now: f64) {
        let painter = ui.painter().clone();
        painter.rect_filled(screen, 0.0, Color32::from_black_alpha(120));
        let box_rect = Rect::from_center_size(screen.center(), Vec2::new(420.0, 170.0));
        painter.rect_filled(box_rect, 10.0, Color32::from_rgb(28, 28, 30));
        painter.rect_stroke(
            box_rect,
            10.0,
            Stroke::new(1.0, Color32::from_white_alpha(44)),
            StrokeKind::Inside,
        );
        let name = self
            .current_path()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "esta foto".to_string());
        painter.text(
            box_rect.center_top() + Vec2::new(0.0, 28.0),
            Align2::CENTER_TOP,
            "¿Enviar a la papelera?",
            FontId::proportional(18.0),
            Color32::WHITE,
        );
        painter.text(
            box_rect.center_top() + Vec2::new(0.0, 58.0),
            Align2::CENTER_TOP,
            name,
            FontId::proportional(13.0),
            Color32::from_white_alpha(170),
        );

        let button_size = Vec2::new(130.0, 34.0);
        for (dx, text, is_yes) in [(-72.0, "Sí, borrar", true), (72.0, "Cancelar", false)] {
            let rect = Rect::from_center_size(
                box_rect.center_bottom() + Vec2::new(dx, -34.0),
                button_size,
            );
            let response = ui.interact(
                rect,
                egui::Id::unique(("lumen-confirm", is_yes)),
                Sense::click(),
            );
            let shade = if response.hovered() { 66 } else { 40 };
            painter.rect_filled(rect, 6.0, Color32::from_white_alpha(shade));
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(14.0),
                Color32::WHITE,
            );
            if response.clicked() {
                if is_yes {
                    self.delete_current(now);
                } else {
                    self.confirm_delete = false;
                }
            }
        }
    }
}

#[cfg(test)]
mod preview_bench {
    //! Not a test of correctness: a stopwatch, run by hand, to check that the small
    //! route the strip uses really is cheaper than reading the whole file.
    //!
    //!     cargo test --release -- --ignored --nocapture preview
    use std::time::Instant;

    #[test]
    #[ignore = "measures a folder given in LUMEN_BENCH_DIR; run by hand"]
    fn preview_is_cheaper_than_full_decode() {
        let Ok(dir) = std::env::var("LUMEN_BENCH_DIR") else {
            eprintln!("set LUMEN_BENCH_DIR to a folder of photos");
            return;
        };
        let files = crate::loader::photos_in(std::path::Path::new(&dir));
        let sample: Vec<_> = files.iter().take(12).collect();
        println!("{} archivos, midiendo {}", files.len(), sample.len());

        let mut full_total = 0u128;
        let mut small_total = 0u128;
        for path in &sample {
            // Both routes are timed with the file already in the operating system's
            // cache. Otherwise whichever runs first pays for the disk and the other
            // looks good for no reason — the first version of this measurement said the
            // reduced route was three times faster, and all of it was that.
            let _ = std::fs::read(path);

            let b = Instant::now();
            let small = crate::loader::load_preview(path, 128).is_ok();
            let small_ms = b.elapsed().as_millis();

            let a = Instant::now();
            let full = crate::loader::load(path).is_ok();
            let full_ms = a.elapsed().as_millis();

            full_total += full_ms;
            small_total += small_ms;
            println!(
                "  {:>7} ms  ->{:>5} ms   {}{}",
                full_ms,
                small_ms,
                path.file_name().unwrap_or_default().to_string_lossy(),
                if full && small { "" } else { "   (fallo)" }
            );
        }
        println!("total: {full_total} ms completo, {small_total} ms reducido");
    }
}
