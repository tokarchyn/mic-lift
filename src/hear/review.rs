use super::{Graph, RATE, Stage, State, graph, show_action};
use crate::{
    App,
    canvas::{Button, Label, set_icon},
    help::{Help, Topic},
    panel::{MARGIN, WIDTH, accent, rect, secondary},
    waveform::Waveform,
};
use objc2::{MainThreadOnly, rc::Retained, sel};
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSRect, NSString, ns_string};

pub struct Review {
    pub view: Retained<NSView>,
    pub(super) listen: Retained<NSSegmentedControl>,
    preview: Label,
    pub(super) input: Label,
    graph: Retained<Graph>,
    zoom: Button,
    play: Button,
    record: Button,
    start: Button,
    start_fill: Retained<NSBox>,
    back: Button,
    pub(super) auto_stop: Button,
    pub live_wave: Retained<Waveform>,
    time: Label,
    guide: Label,
    prompt: Label,
    wave: Retained<Waveform>,
}

impl Review {
    pub fn new(app: &App, help: &mut Help, frame: NSRect) -> Self {
        let mtm = app.mtm();
        let view = NSView::initWithFrame(NSView::alloc(mtm), frame);
        let h = frame.size.height;
        let body = WIDTH - 2. * MARGIN;
        let header = h - 68.;
        let label = |text: &str, x, y, width, size, bold| {
            let item = NSTextField::labelWithString(&NSString::from_str(text), mtm);
            let weight = if bold {
                unsafe { NSFontWeightSemibold }
            } else {
                unsafe { NSFontWeightRegular }
            };
            item.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
            if !bold {
                item.setTextColor(Some(&secondary()));
            }
            item.setFrame(rect(x, y - 10., width, 20.));
            view.addSubview(&item);
            item
        };
        let button = |title: &str, action, frame| {
            let item = unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(title),
                    Some(app),
                    Some(action),
                    mtm,
                )
            };
            item.setFrame(frame);
            view.addSubview(&item);
            item
        };
        let back = button(
            "Back",
            sel!(toggleConfiguration:),
            rect(MARGIN - 3., header - 15., 78., 30.),
        );
        back.setImagePosition(NSCellImagePosition::ImageLeft);
        back.setImageHugsTitle(true);
        set_icon(&back, "chevron.left");
        back.setToolTip(Some(ns_string!("Return to the microphone controls.")));
        let title_x = MARGIN + 90.;
        let title = label("Configure enhancement", title_x, header, 218., 17., true);
        let info = help.button(app, Topic::Recording);
        info.setFrame(rect(
            title_x + title.fittingSize().width + 2.,
            header - 11.,
            22.,
            22.,
        ));
        view.addSubview(&info);
        let input = label(
            "No microphone available",
            363.,
            header - 1.,
            WIDTH - MARGIN - 363.,
            13.,
            false,
        );
        input.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        input.setAlignment(NSTextAlignment::Right);
        let preview = label("Preview", 394., header - 2., 58., 13., false);
        let listen = unsafe {
            NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
                &NSArray::from_slice(&[ns_string!("Original"), ns_string!("Enhanced")]),
                NSSegmentSwitchTracking::SelectOne,
                Some(app),
                Some(sel!(hearListen:)),
                mtm,
            )
        };
        listen.setSegmentDistribution(NSSegmentDistribution::FillEqually);
        listen.setAccessibilityLabel(Some(ns_string!("Recording preview")));
        listen.setToolTip(Some(ns_string!(
            "Compare the same recording with and without your settings. This only changes playback."
        )));
        listen.setFrame(rect(454., header - 14., 196., 28.));
        view.addSubview(&listen);
        let center = header / 2.;
        let live_wave = Waveform::new(
            mtm,
            rect(MARGIN + 54., center - 8., body - 108., 36.),
            usize::MAX,
        );
        view.addSubview(&live_wave);
        let graph = Graph::new(mtm, rect(MARGIN, 78., body, h - 168.));
        view.addSubview(&graph);
        let prompt = NSTextField::wrappingLabelWithString(ns_string!(""), mtm);
        prompt.setFont(Some(&NSFont::systemFontOfSize(14.)));
        prompt.setAlignment(NSTextAlignment::Center);
        prompt.setPreferredMaxLayoutWidth(body - 96.);
        prompt.setFrame(rect(MARGIN + 48., center + 33., body - 96., 48.));
        view.addSubview(&prompt);

        let play = button("Play", sel!(hearPlay:), rect(MARGIN - 2., 34., 86., 32.));
        play.setImagePosition(NSCellImagePosition::ImageLeft);
        play.setImageHugsTitle(true);
        play.setContentTintColor(Some(&accent()));
        set_icon(&play, "play.fill");
        let time = label("", 124., 47., 137., 13., false);
        time.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
            13.,
            unsafe { NSFontWeightMedium },
        )));
        time.setTextColor(Some(&NSColor::labelColor()));
        let wave = Waveform::new(mtm, NSRect::ZERO, usize::MAX);
        view.addSubview(&wave);
        let zoom = button("Zoom in", sel!(hearZoom:), rect(420., 34., 98., 32.));
        let record = button(
            "Record again",
            sel!(hearRecord:),
            rect(526., 34., 128., 32.),
        );
        record.setImagePosition(NSCellImagePosition::ImageLeft);
        record.setImageHugsTitle(true);
        set_icon(&record, "record.circle");
        let start_frame = rect((WIDTH - 144.) / 2., center - 58., 144., 34.);
        let start_fill = NSBox::new(mtm);
        start_fill.setBoxType(NSBoxType::Custom);
        start_fill.setTitlePosition(NSTitlePosition::NoTitle);
        start_fill.setBorderWidth(0.);
        start_fill.setCornerRadius(10.);
        start_fill.setFillColor(&accent());
        start_fill.setFrame(start_frame);
        view.addSubview(&start_fill);
        let start = button("Record", sel!(hearRecord:), start_frame);
        crate::canvas::primary_style(&start);
        set_icon(&start, "record.circle");
        let auto_stop = unsafe {
            NSButton::checkboxWithTitle_target_action(
                ns_string!("Stop after a pause"),
                None,
                None,
                mtm,
            )
        };
        auto_stop.setToolTip(Some(ns_string!(
            "Stop after 1.2 seconds of quiet and trim silence around your voice."
        )));
        auto_stop.sizeToFit();
        let size = auto_stop.frame().size;
        auto_stop.setFrame(rect(
            (WIDTH - size.width) / 2.,
            center - 88.,
            size.width,
            size.height,
        ));
        view.addSubview(&auto_stop);
        let guide = label("", MARGIN, 13., body, 12., false);
        guide.setAlignment(NSTextAlignment::Center);
        Self {
            view,
            preview,
            input,
            listen,
            graph,
            play,
            zoom,
            record,
            start,
            start_fill,
            back,
            auto_stop,
            live_wave,
            time,
            guide,
            prompt,
            wave,
        }
    }

    // Only the time, waveform cursor and graph follow the audio clock.
    pub(super) fn track(&self, s: &State, position: usize) {
        let seconds = position as f64 / RATE;
        let total = s.clip.len() as f64 / RATE;
        self.time
            .setStringValue(&NSString::from_str(&format!("{seconds:.3} / {total:.3} s")));
        self.wave.play(Some(seconds / total));
        self.graph.show(
            &s.analysis.points,
            position,
            s.zoom,
            matches!(s.stage, Stage::Playing(_)),
        );
    }

    pub(super) fn render(&self, s: &State, position: usize) {
        let recording = matches!(s.stage, Stage::Recording(..));
        let playing = matches!(s.stage, Stage::Playing(_));
        let ready = !recording && !s.clip.is_empty();
        let center = (self.view.bounds().size.height - 68.) / 2.;
        self.back.setEnabled(!recording);
        self.auto_stop.setHidden(ready);
        let idle = !ready && !recording;
        if self.live_wave.isHidden() && idle {
            self.live_wave.clear_peaks();
        }
        self.live_wave.setHidden(!idle);
        self.graph.setHidden(!ready);
        self.play.setHidden(!ready);
        self.input.setHidden(ready);
        self.preview.setHidden(!ready);
        self.listen.setHidden(!ready);
        self.listen
            .setSelectedSegment(if s.original { 0 } else { 1 });
        self.zoom
            .setHidden(!ready || s.analysis.points.len() <= graph::DETAIL);
        self.prompt.setHidden(ready);
        self.wave.setHidden(!ready && !recording);
        self.time.setHidden(!ready);
        self.record.setHidden(!ready);
        self.start.setHidden(ready);
        self.start_fill.setHidden(ready);
        self.wave.set_overview(ready);
        self.wave.setToolTip(
            ready.then_some(ns_string!("Drag to move anywhere in the full recording.")),
        );
        let hint = if let Stage::Recording(_, phrase) = &s.stage {
            show_action(&self.start, ("Stop", "stop.fill"));
            let elapsed = phrase.samples.len() as f64 / phrase.rate;
            self.prompt.setStringValue(&NSString::from_str(&format!(
                "Recording   {elapsed:.1} / 15 s"
            )));
            self.wave.setFrame(rect(
                MARGIN + 54.,
                center - 8.,
                WIDTH - 2. * (MARGIN + 54.),
                36.,
            ));
            self.wave.show(&phrase.recent(), &[], true);
            self.wave.play(None);
            if self.auto_stop.state() == 1 {
                "Pause for a moment to hear your recording, or click Stop."
            } else {
                "Pauses are kept. Click Stop to listen, or record for up to 15 seconds."
            }
        } else if ready {
            show_action(
                &self.play,
                if playing {
                    ("Pause", "pause.fill")
                } else {
                    ("Play", "play.fill")
                },
            );
            self.zoom.setTitle(if s.zoom {
                ns_string!("Full clip")
            } else {
                ns_string!("Zoom in")
            });
            self.zoom.setToolTip(Some(if s.zoom {
                ns_string!("Show the full recording.")
            } else {
                ns_string!("Show 250 milliseconds around the playhead.")
            }));
            self.wave.setFrame(rect(264., 36., 144., 26.));
            self.wave
                .show(&s.analysis.levels, &s.analysis.limiting, !s.original);
            self.track(s, position);
            if s.original {
                "Original plays the unprocessed recording. Choose Enhanced to hear your settings."
            } else if playing {
                "Drag to a word to listen again. Pause to see why the gain changes."
            } else if position == 0 {
                "Click a word to inspect the gain. Use the arrow keys to step 1 ms or Space to play."
            } else {
                s.analysis.explanation(position, s.settings)
            }
        } else {
            self.graph.clear();
            show_action(&self.start, ("Record", "record.circle"));
            self.prompt.setStringValue(ns_string!("Record a phrase, pause, then speak more softly.\nCompare the original with your enhanced voice."));
            "Record up to 15 seconds. Closing the window clears the recording."
        };
        let (text, color) = if s.message.is_empty() {
            (hint, secondary())
        } else {
            (s.message.as_str(), NSColor::systemOrangeColor())
        };
        let text = NSString::from_str(text);
        self.guide.setStringValue(&text);
        self.guide.setToolTip(Some(&text));
        self.guide.setTextColor(Some(&color));
    }
}
