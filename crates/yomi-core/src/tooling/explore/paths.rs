//! Turning the explored graph into the paths of the report.

use super::*;

impl<'p, 'f> Explorer<'p, 'f> {
    /// The states from which no way leads to the end or to a state not explored ([`ExploreReport::dead_ends`]).
    pub(super) fn collect_dead_ends(&mut self, nodes: &[Node], edges: &[Edge], seed: u64) {
        let mut incoming: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
        for (e, edge) in edges.iter().enumerate() {
            incoming[edge.to].push(e);
        }
        let mut good = vec![false; nodes.len()];
        let mut queue: VecDeque<usize> = VecDeque::new();
        for (n, node) in nodes.iter().enumerate() {
            if n == END || !node.expanded || node.broken {
                good[n] = true;
                queue.push_back(n);
            }
        }
        while let Some(t) = queue.pop_front() {
            for &e in &incoming[t] {
                let f = edges[e].from;
                if !good[f] {
                    good[f] = true;
                    queue.push_back(f);
                }
            }
        }
        for (n, node) in nodes.iter().enumerate() {
            if good[n] {
                continue;
            }
            let Some(at) = &node.at else { continue };
            if self.dead_keys.insert(at.clone()) {
                self.dead_ends.push(DeadEndPath {
                    seed,
                    steps: prefix_steps(nodes, edges, n),
                    at: at.clone(),
                });
            }
        }
    }

    pub(super) fn collect_paths(&mut self, nodes: &[Node], edges: &[Edge], seed: u64, multi: bool) {
        // The latest edges first: a path to a deep edge covers all the edges before it on the way
        let mut covered = vec![false; edges.len()];
        let mut chosen: Vec<Vec<usize>> = Vec::new();
        for e in (0..edges.len()).rev() {
            if covered[e] || !completes(nodes, edges[e].to) {
                continue;
            }
            let mut ids: Vec<usize> = prefix_edges(nodes, edges, edges[e].from);
            ids.push(e);
            let mut at = edges[e].to;
            while at != END {
                let n = nodes[at].next.expect("a node that completes has an edge");
                ids.push(n);
                at = edges[n].to;
            }
            for &i in &ids {
                covered[i] = true;
            }
            chosen.push(ids);
        }
        // Back to the order the edges were made in
        for ids in chosen.into_iter().rev() {
            let parts: Vec<&str> = ids
                .iter()
                .filter_map(|&i| edges[i].name_part.as_deref())
                .collect();
            let name = self.unique_name(path_name(&parts, seed, multi));
            self.paths.push(TestPath {
                name,
                seed,
                steps: numbered_steps(nodes, edges, &ids),
            });
        }
    }

    pub(super) fn unique_name(&mut self, name: String) -> String {
        let count = self.path_names.entry(name.clone()).or_insert(0);
        *count += 1;
        if *count == 1 {
            name
        } else {
            format!("{name}~{count}")
        }
    }

