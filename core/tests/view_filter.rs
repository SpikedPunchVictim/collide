//! Tests for a view's `filter`, `over` and `description` (ts-0278-ae; 0.10, Views; open question 10). A `filter` is
//! CEL over one task that cuts the members after `include`, `closure` and `exclude` are taken. `over` starts a view
//! from a built-in view's members. Pure: the corpus is fed fixture data.

use collide_core::corpus::Corpus;
use collide_core::item::{Category, PartProblem, StatusDecl};
use collide_core::provider::{Collection, ListResult, Scope, Task};
use collide_core::ready::UnknownTarget;
use collide_core::testing::{default_initialize, fake_task};
use collide_core::view::{MAX_CEL_SOURCE_BYTES, MAX_LIST_ENTRIES, View, ViewError, check_view};
use collide_core::view_builtin::{BuiltinView, bottlenecks_view, ready_view};
use collide_core::view_eval::{
    CompiledView, ViewFailure, ViewResult, compile_view, evaluate_view, view_report,
};
use collide_core::view_expr::{Budgets, ExprError};
use collide_core::yaml::load_yaml;
use serde_json::json;

// --- fixtures ---

const STATUSES: [(&str, Category); 6] = [
    ("todo", Category::Backlog),
    ("ready", Category::Ready),
    ("doing", Category::Active),
    ("review", Category::Review),
    ("done", Category::Done),
    ("dropped", Category::Dropped),
];

fn category_of(status: &str) -> Category {
    STATUSES
        .iter()
        .find(|(name, _)| *name == status)
        .map(|(_, category)| *category)
        .unwrap_or_else(|| panic!("`{status}` is not a fixture status"))
}

fn task(id: &str, status: &str) -> Task {
    let mut task = fake_task(id, &format!("title of {id}"), status, category_of(status));
    task.key = format!("plan:{id}");
    task
}

fn with_link(mut task: Task, link_type: &str, to: &str) -> Task {
    task.links.push(
        serde_json::from_value(json!({ "type": link_type, "to": to })).expect("a link reads"),
    );
    task
}

fn depends(task: Task, to: &str) -> Task {
    with_link(task, "depends_on", to)
}

fn blocked_by(task: Task, to: &str) -> Task {
    with_link(task, "blocked-by", to)
}

fn labelled(mut task: Task, labels: &[&str]) -> Task {
    task.labels = labels.iter().map(|label| (*label).to_string()).collect();
    task
}

fn with_field(mut task: Task, name: &str, value: serde_json::Value) -> Task {
    task.fields.insert(name.into(), value);
    task
}

fn with_problems(mut task: Task, lines: &[u32]) -> Task {
    task.part_problems = lines
        .iter()
        .map(|line| PartProblem {
            part: "claims".into(),
            line: *line,
            reason: format!("a problem on line {line}"),
        })
        .collect();
    task
}

fn board(tasks: Vec<Task>) -> Corpus {
    let mut init = default_initialize();
    init.scope = Scope::Global;
    init.statuses = STATUSES
        .iter()
        .map(|(name, category)| StatusDecl {
            name: (*name).into(),
            category: *category,
            unmapped: false,
        })
        .collect();
    let mut corpus = Corpus::default();
    corpus.declare_source("plan", &init);
    corpus
        .load(
            "plan",
            None,
            ListResult {
                tasks,
                collections: Vec::<Collection>::new(),
                invalid: Vec::new(),
                next_cursor: None,
            },
        )
        .expect("plan is declared");
    corpus
}

fn view(yaml: &str) -> View {
    load_yaml(yaml.as_bytes(), "view.yaml").unwrap_or_else(|error| panic!("{error}\n{yaml}"))
}

fn try_run(view: &View, corpus: &Corpus, budgets: &Budgets) -> Result<ViewResult, ViewFailure> {
    let compiled = compile_view(view, corpus.rows().len(), budgets)?;
    evaluate_view(&compiled, corpus, budgets)
}

fn run(yaml: &str, corpus: &Corpus) -> ViewResult {
    try_run(&view(yaml), corpus, &Budgets::default())
        .unwrap_or_else(|error| panic!("the view should evaluate: {error}\n{yaml}"))
}

