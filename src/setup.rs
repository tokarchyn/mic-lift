use crate::{
    App,
    audio::{Player, Recorder},
    devices,
    dsp::Settings,
    tune::{Feedback, Guide, Phase, Round, SECTIONS, Step},
};
use objc2_app_kit::NSView;
use std::{
    cell::RefCell,
    ops::Range,
    sync::Arc,
    thread::{self, JoinHandle},
};

mod view;
use view::View;

struct Compared {
    round: Arc<Round>,
    picks: Vec<usize>,
}

impl Compared {
    fn select(&mut self, index: usize) {
        if index >= self.round.cards.len() || self.round.phase == Phase::Review {
            return;
        }
        if let Some(i) = self.picks.iter().position(|&p| p == index) {
            self.picks.remove(i);
        } else {
            if self.picks.len() == self.round.required() {
                self.picks.remove(0);
            }
            self.picks.push(index);
        }
    }
}

struct State {
    base: Settings,
    guide: Option<Guide>,
    preview: Option<Step>,
    feedback: Feedback,
    recorder: Option<Recorder>,
    player: Option<Player>,
    playing: Option<usize>,
    rounds: Vec<Compared>,
    job: Option<JoinHandle<Result<Round, String>>>,
    section: usize,
    details: bool,
    message: String,
}

impl State {
    fn new(base: Settings) -> Self {
        Self {
            base,
            guide: None,
            preview: None,
            feedback: Feedback::idle(),
            recorder: None,
            player: None,
            playing: None,
            rounds: vec![],
            job: None,
            section: 0,
            details: true,
            message: String::new(),
        }
    }

    fn active(&self) -> Option<Step> {
        self.guide.as_ref().and_then(Guide::step)
    }

    fn next(&self) -> Option<Step> {
        self.guide.as_ref().map_or(Some(Step::Room), Guide::next)
    }

    fn selected(&self) -> Option<Step> {
        self.preview
            .or_else(|| self.active())
            .or_else(|| self.next())
    }

    fn recorded(&self, step: Step) -> bool {
        self.guide.as_ref().is_some_and(|g| g.level(step).is_some())
    }

    fn retaking(&self) -> bool {
        self.active().is_some_and(|step| self.recorded(step))
    }

    fn cancel_retake(&mut self) -> bool {
        if !self.retaking() {
            return false;
        }
        self.preview = self.active();
        self.recorder = None;
        self.guide.as_mut().unwrap().stop();
        self.feedback = Feedback::idle();
        self.message.clear();
        true
    }

    fn select_take(&mut self, step: Step) {
        if self.job.is_some() || self.selected() == Some(step) {
            return;
        }
        // Browsing never starts the microphone. Keep the current partial take
        // paused, or restore its previous recording if this was a retake.
        self.recorder = None;
        self.cancel_retake();
        self.preview = Some(step);
        self.message.clear();
    }

    fn begin(&mut self, step: Step, rate: f64) {
        let guide = self.guide.get_or_insert_with(|| Guide::new(rate));
        // All recordings must use the same sample rate.
        let step = if guide.rate() != rate {
            *guide = Guide::new(rate);
            Step::Room
        } else {
            step
        };
        if guide.step() != Some(step) {
            guide.begin(step);
            self.feedback = Feedback::idle();
        }
        self.preview = None;
        self.message.clear();
    }

    fn feed(&mut self, chunk: &[f32]) {
        let retake = self.retaking();
        let Some(guide) = self.guide.as_mut() else {
            return;
        };
        self.feedback = guide.feed(chunk);
        if self.feedback.done {
            self.feedback = Feedback::idle();
            if !retake && let Some(step) = guide.next() {
                guide.begin(step);
            } else {
                self.recorder = None;
            }
        }
    }

    fn stop_playback(&mut self) {
        self.player = None;
        self.playing = None;
    }

    fn section(&self) -> Range<usize> {
        self.rounds.last().unwrap().round.sections[self.section].clone()
    }

    fn start_playback(&self, index: usize, position: usize) -> Result<Player, String> {
        let (device, rate) = devices::speakers()?;
        let round = &self.rounds.last().unwrap().round;
        let clips = round
            .cards
            .iter()
            .chain([&round.original])
            .map(|v| v.samples.clone())
            .collect();
        Player::start(
            device,
            clips,
            index,
            position,
            self.section().end,
            round.rate / rate,
        )
        .map_err(|code| format!("Audio error {code} while playing. Check the sound output."))
    }

    fn listen(&mut self, index: usize, fraction: Option<f64>) {
        let Some(current) = self.rounds.last() else {
            return;
        };
        if self.job.is_some() || index > current.round.cards.len() {
            return;
        }
        let section = self.section();
        let pos = section.start
            + ((fraction.unwrap_or(0.) * section.len() as f64) as usize)
                .min(section.len().saturating_sub(1));
        self.message.clear();
        if self.player.as_ref().is_some_and(Player::finished) {
            self.stop_playback()
        }
        if let Some(player) = &self.player {
            if self.playing == Some(index) && fraction.is_none() {
                self.stop_playback();
                return;
            }
            player.select(index);
            if fraction.is_some() {
                player.seek(pos)
            }
        } else {
            match self.start_playback(index, pos) {
                Ok(player) => self.player = Some(player),
                Err(message) => {
                    self.message = message;
                    return;
                }
            }
        }
        self.playing = Some(index);
    }
}

