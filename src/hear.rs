mod graph;
mod review;
use crate::{
    audio::{Preview, Recorder},
    canvas::{Button, set_icon},
    devices,
    dsp::{Settings, db},
    tune::{self, WINDOW_SECONDS},
    waveform::Waveform,
};
use graph::Analysis;
pub use graph::Graph;
use objc2_foundation::NSString;
pub use review::Review;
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

    fn capture(&mut self, chunk: &[f32], auto_stop: bool) -> Progress {
        let limit = (self.rate * MAX_SECONDS) as usize;
        self.feed(&chunk[..chunk.len().min(limit - self.samples.len())]);
        if self.samples.len() == limit {
            Progress::Done
        } else if auto_stop {
            self.progress()
        } else {
            Progress::Speaking
        }
    }

    fn recent(&self) -> [f32; RECENT_WINDOWS] {
        let mut recent = [db(0.); RECENT_WINDOWS];
        for (shown, &level) in recent.iter_mut().rev().zip(self.levels.iter().rev()) {
            *shown = level;
        }
        recent
    }

    fn clip(&self, auto_stop: bool) -> Vec<f32> {
        if !auto_stop {
            return tune::resample(&self.samples, self.rate, RATE);
        }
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
    settings: Settings,
    original: bool,
    zoom: bool,
    cue: usize,
    resume: bool,
    analysis: Analysis,
    message: String,
}

impl State {
    fn processing(&self) -> Settings {
        if self.original {
            Settings::UNTOUCHED
        } else {
            self.settings
        }
    }

    fn reprocess(&mut self, previous: Settings) {
        let settings = self.processing();
        if settings == previous {
            return;
        }
        if let Stage::Playing(preview) = &self.stage {
            preview.apply(settings);
        }
        if !self.clip.is_empty() {
            self.measure();
        }
    }

