//! Per-edge subprocess execution and the parallel scheduler.
//!
//! The scheduler is dependency-driven: at any moment it dispatches every
//! ready edge (all of its inputs already produced or absent from the
//! plan) up to a `-j N` cap. Edge stdout/stderr is captured and handed
//! to the `Status` printer in completion order so logs interleave
//! correctly.
//!
//! Pool depth limits are honored: each edge whose rule (or per-edge
//! binding) sets `pool = name` is dispatched only while the pool's
//! in-flight count is below its declared `depth`. The implicit `console`
//! pool defaults to depth 1.
//!
//! SIGINT, SIGTERM and SIGHUP stop the running commands, and the outputs they
//! had changed are removed.

use super::depfile::{self, canonical_path};
use super::deps_log::DepsLog;
use super::dyndep::{self, Dyndeps};
use super::command::{INTERRUPTED, exit_code};
use super::expand::{edge_binding, expand_in_edge, is_generator, lookup_either};
use super::interrupt::Watch;
use super::jobserver::{self, Slot};
use super::files::{FileId, Files, PerFile, read_mtime};
use super::log;
use super::plan::{build_plan_with_recorded, resolve_targets};
use super::start_time::StartTimes;
use crate::cli::Options;
use crate::graph::{Edge, Rule, State};
use crate::status::{Mode, Status};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStringExt;
use std::sync::mpsc;
use std::thread;
use std::time::SystemTime;

pub struct RunReport {
    pub code: u8,
    /// True when at least one real (non-phony) edge was dispatched. Used
    /// by the manifest-regeneration pass to decide whether the manifest
    /// must be reloaded before the main build.
    pub ran: bool,
}

pub fn run(state: &State, opts: &Options) -> Result<u8, String> {
    Ok(run_targets(state, opts, None, true)?.code)
}

/// Run `targets_override` (or the normal resolved targets when `None`).
/// `announce_no_work` suppresses the trailing "no work to do" line for
/// the manifest-regeneration pass, which must stay silent when the
/// manifest is already up to date.
pub fn run_targets(
    state: &State,
    opts: &Options,
    targets_override: Option<&[String]>,
    announce_no_work: bool,
) -> Result<RunReport, String> {
    let (code, work) = run_selection(state, opts, targets_override, announce_no_work)?;
    Ok(RunReport {
        code,
        ran: work && !opts.dry_run,
    })
}

pub(crate) fn run_selection(
    state: &State,
    opts: &Options,
    targets_override: Option<&[String]>,
    announce_no_work: bool,
) -> Result<(u8, bool), String> {
    let targets = match targets_override {
        Some(t) => t.to_vec(),
        None => resolve_targets(state, opts),
    };
    if targets.is_empty() {
        if !opts.quiet && announce_no_work {
            println!("ninja: no work to do.");
        }
        return Ok((0, false));
    }
    // Surface unknown explicit targets the way ninja does — an error to
    // stdout, exit 1. Source files (no producer) are accepted only when
    // they're listed as inputs of some edge.
    for t in &targets {
        if !state.producers.contains_key(t) {
            let known = state.edges.iter().any(|e| {
                e.inputs.iter().any(|i| i == t)
                    || e.implicit_inputs.iter().any(|i| i == t)
                    || e.order_only_inputs.iter().any(|i| i == t)
            });
            if !known {
                println!("ninja: error: unknown target '{t}'");
                return Ok((1, false));
            }
        }
    }

    let plan = validate_plan(state, &targets, DepsLog::load(&state.record_path(".ninja_deps")))?;
    if plan.edges.order.is_empty() {
        if !opts.quiet && announce_no_work {
            println!("ninja: no work to do.");
        }
        return Ok((0, false));
    }

    let real_count = command_count(state, &plan.edges.order);
    let mode = Mode::detect();
    let mut status = Status::new(mode, opts.quiet, opts.verbose, real_count);
    schedule(
        opts,
        &targets,
        plan,
        &mut status,
        announce_no_work,
    )
}

struct BuildPlan<'a> {
    /// The manifest with every dyndep file loaded so far.
    state: Cow<'a, State>,
    dyndeps: Dyndeps,
    edges: PlannedEdges,
    /// What `deps = gcc` and `deps = msvc` edges reported in earlier builds.
    /// Their depfiles are removed once recorded here.
    deps_log: DepsLog,
    files: Files,
}

/// Edges in dependency order, each with what its depfile reported.
struct PlannedEdges {
    order: Vec<usize>,
    recorded: Vec<Recorded>,
}

struct Recorded {
    /// `None` when the record is missing or stale, so only running the edge
    /// can tell.
    inputs: Option<Vec<FileId>>,
    /// The edges that make any of those inputs.
    producers: Vec<usize>,
}

/// Plan from the manifest and from what earlier runs recorded, as Ninja does:
/// an edge may read a generated file that only its depfile names.
fn plan_recorded(
    state: &State,
    targets: &[String],
    dyndeps: &Dyndeps,
    deps_log: &DepsLog,
    files: &mut Files,
) -> Result<PlannedEdges, String> {
    let mut makers = PerFile::new();
    let mut recorded = HashMap::new();
    let order = build_plan_with_recorded(state, targets, |index| {
        let edge = &state.edges[index];
        files.read_edge(edge);
        // A dyndep file still to load may add an output that the depfile names.
        // Dispatch looks again once it is loaded.
        let pending = edge.dyndep.as_deref().is_some_and(|path| !dyndeps.is_loaded(path));
        let inputs = match load_discovered(state, edge, deps_log, files) {
            Err(_) if pending => None,
            inputs => inputs?,
        };
        let (outputs, edges) = inputs.iter().flatten()
            .filter_map(|&input| makers.get_or_insert_with(input, || {
                let (output, &producer) = state.producers.get_key_value(files.path(input).to_str()?)?;
                Some((output.as_str(), producer))
            }))
            .unzip();
        recorded.insert(index, Recorded { inputs, producers: edges });
        Ok(outputs)
    })?;
    let recorded = order.iter().filter_map(|index| recorded.remove(index)).collect();
    Ok(PlannedEdges { order, recorded })
}

