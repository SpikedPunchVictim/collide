//! Evaluating a view over the corpus (0.10, Views): its members, the steps of its closure, and the counts of what
//! went wrong on it. Pure: no I/O, no daemon, no store. The daemon (`ts-0119-tj`) loads view files and calls this.
//!
//! - **Membership** is `(where ∪ include ∪ closure ∪ over's members) − exclude`, then cut by `filter`, as task keys,
//!   in the corpus's order (key order), each key once. A view with none of the four parts has no members.
//! - **`over`** names a built-in view ([`crate::view_builtin`]) the view starts from. Its members keep the built-in's
//!   order, and its `cycle` and `unknown_blockers` come with them. It stands alone: `where`, `include` and `closure`
//!   are refused beside it.
//! - **`filter`** is a CEL expression over the same names as `where`, tested on the rows of the members once the
//!   rest is joined and `exclude` is out. It only cuts: it never adds a member. It cuts `members`, `steps` and a
//!   closure's `cycle`. It is compiled and budgeted as a `where` is.
//! - **`where`** is tested on each row of the corpus. A key at two paths has a row for each, and is a member when
//!   either row matches.
//! - **`include`, `exclude` and the closure goal** are task keys, as the corpus holds them (a key that was renamed
//!   still matches). A bare id is not a key: it is unmatched and counted, never guessed.
//! - **The closure** walks from the goal along the dependencies of [`crate::view_expr::dependencies`], the ones a
//!   view's `deps` holds, so the two cannot disagree. It walks open tasks only (a category other than `done` or
//!   `dropped`). The goal is always in, but a goal that is done is the whole closure: nothing is walked from it and it
//!   is no step, as the prototype board's generator has it. The walk goes through a task that `exclude` names:
//!   exclude removes members, it does not cut the walk.
//! - **A goal that is a collection's key** (an epic a source lists) makes each open task of the collection a goal. A
//!   collection is read before a task of the same key. One with no open task is an empty closure, not an error.
//! - **A goal that matches no task** (nor a collection) is [`ViewFailure::GoalUnmatched`] for a view whose members
//!   come from the closure alone (no `where`, no `include`), as the generator stops with an error. Beside a `where` or
//!   an `include` it is [`ViewCounts::goal_unmatched`]: the closure is empty and the other members stay.
//! - **The steps** are the closure's layers. The first holds the tasks with no dependency in the set, and each later
//!   one the tasks whose dependencies are all in earlier steps, in key order. When the layering stalls, a cycle is
//!   below it: the last step holds every task it could not place, and [`ViewResult::cycle`] names the ones on a cycle.
//!   Tasks `exclude` names are left out of the steps.
//! - **Counts**: [`ViewCounts`]. A failure of one view is that view's. [`compile_view`] gives a [`ViewFailure`] for a
//!   view that is refused, and nothing else is affected.

use crate::corpus::{Corpus, Row};
use crate::domain::Provenance;
use crate::item::Category;
use crate::owner::task::ViewReport;
use crate::provider::Task;
use crate::ready::UnknownTarget;
use crate::view::{Closure, Follow, View, ViewError, check_view};
use crate::view_builtin::BuiltinView;
use crate::view_expr::{
    Budgets, CompiledExpr, Estimate, ExprError, TaskVars, check_cost, compile_with_hook,
    dependencies, evaluate_pass,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

/// Why a view is refused. Either way it has no members.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewFailure {
    /// [`check_view`] refused it, with every reason.
    Check(Vec<ViewError>),
    /// Its `where` or its `filter` did not compile, names something a view may not, is too costly, or could not run.
    Expr(ExprError),
    /// A view of the closure alone names a goal that matches no task, so there is nothing to show.
    GoalUnmatched { goal: String },
}

impl fmt::Display for ViewFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ViewFailure::Check(errors) => {
                let reasons: Vec<String> = errors.iter().map(ToString::to_string).collect();
                write!(f, "{}", reasons.join("; "))
            }
            ViewFailure::Expr(error) => write!(f, "`where:` or `filter:` is refused: {error}"),
            ViewFailure::GoalUnmatched { goal } => {
                write!(f, "`closure.goal` `{goal}` matches no task")
            }
        }
    }
}

impl std::error::Error for ViewFailure {}

impl From<ExprError> for ViewFailure {
    fn from(error: ExprError) -> ViewFailure {
        ViewFailure::Expr(error)
    }
}

