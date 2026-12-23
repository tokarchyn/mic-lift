use crate::{
    audio::{Preview, Recorder},
    canvas::{Button, Label, set_icon},
    devices,
    dsp::{Settings, db},
    panel::secondary,
    tune::{self, WINDOW_SECONDS},
    waveform::Waveform,
};
use objc2::rc::Retained;
use objc2_app_kit::NSColor;
use objc2_foundation::NSString;
use std::{cell::RefCell, ops::Range, sync::Arc};

const RATE: f64 = 48000.;
const SETTLE_WINDOWS: usize = 5;
const SPEECH_WINDOWS: usize = 6;
const QUIET_WINDOWS: usize = 4;
const CONTRAST: f32 = 10.;
const VOICE_POSITION: f32 = 0.4;
const DIGITAL_SILENCE: f32 = -90.;
const QUIETEST_ROOM: f32 = -70.;
const END_PAUSE: f64 = 1.2;
const LEAD_IN: f64 = 0.3;
const TAIL: f64 = 0.5;
const SILENT_SECONDS: f64 = 8.;
const MAX_SECONDS: f64 = 15.;
const RECENT_WINDOWS: usize = 80;
pub const STATUS_HEIGHT: f64 = 34.;

const INVITE: &str = "Say something and hear how you sound.";
const LISTENING: &str = "Say something, then pause to hear it.";
const UNHEARD: &str = "Mic Lift didn’t hear you. Check your microphone and record again.";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Progress {
    Waiting,
    Speaking,
    Done,
    Unheard,
}

struct Phrase {
    rate: f64,
    samples: Vec<f32>,
    levels: Vec<f32>,
}

impl Phrase {
    fn new(rate: f64) -> Self {
        Self {
            rate,
            samples: vec![],
            levels: vec![],
        }
    }

    fn window(&self) -> usize {
        (self.rate * WINDOW_SECONDS) as usize
    }

    fn feed(&mut self, chunk: &[f32]) {
        self.samples.extend_from_slice(chunk);
        let size = self.window();
        let complete = self.samples.len() / size * size;
        let measured = self.levels.len() * size;
        self.levels
            .extend(tune::windows(&self.samples[measured..complete], size));
    }

    fn voice(&self) -> Option<Range<usize>> {
        let levels = self.levels.get(SETTLE_WINDOWS..)?;
        let started = levels.iter().position(|&level| level > DIGITAL_SILENCE)?;
        let mut sorted = levels[started..].to_vec();
        sorted.sort_by(f32::total_cmp);
        let loud = sorted[sorted.len().checked_sub(SPEECH_WINDOWS)?];
        let quiet = sorted[QUIET_WINDOWS - 1].max(QUIETEST_ROOM);
        if loud - quiet < CONTRAST {
            return None;
        }
        let threshold = quiet + VOICE_POSITION * (loud - quiet);
        let voiced = |pair: &[f32]| pair.iter().all(|&level| level >= threshold);
        let first = levels.windows(2).position(voiced)?;
        let last = levels.windows(2).rposition(voiced)? + 2;
        Some(SETTLE_WINDOWS + first..SETTLE_WINDOWS + last)
    }

    fn progress(&self) -> Progress {
        let seconds = |windows: usize| windows as f64 * WINDOW_SECONDS;
        let length = self.levels.len();
        match self.voice() {
            Some(voice)
                if seconds(length - voice.end) >= END_PAUSE || seconds(length) >= MAX_SECONDS =>
            {
                Progress::Done
            }
            Some(_) => Progress::Speaking,
            None if seconds(length) >= SILENT_SECONDS => Progress::Unheard,
            None => Progress::Waiting,
        }
    }

    fn recent(&self) -> [f32; RECENT_WINDOWS] {
        let mut recent = [db(0.); RECENT_WINDOWS];
        for (shown, &level) in recent.iter_mut().rev().zip(self.levels.iter().rev()) {
            *shown = level;
        }
        recent
    }