fn validate_plan<'a>(state: &'a State, targets: &[String], deps_log: DepsLog) -> Result<BuildPlan<'a>, String> {
    let mut files = Files::default();
    let mut dyndeps = Dyndeps::new(state);
    let mut state = Cow::Borrowed(state);
    let mut inspected = HashSet::new();
    let mut previous_log = None;
    loop {
        let plan = plan_recorded(&state, targets, &dyndeps, &deps_log, &mut files)?;
        let mut planned = vec![false; state.edges.len()];
        for &index in &plan.order {
            planned[index] = true;
        }
        // A dyndep file that no edge makes says what it says before the build.
        let given = dyndeps.pending(|index| planned[index])
            .find(|path| !state.producers.contains_key(*path) && is_file(path))
            .map(str::to_string);
        if let Some(path) = given {
            dyndeps.load(&mut state, &path)?;
            continue;
        }
        let missing = missing_input(&state, targets, &plan.order, &dyndeps, &mut files)?;
        let Some((input, owner)) = missing else {
            return Ok(BuildPlan { state, dyndeps, edges: plan, deps_log, files });
        };
        // A file that an earlier build made may say which edge makes the input.
        let mut ready = None;
        for path in dyndeps.pending(|index| planned[index]) {
            if inspected.insert(path.to_string()) && is_file(path) {
                let build_log = previous_log.get_or_insert_with(|| log::load(&state.record_path(".ninja_log")));
                if producer_is_ready(&state, path, &dyndeps, build_log, &deps_log, &mut files, &mut HashSet::new())? {
                    ready = Some(path.to_string());
                    break;
                }
            }
        }
        let Some(path) = ready else {
            let context = owner.map_or_else(String::new, |out| format!(", needed by '{out}',"));
            return Err(format!("error: '{input}'{context} missing and no known rule to make it"));
        };
        dyndeps.load(&mut state, &path)?;
    }
}

fn command_count(state: &State, order: &[usize]) -> usize {
    order.iter().filter(|&&index| !state.edges[index].is_phony()).count()
}

fn is_file(path: &str) -> bool {
    std::path::Path::new(path).is_file()
}

/// The first input that the manifest names, that no edge makes and that does
/// not exist, with an output of the edge that reads it.
fn missing_input(
    state: &State,
    targets: &[String],
    order: &[usize],
    dyndeps: &Dyndeps,
    files: &mut Files,
) -> Result<Option<(String, Option<String>)>, String> {
    let consumed = order.iter().flat_map(|&index| {
        let edge = &state.edges[index];
        edge.inputs
            .iter()
            .chain(dyndeps.manifest_inputs(index, edge))
            .chain(&edge.order_only_inputs)
            .chain(&edge.dyndep)
            .map(move |input| (input, edge.outputs.first()))
    });
    for (input, owner) in targets.iter().map(|target| (target, None)).chain(consumed) {
        if state.producers.contains_key(input) || files.mtime_of(input).is_some() {
            continue;
        }
        match std::fs::metadata(input) {
            Ok(_) => {}
            Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                return Ok(Some((input.clone(), owner.cloned())));
            }
            Err(error) => return Err(format!("error: stat '{input}': {error}")),
        }
    }
    Ok(None)
}

fn producer_is_ready(
    state: &State,
    path: &str,
    dyndeps: &Dyndeps,
    build_log: &log::BuildLog,
    deps_log: &DepsLog,
    files: &mut Files,
    checking: &mut HashSet<String>,
) -> Result<bool, String> {
    if !checking.insert(path.to_string()) {
        return Err(format!("error: dependency cycle through '{path}'"));
    }
    let plan = plan_recorded(state, &[path.to_string()], dyndeps, deps_log, files)?;
    let mut phony_mtimes = HashMap::new();
    let mut dirty = HashSet::new();
    for (index, recorded) in plan.order.into_iter().zip(plan.recorded) {
        let mut edge = Cow::Borrowed(&state.edges[index]);
        if let Some(path) = edge.dyndep.as_deref() {
            if !std::path::Path::new(path).is_file() {
                return Ok(false);
            }
            let file = dyndep::read(path)?;
            if let Some(entry) = file.entry_for(&edge.outputs) {
                for input in &entry.implicit_inputs {
                    let producer = if state.producers.contains_key(input) {
                        Some(input)
                    } else {
                        file.entries.iter().find_map(|(output, declaration)| {
                            let &index = state.producers.get(output)?;
                            (state.edges[index].dyndep.as_deref() == Some(path)
                                && declaration.implicit_outputs.contains(input))
                            .then_some(output)
                        })
                    };
                    if let Some(producer) = producer
                        && !producer_is_ready(state, producer, dyndeps, build_log, deps_log, files, checking)?
                    {
                        return Ok(false);
                    }
                }
                let edge = edge.to_mut();
                edge.implicit_inputs.extend_from_slice(&entry.implicit_inputs);
                edge.implicit_outputs.extend_from_slice(&entry.implicit_outputs);
                if entry.restat {
                    edge.bindings.insert("restat".to_string(), "1".to_string());
                }
            }
        }
        if edge
            .inputs
            .iter()
            .chain(&edge.implicit_inputs)
            .chain(&edge.order_only_inputs)
            .any(|input| !state.producers.contains_key(input) && files.mtime_of(input).is_none())
        {
            return Ok(false);
        }
        if edge.is_phony() {
            let newest_input = newest_input_mtime(&edge, &phony_mtimes, files);
            let missing = is_zero_input_phony(&edge) && phony_output_missing(&edge, files);
            for output in edge.outputs.iter().chain(&edge.implicit_outputs) {
                let mtime = files.mtime_of(output);
                if missing {
                    dirty.insert(output.clone());
                }
                phony_mtimes.insert(output.clone(), mtime.or(newest_input));
            }
            continue;
        }
        let Some(rule) = state.rules.get(&edge.rule) else {
            return Ok(false);
        };
        let command = rule.bindings.get("command").map(String::as_str).unwrap_or("");
        let hash = log::hash_command(&expand_in_edge(state, &edge, command));
        if !is_generator(state, &edge)
            && edge.outputs.iter().chain(&edge.implicit_outputs).any(|output| {
                !build_log.entries.get(output).is_some_and(|entry| entry.command_hash == hash)
            })
        {
            return Ok(false);
        }
        if edge_needs_run(
            state,
            &edge,
            recorded.inputs.as_deref(),
            files,
            &dirty,
            &phony_mtimes,
            build_log,
            rule_has_restat(state, &edge),
        ) {
            return Ok(false);
        }
    }
    checking.remove(path);
    Ok(true)
}

