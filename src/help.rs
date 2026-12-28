use crate::{
    App,
    dsp::Settings,
    panel::{accent, rect},
};
use objc2::{MainThreadOnly, rc::Retained, sel};
use objc2_app_kit::*;
use objc2_foundation::{MainThreadMarker, NSRectEdge, NSString, ns_string};

#[derive(Clone, Copy)]
pub enum Topic {
    Recording,
    Gain,
    Boost,
    Threshold,
    Target,
    Processing,
    Rumble,
    Limiter,
}

struct CopyText {
    symbol: &'static str,
    explanation: &'static str,
    example: &'static str,
}

impl Topic {
    pub fn title(self, settings: Settings) -> &'static str {
        match self {
            Self::Recording => "Recording graph",
            Self::Gain => "Voice gain",
            Self::Boost if settings.smart => "Max boost",
            Self::Boost if settings.boost() > 24. => "High boost",
            Self::Boost => "Fixed boost",
            Self::Threshold => "Boost threshold",
            Self::Target => "Target loudness",
            Self::Processing => "Audio processing",
            Self::Rumble => "Reduce rumble",
            Self::Limiter => "Peak limiter",
        }
    }

    fn text(self, smart: bool) -> CopyText {
        match self {
            Self::Recording => CopyText {
                symbol: "chart.xyaxis.line",
                explanation: "Input shows your voice before gain. Held level remembers louder words. Output shows what you hear. Smart chooses a boost, then eases the applied gain toward it. Limiter cut shows how much the limiter takes back.",
                example: "Say a loud word, then a soft one. Click the soft word and zoom in. While the held level is high, Smart keeps the boost low. Use the arrow keys to step 1 ms and Space to play or pause.",
            },
            Self::Gain => CopyText {
                symbol: "waveform",
                explanation: "Smart adds more volume when you speak softly and backs off as you get louder. Manual adds the same amount to every sound.",
                example: "If you lean back during a call, Smart can lift your quieter words. Manual leaves the difference in volume intact.",
            },
            Self::Boost if smart => CopyText {
                symbol: "speaker.wave.3",
                explanation: "This sets the most volume Smart can add. It uses less when your voice is already loud enough.",
                example: "If quiet words are hard to hear and Boost keeps hitting this limit, raise it a little. Listen for extra room noise.",
            },
            Self::Boost => CopyText {
                symbol: "speaker.wave.3",
                explanation: "Manual adds this much gain to everything the microphone picks up. High gain can make room noise louder and trigger the limiter often.",
                example: "Adding 6 dB lifts your voice and a computer fan by the same amount. Switch to Smart to ease off during pauses.",
            },
            Self::Threshold => CopyText {
                symbol: "waveform.path",
                explanation: "Smart starts adding volume above this input level. Below it, the extra boost fades away. You can still hear the original sound.",
                example: "If a computer fan or room hiss gets louder between words, check Input RMS during a pause. Set the threshold a few dB above it.",
            },
            Self::Target => CopyText {
                symbol: "scope",
                explanation: "Smart aims for this average voice level. It adds less gain as you approach the target. Brief peaks can still go higher.",
                example: "If you sound too quiet on calls, try raising the target from −18 to −15 dBFS.",
            },
            Self::Processing => CopyText {
                symbol: "slider.horizontal.3",
                explanation: "Mic Lift can reduce deep bass before boosting your voice and limit peaks afterward. Both controls work in Smart and Manual.",
                example: "Try Reduce rumble for a low, steady hum and Peak limiter for a sudden cough or laugh.",
            },
            Self::Rumble => CopyText {
                symbol: "wind",
                explanation: "A 75 Hz low cut softens deep sounds like desk vibrations, wind noise and footsteps, even while you speak.",
                example: "Turn this on if you hear an air conditioner rumbling under your voice. Turn it off if your voice sounds too thin.",
            },
            Self::Limiter => CopyText {
                symbol: "speaker.wave.2",
                explanation: "The limiter briefly turns down sudden loud sounds. Use the slider to set the highest output level it allows. With the limiter off, a guard still caps peaks at 0 dBFS.",
                example: "Set the slider to −2 dBFS. If a cough or laugh would reach 0 dBFS, the limiter turns it down by 2 dB, then lets the volume recover.",
            },
        }
    }
}

