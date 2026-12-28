use super::{
    analysis::{Analysis, Point, Segment},
    reading::{Cause, Reader, minus, signed},
};
use crate::{
    App,
    canvas::{Text, fill, ink, numbers, rounded, white},
    help::{Help, Topic},
    panel::rect,
    profile::{Level, Profile},
};
use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained,
    runtime::AnyObject, sel,
};
use objc2_app_kit::*;
use objc2_foundation::{
    NSNumber, NSObject, NSObjectProtocol, NSPoint, NSRect, NSString, ns_string,
};
use std::cell::{Cell, OnceCell, RefCell};

pub const PLOT_X: f64 = 16.;
pub const PLOT_WIDTH: f64 = 462.;
const VALUES: f64 = 24.;
const FOOT: f64 = 14.;
const LOWEST: f64 = -72.;
const HIGHEST: f64 = 4.;
const COLUMN: f64 = 3.;
const CHIP_X: f64 = 488.;
const CHIP_WIDTH: f64 = 120.;
const CHIP_HEIGHT: f64 = 26.;
const CHIP_SPACING: f64 = 29.;
const NOTE_HEIGHT: f64 = 20.;
const NOTE_ROOM: f64 = 46.;
const REACH: f64 = 5.;
const AUDIBLE_CUT: f32 = 1.;

const MIC: u32 = 0x85858c;
const LIFT: u32 = 0x7cc6ff;
const TRIM: u32 = 0xffa62b;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Column {
    input: f32,
    output: f32,
    peak: f32,
    cut: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    columns: Vec<Column>,
    lifts: Vec<f32>,
    levels: [f32; 3],
    pub boost: f32,
}

impl Picture {
    pub fn new(reader: &Reader, segments: &[Segment]) -> Self {
        let points = &reader.analysis.points;
        let per = points.len() as f64 / PLOT_WIDTH;
        let columns = (0..(PLOT_WIDTH / COLUMN) as usize)
            .map(|i| {
                let from = ((i as f64 * COLUMN * per) as usize).min(points.len() - 1);
                let to = ((i + 1) as f64 * COLUMN * per).ceil() as usize;
                Column::new(reader.analysis, from, to.clamp(from + 1, points.len()))
            })
            .collect();
        let profile = reader.profile;
        Self {
            columns,
            lifts: segments.iter().map(|part| reader.lift(part)).collect(),
            levels: Level::ALL.map(|level| {
                if level == Level::Ceiling && !profile.limiter {
                    0.
                } else {
                    profile.level(level).into()
                }
            }),
            boost: profile.boost(),
        }
    }

    pub fn before_boost(&self) -> Self {
        Self {
            columns: self
                .columns
                .iter()
                .map(|column| Column {
                    output: column.input,
                    peak: column.input,
                    cut: 0.,
                    ..*column
                })
                .collect(),
            lifts: vec![0.; self.lifts.len()],
            ..self.clone()
        }
    }

    pub fn blend(&self, to: &Self, share: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * share;
        Self {
            columns: self
                .columns
                .iter()
                .zip(&to.columns)
                .map(|(a, b)| Column {
                    input: mix(a.input, b.input),
                    output: mix(a.output, b.output),
                    peak: mix(a.peak, b.peak),
                    cut: mix(a.cut, b.cut),
                })
                .collect(),
            lifts: self
                .lifts
                .iter()
                .zip(&to.lifts)
                .map(|(&a, &b)| mix(a, b))
                .collect(),
            levels: std::array::from_fn(|i| mix(self.levels[i], to.levels[i])),
            boost: mix(self.boost, to.boost),
        }
    }

    pub fn lift(&self, part: usize) -> f32 {
        self.lifts[part]
    }

    fn level(&self, level: Level) -> f64 {
        self.levels[level as usize].into()
    }
}

impl Column {
    fn new(analysis: &Analysis, from: usize, to: usize) -> Self {
        let most = |value: fn(&Point) -> f32| analysis.most(from..to, value);
        Self {
            input: most(|p| p.input),
            output: most(|p| p.output),
            peak: most(|p| p.peak),
            cut: most(|p| p.cut),
        }
    }
}

