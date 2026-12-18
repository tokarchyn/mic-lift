use super::{App, Compared, Guide, Phase, State, Step};
use crate::{
    panel::{FOOTER_HEIGHT, FOOTER_ROW, HEIGHT, MARGIN, WIDTH, accent, rect, secondary, title_row},
    tune::{MAX_CHOICES, Tone, Variant},
    waveform::Waveform,
};
use objc2::{MainThreadOnly, rc::Retained, runtime::Sel, sel};
use objc2_app_kit::*;
use objc2_foundation::{MainThreadMarker, NSArray, NSRect, NSString, ns_string};

type Label = Retained<NSTextField>;
type Button = Retained<NSButton>;
type Surface = Retained<NSBox>;
const BODY: f64 = WIDTH - 2. * MARGIN;
const END: f64 = WIDTH - MARGIN;
const GAP: f64 = 14.;
const AFTER_CANCEL: f64 = MARGIN + 88.;
mod recording;
use recording::Recording;

fn frame(x: f64, row: f64, width: f64, height: f64) -> NSRect {
    rect(x, HEIGHT - row - height * 0.5, width, height)
}

fn symbol(name: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)
}

fn show(label: &NSTextField, text: &str) {
    label.setStringValue(&NSString::from_str(text));
}

fn primary_style(button: &NSButton) {
    button.setBordered(false);
    button.setImagePosition(NSCellImagePosition::ImageLeft);
    button.setImageHugsTitle(true);
    button.setContentTintColor(Some(&NSColor::colorWithWhite_alpha(0.08, 1.)));
    button.setFont(Some(&NSFont::systemFontOfSize_weight(13., unsafe {
        NSFontWeightSemibold
    })));
}

struct Canvas {
    view: Retained<NSView>,
    mtm: MainThreadMarker,
}

impl Canvas {
    fn new(mtm: MainThreadMarker) -> Self {
        let view = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., WIDTH, HEIGHT));
        Self { view, mtm }
    }

    fn add(&self, item: &NSView, x: f64, row: f64, w: f64, h: f64) {
        item.setFrame(rect(x, HEIGHT - row - h * 0.5, w, h));
        self.view.addSubview(item);
    }

    fn surface(&self, frame: NSRect, color: &NSColor, radius: f64) -> Retained<NSBox> {
        let fill = NSBox::new(self.mtm);
        fill.setBoxType(NSBoxType::Custom);
        fill.setTitlePosition(NSTitlePosition::NoTitle);
        fill.setBorderWidth(0.);
        fill.setCornerRadius(radius);
        fill.setFillColor(color);
        fill.setFrame(frame);
        self.view.addSubview(&fill);
        fill
    }

    fn label(&self, text: &str, x: f64, row: f64, w: f64, size: f64, bold: bool) -> Label {
        let item = NSTextField::labelWithString(&NSString::from_str(text), self.mtm);
        let weight = if bold {
            unsafe { NSFontWeightSemibold }
        } else {
            unsafe { NSFontWeightRegular }
        };
        item.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
        item.setTextColor(Some(&NSColor::colorWithWhite_alpha(0.94, 1.)));
        item.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        let height = item.fittingSize().height;
        self.add(&item, x, row, w, height);
        item
    }

    fn paragraph(&self, x: f64, row: f64, w: f64, h: f64, size: f64) -> Label {
        let item = NSTextField::wrappingLabelWithString(ns_string!(""), self.mtm);
        item.setFont(Some(&NSFont::systemFontOfSize(size)));
        item.setTextColor(Some(&secondary()));
        item.setPreferredMaxLayoutWidth(w);
        self.add(&item, x, row, w, h);
        item
    }

    fn button(&self, app: &App, title: &str, action: Sel) -> Retained<NSButton> {
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(title),
                Some(app),
                Some(action),
                self.mtm,
            )
        };
        button.setBordered(false);
        button.setImagePosition(NSCellImagePosition::ImageLeft);
        button.setImageHugsTitle(true);
        button.setContentTintColor(Some(&secondary()));
        button
    }
}