/// Dependency-driven scheduler. Walks the topologically-ordered plan and
/// keeps up to `-j N` edges in flight at once. Phony edges complete
/// instantly without spawning a subprocess.
fn schedule(
    opts: &Options,
    targets: &[String],
    plan: BuildPlan<'_>,
    status: &mut Status,
    announce_no_work: bool,
) -> Result<(u8, bool), String> {
    let BuildPlan { mut state, mut dyndeps, edges: mut plan, mut deps_log, mut files } = plan;
    let edge_count = state.edges.len();
    let jobs = opts.jobs_count().max(1);
    let explain = opts.explain();

    // GNU make jobserver client. We only consult MAKEFLAGS when the
    // user did *not* pass `-j N` explicitly — `-j N` always wins,
    // matching reference ninja. A pipe-mode jobserver is rejected
    // with a friendly stderr warning and we fall back to local `-j`.
    let mut jobserver_client = if !opts.dry_run && opts.jobs.is_none() {
        match jobserver::detect_from_env() {
            Ok(c) => c,
            Err(msg) => {
                eprintln!("ninja: warning: {msg}");
                None
            }
        }
    } else {
        None
    };
    // When a jobserver is active, defer to the pool — the local `-j`
    // cap is effectively unlimited so the only thing throttling us is
    // token availability. Otherwise keep the GuessParallelism cap.
    let jobs = if jobserver_client.is_some() {
        usize::MAX
    } else {
        jobs
    };
    // Everything below is indexed by edge, because loading a dyndep file can
    // change the plan while edges run. The implicit token is taken first;
    // explicit ones are written back to the FIFO on release.
    let mut held_slots: Vec<Option<Slot>> = (0..edge_count).map(|_| None).collect();
    let mut done = vec![false; edge_count];
    let mut started = vec![false; edge_count];
    // Edges whose command ran, or would have run in a dry run.
    let mut ran = vec![false; edge_count];
    let mut blocked = vec![false; edge_count];
    let mut failed = Vec::new();
    let Wiring { mut dependents, mut remaining, mut position } = wire(&state, &plan, &done);

    let mut in_flight = 0usize;
    let (tx, rx) = mpsc::channel::<Event>();
    let mut watch: Option<Watch> = None;
    let mut running: HashMap<usize, RunningEdge> = HashMap::new();
    let mut start_times = StartTimes::default();
    // We treat any non-zero exit as a "failure" and stop launching new
    // edges once `failure_count` reaches the user's `-k N` threshold.
    // The first failure code is preserved as the process exit status.
    let mut hard_failure: Option<u8> = None;
    let mut failure_count: usize = 0;
    let failure_limit = opts.failure_limit();
    let mut interrupted = false;
    // Per-pool in-flight counts. Edges whose rule (or per-edge binding)
    // sets `pool = name` may not start while `pool_in_flight[name] >=
    // pools[name]`. The implicit `console` pool has depth 1.
    let mut pool_in_flight: HashMap<String, usize> = HashMap::new();
    // Tracks whether we actually dispatched any subprocess work. If
    // every edge in the plan was skipped (clean / phony) we still owe
    // the user the canonical "ninja: no work to do." message.
    let mut any_real_work = false;
    let mut preview = Vec::new();
    let mut preview_failure = None;
    let mut dyndep_failure: Option<String> = None;
    let mut deps_failure: Option<String> = None;

    // Cross-invocation persistence via `.ninja_log`. We load whatever the
    // last run wrote so a header touch (or command change) two builds ago
    // still triggers a rebuild today, then keep a writer open to append
    // fresh entries as edges complete.
    let log_path = state.record_path(".ninja_log");
    if !opts.dry_run {
        ensure_parent_dir(&log_path);
    }
    let prev_log = log::load(&log_path);
    let mut log_writer = (!opts.dry_run).then(|| log::Writer::new(&log_path));

    // Nodes start clean, apart from the few that `mark_dirty` finds. The check
    // at dispatch, after the dyndep file has supplied any `restat` binding and
    // more inputs, decides whether an edge runs.
    let mut command_hashes: Vec<Option<u64>> = vec![None; edge_count];
    let mut dirty: HashSet<String> = HashSet::new();
    let mut phony_mtimes = HashMap::new();
    mark_dirty(&state, &plan.order, &prev_log, &ran, &mut command_hashes, &mut dirty, &mut files);

    loop {
        // Dispatch every ready edge up to the parallelism cap. We stop
        // launching new work once a hard failure or interruption fires
        // — let in-flight jobs drain so their output is preserved.
        let stop_dispatching =
            failure_count >= failure_limit || interrupted || dyndep_failure.is_some() || deps_failure.is_some();
        let mut progressed = false;
        let mut load_again = false;
        if !stop_dispatching {
            // Load every dyndep file that is ready before deciding which edges
            // to dispatch, as each may add to what the others wait for.
            let ready: Vec<String> = dyndeps.pending(|index| position[index].is_some())
                .filter(|path| state.producers.get(*path).is_none_or(|&producer| done[producer]) && is_file(path))
                .map(str::to_string)
                .collect();
            let mut changed = false;
            for path in ready {
                match dyndeps.load(&mut state, &path) {
                    Ok(added) => changed |= added,
                    Err(error) => {
                        dyndep_failure = Some(error);
                        break;
                    }
                }
            }
            if changed && dyndep_failure.is_none() {
                match plan_recorded(&state, targets, &dyndeps, &deps_log, &mut files) {
                    Ok(updated) => {
                        // An edge that was up to date may read a file that is
                        // now known to be made in this build. Check it again.
                        for &index in &plan.order {
                            if started[index] && !ran[index] {
                                started[index] = false;
                                done[index] = false;
                            }
                        }
                        let known = command_count(&state, &plan.order);
                        plan = updated;
                        Wiring { dependents, remaining, position } = wire(&state, &plan, &done);
                        for &index in &failed {
                            block(index, &dependents, &mut blocked);
                        }
                        mark_dirty(&state, &plan.order, &prev_log, &ran, &mut command_hashes, &mut dirty, &mut files);
                        status.total += command_count(&state, &plan.order) - known;
                    }
                    Err(error) => dyndep_failure = Some(error),
                }
            }
            if dyndep_failure.is_some() {
                continue;
            }
            for slot in 0..plan.order.len() {
                let edge_idx = plan.order[slot];
                if started[edge_idx] || blocked[edge_idx] || remaining[edge_idx] > 0 {
                    continue;
                }
                if in_flight >= jobs {
                    break;
                }
                if let Some(path) = &state.edges[edge_idx].dyndep
                    && !dyndeps.is_loaded(path)
                {
                    if is_file(path) {
                        // Its producer was up to date, and this pass passed it.
                        load_again = true;
                        break;
                    }
                    if opts.dry_run {
                        preview_failure.get_or_insert_with(|| (preview.len(), path.clone()));
                    } else {
                        dyndep_failure = Some(format!("error: loading '{path}': dyndep file is missing"));
                        break;
                    }
                }
                // Pool capacity check. Only real (non-phony) edges
                // count against a pool — phonies don't spawn work.
                let pool_name = pool_for_edge(&state, &state.edges[edge_idx]);
                if let Some(name) = pool_name.as_deref()
                    && !state.edges[edge_idx].is_phony()
                {
                    let cap = state.pools.get(name).copied().unwrap_or(if name == "console" {
                        1
                    } else {
                        usize::MAX
                    });
                    let cur = pool_in_flight.get(name).copied().unwrap_or(0);
                    if cur >= cap {
                        continue;
                    }
                }
                // Console-pool gate: a console edge must own the
                // terminal exclusively. Wait until every in-flight
                // async edge has drained before taking it. Conversely,
                // a non-console edge must never start while the
                // console is locked (defensive — synchronous console
                // execution makes this unreachable in practice).
                let is_console_now =
                    !state.edges[edge_idx].is_phony() && is_console_edge(&state, &state.edges[edge_idx]);
                if is_console_now && in_flight > 0 {
                    continue;
                }
                if !is_console_now && !state.edges[edge_idx].is_phony() && status.console_locked() {
                    continue;
                }
                let edge = state.edges[edge_idx].clone();
                if edge.is_phony() {
                    let newest_input = newest_input_mtime(&edge, &phony_mtimes, &mut files);
                    let input_dirty = edge
                        .inputs
                        .iter()
                        .chain(&edge.implicit_inputs)
                        .any(|input| dirty.contains(input));
                    for output in edge.outputs.iter().chain(&edge.implicit_outputs) {
                        phony_mtimes.insert(output.clone(), files.mtime_of(output).or(newest_input));
                        if input_dirty {
                            dirty.insert(output.clone());
                        }
                    }
                    // Phony "completes" instantly; mark done inline so we
                    // can dispatch its dependents on this same loop turn.
                    started[edge_idx] = true;
                    progressed = true;
                    complete(edge_idx, &dependents, &mut done, &mut remaining);
                    continue;
                }
                let restat = rule_has_restat(&state, &edge);
                if edge.dyndep.is_some() && plan.recorded[slot].inputs.is_none() {
                    plan.recorded[slot].inputs = load_discovered(&state, &edge, &deps_log, &mut files)?;
                }
                let needs = edge_needs_run(&state, &edge, plan.recorded[slot].inputs.as_deref(), &mut files, &dirty, &phony_mtimes, &prev_log, restat);
                if !needs || opts.dry_run {
                    if needs {
                        let (_, shown) = describe_command(&state, &edge, opts)?;
                        preview.push(shown);
                    }
                    started[edge_idx] = true;
                    ran[edge_idx] = needs;
                    for o in edge.outputs.iter().chain(&edge.implicit_outputs) {
                        if needs {
                            dirty.insert(o.clone());
                        } else {
                            dirty.remove(o);
                        }
                    }
                    progressed = true;
                    complete(edge_idx, &dependents, &mut done, &mut remaining);
                    continue;
                }
                if watch.is_none() {
                    let tx = tx.clone();
                    watch = Some(Watch::start(move || {
                        let _ = tx.send(Event::Interrupted);
                    })?);
                }
                if watch.as_ref().is_some_and(Watch::interrupted) {
                    break;
                }
                let acquired_slot = if let Some(c) = jobserver_client.as_mut() {
                    match c.try_acquire() {
                        Some(s) => Some(s),
                        None => continue,
                    }
                } else {
                    None
                };
                started[edge_idx] = true;
                ran[edge_idx] = true;
                held_slots[edge_idx] = acquired_slot;
                in_flight += 1;
                any_real_work = true;
                if let Some(name) = pool_name.as_deref() {
                    *pool_in_flight.entry(name.to_string()).or_insert(0) += 1;
                }
                let prepared = prepare(&state, &edge, opts)?;
                // Capture explain lines for dirty inputs of this edge.
                let explain_lines: Vec<String> = if explain {
                    let mut seen = HashSet::new();
                    edge.inputs
                        .iter()
                        .chain(&edge.implicit_inputs)
                        .chain(&edge.order_only_inputs)
                        .filter(|i| dirty.contains(i.as_str()))
                        .filter(|i| seen.insert((*i).clone()))
                        .map(|i| format!("ninja explain: {i} is dirty"))
                        .collect()
                } else {
                    Vec::new()
                };
                let outputs = edge
                    .outputs
                    .iter()
                    .chain(&edge.implicit_outputs)
                    .map(|path| OutputBeforeRun { path: path.clone(), mtime: files.mtime_of(path) })
                    .collect();
                running.insert(edge_idx, RunningEdge { outputs, restat, depfile: prepared.depfile.clone(), started: start_times.now() });
                if is_console_now {
                    status.build_started_console(&prepared.shown);
                } else {
                    status.build_started(&prepared.shown);
                }
                let tx = tx.clone();
                let cmd_hash = command_hashes[edge_idx].unwrap_or_default();
                let send_outcome = move |run_command: fn(&Prepared) -> OutcomeKind| {
                    let kind = run_command(&prepared);
                    let outcome = EdgeOutcome {
                        edge: edge_idx,
                        shown: prepared.shown,
                        kind,
                        explain: explain_lines,
                        command_hash: cmd_hash,
                    };
                    let _ = tx.send(Event::Finished(outcome));
                };
                if is_console_now {
                    // Console-pool edges run synchronously on the main
                    // thread with inherited stdio so the child can
                    // draw progress bars / read stdin. The status
                    // printer is locked for the duration so any
                    // non-console completion that arrives mid-run is
                    // buffered and drained at unlock time. We still
                    // inject the outcome through `tx` so the unified
                    // reap path handles bookkeeping (dirtiness,
                    // .ninja_log, deps_log, pool/jobserver release).
                    status.lock_console();
                    send_outcome(execute_console);
                } else {
                    thread::spawn(move || send_outcome(execute));
                }
            }
        }

        if load_again {
            continue;
        }
        if in_flight == 0 {
            let unstarted = plan.order.iter().any(|&index| !started[index]);
            if unstarted && progressed && dyndep_failure.is_none() {
                continue;
            }
            if unstarted && held_slots.iter().any(|s| s.is_some()) {
                if let Some(c) = jobserver_client.as_mut() {
                    for held in &mut held_slots {
                        if let Some(token) = held.take() {
                            c.release(token);
                        }
                    }
                }
                continue;
            }
            break;
        }

        // Wait for the next completion, then opportunistically drain
        // any other already-arrived completions before re-entering the
        // dispatch loop. This keeps pacing deterministic and — more
        // importantly — lets us load *all* freshly-written dyndep files
        // before deciding which dependent edges to dispatch, so a
        // "multiple rules generate X" collision is detected before
        // either consumer commits to running.
        let Ok(first) = rx.recv() else {
            break;
        };
        let mut batch = Vec::new();
        for event in std::iter::once(first).chain(rx.try_iter()) {
            if let Event::Finished(outcome) = event {
                batch.push(outcome);
            }
        }
        if watch.as_ref().is_some_and(Watch::interrupted) {
            break;
        }
        // Sort batched completions by plan position so output ordering is
        // deterministic when several short edges finish nearly
        // simultaneously. Edges that finish in a different batch
        // i.e. distinct rx.recv() blocks still appear in completion
        // order, preserving the interleaving asserted by test_issue_1418.
        batch.sort_by_key(|outcome| position[outcome.edge]);
        for outcome in batch {
            in_flight -= 1;
            let edge_idx = outcome.edge;
            let edge_run = running.remove(&edge_idx).expect("a finished edge was running");
            // Release the pool slot this edge held, if any.
            if let Some(name) = pool_for_edge(&state, &state.edges[edge_idx])
                && !state.edges[edge_idx].is_phony()
                && let Some(c) = pool_in_flight.get_mut(&name)
            {
                *c = c.saturating_sub(1);
            }
            // Return the jobserver token, if any, before reaping the
            // next batch — other clients (or our own next dispatch
            // pass) can then claim it.
            if let (Some(c), Some(slot_token)) =
                (jobserver_client.as_mut(), held_slots[edge_idx].take())
            {
                c.release(slot_token);
            }
            if interrupted {
                edge_run.discard_outputs();
                continue;
            }
            for output in &edge_run.outputs {
                files.reread(&output.path);
            }
            // Update dirty status for the outputs based on restat.
            let outputs_dirty = edge_run.outputs.iter().any(|output| {
                !edge_run.restat || output.mtime.is_none() || files.mtime_of(&output.path) != output.mtime
            });
            for output in &edge_run.outputs {
                if outputs_dirty {
                    dirty.insert(output.path.clone());
                } else {
                    dirty.remove(&output.path);
                }
            }
            // Print any captured explain lines just before the
            // corresponding `[N/T]` status line. Doing it here keeps the
            // pair tightly grouped even when multiple edges complete in
            // the same batch.
            for line in &outcome.explain {
                println!("{line}");
            }
            let edge_was_console =
                is_console_edge(&state, &state.edges[edge_idx]) && !state.edges[edge_idx].is_phony();
            match outcome.kind {
                OutcomeKind::Ok { combined } => {
                    complete(edge_idx, &dependents, &mut done, &mut remaining);
                    if edge_was_console {
                        status.build_finished_console(&outcome.shown);
                    } else {
                        status.build_finished(&outcome.shown, &combined);
                    }
                    let finished = SystemTime::now();
                    let entry = log::LogEntry {
                        start_ms: (log::mtime_to_ns(edge_run.started.or(Some(finished))) / 1_000_000) as u64,
                        end_ms: (log::mtime_to_ns(Some(finished)) / 1_000_000) as u64,
                        mtime_ns: log::mtime_to_ns(edge_run.recorded_mtime(is_generator(&state, &state.edges[edge_idx]), &mut files)),
                        command_hash: outcome.command_hash,
                    };
                    if let Some(writer) = &mut log_writer {
                        for output in &edge_run.outputs {
                            writer.record(std::slice::from_ref(&output.path), &entry);
                        }
                    }
                    if let Err(error) = record_cached_deps(&state, &state.edges[edge_idx], &mut deps_log, &mut files) {
                        deps_failure.get_or_insert(error);
                    }
                }
                OutcomeKind::Failed { code, combined } => {
                    if let Some(writer) = &mut log_writer {
                        writer.record(&edge_run.changed_outputs(), &log::LogEntry::FAILED);
                    }
                    // A failed edge never releases its dependents. Mark the
                    // subtree as blocked as well, so blocked dyndep producers
                    // do not prevent independent metadata from being loaded.
                    failed.push(edge_idx);
                    block(edge_idx, &dependents, &mut blocked);
                    if edge_was_console {
                        // The child wrote any failure detail directly
                        // to the terminal; we still emit the
                        // FAILED:/header that execute_console
                        // assembled so the user sees the exit code
                        // and the failing command.
                        status.build_finished_console(&outcome.shown);
                        let mut stdout = std::io::stdout().lock();
                        use std::io::Write as _;
                        let _ = stdout.write_all(&combined);
                        let _ = stdout.flush();
                    } else {
                        status.build_finished(&outcome.shown, &combined);
                    }
                    if hard_failure.is_none() {
                        hard_failure = Some(code);
                    }
                    failure_count += 1;
                }
                OutcomeKind::Interrupted => {
                    interrupted = true;
                }
            }
        }
    }

    if opts.dry_run {
        let mut status = Status::new(Mode::detect(), opts.quiet, opts.verbose, preview.len());
        let (visible, missing) = match &preview_failure {
            Some((visible, path)) => (*visible, Some(path)),
            None => (preview.len(), None),
        };
        for shown in &preview[..visible] {
            status.build_finished(shown, &[]);
        }
        status.finish();
        if let Some(path) = missing {
            println!("ninja: build stopped: loading '{path}': No such file or directory.");
            return Ok((1, visible != 0));
        }
        any_real_work = visible != 0;
    }
    status.finish();
    if let Some(watch) = watch.filter(Watch::interrupted) {
        interrupted = true;
        watch.wait_for_commands();
        for edge in running.values() {
            edge.discard_outputs();
        }
        if let Some(c) = jobserver_client.as_mut() {
            for token in held_slots.iter_mut().filter_map(Option::take) {
                c.release(token);
            }
        }
    }
    if interrupted {
        println!("ninja: build stopped: interrupted by user.");
        return Ok((INTERRUPTED, any_real_work));
    }
    if let Some(msg) = dyndep_failure {
        // Match upstream wording exactly:
        //   ninja: build stopped: multiple rules generate X.
        eprintln!("ninja: build stopped: {msg}.");
        return Ok((1, any_real_work));
    }
    if let Some(error) = deps_failure {
        return Err(error);
    }
    if let Some(code) = hard_failure {
        eprintln!("ninja: build stopped: subcommand failed.");
        return Ok((code, any_real_work));
    }
    if plan.order.iter().any(|&index| !started[index]) {
        return Err("error: build stopped: stuck [this is a bug]".to_string());
    }
    if !any_real_work && !opts.quiet && announce_no_work {
        // Every edge in the plan was either phony or skipped because
        // its outputs were already up to date — match reference ninja
        // and tell the user there's nothing to do.
        println!("ninja: no work to do.");
    }
    Ok((0, any_real_work))
}