#[derive(Clone)]
pub struct Scene {
    pub picture: Picture,
    pub segments: Vec<Segment>,
    pub length: usize,
    pub profile: Profile,
    pub original: bool,
    pub looped: Option<usize>,
    pub shown: Option<usize>,
    pub playhead: Option<f64>,
    pub cause: Option<Cause>,
}

impl Scene {
    pub fn x(&self, ms: f64) -> f64 {
        PLOT_X + ms * PLOT_WIDTH / self.length.max(1) as f64
    }

    pub fn middle(&self, part: usize) -> f64 {
        let shown = &self.segments[part].shown;
        self.x((shown.start + shown.end) as f64 / 2.)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grip {
    Fresh,
    Same,
    Timed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scrub {
    Began,
    Moved,
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    Pull(Level, f64, Grip),
    UseLimiter,
    Seek(usize, Scrub),
}

#[derive(Clone, Copy)]
struct Scale {
    top: f64,
    height: f64,
}

impl Scale {
    fn y(self, level: f64) -> f64 {
        let share = (level.clamp(LOWEST, HIGHEST) - LOWEST) / (HIGHEST - LOWEST);
        self.top + self.height * (1. - share)
    }

    fn level(self, y: f64) -> f64 {
        LOWEST + (HIGHEST - LOWEST) * (1. - (y - self.top) / self.height)
    }
}

fn level_name(level: Level) -> &'static str {
    match level {
        Level::Ceiling => "Ceiling",
        Level::Target => "Target",
        Level::Threshold => "Threshold",
    }
}

fn level_topic(level: Level) -> Topic {
    match level {
        Level::Ceiling => Topic::Limiter,
        Level::Target => Topic::Target,
        Level::Threshold => Topic::Threshold,
    }
}

fn level_note(level: Level, live: bool) -> &'static str {
    match (level, live) {
        (Level::Ceiling, true) => "Peaks stop here",
        (Level::Ceiling, false) => "Peaks cut at 0",
        (Level::Target, true) => "Smart aims here",
        (Level::Threshold, true) => "No boost below",
        (_, false) => "Only in Smart",
    }
}

fn level_tip(level: Level, live: bool) -> &'static str {
    match (level, live) {
        (Level::Ceiling, true) => "Drag to set the highest level peaks can reach.",
        (Level::Ceiling, false) => "Turn on Peak limiter.",
        (Level::Target, true) => "Drag to set how loud Smart makes your voice.",
        (Level::Threshold, true) => "Drag to set the level where the boost starts.",
        (_, false) => "Only Smart uses this.",
    }
}

fn stacked(ideal: [f64; 3], lowest: f64) -> [f64; 3] {
    let mut order = [0, 1, 2];
    order.sort_by(|&a, &b| ideal[a].total_cmp(&ideal[b]));
    let mut at = ideal;
    let mut limit = f64::MIN;
    for i in order {
        at[i] = ideal[i].max(limit).min(lowest);
        limit = at[i] + CHIP_SPACING;
    }
    at
}

fn note_place(at: [f64; 3], i: usize, height: f64) -> Option<f64> {
    let low = at[i] + CHIP_HEIGHT / 2. + NOTE_HEIGHT + 3. > height;
    let others = at.iter().enumerate().filter(|&(j, _)| j != i);
    let room = others
        .map(|(_, &other)| if low { at[i] - other } else { other - at[i] })
        .filter(|&distance| distance > 0.)
        .fold(f64::MAX, f64::min);
    (room >= NOTE_ROOM).then_some(if low { at[i] - 34. } else { at[i] + 14. })
}

pub struct ChipState {
    level: Level,
    setting: Cell<i8>,
    shown: Cell<i8>,
    live: Cell<bool>,
    lit: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MicLiftChip"]
    #[ivars = ChipState]
    pub struct Chip;

