//! A workflow made for one request (ts-0499-dk) is read in the format every workflow has, passes the same checks,
//! and may not hold a key that runs a hook or loosens a limit.

use collide_core::workflow::Workflow;
use collide_core::workflow_check::{RequestRefusal, check_request};
use collide_core::yaml::{YamlError, load_yaml};
use std::collections::{BTreeMap, BTreeSet};

fn parse(yaml: &str) -> Result<Workflow, YamlError> {
    load_yaml(yaml.as_bytes(), "request")
}

fn check(yaml: &str) -> Vec<String> {
    let prompts = BTreeMap::from([
        ("build".to_string(), "Build the tasks".to_string()),
        ("pr".to_string(), "Open a PR".to_string()),
        ("blank".to_string(), " ".to_string()),
    ]);
    let roles = BTreeSet::from(["builder".to_string()]);
    let models = BTreeSet::from(["helium".to_string(), "neon".to_string()]);
    check_request(&parse(yaml).unwrap(), &prompts, &roles, &models)
        .err()
        .unwrap_or_default()
        .iter()
        .map(RequestRefusal::to_string)
        .collect()
}

#[test]
fn agent_and_human_steps_with_known_names_pass() {
    let yaml = "
phases:
  build:
    role: builder
    prompt: build
    fanout: { models: [helium, neon] }
  look:
    human: Look at it
    on: { go: pr }
  pr:
    role: builder
    prompt: pr
";
    assert_eq!(check(yaml), Vec::<String>::new());
}

#[test]
fn hooks_env_and_pack_implementations_are_refused() {
    let yaml = "
workspace: pack/ws
integrate: pack/merge
landing: observed
on_end: [{ op: setStatus }]
phases:
  build:
    role: builder
    prompt: build
    env: { HTTPS_PROXY: http://elsewhere }
    gates: [pack/gate]
    record: true
    then: { script: decide, on: { ok: check } }
  check:
    script: run.sh
  poll:
    wait: ci
    timeout: 1h
  review:
    role: builder
    prompt: build
    fanout:
      instances:
        - { definition: repo:agent.md }
        - { profile: wide }
";
    let refused = check(yaml).join("\n");
    for key in [
        "workspace",
        "integrate",
        "landing",
        "on_end",
        "env",
        "gates",
        "record",
        "then.script",
        "script",
        "wait",
        "definition",
        "profile",
    ] {
        assert!(
            refused.contains(&format!("cannot set `{key}`")),
            "{key}: {refused}"
        );
    }
}

#[test]
fn unknown_names_and_missing_instructions_are_refused() {
    let yaml = "
phases:
  build:
    role: gemini
    prompt: nothing
    fanout: { models: [argon] }
  pr:
    role: builder
    prompt: blank
    then: missing
";
    let refused = check(yaml).join("\n");
    for text in ["`gemini`", "`argon`", "`nothing`", "`blank`", "`missing`"] {
        assert!(refused.contains(text), "{text}: {refused}");
    }
}

#[test]
fn an_artifact_of_another_phase_is_an_instruction() {
    let yaml = "
phases:
  brief:
    role: builder
    prompt: build
  build:
    role: builder
    prompt: { artifact: brief/x.md }
";
    assert_eq!(check(yaml), Vec::<String>::new());
}

#[test]
fn an_artifact_prompt_that_names_no_file_of_another_phase_is_refused() {
    for path in [
        "",
        " ",
        "x.md",
        "brief/",
        "other/x.md",
        "build/x.md",
        "brief/../x.md",
    ] {
        let phase = format!(
            "phases:
  brief: {{ role: builder, prompt: build }}
  build:
    role: builder
    prompt: {{ artifact: '{path}' }}
"
        );
        let instance = format!(
            "phases:
  brief: {{ role: builder, prompt: build }}
  build:
    role: builder
    prompt: build
    fanout:
      instances:
        - {{ prompt: {{ artifact: '{path}' }} }}
"
        );
        for yaml in [phase, instance] {
            // An empty path may already be refused when the table is read.
            if parse(&yaml).is_err() {
                assert!(path.is_empty(), "{path}");
                continue;
            }
            assert_eq!(
                check(&yaml),
                [format!("phase `build`: `{path}` has no instruction")],
                "{path}"
            );
        }
    }
}

#[test]
fn a_limit_key_is_not_part_of_the_format() {
    for key in [
        "sandbox: off",
        "guardMode: open",
        "allowHosts: ['*']",
        "grants: [x]",
        "trust: true",
    ] {
        let top = format!("{key}\nphases: {{ a: {{ role: builder, prompt: build }} }}");
        assert!(parse(&top).is_err(), "{key}");
    }
    for key in [
        "guardMode: open",
        "allowHosts: ['*']",
        "grants: [x]",
        "trust: true",
    ] {
        let phase = format!("phases:\n  a:\n    role: builder\n    prompt: build\n    {key}\n");
        assert!(parse(&phase).is_err(), "{key}");
    }
}