impl Canvas {
    fn centered(&self, text: &str, row: f64, size: f64, bold: bool) -> Label {
        let l = self.label(text, MARGIN, row, BODY, size, bold);
        l.setAlignment(NSTextAlignment::Center);
        l
    }
    fn primary(&self, app: &App, action: Sel, width: f64) -> (Button, Surface) {
        let fill = self.surface(frame(END - width, FOOTER_ROW, width, 34.), &accent(), 10.);
        let b = self.button(app, "", action);
        primary_style(&b);
        self.add(&b, END - width, FOOTER_ROW, width, 34.);
        (b, fill)
    }
}

fn center_text(label: &NSTextField, row: f64) {
    let old = label.frame();
    let height = label.fittingSize().height;
    label.setFrame(frame(old.origin.x, row, old.size.width, height));
}

struct Tile {
    fill: Surface,
    name: Label,
    mark: Retained<NSImageView>,
    pick: Button,
    play: Button,
    circle: Surface,
    wave: Retained<Waveform>,
    values: Vec<(Label, Label)>,
}

impl Tile {
    fn new(c: &Canvas, app: &App, i: usize) -> Self {
        let fill = c.surface(NSRect::ZERO, &secondary(), 15.);
        let name = c.label("", 0., 0., 170., 14., true);
        let values = ["Boost", "Threshold", "Target"]
            .map(|text| {
                let key = c.label(text, 0., 0., 60., 11., false);
                let value = c.label("", 0., 0., 60., 12., false);
                for l in [&key, &value] {
                    l.setAlignment(NSTextAlignment::Center);
                    l.setTextColor(Some(&secondary()));
                }
                (key, value)
            })
            .into_iter()
            .collect();
        let mark = NSImageView::new(c.mtm);
        c.view.addSubview(&mark);
        let pick = c.button(app, "", sel!(setupLike:));
        pick.setTag(i as isize);
        pick.setTransparent(true);
        c.view.addSubview(&pick);
        let circle = c.surface(NSRect::ZERO, &secondary(), 16.);
        let play = c.button(app, "", sel!(setupPlay:));
        play.setTag(i as isize);
        play.setImagePosition(NSCellImagePosition::ImageOnly);
        c.view.addSubview(&play);
        let wave = Waveform::new(c.mtm, NSRect::ZERO, i);
        c.view.addSubview(&wave);
        Self {
            fill,
            name,
            mark,
            pick,
            play,
            circle,
            wave,
            values,
        }
    }
    fn visible(&self, on: bool) {
        self.fill.setHidden(!on);
        self.name.setHidden(!on);
        self.mark.setHidden(!on);
        self.pick.setHidden(!on);
        self.play.setHidden(!on);
        self.circle.setHidden(!on);
        self.wave.setHidden(!on);
        for (key, value) in &self.values {
            key.setHidden(!on);
            value.setHidden(!on)
        }
    }
    fn render(&self, s: &State, current: &Compared, i: usize) {
        let r = &current.round;
        let card = &r.cards[i];
        let count = r.cards.len();
        let review = r.phase == Phase::Review;
        let selected = if review {
            i == 1
        } else {
            current.picks.contains(&i)
        };
        let playing = s.playing == Some(i);
        let cols = match count {
            1 => 1,
            2..=4 => 2,
            _ => 3,
        };
        let rows = count.div_ceil(cols);
        let w = (BODY - GAP * (cols - 1) as f64) / cols as f64;
        let h = if rows == 2 { 145. } else { 254. };
        let last = (count - i / cols * cols).min(cols);
        let x = MARGIN + (cols - last) as f64 * (w + GAP) * 0.5 + (i % cols) as f64 * (w + GAP);
        let y = if rows == 2 {
            232. + (i / cols) as f64 * (h + GAP)
        } else {
            252.
        };
        let center = y + h * 0.5;
        let details = (s.details || review) && card.settings.is_some();
        self.fill.setFrame(frame(x, center, w, h));
        let bg = if selected {
            accent().colorWithAlphaComponent(0.13)
        } else {
            NSColor::colorWithWhite_alpha(1., 0.065)
        };
        self.fill.setFillColor(&bg);
        self.fill.setBorderColor(&accent());
        self.fill.setBorderWidth(if selected { 1.25 } else { 0. });
        self.name.setFrame(frame(x + 15., y + 24., w - 57., 20.));
        show(&self.name, &card.name);
        self.pick.setFrame(frame(x, center, w, h));
        self.pick.setHidden(review);
        self.pick.setEnabled(s.job.is_none());
        self.mark.setHidden(review);
        self.mark.setFrame(frame(x + w - 36., y + 24., 22., 22.));
        self.mark.setImage(
            symbol(if selected {
                "checkmark.circle.fill"
            } else {
                "circle"
            })
            .as_deref(),
        );
        let tint = if selected { accent() } else { secondary() };
        self.mark.setContentTintColor(Some(&tint));
        self.pick
            .setAccessibilityLabel(Some(&NSString::from_str(&format!(
                "{} {}",
                if selected { "Deselect" } else { "Select" },
                card.name
            ))));
        let description =
            (details || card.settings.is_none()).then(|| NSString::from_str(&describe(card)));
        self.pick.setToolTip(description.as_deref());
        self.play
            .setAccessibilityLabel(Some(&NSString::from_str(&format!(
                "{} {}",
                if playing { "Stop" } else { "Play" },
                card.name
            ))));
        self.play
            .setImage(symbol(if playing { "stop.fill" } else { "play.fill" }).as_deref());
        let lit = playing || selected;
        let button_color = if lit {
            accent()
        } else {
            NSColor::colorWithWhite_alpha(1., 0.13)
        };
        let glyph_color = if lit {
            NSColor::blackColor()
        } else {
            NSColor::whiteColor()
        };
        self.circle.setFillColor(&button_color);
        self.play.setContentTintColor(Some(&glyph_color));
        self.play.setEnabled(s.job.is_none());
        let (cx, cy, wave) = if rows == 1 {
            (x + w / 2., y + 160., frame(x + 20., y + 89., w - 40., 72.))
        } else {
            let row = if details { y + 67. } else { y + 85. };
            (
                x + 31.,
                row,
                frame(x + 59., row, w - 74., if details { 41. } else { 60. }),
            )
        };
        self.circle.setFrame(frame(cx - 16., cy, 32., 32.));
        self.play.setFrame(frame(cx - 18., cy, 36., 36.));
        self.wave.setFrame(wave);
        self.wave.setToolTip(description.as_deref());
        let range = s.section();
        let size = (r.rate * crate::tune::WINDOW_SECONDS) as usize;
        let idx = range.start / size..range.end.div_ceil(size).min(card.levels.len());
        self.wave.show(
            &card.levels[idx.clone()],
            card.limiting.get(idx).unwrap_or(&[]),
            selected,
        );
        if !playing {
            self.wave.play(None)
        }
        let values = card.settings.map(|p| {
            [
                format!("+{}", p.boost()),
                format!("−{}", -p.floor),
                format!("−{}", -p.goal),
            ]
        });
        for (j, (key, value)) in self.values.iter().enumerate() {
            key.setHidden(!details);
            value.setHidden(!details);
            if let Some(values) = &values {
                let width = (w - 14.) / 3.;
                let left = x + 7. + j as f64 * width;
                key.setFrame(frame(left, y + h - 36., width, 16.));
                value.setFrame(frame(left, y + h - 18., width, 17.));
                if review {
                    let unit = if j == 0 { "dB" } else { "dBFS" };
                    show(value, &format!("{} {unit}", values[j]));
                } else {
                    show(value, &values[j]);
                }
            }
        }
    }
}