pub struct Help {
    topics: Vec<Topic>,
    popover: Retained<NSPopover>,
}

impl Help {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let popover = NSPopover::new(mtm);
        popover.setBehavior(NSPopoverBehavior::Transient);
        popover.setAppearance(
            NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref(),
        );
        Self {
            topics: Vec::new(),
            popover,
        }
    }

    pub fn button(&mut self, app: &App, topic: Topic) -> Retained<NSButton> {
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                ns_string!(""),
                Some(app),
                Some(sel!(settingHelp:)),
                app.mtm(),
            )
        };
        button.setTag(self.topics.len() as isize);
        self.topics.push(topic);
        button.setBordered(false);
        button.setImagePosition(NSCellImagePosition::ImageOnly);
        button.setImage(
            NSImage::imageWithSystemSymbolName_accessibilityDescription(
                ns_string!("info.circle"),
                None,
            )
            .as_deref(),
        );
        button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        button.setAccessibilityLabel(Some(&NSString::from_str(&format!(
            "About {}",
            topic.title(Settings::default())
        ))));
        button
    }

    pub fn show(&self, sender: &NSButton, settings: Settings) {
        let Some(&topic) = self.topics.get(sender.tag() as usize) else {
            return;
        };
        let mtm = sender.mtm();
        let view = content(mtm, topic, settings);
        let controller = NSViewController::new(mtm);
        controller.setView(&view);
        self.popover.setContentViewController(Some(&controller));
        self.popover.setContentSize(view.frame().size);
        self.popover.showRelativeToRect_ofView_preferredEdge(
            sender.bounds(),
            sender,
            NSRectEdge::MinY,
        );
    }
}

fn content(mtm: MainThreadMarker, topic: Topic, settings: Settings) -> Retained<NSView> {
    const WIDTH: f64 = 326.;
    const PAD: f64 = 18.;
    const BODY: f64 = WIDTH - 2. * PAD;
    let text = topic.text(settings.smart);
    let paragraph = |value: &str| {
        let label = NSTextField::wrappingLabelWithString(&NSString::from_str(value), mtm);
        label.setFont(Some(&NSFont::systemFontOfSize(13.)));
        label.setPreferredMaxLayoutWidth(BODY - 4.);
        label.setTextColor(Some(&NSColor::labelColor()));
        label
    };
    let heading = |value: &str, size| {
        let label = NSTextField::labelWithString(&NSString::from_str(value), mtm);
        label.setFont(Some(&NSFont::systemFontOfSize_weight(size, unsafe {
            NSFontWeightSemibold
        })));
        label
    };
    let title = heading(topic.title(settings), 16.);
    let body = paragraph(text.explanation);
    let caption = heading("Example", 12.);
    caption.setTextColor(Some(&accent()));
    let example = paragraph(text.example);
    let example_height = example.fittingSize().height.ceil();
    let body_height = body.fittingSize().height.ceil();
    let separator = PAD + example_height + 34.;
    let height = separator + 13. + body_height + 10. + 22. + PAD;
    let view = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., WIDTH, height));
    let icon = NSImageView::new(mtm);
    icon.setImage(
        NSImage::imageWithSystemSymbolName_accessibilityDescription(
            &NSString::from_str(text.symbol),
            None,
        )
        .as_deref(),
    );
    icon.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    icon.setContentTintColor(Some(&accent()));
    icon.setFrame(rect(PAD + 1., height - PAD - 22., 22., 22.));
    view.addSubview(&icon);
    title.setFrame(rect(PAD + 30., height - PAD - 22., BODY - 30., 22.));
    view.addSubview(&title);
    body.setFrame(rect(PAD, separator + 13., BODY, body_height));
    view.addSubview(&body);
    let rule = NSBox::new(mtm);
    rule.setBoxType(NSBoxType::Separator);
    rule.setFrame(rect(PAD + 2., separator, BODY - 4., 1.));
    view.addSubview(&rule);
    caption.setFrame(rect(PAD, PAD + example_height + 5., BODY, 16.));
    view.addSubview(&caption);
    example.setFrame(rect(PAD, PAD, BODY, example_height));
    view.addSubview(&example);
    view
}