    fn forget(&mut self) {
        *self = Self {
            heard: self.heard,
            mic: self.mic,
            settings: self.settings,
            original: self.original,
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
        self.analysis = Analysis::new(&self.clip, self.processing());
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

fn show_action(button: &Button, (title, image): (&str, &str)) {
    if button.title().to_string().trim_start() != title {
        button.setTitle(&NSString::from_str(title));
        set_icon(button, image);
    }
}

pub struct Hear {
    ui: Review,
    state: RefCell<State>,
}

impl Hear {
    pub fn new(ui: Review) -> Self {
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

    pub fn graph_playing(&self) -> bool {
        let s = self.state.borrow();
        matches!(s.stage, Stage::Playing(_))
    }

    pub fn record(&self, source: impl FnOnce() -> Result<(u32, f64), String>) {
        if matches!(self.state.borrow().stage, Stage::Recording(..)) {
            self.finish();
            return;
        }
        let mut s = self.state.borrow_mut();
        s.message.clear();
        s.resume = false;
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
        match &s.stage {
            Stage::Playing(preview) => {
                let position = preview.position();
                s.cue = position.min(s.clip.len() - 1);
                s.stage = Stage::Idle;
            }
            Stage::Idle if !s.clip.is_empty() => {
                let start = s.cue;
                s.play(start);
            }
            _ => {}
        }
        drop(s);
        self.render();
    }

    pub fn stop(&self) {
        let mut s = self.state.borrow_mut();
        if let Stage::Playing(preview) = &s.stage {
            s.cue = preview.position().min(s.clip.len() - 1);
        }
        s.stage = Stage::Idle;
        s.resume = false;
        drop(s);
        self.render();
    }

    pub fn discard(&self) {
        let mut s = self.state.borrow_mut();
        s.original = false;
        self.ui.auto_stop.setState(0);
        s.forget();
        drop(s);
        self.render();
    }

    pub fn follow(&self, heard: Option<u32>) {
        self.state.borrow_mut().follow(heard);
        let name = heard.and_then(devices::title).map_or_else(
            || "No microphone available".to_string(),
            |name| format!("Input · {name}"),
        );
        let name = NSString::from_str(&name);
        self.ui.input.setStringValue(&name);
        self.ui.input.setToolTip(Some(&name));
        self.render();
    }

    pub fn apply(&self, settings: Settings) {
        let mut s = self.state.borrow_mut();
        if s.settings == settings {
            return;
        }
        let previous = s.processing();
        s.settings = settings;
        s.reprocess(previous);
        drop(s);
        self.render();
    }

    pub fn listen(&self) {
        let mut s = self.state.borrow_mut();
        let previous = s.processing();
        s.original = self.ui.listen.selectedSegment() == 0;
        s.reprocess(previous);
        drop(s);
        self.render();
    }

    pub fn zoom(&self) {
        let mut s = self.state.borrow_mut();
        s.zoom = !s.zoom;
        drop(s);
        self.render();
    }

    pub fn seek_overview(&self, wave: &Waveform) {
        let length = self.state.borrow().clip.len();
        let position = (wave.clicked() * length as f64) as usize;
        self.seek(position, wave.released());
    }

    pub fn seek(&self, position: usize, released: bool) {
        let mut s = self.state.borrow_mut();
        if s.clip.is_empty() || matches!(s.stage, Stage::Recording(..)) {
            return;
        }
        // Keep the cursor responsive while dragging. Only restart audio once.
        if matches!(s.stage, Stage::Playing(_)) {
            // Arrow keys send an immediate selection without a preceding
            // mouse press. Pause there for precise inspection.
            s.resume = !released;
            s.stage = Stage::Idle;
        }
        s.cue = position.min(s.clip.len() - 1);
        if released && std::mem::take(&mut s.resume) {
            let start = s.cue;
            s.play(start);
        }
        drop(s);
        self.render();
    }

    pub fn track(&self) {
        let s = self.state.borrow();
        if let Stage::Playing(preview) = &s.stage {
            self.ui.track(&s, preview.position());
        }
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
                    Ok(_) if !preview.failed() => return,
                    _ => s.fail("Playback stopped because the sound output changed."),
                }
                None
            }
            Stage::Recording(recorder, phrase) => match recorder.take() {
                Ok(chunk) => Some(phrase.capture(&chunk, self.ui.auto_stop.state() == 1)),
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
        let Stage::Recording(mut recorder, mut phrase) = std::mem::take(&mut s.stage) else {
            return;
        };
        // Stop may arrive between timer ticks. Include the last buffered syllable.
        let tail = recorder.take();
        drop(recorder);
        let auto_stop = self.ui.auto_stop.state() == 1;
        if let Ok(chunk) = &tail {
            phrase.capture(chunk, auto_stop);
        }
        if let Err(message) = tail {
            s.fail(message);
        } else if phrase.samples.len() < phrase.window() {
            s.fail("Record for a little longer to see the graph.");
        } else {
            s.clip = Arc::new(phrase.clip(auto_stop));
            s.cue = 0;
            s.zoom = false;
            s.measure();
            s.play(0);
        }
        drop(s);
        self.render();
    }

    fn render(&self) {
        let s = self.state.borrow();
        let position = match &s.stage {
            Stage::Playing(preview) => preview.position(),
            _ => s.cue,
        };
        self.ui.render(&s, position);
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
                progress = phrase.capture(&chunk, true);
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
        s.settings.floor = -62;
        s.clip = Arc::new(vec![VOICE; 10]);
        s.measure();
        for heard in [None, Some(1), Some(1)] {
            s.message = "Muted".into();
            let changed = s.heard != heard;
            s.follow(heard);
            assert_eq!(s.message.is_empty(), changed);
            assert_eq!(s.clip.len(), 10);
        }
        s.follow(Some(2));
        assert!(s.clip.is_empty());
        assert!(s.analysis.points.is_empty());
        assert_eq!(s.settings.floor, -62);
    }

    #[test]
    fn graph_keeps_long_pauses_and_caps_the_clip_at_fifteen_seconds() {
        let mut phrase = Phrase::new(16000.);
        for (amplitude, seconds) in [(ROOM, 1), (VOICE, 1), (ROOM, 9), (VOICE, 1)] {
            assert_eq!(
                phrase.capture(&vec![amplitude; 16000 * seconds], false),
                Progress::Speaking
            );
        }
        let clip = phrase.clip(false);
        assert_eq!(clip.len(), 48000 * 12);
        assert_eq!(clip[0], ROOM);
        assert_eq!(clip[48000], VOICE);
        assert_eq!(clip[48000 * 10], ROOM);
        assert_eq!(clip[48000 * 11], VOICE);
        assert_eq!(
            phrase.capture(&vec![ROOM; 16000 * 4], false),
            Progress::Done
        );
        assert_eq!(phrase.clip(false).len(), 48000 * 15);
    }

    #[test]
    fn preview_choice_survives_settings_changes() {
        let mut state = State::default();
        assert_eq!(state.processing(), state.settings);
        state.original = true;
        state.settings.floor = -62;
        assert_eq!(state.processing(), Settings::UNTOUCHED);
        state.original = false;
        assert_eq!(state.processing().floor, -62);
    }

    #[test]
    fn a_pause_ends_the_recording_and_only_the_voice_is_kept() {
        for rate in [16000., 44100., 48000., 96000.] {
            let (phrase, progress) = recorded(rate, &[(ROOM, 2.), (VOICE, 1.5), (ROOM, 9.)]);
            assert_eq!(progress, Progress::Done);
            assert!((seconds(&phrase) - 4.7).abs() < 0.15);
            let kept = phrase.clip(true).len() as f64 / RATE;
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
        assert_eq!(phrase.clip(true)[0], VOICE);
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