fn keys(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| format!("plan:{id}")).collect()
}

fn step(ids: &[&str]) -> Vec<String> {
    keys(ids)
}

/// R1 (mvp) and R2 are ready, D1 is done, and X1, X2 and X3 are not.
fn algebra_board() -> Corpus {
    board(vec![
        labelled(task("R1", "ready"), &["mvp"]),
        task("R2", "ready"),
        labelled(task("D1", "done"), &["mvp"]),
        labelled(task("X1", "todo"), &["mvp"]),
        task("X2", "todo"),
        task("X3", "doing"),
    ])
}

// --- filter: where it applies ---

#[test]
fn a_filter_cuts_the_members_a_where_gave() {
    let result = run(
        "name: v\nwhere: \"status == 'ready'\"\nfilter: \"'mvp' in labels\"",
        &algebra_board(),
    );
    assert_eq!(result.members, keys(&["R1"]));
}

#[test]
fn a_filter_cuts_the_keys_include_named() {
    let result = run(
        "name: v\ninclude: [plan:X3, plan:X1, plan:R1]\nfilter: \"status == 'todo' || status == 'ready'\"",
        &algebra_board(),
    );
    assert_eq!(result.members, keys(&["R1", "X1"]));
}

#[test]
fn a_filter_cuts_the_tasks_a_closure_brought_in() {
    let corpus = board(vec![
        depends(task("A", "ready"), "B"),
        task("B", "ready"),
        task("C", "ready"),
    ]);
    let result = run(
        "name: v\nclosure: { goal: plan:A, follow: depends_on }\nfilter: \"key != 'plan:B'\"",
        &corpus,
    );
    assert_eq!(result.members, keys(&["A"]));
}

#[test]
fn a_filter_cuts_the_steps_of_a_closure_and_drops_a_step_that_empties() {
    let corpus = board(vec![
        depends(task("A", "ready"), "B"),
        depends(task("B", "ready"), "C"),
        task("C", "ready"),
    ]);
    let all = run(
        "name: v\nclosure: { goal: plan:A, follow: depends_on }",
        &corpus,
    );
    assert_eq!(all.steps, [step(&["C"]), step(&["B"]), step(&["A"])]);
    let cut = run(
        "name: v\nclosure: { goal: plan:A, follow: depends_on }\nfilter: \"key != 'plan:B'\"",
        &corpus,
    );
    assert_eq!(cut.members, keys(&["A", "C"]));
    assert_eq!(cut.steps, [step(&["C"]), step(&["A"])]);
    assert_eq!(view_report("v", &cut).steps, cut.steps);
    assert_eq!(view_report("v", &cut).members, 2);
}

#[test]
fn a_filter_cuts_the_cycle_list_of_a_closure() {
    let corpus = board(vec![
        depends(task("A", "ready"), "B"),
        depends(task("B", "ready"), "C"),
        depends(task("C", "ready"), "B"),
    ]);
    let all = run(
        "name: v\nclosure: { goal: plan:A, follow: depends_on }",
        &corpus,
    );
    assert_eq!(all.cycle, keys(&["B", "C"]));
    let cut = run(
        "name: v\nclosure: { goal: plan:A, follow: depends_on }\nfilter: \"key != 'plan:C'\"",
        &corpus,
    );
    assert_eq!(cut.members, keys(&["A", "B"]));
    assert_eq!(cut.steps, [step(&["A", "B"])]);
    assert_eq!(cut.cycle, keys(&["B"]));
}

#[test]
fn a_task_that_exclude_names_stays_out_whatever_the_filter_says() {
    let result = run(
        "name: v\nwhere: \"status == 'ready'\"\nexclude: [plan:R1]\nfilter: \"true\"",
        &algebra_board(),
    );
    assert_eq!(result.members, keys(&["R2"]));
}

#[test]
fn a_filter_never_adds_a_member_the_view_did_not_have() {
    let result = run(
        "name: v\nwhere: \"key == 'plan:R1'\"\nfilter: \"status == 'ready'\"",
        &algebra_board(),
    );
    assert_eq!(result.members, keys(&["R1"]));
}

