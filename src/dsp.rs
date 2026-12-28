use std::collections::VecDeque;
use std::f64::consts::{PI, SQRT_2};

pub const LOOK: usize = 192;

// One atomic snapshot per output buffer, including the Smart → Fixed gain reset.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(align(8))]
pub struct Settings {
    pub smart: bool,
    pub low_cut: bool,
    pub boost_tenths: u16,
    pub floor: i8,
    pub goal: i8,
    pub peak: i8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            smart: true,
            low_cut: false,
            boost_tenths: 156,
            floor: -55,
            goal: -18,
            peak: -2,
        }
    }
}

impl Settings {
    pub const UNTOUCHED: Self = Self {
        smart: false,
        low_cut: false,
        boost_tenths: 0,
        floor: -55,
        goal: -18,
        peak: 0,
    };

    pub fn boost(self) -> f32 {
        self.boost_tenths as f32 / 10.0
    }

    pub fn switch_mode(&mut self, smart: bool) {
        if self.smart && !smart && self.boost_tenths > 240 {
            self.boost_tenths = Self::default().boost_tenths;
        }
        self.smart = smart;
    }
}

pub fn db(x: f32) -> f32 {
    20.0 * x.max(1e-6).log10()
}

pub fn follow_power(power: f32, sample: f32) -> f32 {
    power + (sample * sample - power) * 0.0021
}

fn amplitude(db: f32) -> f32 {
    (db / 6.020_6).exp2()
}

#[derive(Clone, Copy)]
struct LowCut {
    b: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
    wet: f32,
}

impl LowCut {
    fn new(rate: f64, enabled: bool) -> Self {
        // Second-order Butterworth high pass at the output sample rate.
        let k = (PI * 75.0 / rate).tan();
        let b = 1.0 / (1.0 + SQRT_2 * k + k * k);
        Self {
            b,
            a1: 2.0 * (k * k - 1.0) * b,
            a2: (1.0 - SQRT_2 * k + k * k) * b,
            z1: 0.0,
            z2: 0.0,
            wet: f32::from(enabled),
        }
    }

    fn filter(&mut self, input: f32, enabled: bool) -> f32 {
        let x = self.b * f64::from(input);
        let y = x + self.z1;
        self.z1 = -2.0 * x - self.a1 * y + self.z2;
        self.z2 = x - self.a2 * y;
        self.wet += (f32::from(enabled) - self.wet) * 0.004;
        input + self.wet * (y as f32 - input)
    }
}

struct Limiter {
    delay: [f32; LOOK],
    peaks: VecDeque<(u64, f32)>,
    time: u64,
    gain: f32,
}

impl Clone for Limiter {
    fn clone(&self) -> Self {
        let mut copy = Self::new();
        copy.clone_from(self);
        copy
    }

    fn clone_from(&mut self, saved: &Self) {
        self.peaks.clear();
        self.peaks.extend(&saved.peaks);
        self.delay = saved.delay;
        self.time = saved.time;
        self.gain = saved.gain;
    }
}

impl Limiter {
    fn new() -> Self {
        Self {
            delay: [0.0; LOOK],
            peaks: VecDeque::with_capacity(LOOK),
            time: 0,
            gain: 1.0,
        }
    }

    fn rescale(&mut self, by: f32) {
        self.delay.iter_mut().for_each(|sample| *sample *= by);
        self.peaks.iter_mut().for_each(|(_, peak)| *peak *= by);
        self.gain = 1.0;
    }

    fn process(&mut self, sample: f32, ceiling: f32) -> f32 {
        let t = self.time;
        self.time += 1;
        let old = std::mem::replace(&mut self.delay[t as usize % LOOK], sample);
        // Keep only potential maxima of the next LOOK samples, largest first.
        if self
            .peaks
            .front()
            .is_some_and(|&(time, _)| t - time >= LOOK as u64)
        {
            self.peaks.pop_front();
        }
        while self
            .peaks
            .back()
            .is_some_and(|&(_, peak)| peak <= sample.abs())
        {
            self.peaks.pop_back();
        }
        self.peaks.push_back((t, sample.abs()));
        let max_peak = old.abs().max(self.peaks[0].1);
        let required = if max_peak > ceiling {
            ceiling / max_peak
        } else {
            1.0
        };
        self.gain = required.min(self.gain + (1.0 - self.gain) * 0.0001736);
        old * self.gain
    }
}

