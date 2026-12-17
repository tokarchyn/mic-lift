use crate::{
    App,
    audio::{Player, Recorder},
    devices,
    dsp::Settings,
    tune::{Feedback, Guide, Phase, Round, Step},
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

    pub fn pause(&self) {
        let mut s = self.state.borrow_mut();
        s.recorder = None;
        s.stop_playback();
        if let Some(guide) = s.guide.as_mut() {
            guide.stop();
        }
        s.feedback = Feedback::idle();
        drop(s);
        self.render();
    }

    pub fn busy(&self) -> bool {
        let s = self.state.borrow();
        s.recorder.is_some() || s.player.is_some() || s.job.is_some()
    }

    pub fn record(&self, source: impl FnOnce() -> Result<(u32, f64), String>) {
        let s = self.state.borrow();
        let recording = s.recorder.is_some();
        let next = s.guide.as_ref().map_or(Some(Step::Room), Guide::next);
        drop(s);
        match (recording, next) {
            (true, _) => self.pause(),
            (false, Some(step)) => self.start(step, source),
            (false, None) => self.compare(),
        }
    }

    pub fn redo(&self, index: usize, source: impl FnOnce() -> Result<(u32, f64), String>) {
        if let Some(&step) = Step::ALL.get(index) {
            self.start(step, source);
        }
    }

    fn start(&self, step: Step, source: impl FnOnce() -> Result<(u32, f64), String>) {
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        if s.job.is_some() {
            return;
        }
        s.stop_playback();
        if s.recorder.is_none() {
            let started = source().and_then(|(mic, rate)| {
                Recorder::start(mic, rate)
                    .map(|recorder| (recorder, rate))
                    .map_err(|code| format!("Audio error {code}. Reconnect the source microphone."))
            });
            match started {
                Ok((recorder, rate)) => {
                    if s.guide.as_ref().is_none_or(|g| g.rate() != rate) {
                        s.guide = Some(Guide::new(rate));
                    }
                    s.recorder = Some(recorder);
                }
                Err(message) => {
                    s.message = message;
                    drop(guard);
                    self.render();
                    return;
                }
            }
        }
        s.message.clear();
        s.feedback = Feedback::idle();
        if let Some(guide) = s.guide.as_mut() {
            guide.begin(step);
        }
        drop(guard);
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
                Ok(chunk) if !chunk.is_empty() => {
                    if let Some(guide) = s.guide.as_mut() {
                        let feedback = guide.feed(&chunk);
                        if feedback.done {
                            match guide.next() {
                                Some(step) => guide.begin(step),
                                None => s.recorder = None,
                            }
                        }
                        s.feedback = if feedback.done {
                            Feedback::idle()
                        } else {
                            feedback
                        };
                    }
                }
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
        if index >= 5 || s.section == index {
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