    unsafe impl NSObjectProtocol for Chip {}

    impl Chip {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            self.draw();
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            false
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            self.ivars().live.get() || self.ivars().level == Level::Ceiling
        }

        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            self.point_out(true);
            true
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            self.point_out(false);
            true
        }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            if self.ivars().live.get() {
                self.addCursorRect_cursor(self.bounds(), &resize_cursor());
            }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if !self.ivars().live.get() {
                self.press();
                return;
            }
            if let Some(window) = self.window() {
                window.makeFirstResponder(Some(self));
            }
            if let Some(graph) = self.graph() {
                graph.grab(self.ivars().level, event);
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if let Some(graph) = self.graph() {
                graph.drag(event);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _: &NSEvent) {
            if let Some(graph) = self.graph() {
                graph.release();
            }
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let shifted = event
                .modifierFlags()
                .contains(NSEventModifierFlags::Shift);
            let step = if shifted { 5. } else { 1. };
            let range = self.ivars().level.range();
            let value = f64::from(self.ivars().setting.get());
            let next = match event.keyCode() {
                126 | 124 => value + step,
                125 | 123 => value - step,
                116 => value + 5.,
                121 => value - 5.,
                115 => f64::from(*range.start()),
                119 => f64::from(*range.end()),
                36 | 76 => {
                    self.press();
                    return;
                }
                _ => {
                    let _: () = unsafe { msg_send![super(self), keyDown: event] };
                    return;
                }
            };
            self.pull(next);
        }

        #[unsafe(method(drawFocusRingMask))]
        fn draw_focus_ring_mask(&self) {
            rounded(self.bounds(), 7.).fill();
        }

        #[unsafe(method(focusRingMaskBounds))]
        fn focus_ring_mask_bounds(&self) -> NSRect {
            self.bounds()
        }

        #[unsafe(method(accessibilityPerformIncrement))]
        fn accessibility_perform_increment(&self) -> bool {
            self.pull(f64::from(self.ivars().setting.get()) + 1.)
        }

        #[unsafe(method(accessibilityPerformDecrement))]
        fn accessibility_perform_decrement(&self) -> bool {
            self.pull(f64::from(self.ivars().setting.get()) - 1.)
        }

        #[unsafe(method(accessibilityPerformPress))]
        fn accessibility_perform_press(&self) -> bool {
            self.press()
        }
    }
);

impl Chip {
    fn new(graph: &Graph, level: Level) -> Retained<Self> {
        let state = ChipState {
            level,
            setting: Cell::new(0),
            shown: Cell::new(0),
            live: Cell::new(true),
            lit: Cell::new(false),
        };
        let this = Self::alloc(graph.mtm()).set_ivars(state);
        let frame = rect(CHIP_X, 0., CHIP_WIDTH, CHIP_HEIGHT);
        let chip: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        chip.setAccessibilityElement(true);
        chip.setAccessibilityRole(Some(unsafe { NSAccessibilitySliderRole }));
        let name = level_topic(level).title(Default::default());
        let name = if level == Level::Ceiling {
            "Limiter ceiling"
        } else {
            name
        };
        chip.setAccessibilityLabel(Some(&NSString::from_str(name)));
        let range = level.range();
        unsafe {
            chip.setAccessibilityMinValue(Some(&NSNumber::new_i8(*range.start())));
            chip.setAccessibilityMaxValue(Some(&NSNumber::new_i8(*range.end())));
        }
        chip
    }

    fn graph(&self) -> Option<Retained<Graph>> {
        unsafe { self.superview() }?.downcast().ok()
    }

    fn point_out(&self, on: bool) {
        if let Some(graph) = self.graph() {
            graph.point_out(on.then_some(self.ivars().level));
        }
    }

    fn pull(&self, value: f64) -> bool {
        let live = self.ivars().live.get();
        if live && let Some(graph) = self.graph() {
            graph.ask(Ask::Pull(self.ivars().level, value, Grip::Timed));
        }
        live
    }