/// A view that passed [`compile_view`]: its checks, and its `where` and `filter` compiled and estimated.
#[derive(Debug)]
pub struct CompiledView {
    view: View,
    where_: Option<(CompiledExpr, Estimate)>,
    filter: Option<(CompiledExpr, Estimate)>,
    /// The built-in view `over` names: the view starts from its members.
    over: Option<BuiltinView>,
    /// The view core holds ([`crate::view_builtin`]) that this is: it has no `where`, and its members come from a rule.
    builtin: Option<BuiltinView>,
}

impl CompiledView {
    /// A view core holds ([`crate::view_builtin`]). It needs no check and no compile.
    pub fn builtin(which: BuiltinView) -> CompiledView {
        CompiledView {
            view: which.view(),
            where_: None,
            filter: None,
            over: None,
            builtin: Some(which),
        }
    }

    /// The built-in `ready` view.
    pub fn ready() -> CompiledView {
        CompiledView::builtin(BuiltinView::Ready)
    }

    /// The built-in `bottlenecks` view.
    pub fn bottlenecks() -> CompiledView {
        CompiledView::builtin(BuiltinView::Bottlenecks)
    }

    /// Whether core holds this view's rule.
    pub fn is_builtin(&self) -> bool {
        self.builtin.is_some()
    }

    pub fn view(&self) -> &View {
        &self.view
    }

    /// The estimate of the `where`, for the editor's note on `matches`. `None` for a view with no `where`.
    pub fn estimate(&self) -> Option<Estimate> {
        self.where_.as_ref().map(|(_, estimate)| *estimate)
    }
}

/// [`check_view`], then the `where`'s compile and its estimate against a board of `board_tasks` tasks, as one result
/// for one view.
pub fn compile_view(
    view: &View,
    board_tasks: usize,
    budgets: &Budgets,
) -> Result<CompiledView, ViewFailure> {
    compile_view_with(view, board_tasks, budgets, &|_| {})
}

/// [`compile_view`] with `before_parse` called with the `where` text just before the parse, on the parse's own thread.
/// A test that makes it panic shows what a panicking parse does to one view and to the others (ts-0119-tj).
pub fn compile_view_with(
    view: &View,
    board_tasks: usize,
    budgets: &Budgets,
    before_parse: &(dyn Fn(&str) + Sync),
) -> Result<CompiledView, ViewFailure> {
    check_view(view).map_err(ViewFailure::Check)?;
    let where_ = compile_part(view.where_.as_deref(), board_tasks, budgets, before_parse)?;
    let filter = compile_part(view.filter.as_deref(), board_tasks, budgets, before_parse)?;
    Ok(CompiledView {
        view: view.clone(),
        where_,
        filter,
        over: view.over.as_deref().and_then(BuiltinView::named),
        builtin: None,
    })
}

/// One CEL part of a view (`where` or `filter`), compiled and estimated: `None` when the view has none.
fn compile_part(
    source: Option<&str>,
    board_tasks: usize,
    budgets: &Budgets,
    before_parse: &(dyn Fn(&str) + Sync),
) -> Result<Option<(CompiledExpr, Estimate)>, ViewFailure> {
    let Some(source) = source else {
        return Ok(None);
    };
    let compiled = compile_with_hook(source, before_parse)?;
    let estimate = check_cost(&compiled, board_tasks, budgets)?;
    Ok(Some((compiled, estimate)))
}

/// What went wrong on one view. A clean view has the default: nothing, nothing and `false`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ViewCounts {
    /// The tasks whose `where` or `filter` raised an error, counted by reason. Each is excluded from `where`'s matches.
    pub errors: BTreeMap<String, u64>,
    /// The tasks that ran out of their own step budget.
    pub over_task_budget: u64,
    /// The pass ran out of its budget: the tasks after the last one tested were not tested.
    pub pass_budget_exhausted: bool,
    /// The tasks the `where` pass did not reach.
    pub not_reached: usize,
    /// The keys of `include` that match no task, so that a typo shows.
    pub unmatched_include: Vec<String>,
    /// The keys of `exclude` that match no task.
    pub unmatched_exclude: Vec<String>,
    /// The closure's goal, when it matches no task and the view has a `where` or an `include`: the closure is empty.
    pub goal_unmatched: Option<String>,
    /// The corpus's invalid items. Every view counts them: an unreadable file has no fields to match.
    pub invalid_items: usize,
    /// The problems in the parts of the members: the entries of each member's `part_problems`, a member once.
    pub part_problems: usize,
}