#[test]
fn a_filter_beside_no_other_part_has_no_members() {
    let result = run("name: v\nfilter: \"true\"", &algebra_board());
    assert!(result.members.is_empty());
}

#[test]
fn a_view_with_no_filter_is_as_it_was() {
    let result = run("name: v\nwhere: \"status == 'ready'\"", &algebra_board());
    assert_eq!(result.members, keys(&["R1", "R2"]));
}

#[test]
fn the_filter_does_not_change_the_order_of_the_members() {
    let result = run(
        "name: v\ninclude: [plan:X2, plan:R2, plan:X1, plan:R1]\nfilter: \"status != 'doing'\"",
        &algebra_board(),
    );
    assert_eq!(result.members, keys(&["R1", "R2", "X1", "X2"]));
}

// --- filter: what goes wrong ---

#[test]
fn a_filter_that_errors_on_a_task_counts_that_task_once_and_drops_it() {
    let corpus = board(vec![
        with_field(task("A", "ready"), "estimate", json!(3)),
        task("B", "ready"),
        with_field(task("C", "ready"), "estimate", json!(1)),
    ]);
    let result = run(
        "name: v\nwhere: \"status == 'ready'\"\nfilter: \"fields.estimate > 2\"",
        &corpus,
    );
    assert_eq!(result.members, keys(&["A"]));
    assert_eq!(result.counts.error_count(), 1);
    let reasons: Vec<&String> = result.counts.errors.keys().collect();
    assert!(reasons[0].contains("estimate"), "{reasons:?}");
}

#[test]
fn a_task_the_view_does_not_hold_is_not_tested_by_the_filter() {
    let corpus = board(vec![
        with_field(task("A", "ready"), "estimate", json!(3)),
        task("B", "ready"),
    ]);
    let result = run(
        "name: v\ninclude: [plan:A]\nfilter: \"fields.estimate > 2\"",
        &corpus,
    );
    assert_eq!(result.members, keys(&["A"]));
    assert_eq!(result.counts.error_count(), 0);
}

#[test]
fn the_errors_of_the_where_and_of_the_filter_are_both_counted() {
    let corpus = board(vec![
        with_field(task("A", "ready"), "estimate", json!(3)),
        task("B", "ready"),
    ]);
    let result = run(
        "name: v\nwhere: \"fields.estimate > 0\"\ninclude: [plan:B]\nfilter: \"fields.estimate > 2\"",
        &corpus,
    );
    assert_eq!(result.members, keys(&["A"]));
    assert_eq!(
        result.counts.error_count(),
        2,
        "B in the where, and B again in the filter"
    );
}

#[test]
fn a_filter_that_runs_a_task_out_of_its_step_budget_counts_that_task() {
    let many: Vec<String> = (0..MAX_LIST_ENTRIES).map(|n| format!("l{n}")).collect();
    let mut hostile = task("HOSTILE", "ready");
    hostile.labels = many;
    let corpus = board(vec![
        labelled(task("A", "ready"), &["x"]),
        hostile,
        labelled(task("Z", "ready"), &["x"]),
    ]);
    let budgets = Budgets {
        per_task: 500,
        ..Budgets::default()
    };
    let source = view("name: v\nwhere: \"true\"\nfilter: \"labels.all(a, a.size() > 0)\"");
    let result = try_run(&source, &corpus, &budgets).unwrap();
    assert_eq!(result.counts.over_task_budget, 1);
    assert_eq!(result.members, keys(&["A", "Z"]));
}

#[test]
fn a_filter_that_is_too_costly_is_refused_for_that_view_only() {
    let corpus = algebra_board();
    let budgets = Budgets::default();
    let costly = "labels.all(a, labels.all(b, labels.all(c, a == b && b == c)))";
    let bad = View {
        filter: Some(costly.into()),
        ..view("name: bad\nwhere: \"true\"")
    };
    assert!(matches!(
        try_run(&bad, &corpus, &budgets),
        Err(ViewFailure::Expr(ExprError::TooCostly { .. }))
    ));
    let good = try_run(
        &view("name: good\nwhere: \"status == 'ready'\""),
        &corpus,
        &budgets,
    );
    assert_eq!(good.unwrap().members, keys(&["R1", "R2"]));
}