    fn press(&self) -> bool {
        let off = !self.ivars().live.get() && self.ivars().level == Level::Ceiling;
        if off && let Some(graph) = self.graph() {
            graph.ask(Ask::UseLimiter);
        }
        off
    }

    fn show(&self, setting: i8, shown: i8, live: bool, lit: bool) {
        let state = self.ivars();
        let was_live = state.live.replace(live);
        let was_setting = state.setting.replace(setting);
        let looked = (state.shown.replace(shown), was_live, state.lit.replace(lit));
        if looked != (shown, live, lit) {
            self.setNeedsDisplay(true);
        }
        if was_live != live
            && let Some(window) = self.window()
        {
            window.invalidateCursorRectsForView(self);
        }
        if (was_setting, was_live) != (setting, live) || self.toolTip().is_none() {
            let described = if live {
                format!("{} dBFS", minus(setting.into()))
            } else {
                "Off".into()
            };
            unsafe { self.setAccessibilityValue(Some(&NSNumber::new_i8(setting))) };
            self.setAccessibilityValueDescription(Some(&NSString::from_str(&described)));
            let tip = level_tip(state.level, live);
            self.setToolTip(Some(&NSString::from_str(tip)));
            self.setAccessibilityHelp(Some(&NSString::from_str(tip)));
        }
    }

    fn draw(&self) {
        let ChipState {
            level,
            shown,
            live,
            lit,
            ..
        } = self.ivars();
        let (live, lit) = (live.get(), lit.get());
        let ceiling = *level == Level::Ceiling;
        let (background, color) = match (live, lit, ceiling) {
            (false, _, _) => (0x36363a, 0xa0a0a6),
            (true, true, true) => (0x73511d, 0xffe2b8),
            (true, true, false) => (0x606068, 0xf0f0f2),
            (true, false, true) => (0x46464b, 0xffcf8f),
            (true, false, false) => (0x46464b, 0xf0f0f2),
        };
        ink(background).set();
        rounded(self.bounds(), 7.).fill();
        let color = ink(color);
        let middle = CHIP_HEIGHT / 2.;
        let mut x = 8.;
        if live {
            let grip = color.colorWithAlphaComponent(0.6);
            for row in [-4., 0., 4.] {
                fill(rect(x, middle + row - 0.5, 7., 1.), &grip);
            }
            x += 13.;
        }
        let name = NSFont::systemFontOfSize(12.);
        Text::new(level_name(*level), &name, &color).draw(x, middle, CHIP_WIDTH - x);
        let value = match (live, ceiling) {
            (true, _) => minus(shown.get().into()),
            (false, true) => "Off".into(),
            (false, false) => return,
        };
        let medium = numbers(12., unsafe { NSFontWeightMedium });
        Text::new(&value, &medium, &color).draw_ending(CHIP_WIDTH - 8., middle);
    }
}

struct LineNote {
    text: Retained<NSTextField>,
    info: Retained<NSButton>,
}

impl LineNote {
    fn show(&self, top: Option<f64>, level: Level, live: bool) {
        self.text.setHidden(top.is_none());
        self.info.setHidden(top.is_none() || !live);
        self.text
            .setStringValue(&NSString::from_str(level_note(level, live)));
        if let Some(top) = top {
            let height = self.text.frame().size.height;
            let middle = top + NOTE_HEIGHT / 2.;
            self.text
                .setFrameOrigin(NSPoint::new(CHIP_X + 6., (middle - height / 2.).round()));
            self.info
                .setFrameOrigin(NSPoint::new(CHIP_X + CHIP_WIDTH - 21., middle - 11.));
        }
    }
}

#[derive(Default)]
pub struct Plot {
    scene: RefCell<Option<Scene>>,
    chips: OnceCell<[Retained<Chip>; 3]>,
    notes: OnceCell<[LineNote; 3]>,
    pointed: Cell<Option<Level>>,
    held: Cell<Option<Level>>,
    offset: Cell<f64>,
    moved: Cell<bool>,
    scrubbing: Cell<bool>,
    ask: Cell<Option<Ask>>,
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MicLiftLevels"]
    #[ivars = Plot]
    pub struct Graph;