    /// The report. `written` is the program before the bodies of the labels not gone into were replaced.
    pub(super) fn finish(self, written: &Program) -> ExploreReport {
        let program = self.program;
        let under = skip::under_skipped(program, written);
        let mut skipped_labels = Vec::new();
        let mut unreached_stops = Vec::new();
        let mut unchosen_options = Vec::new();
        let mut unreached_labels = Vec::new();
        for (l, label) in program.labels.iter().enumerate() {
            let path =
                crate::base::ident::join(&program.modules[label.module as usize], &label.name);
            // The labels of tests run on their own, not from the start label
            if program.tests.iter().any(|t| t.label && t.name == path) {
                continue;
            }
            if label.is_skipped() && self.visited.contains(&(l as u32)) {
                skipped_labels.push(path);
                continue;
            }
            // A script does not have to use all of a package
            if program.is_package_module(label.module) {
                continue;
            }
            // What only a label not gone into may lead to is not known to be out of reach
            if under.contains(&l) && !self.visited.contains(&(l as u32)) {
                continue;
            }
            let arm = crate::program::written_label(&label.name).len() < label.name.len();
            if !arm && !self.visited.contains(&(l as u32)) {
                unreached_labels.push(path);
            }
            for (o, stop) in label.stops.iter().enumerate() {
                if !self.reached.contains(&(l, o as u32)) {
                    unreached_stops.push(stop_name(program, l, stop));
                }
                if let Some(info) = &stop.choice {
                    for (i, opt) in info.options.iter().enumerate() {
                        if !self.chosen.contains(&(l, o as u32, i)) {
                            unchosen_options.push(option_name(
                                program,
                                l,
                                opt.id.as_deref(),
                                opt.line,
                            ));
                        }
                    }
                }
            }
        }
        ExploreReport {
            paths: self.paths,
            errors: self.errors,
            warnings: self.warnings,
            unanswered: self.unanswered,
            unreached_stops,
            unchosen_options,
            unreached_labels,
            skipped_labels,
            states: self.states,
            truncated: self.truncated,
            violations: self.violations,
            depth_limited: self.depth_limited,
            halted: self.halted,
            witnesses: self.witnesses,
            dead_ends: self.dead_ends,
            seeds_skipped: 0,
            strategy: self.config.strategy,
            fuzz_runs: self.fuzz_runs,
            graphs: self.graphs,
        }
    }
}

pub(super) fn completes(nodes: &[Node], node: usize) -> bool {
    node == END || nodes[node].next.is_some()
}

/// Sets `Node::next` of every node that can reach the end: the edge of a shortest way, and among the shortest the one made
/// first (the first of the candidates).
pub(super) fn link_to_end(nodes: &mut [Node], edges: &[Edge]) {
    let mut incoming: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for (e, edge) in edges.iter().enumerate() {
        incoming[edge.to].push(e);
    }
    let mut dist: Vec<Option<usize>> = vec![None; nodes.len()];
    dist[END] = Some(0);
    let mut queue = VecDeque::from([END]);
    while let Some(t) = queue.pop_front() {
        let d = dist[t].expect("queued nodes have a distance");
        for &e in &incoming[t] {
            let f = edges[e].from;
            if dist[f].is_none() {
                dist[f] = Some(d + 1);
                queue.push_back(f);
            }
        }
    }
    for (e, edge) in edges.iter().enumerate() {
        if nodes[edge.from].next.is_none()
            && let (Some(df), Some(dt)) = (dist[edge.from], dist[edge.to])
            && df == dt + 1
        {
            nodes[edge.from].next = Some(e);
        }
    }
}

/// The steps of a path, with the numbers its fibers have when it is run (a path may go on from a state first reached by
/// another way, on which they had other numbers).
fn numbered_steps(nodes: &[Node], edges: &[Edge], path: &[usize]) -> Vec<ExploreStep> {
    // The numbers on this path at the node of the edge, when they are not those of the node
    let mut actual: Option<FiberNumbers> = None;
    path.iter()
        .map(|&e| {
            let edge = &edges[e];
            let here = &nodes[edge.from].fibers;
            let there = &nodes[edge.to].fibers;
            let mut step = edge.step.clone();
            if let Some(a) = &actual {
                step.fiber = FiberId::new(a.translate(here, step.fiber.get()));
            }
            let arrived = edge.fibers.as_ref().unwrap_or(there);
            let next = match &actual {
                Some(a) => a.follow(here, arrived),
                None => arrived.clone(),
            };
            actual = (next != *there).then_some(next);
            step
        })
        .collect()
}

/// The edges from the start to `node` along the first discovery.
pub(super) fn prefix_edges(nodes: &[Node], edges: &[Edge], node: usize) -> Vec<usize> {
    let mut ids = Vec::new();
    let mut at = node;
    while let Some(e) = nodes[at].parent {
        ids.push(e);
        at = edges[e].from;
    }
    ids.reverse();
    ids
}

pub(super) fn prefix_steps(nodes: &[Node], edges: &[Edge], node: usize) -> Vec<ExploreStep> {
    prefix_edges(nodes, edges, node)
        .into_iter()
        .map(|e| edges[e].step.clone())
        .collect()
}
