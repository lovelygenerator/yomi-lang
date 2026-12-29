//! Iterative deepening ([`SearchStrategy::IterativeDeepening`]): depth first under a limit raised by one each time, keeping
//! the shallowest depth of each state and the snapshots of one path only.

use super::*;

impl Explorer<'_, '_> {
    /// Searches from the start state of a seed (`fresh`).
    #[expect(clippy::too_many_arguments)]
    pub(super) fn deepen(
        &mut self,
        scope: Scope<'_>,
        vm: &mut Vm<'_>,
        applied: &mut Option<Vec<u8>>,
        fresh: Fresh,
        persistent: Vec<u8>,
        hash: u128,
        seed: u64,
    ) -> Result<(), VmError> {
        let Some(start) = self.open(scope, fresh, persistent, 0, 0, 0, seed, &Vec::new) else {
            return Ok(());
        };
        // Every state seen in this seed, to count states as the breadth-first search does
        let mut seen: HashMap<(u128, usize), ()> = HashMap::default();
        seen.insert((hash, 0), ());
        self.states += 1;
        let max = self.config.max_depth;
        let mut limit = 1;
        let mut stack: Vec<Frame> = vec![start];
        loop {
            let mut best: HashMap<(u128, usize), usize> = HashMap::default();
            best.insert((hash, 0), 0);
            let mut cut = false;
            let mut next: Vec<usize> = vec![0];
            let mut path: Vec<ExploreStep> = Vec::new();
            'search: while let Some(&k) = next.last() {
                let top = next.len() - 1;
                if k >= stack[top].candidates.len() {
                    if top == 0 {
                        break;
                    }
                    stack.pop();
                    next.pop();
                    path.pop();
                    continue;
                }
                next[top] += 1;
                let frame = &stack[top];
                let depth = frame.depth + 1;
                let part = scope.choice_part(frame, k);
                let step = scope.step(frame, k, &part);
                self.chosen.extend(part.chosen);
                let deep = depth >= limit || (max > 0 && depth >= max);
                let known =
                    |h: u128, f: usize| deep || best.get(&(h, f)).is_some_and(|&d| d <= depth);
                let t = Worker {
                    scope,
                    vm: &mut *vm,
                    host: &mut *self.host,
                    applied: &mut *applied,
                }
                .try_candidate(frame, k, &known)?;
                let steps = || {
                    let mut s = path.clone();
                    s.push(step.clone());
                    s
                };
                self.drew |= t.drew;
                self.visited.extend(t.visited);
                self.take_notes(seed, t.notes, &steps, false);
                match t.got {
                    Got::Error(error) => self.report_error(seed, steps(), error, false)?,
                    Got::Broken => {
                        if self.halted {
                            break 'search;
                        }
                    }
                    Got::End => {}
                    Got::State {
                        hash,
                        frames_done,
                        persistent,
                        fresh,
                        ..
                    } => {
                        let key = (hash, frames_done);
                        if seen.get(&key).is_none() {
                            if self.states >= self.config.max_states {
                                self.truncated = true;
                                break 'search;
                            }
                            seen.insert(key, ());
                            self.states += 1;
                        }
                        if best.get(&key).is_some_and(|&d| d <= depth) {
                            continue;
                        }
                        best.insert(key, depth);
                        if max > 0 && depth >= max {
                            self.depth_limited = true;
                            continue;
                        }
                        if depth >= limit {
                            cut = true;
                            continue;
                        }
                        let fresh = fresh.expect("a state to go into comes with its snapshot");
                        let opened = self.open(
                            scope,
                            *fresh,
                            persistent,
                            0,
                            frames_done,
                            depth,
                            seed,
                            &steps,
                        );
                        if let Some(f) = opened {
                            path.push(step);
                            stack.push(f);
                            next.push(0);
                        }
                    }
                }
            }
            stack.truncate(1);
            if !cut || self.halted || self.truncated {
                return Ok(());
            }
            limit += 1;
        }
    }
}