    unsafe impl NSObjectProtocol for Graph {}

    impl Graph {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            self.draw();
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            false
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            let point = self.place(event);
            let near = self.line_near(point);
            self.point_out(near.or(self.focused()));
            if near.is_some() {
                resize_cursor().set();
            } else if self.is_plot(point) {
                NSCursor::crosshairCursor().set();
            } else if point.x < CHIP_X {
                NSCursor::arrowCursor().set();
            }
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _: &NSEvent) {
            self.point_out(self.focused());
            NSCursor::arrowCursor().set();
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let point = self.place(event);
            if !self.is_plot(point) {
                return;
            }
            if let Some(window) = self.window() {
                window.makeFirstResponder(None);
            }
            if let Some(level) = self.line_near(point) {
                self.grab(level, event);
            } else {
                self.ivars().scrubbing.set(true);
                self.seek(point, Scrub::Began);
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if self.ivars().scrubbing.get() {
                self.seek(self.place(event), Scrub::Moved);
            } else {
                self.drag(event);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            if self.ivars().scrubbing.take() {
                self.seek(self.place(event), Scrub::Ended);
            }
            self.release();
        }
    }
);

impl Graph {
    pub fn new(app: &App, help: &mut Help, frame: NSRect) -> Retained<Self> {
        let mtm = app.mtm();
        let this = Self::alloc(mtm).set_ivars(Plot::default());
        let graph: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                NSTrackingAreaOptions::MouseEnteredAndExited
                    | NSTrackingAreaOptions::MouseMoved
                    | NSTrackingAreaOptions::ActiveInKeyWindow
                    | NSTrackingAreaOptions::InVisibleRect,
                Some(&graph as &AnyObject),
                None,
            )
        };
        graph.addTrackingArea(&area);
        let chips = Level::ALL.map(|level| {
            let chip = Chip::new(&graph, level);
            graph.addSubview(&chip);
            chip
        });
        let notes = Level::ALL.map(|level| {
            let text = NSTextField::labelWithString(ns_string!("Peaks stop here "), mtm);
            text.setFont(Some(&NSFont::systemFontOfSize(12.)));
            text.setTextColor(Some(&ink(0xa0a0a6)));
            text.sizeToFit();
            graph.addSubview(&text);
            let info = help.button(app, level_topic(level));
            info.setFrame(rect(0., 0., 22., 22.));
            graph.addSubview(&info);
            LineNote { text, info }
        });
        let _ = graph.ivars().chips.set(chips);
        let _ = graph.ivars().notes.set(notes);
        graph
    }

    pub fn asked(&self) -> Option<Ask> {
        self.ivars().ask.take()
    }

    pub fn has_focused_chip(&self) -> bool {
        self.focused().is_some()
    }

    pub fn show(&self, scene: Scene) {
        let plot = self.ivars();
        let scale = self.scale();
        let height = self.bounds().size.height;
        let ideal = Level::ALL.map(|level| scale.y(scene.picture.level(level)));
        let at = stacked(ideal, height - 18.);
        for (i, level) in Level::ALL.into_iter().enumerate() {
            let live = scene.profile.uses(level);
            let lit = live && (self.is_hot(level) || scene.cause == Some(Cause::Line(level)));
            let setting = scene.profile.level(level);
            let shown = if live {
                scene.picture.level(level).round() as i8
            } else {
                setting
            };
            let chip = &plot.chips.get().unwrap()[i];
            chip.show(setting, shown, live, lit);
            chip.setFrameOrigin(NSPoint::new(CHIP_X, at[i] - CHIP_HEIGHT / 2.));
            let note = &plot.notes.get().unwrap()[i];
            note.show(note_place(at, i, height), level, live);
        }
        plot.scene.replace(Some(scene));
        self.setNeedsDisplay(true);
    }

    fn scale(&self) -> Scale {
        Scale {
            top: VALUES + 4.,
            height: self.floor() - VALUES - 4.,
        }
    }

    fn floor(&self) -> f64 {
        self.bounds().size.height - FOOT
    }

    fn place(&self, event: &NSEvent) -> NSPoint {
        self.convertPoint_fromView(event.locationInWindow(), None)
    }

    fn is_plot(&self, point: NSPoint) -> bool {
        (PLOT_X - 4.0..=PLOT_X + PLOT_WIDTH + 4.).contains(&point.x)
    }

    fn line_near(&self, point: NSPoint) -> Option<Level> {
        let scene = self.ivars().scene.borrow();
        let scene = scene.as_ref()?;
        let distance = |level: Level| (self.scale().y(scene.picture.level(level)) - point.y).abs();
        Level::ALL
            .into_iter()
            .filter(|&level| {
                self.is_plot(point) && scene.profile.uses(level) && distance(level) < REACH
            })
            .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
    }

    fn focused(&self) -> Option<Level> {
        let first = self.window()?.firstResponder()?;
        let chip = first.downcast::<Chip>().ok()?;
        Some(chip.ivars().level)
    }

    fn is_hot(&self, level: Level) -> bool {
        let plot = self.ivars();
        plot.held.get().or(plot.pointed.get()) == Some(level)
    }

    fn point_out(&self, level: Option<Level>) {
        if self.ivars().pointed.replace(level) != level {
            self.refresh();
        }
    }

    fn refresh(&self) {
        let scene = self.ivars().scene.take();
        if let Some(scene) = scene {
            self.show(scene);
        }
    }

    fn grab(&self, level: Level, event: &NSEvent) {
        let plot = self.ivars();
        let line = plot.scene.borrow().as_ref().map_or(0., |scene| {
            self.scale().y(scene.profile.level(level).into())
        });
        plot.offset.set(line - self.place(event).y);
        plot.held.set(Some(level));
        plot.moved.set(false);
        self.refresh();
    }

    fn drag(&self, event: &NSEvent) {
        let plot = self.ivars();
        let Some(level) = plot.held.get() else {
            return;
        };
        let y = self.place(event).y + plot.offset.get();
        let grip = if plot.moved.replace(true) {
            Grip::Same
        } else {
            Grip::Fresh
        };
        self.ask(Ask::Pull(level, self.scale().level(y), grip));
    }

    fn release(&self) {
        if self.ivars().held.take().is_some() {
            self.refresh();
        }
    }

    fn seek(&self, point: NSPoint, phase: Scrub) {
        let length = self.ivars().scene.borrow().as_ref().map_or(0, |s| s.length);
        let share = ((point.x - PLOT_X) / PLOT_WIDTH).clamp(0., 1.);
        let ms = (share * length.saturating_sub(1) as f64) as usize;
        self.ask(Ask::Seek(ms, phase));
    }

    fn ask(&self, ask: Ask) {
        self.ivars().ask.set(Some(ask));
        unsafe {
            NSApplication::sharedApplication(self.mtm()).sendAction_to_from(
                sel!(hearGraph:),
                None,
                Some(self),
            )
        };
    }

    fn draw(&self) {
        let scene = self.ivars().scene.borrow();
        let Some(scene) = scene.as_ref() else {
            return;
        };
        self.draw_parts(scene);
        self.draw_bars(scene);
        self.draw_lifts(scene);
        self.draw_lines(scene);
        if let Some(ms) = scene.playhead {
            let bottom = if scene.shown.is_some() {
                self.floor()
            } else {
                self.bounds().size.height
            };
            fill(
                rect(scene.x(ms) - 0.75, VALUES, 1.5, bottom - VALUES),
                &NSColor::whiteColor(),
            );
        }
    }

    fn draw_parts(&self, scene: &Scene) {
        let height = self.bounds().size.height;
        if let Some(part) = scene.shown.and_then(|i| scene.segments.get(i)) {
            let color = if scene.looped.is_some() {
                ink(LIFT).colorWithAlphaComponent(0.09)
            } else {
                white(0.045)
            };
            let (from, to) = (
                scene.x(part.shown.start as f64),
                scene.x(part.shown.end as f64),
            );
            fill(rect(from, 0., to - from, height), &color);
        }
        for part in scene.segments.iter().skip(1) {
            let x = scene.x(part.shown.start as f64).round();
            fill(rect(x, 0., 1., height), &white(0.09));
        }
    }

    fn draw_bars(&self, scene: &Scene) {
        let scale = self.scale();
        let floor = self.floor();
        let limit = scene.picture.levels[Level::Ceiling as usize];
        let limit_y = scale.y(limit.into());
        let ceiling_hot = scene.profile.limiter && self.is_hot(Level::Ceiling);
        let threshold_hot = scene.profile.smart && self.is_hot(Level::Threshold);
        let threshold = scene.picture.levels[Level::Threshold as usize];
        let dim = if scene.original { 0.2 } else { 1. };
        let looped = scene.looped.and_then(|i| scene.segments.get(i));
        for (i, column) in scene.picture.columns.iter().enumerate() {
            let x = PLOT_X + i as f64 * COLUMN;
            let away = looped.map_or(1., |part| {
                let middle = (i as f64 + 0.5) * COLUMN;
                let (from, to) = (
                    scene.x(part.shown.start as f64) - PLOT_X,
                    scene.x(part.shown.end as f64) - PLOT_X,
                );
                if (from..=to).contains(&middle) {
                    1.
                } else {
                    0.32
                }
            });
            let bar = |top: f64, bottom: f64, color: &NSColor, alpha: f64| {
                if bottom > top {
                    let color = color.colorWithAlphaComponent(alpha);
                    fill(rect(x, top, COLUMN - 1., bottom - top), &color);
                }
            };
            let y = |level: f32| scale.y(level.into());
            let below = threshold_hot && column.input < threshold;
            bar(
                y(column.input),
                floor,
                &ink(MIC),
                away * if below { 0.45 } else { 1. },
            );
            bar(y(column.output), y(column.input), &ink(LIFT), away * dim);
            let hit = column.cut >= AUDIBLE_CUT && column.peak > limit - 6.;
            if hit || ceiling_hot {
                let loud = f64::from(((column.peak + 40.) / 24.).clamp(0., 1.));
                let top = y(column.input.max(column.output));
                bar(
                    y(column.peak),
                    top,
                    &ink(0xcfe9ff),
                    away * dim * 0.26 * loud,
                );
            }
            if hit {
                let wanted = f64::from(column.peak + column.cut);
                if wanted > HIGHEST {
                    fade_out(
                        rect(x, VALUES, COLUMN - 1., limit_y - VALUES),
                        &ink(TRIM).colorWithAlphaComponent(away * dim),
                    );
                } else {
                    let top = scale.y(wanted).min(limit_y - 3.).max(VALUES);
                    bar(top, limit_y, &ink(TRIM), away * dim);
                }
            }
        }
    }

    fn draw_lifts(&self, scene: &Scene) {
        if scene.original {
            return;
        }
        let font = numbers(12., unsafe { NSFontWeightMedium });
        for (i, lift) in scene.picture.lifts.iter().enumerate() {
            let lift = lift.round() as i32;
            if lift != 0 {
                let color = ink(if lift > 0 { LIFT } else { TRIM });
                Text::new(&signed(lift), &font, &color).draw_centered(scene.middle(i), 13.);
            }
        }
    }

    fn draw_lines(&self, scene: &Scene) {
        let scale = self.scale();
        let chips = self.ivars().chips.get().unwrap();
        for (i, level) in Level::ALL.into_iter().enumerate() {
            let live = scene.profile.uses(level);
            if !live && level != Level::Ceiling {
                continue;
            }
            let y = scale.y(scene.picture.level(level)).round();
            let hot = live && self.is_hot(level);
            let blamed = live && scene.cause == Some(Cause::Line(level));
            let (line, link) = match (hot || blamed, live) {
                (true, _) => (0.95, 0.7),
                (false, true) => (0.42, 0.35),
                (false, false) => (0.2, 0.2),
            };
            let color = if level == Level::Ceiling && live {
                ink(TRIM)
            } else {
                white(1.)
            };
            let thickness = if hot { 2. } else { 1. };
            let shade = ink(0x202023).colorWithAlphaComponent(0.5);
            fill(rect(PLOT_X, y - 1., PLOT_WIDTH, thickness + 2.), &shade);
            fill(
                rect(PLOT_X, y, PLOT_WIDTH + 2., thickness),
                &color.colorWithAlphaComponent(line),
            );
            let chip = chips[i].frame();
            color.colorWithAlphaComponent(link).set();
            NSBezierPath::strokeLineFromPoint_toPoint(
                NSPoint::new(PLOT_X + PLOT_WIDTH + 2., y + 0.5),
                NSPoint::new(CHIP_X, chip.origin.y + CHIP_HEIGHT / 2. + 0.5),
            );
        }
    }
}