fn describe(card: &Variant) -> String {
    match card.settings {
        None => "Unprocessed recording".into(),
        Some(p) => format!(
            "Max boost +{} dB · Boost threshold {} dBFS · Target loudness {} dBFS · Peak reduction {:.1} dB",
            p.boost(),
            p.floor,
            p.goal,
            card.reduction()
        ),
    }
}

struct Comparison {
    view: Retained<NSView>,
    details: Button,
    segment: Retained<NSSegmentedControl>,
    tiles: Vec<Tile>,
    original: Button,
    status: Label,
    advance: Button,
    fill: Surface,
    apply: Button,
}

impl Comparison {
    fn new(app: &App, title_row: f64) -> Self {
        let c = Canvas::new(app.mtm());
        let details = c.button(app, "Settings", sel!(setupDetails:));
        details.setImage(symbol("slider.horizontal.3").as_deref());
        details.setToolTip(Some(ns_string!(
            "Show or hide settings under each waveform"
        )));
        c.add(&details, END - 98., title_row, 100., 28.);
        let segment = unsafe {
            NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
                &NSArray::from_slice(&[
                    ns_string!("Full clip"),
                    ns_string!("Normal"),
                    ns_string!("Pause"),
                    ns_string!("Quiet"),
                    ns_string!("Loud"),
                ]),
                NSSegmentSwitchTracking::SelectOne,
                Some(app),
                Some(sel!(setupSection:)),
                c.mtm,
            )
        };
        segment.setAccessibilityLabel(Some(ns_string!("Part of the recording to compare")));
        segment.setSegmentDistribution(NSSegmentDistribution::FillEqually);
        c.add(&segment, MARGIN - 2., 197., BODY + 4., 30.);
        let tiles = (0..MAX_CHOICES).map(|i| Tile::new(&c, app, i)).collect();
        let back = c.button(app, "Back", sel!(setupBack:));
        back.setImage(symbol("chevron.left").as_deref());
        c.add(&back, AFTER_CANCEL - 8., FOOTER_ROW, 64., 30.);
        let original = c.button(app, "Original", sel!(setupPlay:));
        c.add(&original, AFTER_CANCEL + 64., FOOTER_ROW, 100., 30.);
        let status_x = AFTER_CANCEL + 172.;
        let status = c.paragraph(status_x, FOOTER_ROW, END - status_x - 146., 44., 12.);
        status.setAlignment(NSTextAlignment::Right);
        let (advance, fill) = c.primary(app, sel!(setupNarrow:), 130.);
        let apply = c.button(app, "Apply", sel!(setupChoose:));
        primary_style(&apply);
        apply.setImage(symbol("checkmark").as_deref());
        c.add(&apply, END - 130., FOOTER_ROW, 130., 34.);
        Self {
            view: c.view,
            details,
            segment,
            tiles,
            original,
            status,
            advance,
            fill,
            apply,
        }
    }
    fn render(&self, s: &State, current: &Compared) {
        let r = &current.round;
        let review = r.phase == Phase::Review;
        self.segment.setSelectedSegment(s.section as isize);
        let pending = s.job.is_some();
        self.segment.setEnabled(!pending);
        let color = if s.details { accent() } else { secondary() };
        self.details.setContentTintColor(Some(&color));
        self.details.setHidden(review);
        self.original.setHidden(review);
        self.original.setEnabled(!pending);
        self.original.setTag(r.cards.len() as isize);
        self.original.setImage(
            symbol(if s.playing == Some(r.cards.len()) {
                "stop.fill"
            } else {
                "play.fill"
            })
            .as_deref(),
        );
        for (i, tile) in self.tiles.iter().enumerate() {
            let visible = i < r.cards.len();
            tile.visible(visible);
            if visible {
                tile.render(s, current, i)
            }
        }
        let ready = review || (!pending && current.picks.len() == r.required());
        self.advance.setEnabled(ready);
        self.advance.setHidden(review);
        self.apply.setHidden(!review);
        self.fill.setAlphaValue(if ready { 1. } else { 0.4 });
        let action = match r.phase {
            Phase::Explore if r.required() == 2 => "Refine",
            Phase::Refine => "Final pair",
            _ => "Review",
        };
        self.advance.setTitle(&NSString::from_str(if pending {
            "Processing…"
        } else {
            action
        }));
        self.advance.setImage(symbol("arrow.right").as_deref());
        self.advance
            .setImagePosition(NSCellImagePosition::ImageRight);
        let status = if review {
            "Save for this microphone".into()
        } else if r.required() == 1 {
            if current.picks.is_empty() {
                "Choose one"
            } else {
                "1 selected"
            }
            .into()
        } else {
            format!("{} of {} selected", current.picks.len(), r.required())
        };
        show(
            &self.status,
            if s.message.is_empty() {
                &status
            } else {
                &s.message
            },
        );
        center_text(&self.status, FOOTER_ROW);
    }
}