pub struct Setup {
    ui: View,
    state: RefCell<State>,
}

impl Setup {
    pub fn new(app: &App, root: &NSView) -> Self {
        Self {
            ui: View::new(app, root),
            state: RefCell::new(State::new(Settings::default())),
        }
    }
    fn render(&self) {
        self.ui.render(&self.state.borrow())
    }
    pub fn open(&self, base: Settings) {
        self.state.replace(State::new(base));
        self.render();
        self.ui.root.setHidden(false);
    }

    pub fn restart(&self, base: Settings) {
        if !self.ui.root.isHidden() {
            self.open(base);
        }
    }

    pub fn close(&self) {
        self.state.replace(State::new(Settings::default()));
        self.ui.root.setHidden(true);
    }

    pub fn show_source(&self, name: &str) {
        self.ui.show_source(name);
    }

    pub fn select_take(&self, index: usize) {
        if let Some(&step) = Step::ALL.get(index) {
            self.state.borrow_mut().select_take(step);
            self.render();
        }
    }

    pub fn cancel_retake(&self) -> bool {
        let cancelled = self.state.borrow_mut().cancel_retake();
        if cancelled {
            self.render();
        }
        cancelled
    }

    pub fn busy(&self) -> bool {
        let s = self.state.borrow();
        s.recorder.is_some() || s.player.is_some() || s.job.is_some()
    }

    pub fn record(&self, source: impl FnOnce() -> Result<(u32, f64), String>) {
        let mut s = self.state.borrow_mut();
        if s.recorder.take().is_some() {
            // Release the device, keeping the partial recording for Resume.
            drop(s);
            self.render();
            return;
        }
        let next = s.active().or_else(|| s.next());
        drop(s);
        if let Some(step) = next {
            self.start(step, source);
        } else {
            self.compare();
        }
    }

    pub fn redo(&self, source: impl FnOnce() -> Result<(u32, f64), String>) {
        let s = self.state.borrow();
        let step = s.selected().filter(|&step| s.recorded(step));
        drop(s);
        if let Some(step) = step {
            self.start(step, source);
        }
    }

    fn start(&self, step: Step, source: impl FnOnce() -> Result<(u32, f64), String>) {
        let mut s = self.state.borrow_mut();
        if s.job.is_some() || s.recorder.is_some() || !s.rounds.is_empty() {
            return;
        }
        let started = source().and_then(|(mic, rate)| {
            Recorder::start(mic, rate)
                .map(|recorder| (recorder, rate))
                .map_err(|code| format!("Audio error {code}. Reconnect the source microphone."))
        });
        match started {
            Ok((recorder, rate)) => {
                s.begin(step, rate);
                s.recorder = Some(recorder);
            }
            Err(message) => s.message = message,
        }
        drop(s);
        self.render();
    }