#[test]
fn a_filter_that_does_not_parse_is_refused_for_that_view_only() {
    let corpus = algebra_board();
    let budgets = Budgets::default();
    let bad = view("name: bad\nwhere: \"true\"\nfilter: \"status ==\"");
    assert!(matches!(
        try_run(&bad, &corpus, &budgets),
        Err(ViewFailure::Expr(ExprError::Syntax { .. }))
    ));
    let named = view("name: bad\nwhere: \"true\"\nfilter: \"tasks.size() > 0\"");
    assert!(matches!(
        try_run(&named, &corpus, &budgets),
        Err(ViewFailure::Expr(ExprError::UnknownName { .. }))
    ));
    let good = try_run(
        &view("name: good\nwhere: \"status == 'ready'\""),
        &corpus,
        &budgets,
    );
    assert_eq!(good.unwrap().members, keys(&["R1", "R2"]));
}

#[test]
fn a_filter_that_is_empty_or_too_long_is_refused_as_a_where_is() {
    let empty = view("name: v\nfilter: \" \"");
    assert_eq!(check_view(&empty), Err(vec![ViewError::EmptyFilter]));
    let long = format!("true{}", "&&true".repeat(200));
    let too_long = View {
        filter: Some(long.clone()),
        ..view("name: v")
    };
    assert_eq!(
        check_view(&too_long),
        Err(vec![ViewError::FilterTooLong { bytes: long.len() }])
    );
    let exact = View {
        filter: Some("a".repeat(MAX_CEL_SOURCE_BYTES)),
        ..view("name: v")
    };
    assert_eq!(check_view(&exact), Ok(()));
}

#[test]
fn the_part_problems_of_a_cut_view_are_the_ones_its_members_hold() {
    let corpus = board(vec![
        with_problems(task("S1", "ready"), &[1, 2]),
        with_problems(task("S2", "ready"), &[1]),
    ]);
    let result = run(
        "name: v\ninclude: [plan:S1, plan:S2]\nfilter: \"key == 'plan:S2'\"",
        &corpus,
    );
    assert_eq!(result.members, keys(&["S2"]));
    assert_eq!(result.counts.part_problems, 1);
}

// --- over ---

/// B and C wait on A, D waits on C; E is blocked by a task that is no item; F and G block each other.
fn flow_board() -> Corpus {
    board(vec![
        labelled(task("A", "ready"), &["mvp"]),
        blocked_by(task("B", "ready"), "A"),
        blocked_by(task("C", "ready"), "A"),
        blocked_by(task("D", "ready"), "C"),
        blocked_by(task("E", "ready"), "nowhere"),
        blocked_by(task("F", "ready"), "G"),
        blocked_by(task("G", "ready"), "F"),
        labelled(task("H", "ready"), &["mvp"]),
        task("I", "todo"),
    ])
}

fn builtin(which: BuiltinView, corpus: &Corpus) -> ViewResult {
    evaluate_view(&CompiledView::builtin(which), corpus, &Budgets::default()).unwrap()
}

#[test]
fn over_ready_is_the_members_of_ready_in_its_order_with_its_cycle_and_unknown_blockers() {
    let corpus = flow_board();
    let base = builtin(BuiltinView::Ready, &corpus);
    assert_eq!(
        base.members,
        keys(&["A", "H"]),
        "the fixture says what ready is"
    );
    assert!(!base.cycle.is_empty() && !base.unknown_blockers.is_empty());
    let result = run("name: v\nover: ready", &corpus);
    assert_eq!(result.members, base.members);
    assert_eq!(result.cycle, base.cycle);
    assert_eq!(result.unknown_blockers, base.unknown_blockers);
    assert_eq!(
        result.unknown_blockers,
        [UnknownTarget {
            from: "plan:E".into(),
            to: "nowhere".into()
        }]
    );
    assert_eq!(view_report("v", &result).cycle, base.cycle);
}

#[test]
fn over_ready_with_a_filter_keeps_what_the_filter_keeps_and_the_cycle_and_unknown_blockers() {
    let corpus = flow_board();
    let base = builtin(BuiltinView::Ready, &corpus);
    let result = run("name: v\nover: ready\nfilter: \"key == 'plan:H'\"", &corpus);
    assert_eq!(result.members, keys(&["H"]));
    assert_eq!(result.cycle, base.cycle);
    assert_eq!(result.unknown_blockers, base.unknown_blockers);
}