pub(super) struct View {
    pub(super) root: Retained<NSView>,
    steps: Vec<Label>,
    cancel: Button,
    separator: Surface,
    title: Label,
    guide: Label,
    recording: Recording,
    comparison: Comparison,
}

impl View {
    pub(super) fn new(app: &App, root: &NSView) -> Self {
        let page = Canvas::new(app.mtm());
        // Only the tuning flow has a footer.
        page.surface(
            rect(0., 0., WIDTH, FOOTER_HEIGHT),
            &NSColor::colorWithSRGBRed_green_blue_alpha(41. / 255., 41. / 255., 44. / 255., 1.),
            0.,
        );
        page.surface(
            rect(0., FOOTER_HEIGHT, WIDTH, 1.),
            &NSColor::colorWithWhite_alpha(1., 0.10),
            0.,
        );
        let recording = Recording::new(app);
        let comparison = Comparison::new(app, title_row(root));
        page.view.addSubview(&recording.view);
        page.view.addSubview(&comparison.view);
        let cancel = page.button(app, "Cancel", sel!(setupCancel:));
        cancel.setKeyEquivalent(ns_string!("\u{1b}"));
        page.add(&cancel, MARGIN - 8., FOOTER_ROW, 60., 30.);
        let separator = page.surface(
            frame(AFTER_CANCEL - 20., FOOTER_ROW, 1., 18.),
            &NSColor::colorWithWhite_alpha(1., 0.16),
            0.,
        );
        let steps = ["Record", "Compare", "Decide"]
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let x = WIDTH / 2. - 185. + 140. * i as f64;
                if i != 0 {
                    page.surface(
                        frame(x - 43., 80., 36., 1.),
                        &NSColor::colorWithWhite_alpha(1., 0.17),
                        0.,
                    );
                }
                let label = page.label(name, x, 80., 90., 13., true);
                label.setAlignment(NSTextAlignment::Center);
                label
            })
            .collect();
        let title = page.centered("Record four short takes", 121., 23., true);
        let guide = page.centered("Use the microphone you use for calls.", 153., 13., false);
        guide.setTextColor(Some(&secondary()));
        page.view.setHidden(true);
        root.addSubview(&page.view);
        Self {
            root: page.view,
            cancel,
            separator,
            steps,
            title,
            guide,
            recording,
            comparison,
        }
    }
    pub(super) fn show_source(&self, name: &str) {
        self.recording.show_source(name);
    }

    pub(super) fn playhead(&self, s: &State) {
        if let (Some(i), Some(player)) = (s.playing, &s.player)
            && s.rounds.last().is_some_and(|c| i < c.round.cards.len())
        {
            let range = s.section();
            self.comparison.tiles[i].wave.play(Some(
                player.position().saturating_sub(range.start) as f64 / range.len().max(1) as f64,
            ));
        }
    }

    pub(super) fn render(&self, s: &State) {
        let current = s.rounds.last();
        self.recording.view.setHidden(current.is_some());
        self.comparison.view.setHidden(current.is_none());
        let retake = current.is_none() && s.retaking();
        self.cancel.setTitle(if retake {
            ns_string!("Cancel retake")
        } else {
            ns_string!("Cancel")
        });
        let extra = if retake { 38. } else { 0. };
        self.cancel
            .setFrame(frame(MARGIN - 8., FOOTER_ROW, 60. + extra, 30.));
        self.separator
            .setFrame(frame(AFTER_CANCEL - 20. + extra, FOOTER_ROW, 1., 18.));
        self.title.setHidden(current.is_none());
        self.guide.setHidden(current.is_none());
        let (active, title, guide) = if let Some(c) = current {
            self.comparison.render(s, c);
            self.playhead(s);
            match c.round.phase {
                Phase::Explore if c.round.required() == 1 => (
                    1,
                    "One distinct sound",
                    "Select the sample to review it against your original recording.",
                ),
                Phase::Explore => (
                    1,
                    "Pick two favorites",
                    "Play the same moment across samples. Select two cards to keep.",
                ),
                Phase::Refine => (
                    1,
                    "Which sounds closest?",
                    "Choose one version to fine-tune.",
                ),
                Phase::Decide => (
                    2,
                    "Choose your final sound",
                    "Compare your pick with a small adjustment to the settings.",
                ),
                Phase::Review => (
                    2,
                    "Your voice settings",
                    "Compare with the original. Apply to save these Smart settings.",
                ),
            }
        } else {
            self.recording.render(s);
            (0, "", "")
        };
        show(&self.title, title);
        show(&self.guide, guide);
        for (i, label) in self.steps.iter().enumerate() {
            let number = if i < active {
                "✓"
            } else {
                ["①", "②", "③"][i]
            };
            show(
                label,
                &format!("{number}  {}", ["Record", "Compare", "Decide"][i]),
            );
            let color = if i == active { accent() } else { secondary() };
            label.setTextColor(Some(&color));
        }
    }
}