    fn clip(&self) -> Vec<f32> {
        let end = self.samples.len();
        let frames = |seconds: f64| (seconds * self.rate) as usize;
        let spoken = self.voice().map_or(0..end, |voice| {
            let start = (voice.start * self.window()).saturating_sub(frames(LEAD_IN));
            start..(voice.end * self.window() + frames(TAIL)).min(end)
        });
        tune::resample(&self.samples[spoken], self.rate, RATE)
    }
}

#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    Recording(Recorder, Phrase),
    Playing(Preview),
}

#[derive(Default)]
struct State {
    stage: Stage,
    heard: Option<u32>,
    mic: Option<u32>,
    clip: Arc<Vec<f32>>,
    settings: Option<Settings>,
    levels: Vec<f32>,
    limiting: Vec<f32>,
    message: String,
}

impl State {
    fn processing(&self) -> Settings {
        self.settings.unwrap_or(Settings::UNTOUCHED)
    }

    fn forget(&mut self) {
        *self = Self {
            heard: self.heard,
            mic: self.mic,
            settings: self.settings,
            ..Self::default()
        };
    }

    fn follow(&mut self, heard: Option<u32>) {
        if self.heard == heard {
            return;
        }
        self.heard = heard;
        self.message.clear();
        if heard.is_some() && self.mic != heard {
            self.mic = heard;
            self.forget();
        }
    }

    fn measure(&mut self) {
        let window = (RATE * WINDOW_SECONDS) as usize;
        let heard = tune::render(&self.clip, RATE, self.processing(), window);
        self.levels = tune::windows(&heard.samples, window);
        self.limiting = heard.limiting;
    }

    fn play(&mut self, position: usize) {
        self.message.clear();
        self.stage = Stage::Idle;
        let started = devices::speakers()
            .map_err(String::from)
            .and_then(|output| {
                let settings = self.processing();
                Preview::start(output, RATE, self.clip.clone(), position, settings).map_err(
                    |code| format!("Audio error {code} while playing. Check the sound output."),
                )
            });
        match started {
            Ok(preview) => self.stage = Stage::Playing(preview),
            Err(message) => self.message = message,
        }
    }

    fn fail(&mut self, message: &str) {
        self.stage = Stage::Idle;
        self.message = message.into();
    }
}

pub struct Controls {
    pub record: Button,
    pub play: Button,
    pub status: Label,
    pub wave: Retained<Waveform>,
}

pub struct Hear {
    ui: Controls,
    state: RefCell<State>,
}

impl Hear {
    pub fn new(ui: Controls) -> Self {
        let hear = Self {
            ui,
            state: RefCell::default(),
        };
        hear.render();
        hear
    }

    pub fn busy(&self) -> bool {
        !matches!(self.state.borrow().stage, Stage::Idle)
    }

    pub fn record(&self, source: impl FnOnce() -> Result<(u32, f64), String>) {
        if matches!(self.state.borrow().stage, Stage::Recording(..)) {
            self.finish();
            return;
        }
        let mut s = self.state.borrow_mut();
        s.message.clear();
        s.stage = Stage::Idle;
        let started = source().and_then(|(mic, rate)| {
            Recorder::start(mic, rate)
                .map(|recorder| Stage::Recording(recorder, Phrase::new(rate)))
                .map_err(|code| format!("Audio error {code}. Reconnect the microphone."))
        });
        match started {
            Ok(stage) => s.stage = stage,
            Err(message) => s.message = message,
        }
        drop(s);
        self.render();
    }

    pub fn play(&self) {
        let mut s = self.state.borrow_mut();
        match s.stage {
            Stage::Playing(_) => s.stage = Stage::Idle,
            Stage::Idle if !s.clip.is_empty() => s.play(0),
            _ => {}
        }
        drop(s);
        self.render();
    }

    pub fn stop(&self) {
        self.state.borrow_mut().stage = Stage::Idle;
        self.render();
    }

    pub fn discard(&self) {
        self.state.borrow_mut().forget();
        self.render();
    }

    pub fn follow(&self, heard: Option<u32>) {
        self.state.borrow_mut().follow(heard);
        self.render();
    }

    pub fn apply(&self, settings: Option<Settings>) {
        let mut s = self.state.borrow_mut();
        if s.settings == settings {
            return;
        }
        s.settings = settings;
        s.message.clear();
        if let Stage::Playing(preview) = &s.stage {
            preview.apply(s.processing());
        }
        if !s.clip.is_empty() {
            s.measure();
        }
        drop(s);
        self.render();
    }