/// How the planned edges wait for each other, by edge index.
struct Wiring {
    dependents: Vec<Vec<usize>>,
    /// How many edges that are not done each edge waits for.
    remaining: Vec<usize>,
    /// Where each planned edge stands in the plan.
    position: Vec<Option<usize>>,
}

fn wire(state: &State, plan: &PlannedEdges, done: &[bool]) -> Wiring {
    let mut dependents = vec![Vec::new(); state.edges.len()];
    let mut remaining = vec![0; state.edges.len()];
    let mut position = vec![None; state.edges.len()];
    for (slot, &index) in plan.order.iter().enumerate() {
        position[index] = Some(slot);
    }
    for (&index, recorded) in plan.order.iter().zip(&plan.recorded) {
        let edge = &state.edges[index];
        let mut seen = HashSet::new();
        for &producer in edge
            .inputs
            .iter()
            .chain(&edge.implicit_inputs)
            .chain(&edge.order_only_inputs)
            .chain(&edge.dyndep)
            .filter_map(|input| state.producers.get(input))
            .chain(&recorded.producers)
        {
            if position[producer].is_some() && seen.insert(producer) {
                dependents[producer].push(index);
                remaining[index] += usize::from(!done[producer]);
            }
        }
    }
    Wiring { dependents, remaining, position }
}