    pub fn tick(&self) {
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        if let Some(job) = &s.job {
            if !job.is_finished() {
                return;
            }
            let result = s
                .job
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("Could not process the recording. Try again.".into()));
            match result {
                Ok(round) => {
                    s.message.clear();
                    s.rounds.push(Compared {
                        round: Arc::new(round),
                        picks: vec![],
                    });
                }
                Err(message) => s.message = message,
            }
        }
        if let Some(recorder) = s.recorder.as_mut() {
            match recorder.take() {
                Err(message) => {
                    s.recorder = None;
                    s.message = message.into();
                    s.feedback = Feedback::idle();
                    if let Some(guide) = s.guide.as_mut() {
                        guide.stop();
                    }
                }
                Ok(chunk) if !chunk.is_empty() => s.feed(&chunk),
                Ok(_) => {}
            }
        }
        if let Some(player) = &s.player {
            if player.failed() {
                s.message = "Playback stopped because the sound output changed.".into();
                s.stop_playback();
            } else if player.finished() {
                s.stop_playback();
            } else {
                self.ui.playhead(s);
                return;
            }
        }
        drop(guard);
        self.render();
    }

    fn compare(&self) {
        let mut s = self.state.borrow_mut();
        if s.job.is_some() {
            return;
        }
        let Some(guide) = s.guide.as_ref() else {
            return;
        };
        let (Some(levels), Some(clip)) = (guide.levels(), guide.test_clip()) else {
            return;
        };
        let base = s.base;
        match devices::speakers() {
            Ok((_, rate)) => {
                s.message.clear();
                s.section = 0;
                s.job = Some(thread::spawn(move || {
                    let clip = if clip.rate == rate {
                        clip
                    } else {
                        clip.resample(rate)
                    };
                    Round::explore(clip, levels, base)
                }));
            }
            Err(message) => s.message = message.into(),
        }
        drop(s);
        self.render();
    }

    pub fn play(&self, index: usize) {
        self.state.borrow_mut().listen(index, None);
        self.render();
    }

    pub fn seek(&self, index: usize, fraction: f64) {
        self.state.borrow_mut().listen(index, Some(fraction));
        self.render();
    }

    pub fn section(&self, index: usize) {
        let mut s = self.state.borrow_mut();
        if index >= SECTIONS || s.section == index {
            return;
        }
        let playing = s.playing;
        s.stop_playback();
        s.section = index;
        if let Some(i) = playing {
            s.listen(i, None)
        }
        drop(s);
        self.render();
    }

    pub fn toggle_details(&self) {
        let mut s = self.state.borrow_mut();
        s.details = !s.details;
        drop(s);
        self.render();
    }

    pub fn like(&self, index: usize) {
        let mut s = self.state.borrow_mut();
        if s.job.is_none()
            && let Some(current) = s.rounds.last_mut()
        {
            current.select(index);
        }
        drop(s);
        self.render();
    }

    pub fn narrow(&self) {
        let mut s = self.state.borrow_mut();
        let Some(current) = s.rounds.last() else {
            return;
        };
        if s.job.is_some()
            || current.picks.len() != current.round.required()
            || current.round.phase == Phase::Review
        {
            return;
        }
        let mut picks = current.picks.clone();
        picks.sort_unstable();
        let round = current.round.clone();
        s.stop_playback();
        s.message.clear();
        s.job = Some(thread::spawn(move || Ok(round.advance(&picks))));
        drop(s);
        self.render();
    }

    pub fn back(&self) {
        let mut s = self.state.borrow_mut();
        s.stop_playback();
        s.job = None;
        s.rounds.pop();
        s.message.clear();
        drop(s);
        self.render();
    }

    pub fn chosen(&self) -> Option<Settings> {
        let state = self.state.borrow();
        let current = state.rounds.last()?;
        if current.round.phase == Phase::Review {
            current.round.cards[1].settings
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48000.;

    fn feed(s: &mut State, sample: f32, ticks: usize) {
        for _ in 0..ticks {
            s.feed(&[sample; 2880]);
        }
    }

    #[test]
    fn preview_and_resume_keep_the_current_take() {
        let mut s = State::new(Settings::default());
        s.select_take(Step::Loud);
        assert_eq!(s.selected(), Some(Step::Loud));
        assert_eq!(s.next(), Some(Step::Room));
        assert!(s.guide.is_none());

        s.begin(Step::Room, RATE);
        feed(&mut s, 0.0005, 30);
        let progress = s.feedback.progress;
        assert!(progress > 0.);
        s.select_take(Step::Quiet);
        assert_eq!(s.active(), Some(Step::Room));
        assert_eq!(s.selected(), Some(Step::Quiet));
        s.begin(Step::Room, RATE);
        assert_eq!(s.feedback.progress, progress);
        feed(&mut s, 0.0005, 30);
        assert_eq!(s.selected(), Some(Step::Normal));
        assert!(s.recorded(Step::Room));
    }

    #[test]
    fn cancelling_a_retake_keeps_the_original_and_completed_takes() {
        let mut s = State::new(Settings::default());
        s.begin(Step::Room, RATE);
        feed(&mut s, 0.0005, 60);
        for (step, sample) in [
            (Step::Normal, 0.01),
            (Step::Quiet, 0.003),
            (Step::Loud, 0.04),
        ] {
            assert_eq!(s.active(), Some(step));
            feed(&mut s, sample, 55);
            feed(&mut s, 0.0005, 12);
            if step == Step::Normal {
                assert_eq!(s.active(), Some(Step::Short));
                feed(&mut s, 0.0005, 9);
                for _ in 0..3 {
                    feed(&mut s, 0.01, 4);
                    feed(&mut s, 0.0005, 8);
                }
                feed(&mut s, 0.0005, 4);
            }
        }
        assert_eq!(s.selected(), None);
        let original = s.guide.as_ref().unwrap().test_clip().unwrap();
        s.begin(Step::Normal, RATE);
        feed(&mut s, 0.02, 25);
        assert!(s.cancel_retake());
        assert_eq!(s.selected(), Some(Step::Normal));
        assert_eq!(
            s.guide.as_ref().unwrap().test_clip().unwrap().samples,
            original.samples
        );
        assert!(!s.cancel_retake());
        s.begin(Step::Normal, RATE);
        feed(&mut s, 0.02, 55);
        feed(&mut s, 0.0005, 12);
        assert_eq!(s.selected(), None);
        assert!(s.guide.as_ref().unwrap().level(Step::Normal).unwrap() > -35.);
    }

    #[test]
    fn changing_sample_rate_restarts_calibration() {
        let mut s = State::new(Settings::default());
        s.begin(Step::Room, RATE);
        feed(&mut s, 0.0005, 60);
        s.begin(Step::Normal, 44100.);
        assert_eq!(s.active(), Some(Step::Room));
        assert!(!s.recorded(Step::Room));
        assert_eq!(s.feedback.progress, 0.);
    }
}