    pub fn tick(&self) {
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        let progress = match &mut s.stage {
            Stage::Idle => return,
            Stage::Playing(preview) => {
                let position = preview.position();
                match devices::speakers() {
                    _ if preview.finished() => s.stage = Stage::Idle,
                    Ok(output) if output != preview.output => s.play(position),
                    Ok(_) if !preview.failed() => {}
                    _ => s.fail("Playback stopped because the sound output changed."),
                }
                None
            }
            Stage::Recording(recorder, phrase) => match recorder.take() {
                Ok(chunk) => {
                    phrase.feed(&chunk);
                    Some(phrase.progress())
                }
                Err(message) => {
                    s.fail(message);
                    None
                }
            },
        };
        if progress == Some(Progress::Unheard) {
            s.fail(UNHEARD);
        }
        drop(guard);
        if progress == Some(Progress::Done) {
            self.finish();
        } else {
            self.render();
        }
    }

    fn finish(&self) {
        let mut s = self.state.borrow_mut();
        let Stage::Recording(recorder, phrase) = std::mem::take(&mut s.stage) else {
            return;
        };
        drop(recorder);
        if phrase.levels.len() > SETTLE_WINDOWS {
            s.clip = Arc::new(phrase.clip());
            s.measure();
            s.play(0);
        }
        drop(s);
        self.render();
    }