/// Mark what is known to be out of date before anything runs: outputs whose
/// logged command differs, and phony edges with no inputs and a missing output
/// ('.FORCE'-style nodes). An edge that ran has settled its outputs already.
fn mark_dirty(
    state: &State,
    order: &[usize],
    previous_log: &log::BuildLog,
    ran: &[bool],
    command_hashes: &mut [Option<u64>],
    dirty: &mut HashSet<String>,
    files: &mut Files,
) {
    for &index in order {
        if ran[index] {
            continue;
        }
        let edge = &state.edges[index];
        let hash = *command_hashes[index].get_or_insert_with(|| {
            let command = state.rules.get(&edge.rule).and_then(|rule| rule.bindings.get("command"));
            match command {
                Some(command) if !edge.is_phony() => log::hash_command(&expand_in_edge(state, edge, command)),
                _ => 0,
            }
        });
        if edge.is_phony() {
            if is_zero_input_phony(edge) && phony_output_missing(edge, files) {
                dirty.extend(edge.outputs.iter().chain(&edge.implicit_outputs).cloned());
            }
        } else if !is_generator(state, edge) {
            dirty.extend(
                edge.outputs
                    .iter()
                    .chain(&edge.implicit_outputs)
                    .filter(|output| previous_log.entries.get(*output).is_none_or(|entry| entry.command_hash != hash))
                    .cloned(),
            );
        }
    }
}

