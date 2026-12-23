use super::*;
use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSPoint, NSSize};

const SIDEBAR: f64 = 172.;
const CENTER: f64 = (WIDTH + SIDEBAR) / 2.;
const MID: f64 = 359.;
const TAKE_WIDTH: f64 = SIDEBAR - 24.;
const TAKE_HEIGHT: f64 = 46.;
const TAKE_GAP: f64 = 6.;
const PRIVACY: &str =
    "Mic Lift keeps recordings in memory and discards them when you leave tuning.";

type Image = Retained<NSImageView>;

impl Canvas {
    fn image(&self, name: &str, x: f64, row: f64, size: f64) -> Image {
        let view = NSImageView::new(self.mtm);
        view.setImage(symbol(name).as_deref());
        view.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        view.setContentTintColor(Some(&secondary()));
        self.add(&view, x, row, size, size);
        view
    }

    fn prompt(&self, row: f64, size: f64) -> Label {
        let text = self.label("", CENTER - 206., row, 412., size, true);
        text.setAlignment(NSTextAlignment::Center);
        text
    }
}

struct TakeRow {
    fill: Surface,
    icon: Image,
    name: Label,
    check: Image,
    button: Button,
    progress: Surface,
    row: f64,
}

impl TakeRow {
    fn new(c: &Canvas, app: &App, step: Step) -> Self {
        let x = MARGIN + 12.;
        let middle = (Step::ALL.len() - 1) as f64 / 2.;
        let row = MID + (step as usize as f64 - middle) * (TAKE_HEIGHT + TAKE_GAP);
        let fill = c.surface(
            frame(x, row, TAKE_WIDTH, TAKE_HEIGHT),
            &accent().colorWithAlphaComponent(0.12),
            9.,
        );
        let glyph = match step {
            Step::Room => "ear",
            Step::Normal => "person.wave.2",
            Step::Short => "ellipsis.bubble",
            Step::Quiet => "speaker.wave.1",
            Step::Loud => "speaker.wave.3",
        };
        let icon = c.image(glyph, x + 13., row, 18.);
        let name = c.label(step.name(), x + 40., row, 78., 14., true);
        let check = c.image("checkmark", x + TAKE_WIDTH - 26., row, 13.);
        check.setContentTintColor(Some(&NSColor::systemGreenColor()));
        let progress = c.surface(NSRect::ZERO, &accent(), 1.5);
        let button = c.button(app, "", sel!(setupStep:));
        button.setTag(step as isize);
        button.setTransparent(true);
        c.add(&button, x, row, TAKE_WIDTH, TAKE_HEIGHT);
        Self {
            fill,
            icon,
            name,
            check,
            button,
            progress,
            row,
        }
    }

    fn render(&self, s: &State, step: Step) {
        let selected = s.selected() == Some(step);
        let active = s.active() == Some(step);
        let recorded = s.recorded(step) && !active;
        self.button.setEnabled(s.job.is_none());
        let state = match (active, recorded, s.recorder.is_some()) {
            (true, _, true) => "recording",
            (true, _, false) => "paused",
            (_, true, _) => "recorded",
            _ => "preview",
        };
        self.button
            .setAccessibilityLabel(Some(&NSString::from_str(&format!(
                "{}, {state}",
                step.name()
            ))));
        self.fill.setHidden(!selected);
        self.check.setHidden(!recorded);
        let color = if selected { accent() } else { secondary() };
        self.icon.setContentTintColor(Some(&color));
        self.name.setTextColor(Some(&color));
        self.progress
            .setHidden(!active || s.feedback.progress == 0.);
        if active {
            self.progress.setFrame(frame(
                MARGIN + 18.,
                self.row + TAKE_HEIGHT / 2. - 2.,
                (TAKE_WIDTH - 12.) * f64::from(s.feedback.progress),
                3.,
            ));
        }
    }
}

// Only accepted room samples advance the arc, so a noise spike resets it
// with the countdown.
fn room_image(progress: f64, complete: bool) -> Retained<NSImage> {
    let draw = RcBlock::new(move |_: NSRect| {
        let color = if complete {
            NSColor::systemGreenColor()
        } else {
            accent()
        };
        for (i, h) in [
            3., 6., 3., 5., 12., 6., 4., 9., 18., 23., 14., 7., 17., 30., 43., 33., 20., 9., 5.,
            10., 14., 7., 3.,
        ]
        .into_iter()
        .enumerate()
        {
            color
                .colorWithAlphaComponent((i as f64 / 17.).min(1.))
                .set();
            for x in [5. + i as f64 * 4.5, 312. - i as f64 * 4.5] {
                NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(
                    rect(x, 50. - h / 2., 3., h),
                    1.5,
                    1.5,
                )
                .fill();
            }
        }
        let disc = NSBezierPath::bezierPathWithOvalInRect(rect(121., 11., 78., 78.));
        color.colorWithAlphaComponent(0.1).set();
        disc.fill();
        NSBezierPath::bezierPathWithOvalInRect(rect(112., 2., 96., 96.)).stroke();
        color.colorWithAlphaComponent(0.22).set();
        disc.stroke();
        if progress > 0. {
            color.set();
            let arc = NSBezierPath::bezierPath();
            arc.setLineWidth(3.);
            arc.setLineCapStyle(NSLineCapStyle::Round);
            arc.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle_clockwise(
                NSPoint::new(160., 50.),
                39.,
                90.,
                90. - 360. * progress,
                true,
            );
            arc.stroke();
        }
        Bool::YES
    });
    NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(320., 100.), false, &draw)
}