#[derive(Clone, Default)]
pub struct Peaks {
    pub input: f32,
    pub output: f32,
    pub reduction: f32,
}

#[derive(Clone)]
pub struct Processor {
    settings: Settings,
    ceiling: f32,
    filter: LowCut,
    limiter: Limiter,
    interval: u32,
    countdown: u32,
    power: f32,
    slow_power: f32,
    peak: f32,
    wanted: f32,
    speed: f32,
    pub rms_db: f32,
    pub applied_db: f32,
    pub peaks: Peaks,
}

impl Processor {
    pub fn new(rate: f64, settings: Settings) -> Self {
        Self {
            settings,
            ceiling: amplitude(settings.peak.into()),
            filter: LowCut::new(rate, settings.low_cut),
            limiter: Limiter::new(),
            interval: (rate * 0.001).round() as u32,
            countdown: 0,
            power: 0.0,
            slow_power: 0.0,
            peak: 0.0,
            wanted: 0.0,
            speed: 0.0,
            rms_db: -120.0,
            applied_db: if settings.smart {
                0.0
            } else {
                settings.boost()
            },
            peaks: Peaks::default(),
        }
    }

    pub fn configure(&mut self, settings: Settings) {
        self.settings = settings;
        self.ceiling = amplitude(settings.peak.into());
    }

    pub fn rewind(&mut self, saved: &Self) {
        self.limiter.clone_from(&saved.limiter);
        self.filter = saved.filter;
        self.countdown = saved.countdown;
        self.power = saved.power;
        self.slow_power = saved.slow_power;
        self.peak = saved.peak;
        self.wanted = saved.wanted;
        self.speed = saved.speed;
        self.rms_db = saved.rms_db;
        self.applied_db = saved.applied_db;
        if self.settings != saved.settings {
            self.update_gain();
            self.applied_db = self.wanted;
            self.limiter
                .rescale(amplitude(self.applied_db - saved.applied_db));
        }
    }

    // The recording graph reads these from its own offline processor.
    pub fn remembered_db(&self) -> f32 {
        db(self.slow_power.sqrt())
    }

    pub fn desired_db(&self) -> f32 {
        self.wanted
    }

    fn update_gain(&mut self) {
        self.rms_db = db(self.power.sqrt());
        let s = self.settings;
        self.wanted = s.boost();
        let mut ms = 10.0;
        if s.smart {
            // Gate only the added gain. Hold louder levels between words.
            let t = ((self.rms_db - f32::from(s.floor)) / 12.0).clamp(0.0, 1.0);
            let room = f32::from(s.goal) - self.remembered_db();
            let headroom = -6.0 - db(self.peak);
            let available = self.wanted.min(room).min(headroom).max(0.0);
            self.wanted = t * t * (3.0 - 2.0 * t) * available;
            ms = if available < self.applied_db {
                2.0
            } else if self.wanted < self.applied_db {
                32.0
            } else {
                6.0
            };
        }
        self.speed = 1.0 / (ms * self.interval as f32);
    }

    pub fn process(&mut self, input: f32) -> f32 {
        let a = self.filter.filter(input, self.settings.low_cut);
        self.power = follow_power(self.power, a);
        self.slow_power = self.power.max(self.slow_power * 0.99974);
        self.peak = a.abs().max(self.peak * 0.99974);
        if self.countdown == 0 {
            self.countdown = self.interval;
            self.update_gain();
        }
        self.countdown -= 1;
        self.applied_db += (self.wanted - self.applied_db) * self.speed;
        let out = self
            .limiter
            .process(a * amplitude(self.applied_db), self.ceiling);
        self.peaks.input = self.peaks.input.max(input.abs());
        self.peaks.output = self.peaks.output.max(out.abs());
        self.peaks.reduction = self.peaks.reduction.max(1.0 - self.limiter.gain);
        out
    }
}