/// `a-big` has four waiters, `b-mid` has three, `c-big` has four, and `d-small` has two.
fn hub_board() -> Corpus {
    let mut tasks = Vec::new();
    for (hub, waiters) in [("b-mid", 3), ("c-big", 4), ("a-big", 4), ("d-small", 2)] {
        let status = if hub == "b-mid" { "doing" } else { "ready" };
        let mut one = task(hub, status);
        if hub == "c-big" {
            one = labelled(one, &["mvp"]);
        }
        tasks.push(one);
        for n in 0..waiters {
            tasks.push(blocked_by(task(&format!("w-{hub}-{n}"), "todo"), hub));
        }
    }
    board(tasks)
}

#[test]
fn over_bottlenecks_keeps_its_order_the_most_waited_on_first_and_ties_in_key_order() {
    let corpus = hub_board();
    let base = builtin(BuiltinView::Bottlenecks, &corpus);
    assert_eq!(base.members, keys(&["a-big", "c-big", "b-mid"]));
    let result = run("name: v\nover: bottlenecks", &corpus);
    assert_eq!(result.members, base.members);
}

#[test]
fn a_filter_over_bottlenecks_keeps_its_order() {
    let result = run(
        "name: v\nover: bottlenecks\nfilter: \"status != 'doing'\"",
        &hub_board(),
    );
    assert_eq!(result.members, keys(&["a-big", "c-big"]));
    let labelled_only = run(
        "name: v\nover: bottlenecks\nfilter: \"'mvp' in labels || key == 'plan:b-mid'\"",
        &hub_board(),
    );
    assert_eq!(labelled_only.members, keys(&["c-big", "b-mid"]));
}

#[test]
fn over_with_an_exclude_takes_the_excluded_task_out_and_keeps_the_order() {
    let result = run(
        "name: v\nover: bottlenecks\nexclude: [plan:c-big]",
        &hub_board(),
    );
    assert_eq!(result.members, keys(&["a-big", "b-mid"]));
}

#[test]
fn over_counts_the_part_problems_of_the_members_it_keeps() {
    let corpus = board(vec![
        with_problems(task("A", "ready"), &[1, 2]),
        with_problems(task("B", "ready"), &[1]),
    ]);
    let all = run("name: v\nover: ready", &corpus);
    assert_eq!(all.counts.part_problems, 3);
    let cut = run("name: v\nover: ready\nfilter: \"key == 'plan:B'\"", &corpus);
    assert_eq!(cut.counts.part_problems, 1);
}

#[test]
fn over_a_name_that_is_no_built_in_view_is_refused_naming_it() {
    let corpus = flow_board();
    for name in ["nothing", "Ready", "collide/plan/spikes", ""] {
        let bad = View {
            over: Some(name.into()),
            ..view("name: v")
        };
        assert_eq!(
            check_view(&bad),
            Err(vec![ViewError::BadOver { name: name.into() }]),
            "{name:?}"
        );
        assert!(matches!(
            compile_view(&bad, corpus.rows().len(), &Budgets::default()),
            Err(ViewFailure::Check(_))
        ));
    }
    let message = ViewError::BadOver {
        name: "nothing".into(),
    }
    .to_string();
    assert!(
        message.contains("over") && message.contains("nothing"),
        "{message}"
    );
}

#[test]
fn over_beside_a_where_an_include_or_a_closure_is_refused_naming_each() {
    for (line, key) in [
        ("where: \"true\"", "where"),
        ("include: [plan:A]", "include"),
        ("closure: { goal: plan:A, follow: depends_on }", "closure"),
    ] {
        let bad = view(&format!("name: v\nover: ready\n{line}"));
        let Err(errors) = check_view(&bad) else {
            panic!("over beside {key} is refused");
        };
        assert_eq!(errors, [ViewError::OverBeside { key }]);
        assert!(errors[0].to_string().contains(key), "{}", errors[0]);
    }
    let all = view(
        "name: v\nover: ready\nwhere: \"true\"\ninclude: [plan:A]\n\
         closure: { goal: plan:A, follow: depends_on }",
    );
    assert_eq!(check_view(&all).unwrap_err().len(), 3);
}

