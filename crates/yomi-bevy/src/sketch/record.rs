//! Recording the input of each frame, rewinding and replaying ([`FrameRecorder`]).

use super::Sketch;
use crate::YomiRunner;
use bevy_ecs::prelude::*;
use std::collections::VecDeque;
use yomi_sketch::frame::Tick;

pub use yomi_sketch::frame::FrameRecording;

/// The frames between two saves.
const SNAPSHOT_EVERY: usize = 30;
/// The saves kept (the oldest is dropped): about a minute at 60 frames a second.
const SNAPSHOTS_KEPT: usize = 120;

/// Records the `frame::Tick` given at each frame of the runner it is on (with [`Sketch`]), and saves the run every 30
/// frames so that [`SketchRewind`] can take it back. [`SketchReplay`] runs it again from the start with recorded ticks.
#[derive(Component, Debug, Default)]
pub struct FrameRecorder {
    seed: u64,
    start: String,
    ticks: Vec<Tick>,
    /// Saves taken before the frame of the number of ticks given then.
    snapshots: VecDeque<(usize, Vec<u8>)>,
    /// Recorded ticks still to give in place of the input.
    queue: VecDeque<Tick>,
    /// Set while a load or restart asked for by a rewind or a replay has not replaced the VM yet.
    own_change: bool,
    /// The runner's VM and program seen last, to tell a load or restart of the host (which drops the record).
    seen: Option<(u64, u64)>,
}

impl FrameRecorder {
    /// The number of frames recorded.
    pub fn frames(&self) -> usize {
        self.ticks.len()
    }

    /// Whether [`SketchRewind`] with `frames` would go back (a save at or before that frame is kept).
    pub fn can_rewind(&self, frames: usize) -> bool {
        let target = self.ticks.len().saturating_sub(frames);
        self.snapshots.iter().any(|(f, _)| *f <= target)
    }

    /// Whether recorded ticks are being given in place of the input.
    pub fn is_replaying(&self) -> bool {
        !self.queue.is_empty()
    }

    /// The recording so far.
    pub fn recording(&self) -> FrameRecording {
        FrameRecording {
            seed: self.seed,
            start: self.start.clone(),
            ticks: self.ticks.clone(),
        }
    }

    fn reset(&mut self) {
        self.ticks.clear();
        self.snapshots.clear();
        self.queue.clear();
    }

    /// Drops the record when the host loaded or restarted the run (a reload keeps it).
    pub(crate) fn observe(&mut self, runner: &YomiRunner) {
        self.seed = runner.seed;
        self.start.clone_from(&runner.start);
        let now = (runner.persistent_base, runner.generation);
        let Some((base, generation)) = self.seen.replace(now) else {
            return;
        };
        if base != now.0
            && generation == now.1
            && runner.vm.is_some()
            && !std::mem::take(&mut self.own_change)
        {
            self.reset();
        }
    }

    /// The tick to give this frame (a recorded one while replaying, else `live`); records it, saving first now and then.
    pub(crate) fn give(&mut self, live: Tick, runner: Option<&YomiRunner>) -> Tick {
        let tick = self.queue.pop_front().unwrap_or(live);
        let frame = self.ticks.len();
        if frame.is_multiple_of(SNAPSHOT_EVERY)
            && self.snapshots.back().is_none_or(|(f, _)| *f != frame)
            && let Some(bytes) = runner.and_then(|r| r.save().ok())
        {
            self.snapshots.push_back((frame, bytes));
            if self.snapshots.len() > SNAPSHOTS_KEPT {
                self.snapshots.pop_front();
            }
        }
        self.ticks.push(tick.clone());
        tick
    }

    /// Takes the record back by `frames`: the save to load, with the ticks after it queued.
    fn rewind(&mut self, frames: usize) -> Option<Vec<u8>> {
        let target = self.ticks.len().saturating_sub(frames);
        let i = self.snapshots.iter().rposition(|(f, _)| *f <= target)?;
        self.snapshots.truncate(i + 1);
        let (at, bytes) = self.snapshots[i].clone();
        self.queue = self.ticks.drain(at..).take(target - at).collect();
        self.own_change = true;
        Some(bytes)
    }
}

/// Takes the run of `runner` back by `frames` frames (see [`FrameRecorder`]). Does nothing when the runner has no
/// recorder or no save is that old.
#[derive(Message, Debug, Clone)]
pub struct SketchRewind {
    /// The runner's entity.
    pub runner: Entity,
    /// The frames to go back.
    pub frames: usize,
}

/// Runs `runner` again from the start with the seed and start label of `recording`, giving its ticks one a frame in
/// place of the input. Does nothing when the runner has no [`FrameRecorder`].
#[derive(Message, Debug, Clone)]
pub struct SketchReplay {
    /// The runner's entity.
    pub runner: Entity,
    /// The recording to give.
    pub recording: FrameRecording,
}

/// Forgets what the canvas waits for: the load or restart sends the stops again.
fn forget_waits(sketch: &mut Sketch) {
    sketch.waiting = false;
    sketch.sizing.clear();
    sketch.ticking.clear();
}

pub(super) fn rewind_and_replay(
    mut rewinds: MessageReader<SketchRewind>,
    mut replays: MessageReader<SketchReplay>,
    mut runners: Query<(&mut FrameRecorder, &mut YomiRunner, &mut Sketch)>,
) {
    for m in rewinds.read() {
        let Ok((mut rec, mut runner, mut sketch)) = runners.get_mut(m.runner) else {
            continue;
        };
        if let Some(bytes) = rec.rewind(m.frames) {
            runner.load(bytes);
            forget_waits(&mut sketch);
        }
    }
    for m in replays.read() {
        let Ok((mut rec, mut runner, mut sketch)) = runners.get_mut(m.runner) else {
            continue;
        };
        rec.reset();
        rec.queue = m.recording.ticks.iter().cloned().collect();
        rec.own_change = true;
        runner.seed = m.recording.seed;
        runner.start.clone_from(&m.recording.start);
        runner.restart();
        forget_waits(&mut sketch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick(dt: f64) -> Tick {
        Tick::idle(dt)
    }

    #[test]
    fn rewind_loads_the_save_before_and_queues_the_ticks_after_it() {
        let mut rec = FrameRecorder::default();
        for i in 0..100 {
            rec.ticks.push(tick(f64::from(i)));
            if (i + 1) % 30 == 0 {
                rec.snapshots.push_back(((i + 1) as usize, vec![i as u8]));
            }
        }
        rec.snapshots.push_front((0, vec![255]));
        assert!(rec.can_rewind(60));
        let bytes = rec.rewind(60).unwrap();
        assert_eq!(bytes, vec![29]);
        assert_eq!(rec.frames(), 30);
        let queued: Vec<f64> = rec.queue.iter().map(|t| t.dt).collect();
        assert_eq!(queued, (30..40).map(f64::from).collect::<Vec<_>>());
        assert!(rec.is_replaying());
    }

    #[test]
    fn rewind_without_an_old_enough_save_does_nothing() {
        let mut rec = FrameRecorder::default();
        rec.ticks.push(tick(0.0));
        assert!(!rec.can_rewind(1));
        assert!(rec.rewind(1).is_none());
        assert_eq!(rec.frames(), 1);
    }

    #[test]
    fn give_uses_the_queue_before_the_live_input() {
        let mut rec = FrameRecorder::default();
        rec.queue.push_back(tick(0.5));
        assert_eq!(rec.give(tick(0.1), None).dt, 0.5);
        assert_eq!(rec.give(tick(0.1), None).dt, 0.1);
        assert_eq!(rec.recording().ticks.len(), 2);
    }
}