/// Keep `index` and everything that waits for it from running.
fn block(index: usize, dependents: &[Vec<usize>], blocked: &mut [bool]) {
    let mut pending = vec![index];
    let mut seen = HashSet::new();
    while let Some(index) = pending.pop() {
        if seen.insert(index) {
            blocked[index] = true;
            pending.extend(&dependents[index]);
        }
    }
}

fn complete(index: usize, dependents: &[Vec<usize>], done: &mut [bool], remaining: &mut [usize]) {
    done[index] = true;
    for &dependent in &dependents[index] {
        if !done[dependent] {
            remaining[dependent] -= 1;
        }
    }
}

/// Decide whether the edge still needs to run *right now*. An edge
/// needs to run if any of its outputs is missing on disk, any of its
/// outputs has been flagged dirty, or any of its inputs is currently
/// flagged dirty. Inputs its depfile reported count like declared ones.
fn edge_needs_run(
    state: &State,
    edge: &Edge,
    discovered: Option<&[FileId]>,
    files: &mut Files,
    dirty: &HashSet<String>,
    phony_mtimes: &HashMap<String, Option<SystemTime>>,
    previous_log: &log::BuildLog,
    restat: bool,
) -> bool {
    let Some(discovered) = discovered else {
        return true;
    };
    if edge
        .inputs
        .iter()
        .chain(&edge.implicit_inputs)
        .any(|input| dirty.contains(input) || (files.mtime_of(input).is_none() && !state.producers.contains_key(input)))
    {
        return true;
    }
    let mut newest_discovered = None;
    for &input in discovered {
        if !dirty.is_empty() && files.path(input).to_str().is_some_and(|path| dirty.contains(path)) {
            return true;
        }
        let mtime = match files.mtime(input) {
            Some(mtime) => Some(mtime),
            // A phony input need not exist: it is as new as its own inputs.
            None => match files.path(input).to_str().and_then(|path| phony_mtimes.get(path)) {
                Some(mtime) => *mtime,
                None => return true,
            },
        };
        newest_discovered = newest_discovered.max(mtime);
    }
    let mut newest_input = None;
    let generator = is_generator(state, edge);
    for o in edge.outputs.iter().chain(&edge.implicit_outputs) {
        if dirty.contains(o) {
            return true;
        }
        let Some(observed) = files.mtime_of(o) else {
            return true;
        };
        let entry = previous_log.entries.get(o);
        // An edge that a dyndep file or `generator` spares the comparison of
        // commands still has to notice this.
        if entry == Some(&log::LogEntry::FAILED) {
            return true;
        }
        let built_ns = built_ns(entry, observed, restat, generator);
        let input_mtime = *newest_input
            .get_or_insert_with(|| log::mtime_to_ns(newest_input_mtime(edge, phony_mtimes, files).max(newest_discovered)));
        if built_ns < input_mtime {
            return true;
        }
    }
    false
}

/// The time an input must not be newer than for the output to be current.
///
/// An input edited while the command ran can be older than the output, so the
/// logged start of the command counts too.
fn built_ns(entry: Option<&log::LogEntry>, observed: SystemTime, restat: bool, generator: bool) -> u128 {
    let observed_ns = log::mtime_to_ns(Some(observed));
    match entry {
        None => observed_ns,
        // The command may have left an older output as it was.
        Some(entry) if restat => entry.mtime_ns,
        Some(entry) if generator => observed_ns.min(entry.mtime_ns),
        // Earlier versions logged the output's own time here. Their start time
        // is in whole milliseconds, so allow for the part that was cut off.
        Some(entry) => observed_ns.min(entry.mtime_ns).min((u128::from(entry.start_ms) + 1) * 1_000_000),
    }
}

// A zero-input phony may name a real file (Meson uses this for optional
// regeneration inputs). If any output is missing the edge acts as a force
// dependency, otherwise each output retains its own observed timestamp.
fn is_zero_input_phony(edge: &Edge) -> bool {
    edge.is_phony() && edge.inputs.is_empty() && edge.implicit_inputs.is_empty() && edge.order_only_inputs.is_empty()
}

fn phony_output_missing(edge: &Edge, files: &mut Files) -> bool {
    edge.outputs.iter().chain(&edge.implicit_outputs).any(|output| files.mtime_of(output).is_none())
}