#[test]
fn over_beside_an_exclude_a_filter_and_a_description_is_fine() {
    let good = view(
        "name: v\nover: ready\nexclude: [plan:A]\nfilter: \"true\"\ndescription: What can start now.",
    );
    assert_eq!(check_view(&good), Ok(()));
}

#[test]
fn a_view_that_names_over_is_not_a_built_in_view() {
    let compiled = compile_view(&view("name: v\nover: ready"), 0, &Budgets::default()).unwrap();
    assert!(!compiled.is_builtin());
    assert!(CompiledView::ready().is_builtin());
    assert_eq!(ready_view().over, None);
    assert_eq!(bottlenecks_view().filter, None);
    assert_eq!(bottlenecks_view().description, None);
}

// --- description ---

#[test]
fn a_description_of_200_characters_is_fine_and_one_of_201_is_refused() {
    let exact = View {
        description: Some("é".repeat(200)),
        ..view("name: v")
    };
    assert_eq!(check_view(&exact), Ok(()), "characters, not bytes");
    let over = View {
        description: Some("a".repeat(201)),
        ..view("name: v")
    };
    assert_eq!(
        check_view(&over),
        Err(vec![ViewError::DescriptionTooLong { chars: 201 }])
    );
}

#[test]
fn a_description_with_a_line_break_is_refused() {
    for text in ["one\ntwo", "one\r\ntwo", "one\rtwo", "one\u{2028}two"] {
        let bad = View {
            description: Some(text.into()),
            ..view("name: v")
        };
        assert_eq!(
            check_view(&bad),
            Err(vec![ViewError::DescriptionLineBreak]),
            "{text:?}"
        );
    }
}

#[test]
fn a_description_error_names_the_key() {
    assert!(
        ViewError::DescriptionTooLong { chars: 201 }
            .to_string()
            .contains("description")
    );
    assert!(
        ViewError::DescriptionLineBreak
            .to_string()
            .contains("description")
    );
    assert!(ViewError::EmptyFilter.to_string().contains("filter"));
    assert!(
        ViewError::FilterTooLong { bytes: 2000 }
            .to_string()
            .contains("filter")
    );
}

#[test]
fn the_three_keys_read_and_write_back_under_the_names_written() {
    let source = view(
        "name: v\nover: ready\nfilter: \"key != 'plan:A'\"\ndescription: What can start now, less one.",
    );
    assert_eq!(source.over.as_deref(), Some("ready"));
    assert_eq!(source.filter.as_deref(), Some("key != 'plan:A'"));
    assert_eq!(
        source.description.as_deref(),
        Some("What can start now, less one.")
    );
    let written = serde_json::to_value(&source).unwrap();
    assert_eq!(written["over"], "ready");
    assert_eq!(written["filter"], "key != 'plan:A'");
    assert_eq!(written["description"], "What can start now, less one.");
    let bare = serde_json::to_value(view("name: w")).unwrap();
    for key in ["over", "filter", "description"] {
        assert!(
            bare.get(key).is_none(),
            "{key} is left out when it is not set"
        );
    }
}

// --- a view is a value ---

#[test]
fn a_view_copied_from_another_keeps_its_members_when_the_other_changes() {
    let corpus = algebra_board();
    let mut base = view("name: base\nwhere: \"status == 'ready'\"\nfilter: \"'mvp' in labels\"");
    let copy = View {
        name: "copy".into(),
        ..base.clone()
    };
    let before = try_run(&copy, &corpus, &Budgets::default())
        .unwrap()
        .members;
    assert_eq!(before, keys(&["R1"]));
    base.where_ = Some("status == 'todo'".into());
    base.filter = None;
    let after = try_run(&copy, &corpus, &Budgets::default())
        .unwrap()
        .members;
    assert_eq!(after, before, "the copy holds the rules it was saved with");
    let changed = try_run(&base, &corpus, &Budgets::default())
        .unwrap()
        .members;
    assert_eq!(changed, keys(&["X1", "X2"]));
}