impl ViewCounts {
    /// The tasks that raised an error, over every reason.
    pub fn error_count(&self) -> u64 {
        self.errors.values().sum()
    }
}

/// A view's members and the steps of its closure.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ViewResult {
    /// The keys of the members, in the corpus's order.
    pub members: Vec<String>,
    /// The closure's layers, in key order inside each. See the module comment.
    pub steps: Vec<Vec<String>>,
    /// The tasks of the closure that lie on a dependency cycle, in key order. When there are any, the last step is
    /// the tasks the layering could not place: these, and the tasks that wait on them. For the built-in `ready` view,
    /// the tasks on a `blocked-by` cycle, none of which is ready.
    pub cycle: Vec<String>,
    /// The `blocked-by` links of the built-in `ready` view that name no item. Empty for any other view.
    pub unknown_blockers: Vec<UnknownTarget>,
    pub counts: ViewCounts,
}

/// The wire report of one evaluation of the view called `name`.
pub fn view_report(name: &str, result: &ViewResult) -> ViewReport {
    let counts = &result.counts;
    ViewReport {
        name: name.to_string(),
        error: None,
        members: wire_count(result.members.len()),
        errors: counts.errors.clone(),
        over_task_budget: counts.over_task_budget,
        pass_budget_exhausted: counts.pass_budget_exhausted,
        not_reached: wire_count(counts.not_reached),
        unmatched_include: counts.unmatched_include.clone(),
        unmatched_exclude: counts.unmatched_exclude.clone(),
        goal_unmatched: counts.goal_unmatched.clone(),
        invalid_items: wire_count(counts.invalid_items),
        part_problems: wire_count(counts.part_problems),
        steps: result.steps.clone(),
        cycle: result.cycle.clone(),
        unknown_blockers: result.unknown_blockers.clone(),
    }
}

fn wire_count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// The members, steps and counts of `compiled` over `corpus`.
pub fn evaluate_view(
    compiled: &CompiledView,
    corpus: &Corpus,
    budgets: &Budgets,
) -> Result<ViewResult, ViewFailure> {
    if let Some(builtin) = compiled.builtin {
        return Ok(builtin.evaluate(corpus));
    }
    let mut result = joined(compiled, corpus, budgets)?;
    if let Some((expression, _)) = &compiled.filter {
        cut_by_filter(
            &mut result,
            expression,
            compiled.over.is_none(),
            corpus,
            budgets,
        )?;
    }
    Ok(result)
}

/// The members the view's parts join to, `exclude` out and `filter` not yet applied.
fn joined(
    compiled: &CompiledView,
    corpus: &Corpus,
    budgets: &Budgets,
) -> Result<ViewResult, ViewFailure> {
    let view = &compiled.view;
    if let Some(over) = compiled.over {
        let mut result = over.evaluate(corpus);
        let (excluded, unmatched) = resolve_keys(corpus, &view.exclude);
        result.counts.unmatched_exclude = unmatched;
        result.members.retain(|key| !excluded.contains(key));
        result.counts.part_problems = part_problems_of(&corpus.rows(), &result.members);
        return Ok(result);
    }
    let rows = corpus.rows();
    let mut counts = ViewCounts {
        invalid_items: corpus.invalid().len(),
        ..ViewCounts::default()
    };
    let mut members: BTreeSet<String> = BTreeSet::new();

    if let Some((expression, _)) = &compiled.where_ {
        members.extend(matching(expression, corpus, &rows, budgets, &mut counts)?);
    }
    let (included, unmatched) = resolve_keys(corpus, &view.include);
    counts.unmatched_include = unmatched;
    members.extend(included);
    let (excluded, unmatched) = resolve_keys(corpus, &view.exclude);
    counts.unmatched_exclude = unmatched;

    let mut closure = Reach::default();
    if let Some(spec) = &view.closure {
        match goals_of(corpus, &rows, &spec.goal) {
            Some(goals) => closure = walk(corpus, &rows, spec, &goals),
            None if view.where_.is_none() && view.include.is_empty() => {
                return Err(ViewFailure::GoalUnmatched {
                    goal: spec.goal.clone(),
                });
            }
            None => counts.goal_unmatched = Some(spec.goal.clone()),
        }
    }
    members.extend(closure.set.iter().cloned());

    let (mut steps, mut cycle) = layers(&closure);
    steps
        .iter_mut()
        .for_each(|step| step.retain(|key| !excluded.contains(key)));
    steps.retain(|step| !step.is_empty());
    cycle.retain(|key| !excluded.contains(key));

    let mut seen = BTreeSet::new();
    let mut part_problems = 0;
    let members = rows
        .iter()
        .filter(|row| {
            let key = &row.task.key;
            members.contains(key) && !excluded.contains(key) && seen.insert(key)
        })
        .map(|row| {
            part_problems += row.task.part_problems.len();
            row.task.key.clone()
        })
        .collect();
    counts.part_problems = part_problems;
    Ok(ViewResult {
        members,
        steps,
        cycle,
        unknown_blockers: Vec::new(),
        counts,
    })
}