fn newest_input_mtime(
    edge: &Edge,
    phony_mtimes: &HashMap<String, Option<SystemTime>>,
    files: &mut Files,
) -> Option<SystemTime> {
    edge.inputs
        .iter()
        .chain(&edge.implicit_inputs)
        .filter_map(|input| match phony_mtimes.get(input) {
            Some(mtime) => *mtime,
            None => files.mtime_of(input),
        })
        .max()
}

/// The inputs an edge's last run reported through its depfile, or `None` when
/// the record is missing or stale.
fn load_discovered(
    state: &State,
    edge: &Edge,
    deps_log: &DepsLog,
    files: &mut Files,
) -> Result<Option<Vec<FileId>>, String> {
    let (Some(rule), Some(out)) = (state.rules.get(&edge.rule), first_output(edge)) else {
        return Ok(Some(Vec::new()));
    };
    let Some(path) = edge_binding(state, edge, rule, "depfile").filter(|path| !path.is_empty()) else {
        return Ok(Some(Vec::new()));
    };
    if uses_deps_log(edge, rule) {
        // Ninja removes the depfile once it is recorded. One that still has
        // content was left by a run that could not record it.
        let pending = std::fs::metadata(&path).is_ok_and(|depfile| depfile.len() > 0);
        let mtime_ns = log::mtime_to_ns(files.mtime_of(out));
        let record = deps_log.records.get(out)
            .filter(|record| !pending && mtime_ns <= u128::from(record.mtime_ns));
        return Ok(record.map(|record| record.deps.iter().map(|&dep| files.logged(deps_log, dep)).collect()));
    }
    let Some(content) = read_depfile(&path)? else {
        return Ok(None);
    };
    let error = |reason: &str| Err(format!("error: {path}: {reason}"));
    let parsed = match depfile::parse(&content) {
        Ok(parsed) => parsed,
        Err(reason) => return error(&reason.to_string()),
    };
    let mut targets = parsed.outs.into_iter();
    let Some(primary) = targets.next() else {
        return error("no outputs declared");
    };
    if canonical_path(primary) != canonical_path(out.as_bytes().into()) {
        return Ok(None);
    }
    if let Some(unknown) = targets.find(|target| {
        !edge.outputs.iter().chain(&edge.implicit_outputs).any(|output| output.as_bytes() == &**target)
    }) {
        let unknown = String::from_utf8_lossy(&unknown);
        return error(&format!("depfile mentions '{unknown}' as an output, but no such output was declared"));
    }
    Ok(Some(dependency_paths(parsed.ins).iter().map(|input| files.id(input)).collect()))
}

fn first_output(edge: &Edge) -> Option<&String> {
    edge.outputs.iter().chain(&edge.implicit_outputs).next()
}

/// Read a depfile, or `None` if it is missing or empty: Ninja treats both as
/// a command that reported nothing.
fn read_depfile(path: &str) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(path) {
        Ok(content) => Ok(Some(content).filter(|content| !content.is_empty())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("reading depfile '{path}': {error}")),
    }
}

fn dependency_paths(paths: Vec<Cow<'_, [u8]>>) -> Vec<OsString> {
    paths.into_iter().map(|path| OsString::from_vec(canonical_path(path).into_owned())).collect()
}

fn uses_deps_log(edge: &Edge, rule: &Rule) -> bool {
    matches!(lookup_either(edge, rule, "deps").as_deref(), Some("gcc") | Some("msvc"))
}

fn record_cached_deps(state: &State, edge: &Edge, deps_log: &mut DepsLog, files: &mut Files) -> Result<(), String> {
    let Some(rule) = state.rules.get(&edge.rule) else { return Ok(()); };
    if !uses_deps_log(edge, rule) {
        return Ok(());
    }
    let Some(path) = edge_binding(state, edge, rule, "depfile").filter(|path| !path.is_empty()) else {
        return Ok(());
    };
    let content = read_depfile(&path)?;
    let deps = match &content {
        Some(content) => {
            let parsed = depfile::parse(content).map_err(|reason| format!("error: {path}: {reason}"))?;
            dependency_paths(parsed.ins)
        }
        None => Vec::new(),
    };
    for out in edge.outputs.iter().chain(&edge.implicit_outputs) {
        let mtime_ns = log::mtime_to_ns(files.mtime_of(out)) as u64;
        deps_log.record(out, mtime_ns, &deps)
            .map_err(|error| format!("writing .ninja_deps for '{out}': {error}"))?;
    }
    if content.is_some() {
        std::fs::remove_file(&path).map_err(|error| format!("removing depfile '{path}': {error}"))?;
    }
    Ok(())
}

/// As in Ninja, any value but an empty one turns `restat` on, `0` too.
fn rule_has_restat(state: &State, edge: &Edge) -> bool {
    edge.bindings.get("restat")
        .or_else(|| state.rules.get(&edge.rule)?.bindings.get("restat"))
        .is_some_and(|value| !value.is_empty())
}

/// Resolve the pool name for an edge by walking the standard binding
/// chain: per-edge bindings first, then the rule's bindings. Empty or
/// missing means "no pool" (unbounded).
fn pool_for_edge(state: &State, edge: &Edge) -> Option<String> {
    if let Some(v) = edge.bindings.get("pool")
        && !v.is_empty()
    {
        return Some(v.clone());
    }
    if let Some(rule) = state.rules.get(&edge.rule)
        && let Some(v) = rule.bindings.get("pool")
        && !v.is_empty()
    {
        return Some(v.clone());
    }
    None
}

/// True when this edge is bound to the implicit `console` pool, in
/// which case it must run with stdin/stdout/stderr inherited from
/// ninja and own the terminal exclusively for the duration.
fn is_console_edge(state: &State, edge: &Edge) -> bool {
    pool_for_edge(state, edge).as_deref() == Some("console")
}

/// Everything needed to run an edge in a worker thread, pre-resolved on
/// the main thread so the worker does no graph access.
struct Prepared {
    shown: String,
    command: String,
    shell: super::command::ShellPolicy,
    outputs: String,
    depfile: Option<String>,
    rspfile: Option<(String, String)>,
}

fn describe_command(state: &State, edge: &Edge, opts: &Options) -> Result<(String, String), String> {
    let rule = state
        .rules
        .get(&edge.rule)
        .ok_or_else(|| format!("unknown rule '{}'", edge.rule))?;
    let command = expand_in_edge(
        state,
        edge,
        rule.bindings
            .get("command")
            .map(|s| s.as_str())
            .unwrap_or(""),
    );
    let description = rule
        .bindings
        .get("description")
        .map(|d| expand_in_edge(state, edge, d))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| command.clone());
    let shown = if opts.verbose {
        command.clone()
    } else {
        description
    };
    Ok((command, shown))
}