#[allow(deprecated)]
fn resize_cursor() -> Retained<NSCursor> {
    NSCursor::resizeUpDownCursor()
}

fn fade_out(frame: NSRect, color: &NSColor) {
    let clear = color.colorWithAlphaComponent(0.);
    let gradient =
        NSGradient::initWithStartingColor_endingColor(NSGradient::alloc(), &clear, color);
    if let Some(gradient) = gradient {
        gradient.drawInRect_angle(frame, 90.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_and_heights_convert_both_ways() {
        let scale = Scale {
            top: 28.,
            height: 368.,
        };
        assert_eq!(scale.y(HIGHEST), 28.);
        assert_eq!(scale.y(LOWEST), 396.);
        for level in Level::ALL {
            for value in level.range() {
                assert_eq!(level.clamp(scale.level(scale.y(value.into()))), value);
            }
        }
        assert_eq!(scale.y(-90.), scale.y(LOWEST));
    }

    #[test]
    fn chips_never_cover_each_other_or_leave_the_graph() {
        let scale = Scale {
            top: 28.,
            height: 368.,
        };
        for ceiling in Level::Ceiling.range() {
            for goal in Level::Target.range() {
                for floor in Level::Threshold.range() {
                    if floor > goal - 6 {
                        continue;
                    }
                    let ideal = [ceiling, goal, floor].map(|level| scale.y(level.into()));
                    let at = stacked(ideal, 392.);
                    let mut sorted = at;
                    sorted.sort_by(f64::total_cmp);
                    assert!(sorted[1] - sorted[0] >= CHIP_HEIGHT);
                    assert!(sorted[2] - sorted[1] >= CHIP_HEIGHT);
                    assert!(sorted[0] >= CHIP_HEIGHT / 2. && sorted[2] <= 392.);
                    for i in 0..3 {
                        let Some(top) = note_place(at, i, 410.) else {
                            continue;
                        };
                        assert!(top >= 0. && top + NOTE_HEIGHT <= 410.);
                        for other in at {
                            let apart = (top + NOTE_HEIGHT / 2. - other).abs();
                            assert!(apart >= (NOTE_HEIGHT + CHIP_HEIGHT) / 2.);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn blending_starts_and_ends_exactly() {
        let picture = |level: f32| Picture {
            columns: vec![Column {
                input: level,
                output: level + 10.,
                peak: level + 12.,
                cut: 1.,
            }],
            lifts: vec![10.],
            levels: [-2., -18., level],
            boost: 15.,
        };
        let (from, to) = (picture(-60.), picture(-40.));
        assert_eq!(from.blend(&to, 0.), from);
        assert_eq!(from.blend(&to, 1.), to);
        assert_eq!(from.blend(&to, 0.5).levels[2], -50.);
        let before = to.before_boost();
        assert_eq!(before.columns[0].output, before.columns[0].input);
        assert_eq!(before.lifts, [0.]);
        assert_eq!(before.levels, to.levels);
    }
}
