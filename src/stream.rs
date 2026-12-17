use crate::dsp::{Processor, Settings, db};
use crossbeam_utils::atomic::AtomicCell;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

const _: () = assert!(AtomicCell::<Settings>::is_lock_free());

#[derive(Default)]
pub struct Shared {
    pub settings: AtomicCell<Settings>,
    pub bad_stream: AtomicBool,
    pub received: AtomicBool,
    input: AtomicU32,
    output: AtomicU32,
    reduction: AtomicU32,
    rms: AtomicCell<f32>,
    boost: AtomicCell<f32>,
}

pub struct Levels {
    pub input: f32,
    pub output: f32,
    pub reduction: f32,
    pub rms: f32,
    pub boost: f32,
}

impl Shared {
    pub fn levels(&self) -> Levels {
        let take = |a: &AtomicU32| f32::from_bits(a.swap(0, Relaxed));
        Levels {
            input: db(take(&self.input)),
            output: db(take(&self.output)),
            reduction: -db(1.0 - take(&self.reduction)),
            rms: self.rms.load(),
            boost: self.boost.load(),
        }
    }
}

pub struct Input {
    pub shared: Arc<Shared>,
    queue: Producer<f32>,
    #[cfg(test)]
    pub overruns: usize,
}

pub struct Output {
    pub shared: Arc<Shared>,
    queue: Consumer<f32>,
    processor: Processor,
    ratio: f64,
    fill: usize,
    primed: bool,
    drift: f64,
    phase: f64,
    #[cfg(test)]
    pub underruns: usize,
}

pub fn stream(
    settings: Settings,
    input_rate: f64,
    output_rate: f64,
    fill: usize,
) -> (Input, Output) {
    let (writer, reader) = RingBuffer::new(32768);
    let shared = Arc::new(Shared::default());
    shared.settings.store(settings);
    shared.rms.store(-120.0);
    (
        Input {
            shared: shared.clone(),
            queue: writer,
            #[cfg(test)]
            overruns: 0,
        },
        Output {
            shared,
            queue: reader,
            processor: Processor::new(output_rate, settings),
            ratio: input_rate / output_rate,
            fill,
            primed: false,
            drift: 0.0,
            phase: 0.0,
            #[cfg(test)]
            underruns: 0,
        },
    )
}

pub fn capture(capacity: usize) -> (Input, Consumer<f32>) {
    let (writer, reader) = RingBuffer::new(capacity);
    (
        Input {
            shared: Arc::default(),
            queue: writer,
            #[cfg(test)]
            overruns: 0,
        },
        reader,
    )
}

impl Input {
    pub fn push(&mut self, a: f32) {
        let sample = if a.is_finite() { a } else { 0.0 };
        if self.queue.push(sample).is_err() {
            #[cfg(test)]
            {
                self.overruns += 1;
            }
        }
    }
}

impl Output {
    pub fn render(&mut self, frames: usize, mut write: impl FnMut(usize, f32)) {
        let available = self.queue.slots();
        let target = self.fill + (frames as f64 * self.ratio).ceil() as usize;
        if !self.primed && available < target {
            for i in 0..frames {
                write(i, 0.0);
            }
            return;
        }
        self.primed = true;
        // Correct small differences between the hardware clocks. After a long
        // stall, discard old samples instead of playing a backlog.
        let skip = if available > target + 8192 {
            available - target
        } else {
            0
        };
        let error = (available - skip) as f64 - target as f64;
        self.drift += 0.025 * (error - self.drift);
        let step = self.ratio * (1.0 + (self.drift * 0.000002).clamp(-0.0025, 0.0025));
        self.processor.configure(self.shared.settings.load());

        // Only this consumer removes frames. The producer may add more while we render.
        let chunk = self.queue.read_chunk(available).unwrap();
        let (first, second) = chunk.as_slices();
        let sample = |i: usize| {
            if i < first.len() {
                first[i]
            } else {
                second[i - first.len()]
            }
        };
        let mut pos = skip;
        for i in 0..frames {
            if available - pos < 3 {
                #[cfg(test)]
                {
                    self.underruns += 1;
                }
                self.primed = false;
                self.phase = 0.0;
                for j in i..frames {
                    write(j, 0.0);
                }
                break;
            }
            let a = sample(pos);
            let x = a + (sample(pos + 1) - a) * self.phase as f32;
            self.phase += step;
            pos += self.phase as usize;
            self.phase = self.phase.fract();
            write(i, self.processor.process(x));
        }
        chunk.commit(pos);

        // IEEE positive floats have the same ordering as their unsigned bits.
        let peaks = std::mem::take(&mut self.processor.peaks);
        self.shared.input.fetch_max(peaks.input.to_bits(), Relaxed);
        self.shared
            .output
            .fetch_max(peaks.output.to_bits(), Relaxed);
        self.shared
            .reduction
            .fetch_max(peaks.reduction.to_bits(), Relaxed);
        self.shared.rms.store(self.processor.rms_db);
        self.shared.boost.store(self.processor.applied_db);
    }
}