    fn render(&self) {
        let s = self.state.borrow();
        let ui = &self.ui;
        let recorded = !s.clip.is_empty();
        let (recording, playing) = match &s.stage {
            Stage::Idle => (false, None),
            Stage::Recording(..) => (true, None),
            Stage::Playing(preview) => {
                (false, Some(preview.position() as f64 / s.clip.len() as f64))
            }
        };
        let status = match &s.stage {
            _ if !s.message.is_empty() => Some(s.message.as_str()),
            Stage::Recording(_, phrase) if phrase.voice().is_none() => Some(LISTENING),
            Stage::Idle if !recorded => Some(INVITE),
            _ => None,
        };
        if let Stage::Recording(_, phrase) = &s.stage {
            ui.wave.show(&phrase.recent(), &[], false);
        } else {
            ui.wave.show(&s.levels, &s.limiting, s.settings.is_some());
        }
        ui.wave.play(playing);
        ui.wave.setHidden(status.is_some());
        ui.status.setHidden(status.is_none());
        let text = NSString::from_str(status.unwrap_or_default());
        ui.status.setStringValue(&text);
        ui.status.setToolTip(Some(&text));
        let color = if s.message.is_empty() {
            secondary()
        } else {
            NSColor::systemOrangeColor()
        };
        ui.status.setTextColor(Some(&color));
        let mut frame = ui.status.frame();
        let center = frame.origin.y + frame.size.height / 2.;
        frame.size.height = ui.status.fittingSize().height.min(STATUS_HEIGHT);
        frame.origin.y = center - frame.size.height / 2.;
        ui.status.setFrame(frame);
        let show = |button: &Button, on: bool, idle: (&str, &str)| {
            let (title, image) = if on { ("Stop", "stop.fill") } else { idle };
            if button.title().to_string().trim_start() != title {
                button.setTitle(&NSString::from_str(title));
                set_icon(button, image);
            }
        };
        show(&ui.record, recording, ("Record", "record.circle"));
        show(&ui.play, playing.is_some(), ("Play", "play.fill"));
        ui.play.setHidden(!recorded || recording);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: f32 = 0.0006;
    const VOICE: f32 = 0.03;

    fn recorded(rate: f64, parts: &[(f32, f64)]) -> (Phrase, Progress) {
        let mut phrase = Phrase::new(rate);
        let mut progress = Progress::Waiting;
        for &(amplitude, seconds) in parts {
            let mut left = (seconds * rate) as usize;
            while left > 0 && !matches!(progress, Progress::Done | Progress::Unheard) {
                let count = left.min((rate * 0.06) as usize);
                let start = phrase.samples.len();
                let chunk: Vec<f32> = (start..start + count)
                    .map(|i| if i % 2 == 0 { amplitude } else { -amplitude })
                    .collect();
                phrase.feed(&chunk);
                progress = phrase.progress();
                left -= count;
            }
        }
        (phrase, progress)
    }

    fn seconds(phrase: &Phrase) -> f64 {
        phrase.samples.len() as f64 / phrase.rate
    }

    #[test]
    fn a_recording_stays_until_apps_hear_another_microphone() {
        let mut s = State::default();
        s.follow(Some(1));
        s.settings = Some(Settings::default());
        s.clip = Arc::new(vec![VOICE; 10]);
        for heard in [None, Some(1), Some(1)] {
            s.message = "Muted".into();
            let changed = s.heard != heard;
            s.follow(heard);
            assert_eq!(s.message.is_empty(), changed);
            assert_eq!(s.clip.len(), 10);
        }
        s.follow(Some(2));
        assert!(s.clip.is_empty());
        assert_eq!(s.settings, Some(Settings::default()));
    }

    #[test]
    fn a_pause_ends_the_recording_and_only_the_voice_is_kept() {
        for rate in [16000., 44100., 48000., 96000.] {
            let (phrase, progress) = recorded(rate, &[(ROOM, 2.), (VOICE, 1.5), (ROOM, 9.)]);
            assert_eq!(progress, Progress::Done);
            assert!((seconds(&phrase) - 4.7).abs() < 0.15);
            let kept = phrase.clip().len() as f64 / RATE;
            assert!((kept - (LEAD_IN + 1.5 + TAIL)).abs() < 0.15, "{kept}");
        }
    }

    #[test]
    fn short_gaps_between_words_dont_end_the_recording() {
        let sentence = [
            (VOICE, 0.6),
            (ROOM, 0.8),
            (VOICE, 0.6),
            (ROOM, 0.8),
            (VOICE, 0.6),
        ];
        let (phrase, progress) = recorded(RATE, &sentence);
        assert_eq!(progress, Progress::Speaking);
        assert!((seconds(&phrase) - 3.4).abs() < 0.01);
        let (_, progress) = recorded(RATE, &[&sentence[..], &[(ROOM, 1.4)]].concat());
        assert_eq!(progress, Progress::Done);
    }

    #[test]
    fn speaking_right_away_keeps_the_first_word() {
        let (phrase, progress) = recorded(RATE, &[(VOICE, 1.), (ROOM, 2.)]);
        assert_eq!(progress, Progress::Done);
        assert_eq!(phrase.clip()[0], VOICE);
    }

    #[test]
    fn a_quiet_voice_in_a_noisy_room_is_heard() {
        let (_, progress) = recorded(RATE, &[(0.004, 1.), (0.016, 1.), (0.004, 2.)]);
        assert_eq!(progress, Progress::Done);
    }

    #[test]
    fn silence_and_a_click_are_not_a_voice() {
        for parts in [
            &[(0., 9.)][..],
            &[(ROOM, 9.)],
            &[(ROOM, 1.), (0.5, 0.1), (ROOM, 9.)],
            &[(0., 0.2), (ROOM, 9.)],
        ] {
            let (phrase, progress) = recorded(RATE, parts);
            assert_eq!(progress, Progress::Unheard);
            assert!((seconds(&phrase) - SILENT_SECONDS).abs() < 0.1);
        }
    }

    #[test]
    fn microphones_that_gate_pauses_to_digital_silence_still_end() {
        let words = [(0., 1.), (0.01, 0.3), (VOICE, 0.6), (0.01, 0.3), (0., 3.)];
        let (phrase, progress) = recorded(RATE, &words);
        assert_eq!(progress, Progress::Done);
        assert!(seconds(&phrase) < 3.6);
    }

    #[test]
    fn talking_without_a_pause_stops_at_the_limit() {
        let (phrase, progress) = recorded(RATE, &[(ROOM, 0.5), (VOICE, 30.)]);
        assert_eq!(progress, Progress::Done);
        assert!((seconds(&phrase) - MAX_SECONDS).abs() < 0.1);
    }
}