fn prepare(state: &State, edge: &Edge, opts: &Options) -> Result<Prepared, String> {
    let (command, shown) = describe_command(state, edge, opts)?;
    let rule = &state.rules[&edge.rule];
    // Output and depfile parent dirs are created up-front so commands can
    // assume the output directory exists. Matches
    // `test_depfile_directory_creation`.
    for out in edge.outputs.iter().chain(&edge.implicit_outputs) {
        ensure_parent_dir(out);
    }
    let depfile = edge_binding(state, edge, rule, "depfile").filter(|path| !path.is_empty());
    if let Some(path) = &depfile {
        ensure_parent_dir(path);
    }

    let rspfile = edge_binding(state, edge, rule, "rspfile")
        .filter(|s| !s.is_empty())
        .map(|path| {
            let content = edge_binding(state, edge, rule, "rspfile_content")
                .unwrap_or_default();
            (path, content)
        });

    Ok(Prepared {
        shown,
        command,
        shell: super::command::ShellPolicy::from_env(),
        outputs: edge.outputs.join(" "),
        depfile,
        rspfile,
    })
}

struct OutputBeforeRun {
    path: String,
    mtime: Option<SystemTime>,
}

struct RunningEdge {
    outputs: Vec<OutputBeforeRun>,
    restat: bool,
    depfile: Option<String>,
    started: Option<SystemTime>,
}

impl RunningEdge {
    /// The time to log for a finished command: its start, so that an input
    /// edited while it ran is newer. Like Ninja, `restat` and `generator` edges
    /// log their newest output instead, unless `restat` finds one unchanged.
    fn recorded_mtime(&self, generator: bool, files: &mut Files) -> Option<SystemTime> {
        if self.started.is_some() && !self.restat && !generator {
            return self.started;
        }
        let mut newest = self.started;
        for output in &self.outputs {
            let mtime = files.mtime_of(&output.path);
            if self.started.is_some() && self.restat && mtime == output.mtime {
                return self.started;
            }
            newest = newest.max(mtime);
        }
        newest
    }

    /// What a failed command may have half written.
    fn changed_outputs(&self) -> Vec<String> {
        self.outputs
            .iter()
            .filter(|output| read_mtime(output.path.as_ref()) != output.mtime)
            .map(|output| output.path.clone())
            .collect()
    }

    /// Removes what an interrupted command may have half written.
    fn discard_outputs(&self) {
        let changed = self
            .outputs
            .iter()
            .filter(|output| self.depfile.is_some() || read_mtime(output.path.as_ref()) != output.mtime)
            .map(|output| &output.path);
        for path in changed.chain(&self.depfile) {
            if let Err(error) = std::fs::remove_file(path)
                && error.kind() != ErrorKind::NotFound
            {
                eprintln!("ninja: error: remove({path}): {error}");
            }
        }
    }
}

enum Event {
    Finished(EdgeOutcome),
    Interrupted,
}

struct EdgeOutcome {
    edge: usize,
    shown: String,
    kind: OutcomeKind,
    explain: Vec<String>,
    /// Hash of the command we ran for this edge. Carried into the
    /// completion handler so it can be appended to `.ninja_log`.
    command_hash: u64,
}

enum OutcomeKind {
    Ok { combined: Vec<u8> },
    Failed { code: u8, combined: Vec<u8> },
    Interrupted,
}

/// Worker-side: write the rspfile, spawn the command, capture output,
/// remove the rspfile. Decides whether the exit code maps to Ok, Failed,
/// or Interrupted (SIGINT).
fn execute(p: &Prepared) -> OutcomeKind {
    if let Some((path, content)) = &p.rspfile {
        ensure_parent_dir(path);
        if let Err(e) = std::fs::write(path, content) {
            return not_started(p, &format!("rspfile '{path}': {e}"));
        }
    }

    let result = super::command::output(&p.command, p.shell);

    if let Some((path, _)) = &p.rspfile {
        let _ = std::fs::remove_file(path);
    }

    let output = match result {
        Ok(o) => o,
        Err(e) => return not_started(p, &format!("failed to spawn: {e}")),
    };

    let mut combined = output.stdout;
    combined.extend_from_slice(&output.stderr);

    if output.status.success() {
        return OutcomeKind::Ok { combined };
    }

    let raw = exit_code(output.status);
    if raw == i32::from(INTERRUPTED) {
        return OutcomeKind::Interrupted;
    }
    let code: u8 = if !(0..=255).contains(&raw) {
        1
    } else {
        raw as u8
    };
    // Prepend the standard `FAILED: [code=N] outputs\ncommand\n` block
    // so it shows up between the status line and any captured output.
    let header = format!("FAILED: [code={raw}] {} \n{}\n", p.outputs, p.command);
    let mut buf = header.into_bytes();
    buf.extend_from_slice(&combined);
    OutcomeKind::Failed { code, combined: buf }
}

/// A command that never ran is a failed one, so that the build waits for the others.
fn not_started(p: &Prepared, reason: &str) -> OutcomeKind {
    let combined = format!("FAILED: [code=1] {} \n{}\nninja: {reason}\n", p.outputs, p.command).into_bytes();
    OutcomeKind::Failed { code: 1, combined }
}

/// Console-pool variant of `execute`: spawns the subprocess with
/// stdin/stdout/stderr inherited from ninja so the child owns the
/// terminal. Returns an `OutcomeKind` with empty `combined` on success
/// (the child's output went straight to the terminal); failures still
/// carry a synthetic `FAILED: [code=N] outputs\ncommand\n` header so
/// the eventual reap path can replay it after the console unlocks.
fn execute_console(p: &Prepared) -> OutcomeKind {
    if let Some((path, content)) = &p.rspfile {
        ensure_parent_dir(path);
        if let Err(e) = std::fs::write(path, content) {
            return not_started(p, &format!("rspfile '{path}': {e}"));
        }
    }

    let result = super::command::status(&p.command, p.shell);

    if let Some((path, _)) = &p.rspfile {
        let _ = std::fs::remove_file(path);
    }

    let status = match result {
        Ok(s) => s,
        Err(e) => return not_started(p, &format!("failed to spawn: {e}")),
    };

    if status.success() {
        return OutcomeKind::Ok {
            combined: Vec::new(),
        };
    }

    let raw = exit_code(status);
    if raw == i32::from(INTERRUPTED) {
        return OutcomeKind::Interrupted;
    }
    let code: u8 = if !(0..=255).contains(&raw) {
        1
    } else {
        raw as u8
    };
    let header = format!("FAILED: [code={raw}] {} \n{}\n", p.outputs, p.command);
    OutcomeKind::Failed {
        code,
        combined: header.into_bytes(),
    }
}

fn ensure_parent_dir(path: &str) {
    if let Some(parent) = std::path::Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = std::fs::create_dir_all(parent);
    }
}