pub(super) struct Recording {
    pub(super) view: Retained<NSView>,
    source: Label,
    mic: Image,
    rows: [TakeRow; Step::ALL.len()],
    dot: Surface,
    status: Label,
    room: Image,
    check: Image,
    countdown: Label,
    ready: Label,
    cue: Label,
    phrase: Label,
    wave: Retained<Waveform>,
    redo: Button,
    privacy: Label,
    lock: Image,
    error: Label,
    record: Button,
}

impl Recording {
    pub(super) fn new(app: &App) -> Self {
        let c = Canvas::new(app.mtm());
        c.centered("Record five short takes", 148., 23., true);
        let source = c.centered("", 179., 12., false);
        source.setTextColor(Some(&secondary()));
        let mic = c.image("mic", 0., 179., 14.);
        let panel = NSColor::colorWithWhite_alpha(1., 0.055);
        let side =
            NSColor::colorWithSRGBRed_green_blue_alpha(41. / 255., 41. / 255., 44. / 255., 1.);
        c.surface(frame(MARGIN, MID, BODY, 278.), &panel, 14.);
        c.surface(frame(MARGIN, MID, SIDEBAR, 278.), &side, 14.);
        c.surface(frame(MARGIN + SIDEBAR - 16., MID, 16., 278.), &side, 0.);
        c.surface(
            frame(MARGIN + SIDEBAR, MID, 1., 278.),
            &NSColor::colorWithWhite_alpha(1., 0.1),
            0.,
        );
        let rows = Step::ALL.map(|step| TakeRow::new(&c, app, step));
        let dot = c.surface(NSRect::ZERO, &NSColor::systemRedColor(), 3.5);
        let status = c.prompt(246., 12.);
        let room = NSImageView::new(c.mtm);
        c.add(&room, CENTER - 160., 331., 320., 100.);
        let check = c.image("checkmark", CENTER - 16., 331., 32.);
        check.setContentTintColor(Some(&NSColor::systemGreenColor()));
        let countdown = c.prompt(371., 34.);
        let ready = c.prompt(410., 21.);
        show(&ready, "Ready to compare");
        let cue = c.prompt(314., 14.);
        cue.setTextColor(Some(&accent()));
        let phrase = c.paragraph(CENTER - 181., MID, 362., 100., 21.);
        phrase.setAlignment(NSTextAlignment::Center);
        phrase.setTextColor(Some(&NSColor::labelColor()));
        let wave = Waveform::new(c.mtm, frame(CENTER - 147., 443., 294., 42.), usize::MAX);
        c.view.addSubview(&wave);
        let redo = c.button(app, "Record again", sel!(setupRedo:));
        redo.setContentTintColor(Some(&accent()));
        set_icon(&redo, "arrow.counterclockwise");
        c.add(&redo, CENTER - 75., 455., 150., 32.);
        let lock = c.image("lock", AFTER_CANCEL, FOOTER_ROW, 14.);
        let privacy = c.label(
            "Recordings aren’t saved",
            AFTER_CANCEL + 18.,
            FOOTER_ROW,
            175.,
            12.,
            false,
        );
        privacy.setTextColor(Some(&secondary()));
        let tip = NSString::from_str(PRIVACY);
        privacy.setToolTip(Some(&tip));
        lock.setToolTip(Some(&tip));
        privacy.setAccessibilityHelp(Some(&tip));
        let error = c.paragraph(
            AFTER_CANCEL,
            FOOTER_ROW,
            END - AFTER_CANCEL - 185.,
            46.,
            12.,
        );
        error.setTextColor(Some(&NSColor::systemOrangeColor()));
        let (record, _) = c.primary(app, sel!(setupRecord:), 172.);
        Self {
            view: c.view,
            source,
            mic,
            rows,
            dot,
            status,
            room,
            check,
            countdown,
            ready,
            cue,
            phrase,
            wave,
            redo,
            privacy,
            lock,
            error,
            record,
        }
    }

    pub(super) fn show_source(&self, name: &str) {
        show(&self.source, &format!("{name}    ·    About 1 minute"));
        let width = self.source.fittingSize().width.min(BODY - 24.);
        let x = (WIDTH - width + 20.) / 2.;
        self.source.setFrame(frame(x, 179., width, 18.));
        self.source.setToolTip(Some(&NSString::from_str(name)));
        self.mic.setFrame(frame(x - 19., 179., 14., 14.));
    }