/// Cuts `result` to the members `expression` keeps. It tests the rows of the members only, and adds what went wrong to
/// the counts of the `where`. `cycle` of a closure is cut with the steps; `cycle` of `over` is the built-in's, and
/// stays whole, as it names tasks the built-in does not list.
fn cut_by_filter(
    result: &mut ViewResult,
    expression: &CompiledExpr,
    cut_cycle: bool,
    corpus: &Corpus,
    budgets: &Budgets,
) -> Result<(), ViewFailure> {
    let held: BTreeSet<&String> = result.members.iter().collect();
    let rows: Vec<Row<'_>> = corpus
        .rows()
        .into_iter()
        .filter(|row| held.contains(&row.task.key))
        .collect();
    let kept: BTreeSet<String> = matching(expression, corpus, &rows, budgets, &mut result.counts)?
        .into_iter()
        .collect();
    result.members.retain(|key| kept.contains(key));
    result
        .steps
        .iter_mut()
        .for_each(|step| step.retain(|key| kept.contains(key)));
    result.steps.retain(|step| !step.is_empty());
    if cut_cycle {
        result.cycle.retain(|key| kept.contains(key));
    }
    result.counts.part_problems = part_problems_of(&corpus.rows(), &result.members);
    Ok(())
}

/// The keys of the rows `expression` matches, with what went wrong written into `counts`.
fn matching(
    expression: &CompiledExpr,
    corpus: &Corpus,
    rows: &[Row<'_>],
    budgets: &Budgets,
    counts: &mut ViewCounts,
) -> Result<Vec<String>, ViewFailure> {
    let unblocks = corpus.unblocks();
    let mut bound = Vec::with_capacity(rows.len());
    let mut keys = Vec::with_capacity(rows.len());
    for row in rows {
        let source = row
            .task
            .key
            .split_once(':')
            .map_or("", |(source, _)| source);
        let kind = corpus.kind_of(source, row.task);
        // The corpus's ingest caps every task, so a bind that fails here is a bug, counted and not hidden.
        let provenance = row.task.provenance.as_ref().map(Provenance::from);
        match TaskVars::bind(row.task, &kind, provenance.as_ref()) {
            Ok(mut vars) => {
                vars.unblocks = unblocks.get(&vars.key).copied().unwrap_or(0);
                bound.push(vars);
                keys.push(row.task.key.clone());
            }
            Err(error) => *counts.errors.entry(error.reason).or_default() += 1,
        }
    }
    let outcome = evaluate_pass(expression, &bound, budgets)?;
    for (reason, tasks) in &outcome.errors {
        *counts.errors.entry(reason.clone()).or_default() += tasks;
    }
    counts.over_task_budget += outcome.over_task_budget;
    counts.pass_budget_exhausted |= outcome.pass_budget_exhausted;
    counts.not_reached += outcome.not_reached;
    Ok(outcome
        .matched
        .into_iter()
        .map(|position| keys[position].clone())
        .collect())
}

/// The entries of `part_problems` the tasks `members` name hold, a member once.
fn part_problems_of(rows: &[Row<'_>], members: &[String]) -> usize {
    let held: BTreeSet<&String> = members.iter().collect();
    let mut seen = BTreeSet::new();
    rows.iter()
        .filter(|row| held.contains(&row.task.key) && seen.insert(&row.task.key))
        .map(|row| row.task.part_problems.len())
        .sum()
}

/// The keys the corpus holds, for `wanted`, and the entries that match none.
fn resolve_keys(corpus: &Corpus, wanted: &[String]) -> (BTreeSet<String>, Vec<String>) {
    let mut found = BTreeSet::new();
    let mut unmatched = Vec::new();
    for key in wanted {
        match corpus.resolve_key(key) {
            Some(held) => {
                found.insert(held);
            }
            None => unmatched.push(key.clone()),
        }
    }
    (found, unmatched)
}

/// A closure: its tasks, and the dependencies each walked task has inside the set. A done goal is in `set` and is not
/// walked, so it has no entry in `needs` and is no step ([`layers`] places the tasks of `needs`).
#[derive(Debug, Default)]
struct Reach {
    set: BTreeSet<String>,
    needs: BTreeMap<String, BTreeSet<String>>,
}

/// Whether a task is open: its category is not `done` or `dropped`, the rule a closure and `unblocks` walk by.
pub(crate) fn is_open(task: &Task) -> bool {
    !matches!(task.state.category, Category::Done | Category::Dropped)
}

/// The goals `goal` names: the keys of the open tasks of the collection it is the key of, else the task it is the key
/// of. `None` when it is neither. A collection is read first: `collide/plan` lists an epic as a task and as a
/// collection under one key, and the closure of the epic is what its tasks need.
fn goals_of(corpus: &Corpus, rows: &[Row<'_>], goal: &str) -> Option<Vec<String>> {
    if corpus.has_collection(goal) {
        let mut open: Vec<String> = rows
            .iter()
            .filter(|row| is_open(row.task) && row.task.collections.iter().any(|id| id == goal))
            .map(|row| row.task.key.clone())
            .collect();
        open.dedup();
        return Some(open);
    }
    corpus.resolve_key(goal).map(|key| vec![key])
}

/// The closure of `goals`: the goals, and every open task they reach through open tasks. A goal that is not open is
/// in the closure and walked from by no one: the generator walks nothing from a done goal.
fn walk(corpus: &Corpus, rows: &[Row<'_>], spec: &Closure, goals: &[String]) -> Reach {
    let mut by_key: HashMap<&str, &Task> = HashMap::new();
    for row in rows {
        by_key.entry(row.task.key.as_str()).or_insert(row.task);
    }
    let mut set: BTreeSet<String> = goals.iter().cloned().collect();
    let mut pending: Vec<String> = goals
        .iter()
        .filter(|goal| by_key.get(goal.as_str()).is_some_and(|task| is_open(task)))
        .cloned()
        .collect();
    if pending.is_empty() {
        return Reach {
            set,
            needs: BTreeMap::new(),
        };
    }
    let mut reached: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    while let Some(key) = pending.pop() {
        let Some(task) = by_key.get(key.as_str()) else {
            continue;
        };
        let source = key.split_once(':').map_or("", |(source, _)| source);
        let targets = match spec.follow {
            Follow::DependsOn => dependencies(task),
        };
        let mut found = BTreeSet::new();
        for target in targets {
            let Some(held) = corpus.resolve_target(source, &target) else {
                continue;
            };
            if by_key.get(held.as_str()).is_some_and(|task| is_open(task))
                && set.insert(held.clone())
            {
                pending.push(held.clone());
            }
            found.insert(held);
        }
        reached.insert(key, found);
    }
    let needs = reached
        .into_iter()
        .map(|(key, found)| {
            (
                key,
                found
                    .into_iter()
                    .filter(|held| set.contains(held))
                    .collect(),
            )
        })
        .collect();
    Reach { set, needs }
}

/// The closure's layers, and the tasks on a cycle.
fn layers(closure: &Reach) -> (Vec<Vec<String>>, Vec<String>) {
    let mut steps = Vec::new();
    let mut placed: BTreeSet<&String> = BTreeSet::new();
    let mut remaining: BTreeSet<&String> = closure.needs.keys().collect();
    while !remaining.is_empty() {
        let layer: Vec<&String> = remaining
            .iter()
            .copied()
            .filter(|key| closure.needs[*key].iter().all(|need| placed.contains(need)))
            .collect();
        if layer.is_empty() {
            let cycle = remaining
                .iter()
                .copied()
                .filter(|key| reaches_itself(closure, &remaining, key))
                .cloned()
                .collect();
            steps.push(remaining.into_iter().cloned().collect());
            return (steps, cycle);
        }
        for key in &layer {
            remaining.remove(*key);
            placed.insert(*key);
        }
        steps.push(layer.into_iter().cloned().collect());
    }
    (steps, Vec::new())
}

/// Whether `start` depends, through `among`, on itself.
fn reaches_itself(closure: &Reach, among: &BTreeSet<&String>, start: &String) -> bool {
    let mut visited: BTreeSet<&String> = BTreeSet::new();
    let mut pending: Vec<&String> = closure.needs[start].iter().collect();
    while let Some(key) = pending.pop() {
        if key == start {
            return true;
        }
        if among.contains(key) && visited.insert(key) {
            pending.extend(closure.needs[key].iter());
        }
    }
    false
}