    pub(super) fn render(&self, s: &State) {
        for (row, step) in self.rows.iter().zip(Step::ALL) {
            row.render(s, step);
        }
        let selected = s.selected();
        let step = selected.unwrap_or(Step::Room);
        let active = s.active() == Some(step);
        let recorded = selected.is_some() && s.recorded(step) && !active;
        let done = selected.is_none();
        let room = step == Step::Room;
        let pending = s.job.is_some();
        let feedback = &s.feedback;
        let (message, color) = if recorded {
            ("Recorded", NSColor::systemGreenColor())
        } else if s.recorder.is_none() {
            ("Paused", NSColor::systemOrangeColor())
        } else {
            match feedback.tone {
                Tone::Warning => (feedback.message, NSColor::systemOrangeColor()),
                Tone::Danger => (feedback.message, NSColor::systemRedColor()),
                Tone::Good if feedback.progress >= 1. && step != Step::Short => {
                    ("Finish your sentence", NSColor::systemRedColor())
                }
                _ => ("Recording", NSColor::systemRedColor()),
            }
        };
        self.dot.setHidden(!active && !recorded);
        self.status.setHidden(!active && !recorded);
        if active || recorded {
            show(&self.status, message);
            let width = self.status.fittingSize().width;
            self.dot
                .setFrame(frame(CENTER - width * 0.5 - 10., 246., 7., 7.));
            self.dot.setFillColor(&color);
            self.status.setTextColor(Some(&secondary()));
        }
        self.redo.setHidden(!recorded || pending);
        let room_graphic = room && (active || recorded || done);
        self.room.setHidden(!room_graphic);
        self.check.setHidden(!room_graphic || active);
        self.countdown.setHidden(!room || !active);
        self.ready.setHidden(!done);
        self.cue.setHidden(done);
        self.phrase.setHidden(room_graphic);
        self.wave.setHidden(room || !active);

        let cue = match (step, active, recorded) {
            (Step::Room, true, _) => "Stay quiet",
            (Step::Room, _, true) => "Room sound captured",
            _ => step.instruction(),
        };
        show(&self.cue, cue);
        center_text(&self.cue, if active || recorded { 293. } else { 314. });
        if room_graphic {
            let row = if done { 331. } else { 371. };
            self.room.setFrame(frame(CENTER - 160., row, 320., 100.));
            self.check.setFrame(frame(CENTER - 16., row, 32., 32.));
            let progress = if active {
                f64::from(feedback.progress)
            } else {
                0.
            };
            self.room.setImage(Some(&room_image(progress, !active)));
            let left = ((1. - progress) * crate::tune::ROOM_SECONDS).ceil().max(1.);
            show(&self.countdown, &format!("{left}"));
            if done && let Some(levels) = s.guide.as_ref().and_then(Guide::levels) {
                self.ready
                    .setToolTip(Some(&NSString::from_str(&levels.advice())));
            }
        } else {
            show(&self.phrase, step.phrase());
            center_text(&self.phrase, if active || recorded { 355. } else { 375. });
            if active && let Some(guide) = &s.guide {
                self.wave.show(&guide.recent_levels(), &[], true);
            }
        }

        let (name, image) = if pending {
            ("Processing…", "waveform")
        } else if s.recorder.is_some() {
            ("Pause", "pause.fill")
        } else if s.active().is_some() {
            ("Resume", "play.fill")
        } else if s.next().is_none() {
            ("Compare", "arrow.right")
        } else if s.guide.as_ref().is_some_and(Guide::has_takes) {
            ("Continue", "record.circle")
        } else if selected != Some(Step::Room) {
            ("Start with Room", "record.circle")
        } else {
            ("Start recording", "record.circle")
        };
        self.record.setEnabled(!pending);
        self.record.setImagePosition(if image == "arrow.right" {
            NSCellImagePosition::ImageRight
        } else {
            NSCellImagePosition::ImageLeft
        });
        self.record.setTitle(&NSString::from_str(name));
        set_icon(&self.record, image);
        let x = AFTER_CANCEL + if s.retaking() { 38. } else { 0. };
        self.lock.setHidden(!s.message.is_empty());
        self.privacy.setHidden(!s.message.is_empty());
        self.lock.setFrame(frame(x, FOOTER_ROW, 14., 14.));
        // Keep the label's fitted height so AppKit centers its baseline beside the lock.
        self.privacy
            .setFrameOrigin(NSPoint::new(x + 18., self.privacy.frame().origin.y));
        self.error.setHidden(s.message.is_empty());
        if !s.message.is_empty() {
            let width = END - x - 185.;
            self.error.setPreferredMaxLayoutWidth(width - 6.);
            self.error.setFrame(frame(x, FOOTER_ROW, width, 46.));
            self.error.setToolTip(Some(&NSString::from_str(&s.message)));
            show(&self.error, &s.message);
            center_text(&self.error, FOOTER_ROW);
        }
    }
}
