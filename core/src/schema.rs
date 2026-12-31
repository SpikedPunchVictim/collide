//! The contract schemas. Every contract type is written once, in Rust, with serde and `schemars` derives. This
//! module turns the types into JSON Schema, and `pnpm gen` writes the schemas to `schemas/` and then makes the
//! TypeScript in `packages/pack-sdk` from them (0.6).
//!
//! Rules for a contract type, so that the schema rejects what serde rejects:
//! - derive `Serialize`, `Deserialize` and `JsonSchema`;
//! - put `#[serde(deny_unknown_fields)]` on every struct and on every tagged enum, so each one gets
//!   `additionalProperties: false`;
//! - write a tagged variant with no fields as `Wait {}`, never `Wait`: serde does not enforce
//!   `deny_unknown_fields` on a unit variant of an internally tagged enum;
//! - to add a type, add one `registry.add::<T>()` line to [`registry`].

use crate::agent::{
    AgentEvent, Capabilities, PermissionReply, PermissionRequest, SessionStart, Usage, UserModels,
};
use crate::ask;
use crate::board::{Board, CollidePointer};
use crate::change::{Change, Rename, TaskPointPayload};
use crate::context::ContextRecord;
use crate::events::Event;
use crate::guard_mode::{GuardMode, GuardSource};
use crate::hook::{HookInput, HookResult};
use crate::item::{
    Assumption, Claim, Coverage, Decision, Evidence, Feature, FeatureProblem, Finding, KindDecl,
    LinkTypeDecl, PartProblem, PlanningFields, Preregistration,
};
use crate::lock::{PackLock, UserPacks};
use crate::observer::{ObserverAck, ObserverEvent};
use crate::owner;
use crate::pack::{PackManifest, RunBudget};
use crate::points::Point;
use crate::presence::Presence;
use crate::profile::Profile;
use crate::provider::{
    ApplyParams, ApplyResult, BoardInfo, CollectionsChanged, GetParams, GetResult,
    InitializeParams, InitializeResult, ListParams, ListResult, PreviewResult, SourceRedeclare,
    SourceStale, StaleCause, Task, TaskChanged, TaskCollision, TaskInvalid, TaskProvenance,
    TaskRemoved, WatchParams, WatchResult,
};
use crate::report::ReportLine;
use crate::section::{NearDuplicateGroup, SectionUse, Sections};
use crate::settings::ConfigFile;
use crate::shim::{DaemonMessage, ExitRecord, ShimMessage};
use crate::span::Span;
use crate::stage::Stage;
use crate::state::{PhaseState, RunState, WorkspaceState};
use crate::ui_tools;
use crate::view::View;
use crate::workflow::{Adoption, Workflow};
use schemars::generate::{SchemaGenerator, SchemaSettings};
use schemars::{JsonSchema, Schema};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// Makes one registered type's name and schema with a shared generator.
type TypeSchema = fn(&mut SchemaGenerator) -> (String, Schema);

/// JSON Schema files, by file name. Each type added gets two: `<Name>.input.json` for what a user writes
/// (`Deserialize`, so defaulted fields are optional) and `<Name>.output.json` for what Collide emits
/// (`Serialize`, so every field is present).
///
/// [`Registry::render`] emits one schema per type (used by in-memory contract tests and `collide schema`);
/// [`Registry::render_bundles`] bundles all input types into `input.json` and all output types into `output.json`
/// with shared `$defs` (written to `schemas/` by `pnpm gen`).
#[derive(Debug, Default)]
pub struct Registry {
    files: BTreeMap<String, Value>,
    types: Vec<TypeSchema>,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the input and output schema of `T`, named after `T`. Panics if `T`'s name is already there.
    pub fn add<T: JsonSchema>(&mut self) {
        let name = T::schema_name();
        self.insert(
            format!("{name}.input.json"),
            schema_for::<T>(SchemaSettings::draft2020_12().for_deserialize()),
        );
        self.insert(
            format!("{name}.output.json"),
            schema_for::<T>(SchemaSettings::draft2020_12().for_serialize()),
        );
        self.types.push(add_to_bundle::<T>);
    }

    fn insert(&mut self, file: String, schema: Value) {
        let previous = self.files.insert(file.clone(), schema);
        assert!(previous.is_none(), "{file} is already in the registry");
    }

    /// The text of each per-type schema file, by file name: pretty-printed JSON with a final newline. Names come out
    /// in sorted order, and so do the keys inside each schema, so the text is the same on every run.
    pub fn render(&self) -> BTreeMap<String, String> {
        self.files
            .iter()
            .map(|(file, schema)| (file.clone(), pretty_json(schema)))
            .collect()
    }

    /// The two bundled JSON Schema 2020-12 documents (`input.json` and `output.json`), with every registered root type
    /// listed under `properties` and all definitions deduplicated under `$defs`.
    pub fn render_bundles(&self) -> BTreeMap<String, String> {
        BTreeMap::from([
            (
                "input.json".to_string(),
                pretty_json(&self.build_bundle(SchemaSettings::draft2020_12().for_deserialize())),
            ),
            (
                "output.json".to_string(),
                pretty_json(&self.build_bundle(SchemaSettings::draft2020_12().for_serialize())),
            ),
        ])
    }

    fn build_bundle(&self, settings: SchemaSettings) -> Value {
        let mut generator = settings.into_generator();
        let mut properties = BTreeMap::new();
        for add in &self.types {
            let (name, sub) = add(&mut generator);
            let value = sub.to_value();
            let expected_ref = format!("#/$defs/{name}");
            let property = if let Some(reference) = value.get("$ref").and_then(Value::as_str) {
                assert_eq!(
                    reference, expected_ref,
                    "registered root `{name}` collided with an earlier non-root definition (`{reference}`); \
                     register `{name}` earlier or give the non-root type a distinct `schema_name`"
                );
                value
            } else {
                let previous = generator.definitions_mut().insert(name.clone(), value);
                assert!(
                    previous.is_none(),
                    "inline registered root `{name}` collided with an existing definition"
                );
                json!({ "$ref": expected_ref })
            };
            properties.insert(name, property);
        }

        let mut root_map = Map::new();
        if let Some(meta) = generator.settings().meta_schema.as_deref() {
            root_map.insert("$schema".to_string(), Value::String(meta.to_string()));
        }
        root_map.insert("title".to_string(), Value::String("Schemas".to_string()));
        root_map.insert("type".to_string(), Value::String("object".to_string()));
        root_map.insert("additionalProperties".to_string(), Value::Bool(false));
        root_map.insert(
            "properties".to_string(),
            Value::Object(properties.into_iter().collect()),
        );
        let defs = generator.take_definitions(true);
        if !defs.is_empty() {
            root_map.insert("$defs".to_string(), Value::Object(defs));
        }

        let mut root = Schema::from(root_map);
        for transform in generator.transforms_mut() {
            transform.transform(&mut root);
        }
        root.to_value()
    }
}

fn add_to_bundle<T: JsonSchema>(generator: &mut SchemaGenerator) -> (String, Schema) {
    (
        T::schema_name().into_owned(),
        generator.subschema_for::<T>(),
    )
}

fn pretty_json(schema: &Value) -> String {
    let mut text = serde_json::to_string_pretty(schema).expect("a schema is JSON");
    text.push('\n');
    text
}

fn schema_for<T: JsonSchema>(settings: SchemaSettings) -> Value {
    let schema = settings.into_generator().into_root_schema_for::<T>();
    serde_json::to_value(schema).expect("a schema is JSON")
}

/// Every contract type, which `pnpm gen` writes to `schemas/`. Later items add their types here.
pub fn registry() -> Registry {
    let mut registry = Registry::new();
    registry.add::<Adoption>();
    registry.add::<AgentEvent>();
    registry.add::<ApplyParams>();
    registry.add::<ApplyResult>();
    registry.add::<Assumption>();
    registry.add::<Board>();
    registry.add::<BoardInfo>();
    registry.add::<Capabilities>();
    registry.add::<Change>();
    registry.add::<Claim>();
    registry.add::<CollectionsChanged>();
    registry.add::<CollidePointer>();
    registry.add::<ConfigFile>();
    registry.add::<ContextRecord>();
    registry.add::<Coverage>();
    registry.add::<DaemonMessage>();
    registry.add::<Decision>();
    registry.add::<Evidence>();
    registry.add::<Event>();
    registry.add::<ExitRecord>();
    registry.add::<Feature>();
    registry.add::<FeatureProblem>();
    registry.add::<Finding>();
    registry.add::<GetParams>();
    registry.add::<GetResult>();
    registry.add::<HookInput>();
    registry.add::<HookResult>();
    registry.add::<InitializeParams>();
    registry.add::<InitializeResult>();
    registry.add::<KindDecl>();
    registry.add::<LinkTypeDecl>();
    registry.add::<ListParams>();
    registry.add::<ListResult>();
    registry.add::<NearDuplicateGroup>();
    registry.add::<ObserverAck>();
    registry.add::<ObserverEvent>();
    registry.add::<PackLock>();
    registry.add::<PackManifest>();
    registry.add::<PartProblem>();
    registry.add::<PermissionReply>();
    registry.add::<PermissionRequest>();
    registry.add::<PhaseState>();
    registry.add::<Point>();
    registry.add::<PlanningFields>();
    registry.add::<Preregistration>();
    registry.add::<PreviewResult>();
    registry.add::<Profile>();
    registry.add::<ReportLine>();
    // `Rename` is also the body of the provider's `task.renamed` notification.
    registry.add::<Rename>();
    registry.add::<RunBudget>();
    registry.add::<RunState>();
    registry.add::<SectionUse>();
    registry.add::<Sections>();
    registry.add::<SessionStart>();
    registry.add::<ShimMessage>();
    registry.add::<SourceRedeclare>();
    registry.add::<SourceStale>();
    registry.add::<StaleCause>();
    registry.add::<Span>();
    registry.add::<Stage>();
    registry.add::<Task>();
    registry.add::<TaskProvenance>();
    registry.add::<TaskChanged>();
    registry.add::<TaskCollision>();
    registry.add::<TaskInvalid>();
    registry.add::<TaskPointPayload>();
    registry.add::<TaskRemoved>();
    registry.add::<Usage>();
    registry.add::<UserModels>();
    registry.add::<UserPacks>();
    registry.add::<View>();
    registry.add::<WatchParams>();
    registry.add::<WatchResult>();
    registry.add::<Workflow>();
    registry.add::<WorkspaceState>();
    // The owner's JSON-RPC (ts-0032-pp): the envelope, the notices, and each method's request and result.
    registry.add::<owner::Request>();
    registry.add::<owner::Response>();
    registry.add::<owner::Notification>();
    registry.add::<owner::Notice>();
    registry.add::<owner::RpcError>();
    registry.add::<owner::Ack>();
    registry.add::<owner::BoardChecksParams>();
    registry.add::<owner::BoardChecksResult>();
    registry.add::<owner::BoardStackPresetsParams>();
    registry.add::<owner::BoardStackPresetsResult>();
    registry.add::<owner::BoardPromoteRulingParams>();
    registry.add::<owner::BoardPromoteRulingResult>();
    registry.add::<owner::BoardInitParams>();
    registry.add::<owner::BoardInitResult>();
    registry.add::<owner::BoardListParams>();
    registry.add::<owner::BoardListResult>();
    registry.add::<owner::BoardLocateParams>();
    registry.add::<owner::BoardLocateResult>();
    registry.add::<owner::BoardOpenParams>();
    registry.add::<owner::BoardOpenResult>();
    registry.add::<owner::BoardEcosystemsParams>();
    registry.add::<owner::BoardEcosystemsResult>();
    registry.add::<owner::BoardSetEcosystemsParams>();
    registry.add::<owner::BoardImportsParams>();
    registry.add::<owner::BoardImportSessionsParams>();
    registry.add::<owner::BoardRemoveImportsParams>();
    registry.add::<owner::BoardImportsResult>();
    registry.add::<owner::ImportedSessionSummary>();
    registry.add::<owner::ImportedSessionInfo>();
    registry.add::<owner::BoardPickParams>();
    registry.add::<owner::BoardRemoveParams>();
    registry.add::<owner::BoardTrustParams>();
    registry.add::<owner::BoardTrustResult>();
    registry.add::<owner::BoardTrustReviewParams>();
    registry.add::<owner::BoardTrustReviewResult>();
    registry.add::<owner::ConfigGetParams>();
    registry.add::<owner::ConfigGetResult>();
    registry.add::<owner::ConfigHostsParams>();
    registry.add::<owner::ConfigHostsResult>();
    registry.add::<owner::RunHostScope>();
    registry.add::<owner::RunHostFile>();
    registry.add::<owner::AskedHostAnswer>();
    registry.add::<owner::AskedHost>();
    registry.add::<owner::ConfigPackAddParams>();
    registry.add::<owner::ConfigPackEnableParams>();
    registry.add::<owner::ConfigPackLinkParams>();
    registry.add::<owner::ConfigPackListParams>();
    registry.add::<owner::ConfigPackListResult>();
    registry.add::<owner::ConfigPackResult>();
    registry.add::<owner::ConfigPackUpdateParams>();
    registry.add::<owner::ConfigPackUpdateResult>();
    registry.add::<owner::ConfigResetParams>();
    registry.add::<owner::ConfigResetResult>();
    registry.add::<owner::PackPin>();
    registry.add::<owner::PackFileChange>();
    registry.add::<owner::PackFileChangeKind>();
    registry.add::<owner::ConfigSetParams>();
    registry.add::<owner::ConfigSetResult>();
    registry.add::<owner::DaemonAgentVersionsParams>();
    registry.add::<owner::DaemonAgentVersionsResult>();
    registry.add::<owner::DaemonRecaptureEnvironmentParams>();
    registry.add::<owner::DaemonRecaptureEnvironmentResult>();
    registry.add::<owner::DaemonStatusParams>();
    registry.add::<owner::DaemonStatusResult>();
    registry.add::<owner::DaemonSubscribeParams>();
    registry.add::<owner::DaemonSubscribeResult>();
    registry.add::<owner::OwnerInitializeParams>();
    registry.add::<owner::OwnerInitializeResult>();
    registry.add::<owner::QueueAnswerParams>();
    registry.add::<owner::QueueAnswerResult>();
    registry.add::<owner::QueueContextParams>();
    registry.add::<owner::QueueListParams>();
    registry.add::<owner::QueueListResult>();
    registry.add::<owner::SessionQueueAddParams>();
    registry.add::<owner::SessionQueueNextParams>();
    registry.add::<owner::SessionQueueDoneParams>();
    registry.add::<owner::SessionQueueListParams>();
    registry.add::<owner::SessionQueueEntryResult>();
    registry.add::<owner::SessionQueueNextResult>();
    registry.add::<owner::SessionQueueListResult>();
    registry.add::<owner::UpNextAddParams>();
    registry.add::<owner::UpNextListParams>();
    registry.add::<owner::UpNextMoveParams>();
    registry.add::<owner::UpNextRemoveParams>();
    registry.add::<owner::UpNextSetOptionsParams>();
    registry.add::<owner::UpNextResumeParams>();
    registry.add::<owner::UpNextSkipParams>();
    registry.add::<owner::UpNextAdvanceParams>();
    registry.add::<owner::UpNextEntryResult>();
    registry.add::<owner::UpNextListResult>();
    registry.add::<owner::DeskOpenParams>();
    registry.add::<owner::PlanOpenParams>();
    registry.add::<owner::DeskOpenResult>();
    registry.add::<owner::DeskFocusParams>();
    registry.add::<owner::DeskScreenParams>();
    registry.add::<owner::DeskScreenResult>();
    registry.add::<owner::DeskSyncParams>();
    registry.add::<owner::DeskSyncResult>();
    registry.add::<owner::RunAskAcceptParams>();
    registry.add::<owner::RunAskAcceptResult>();
    registry.add::<owner::RunDetachParams>();
    registry.add::<owner::RunRevokeHostParams>();
    registry.add::<owner::RunRevokeHostResult>();
    registry.add::<owner::RunRewindParams>();
    registry.add::<owner::RunRewindResult>();
    registry.add::<owner::RunCallsParams>();
    registry.add::<owner::RunCallsResult>();
    registry.add::<owner::RunOptimizeParams>();
    registry.add::<owner::RunOptimizeResult>();
    registry.add::<owner::RunOptimizeCancelParams>();
    registry.add::<owner::OptimizeOutcome>();
    registry.add::<owner::RunDiffParams>();
    registry.add::<owner::RunDiffResult>();
    registry.add::<owner::RunEndTakeOverParams>();
    registry.add::<owner::RunGetParams>();
    registry.add::<owner::RunGetResult>();
    registry.add::<GuardMode>();
    registry.add::<GuardSource>();
    registry.add::<Presence>();
    registry.add::<owner::RunGuardParams>();
    registry.add::<owner::RunGuardResult>();
    registry.add::<owner::UserFlag>();
    registry.add::<owner::UserFlagKind>();
    registry.add::<owner::ChatAttachmentInput>();
    registry.add::<owner::RunIntervenParams>();
    registry.add::<owner::RunPauseParams>();
    registry.add::<owner::RunResumeParams>();
    registry.add::<owner::RunListParams>();
    registry.add::<owner::RunListResult>();
    registry.add::<owner::RunOutputParams>();
    registry.add::<owner::RunOutputResult>();
    registry.add::<owner::RunPreviewResult>();
    registry.add::<owner::RunRecordParams>();
    registry.add::<owner::RunRecordResult>();
    registry.add::<owner::RunStartFileParams>();
    registry.add::<owner::RunStartParams>();
    registry.add::<owner::UsageQueryParams>();
    registry.add::<owner::UsageQueryResult>();
    registry.add::<owner::RunStartResult>();
    registry.add::<owner::RunStopParams>();
    registry.add::<owner::RunStopResult>();
    registry.add::<owner::RunTakeOverParams>();
    registry.add::<owner::RunTakeOverResult>();
    registry.add::<owner::RunTerminalInputParams>();
    registry.add::<owner::RunTerminalResizeParams>();
    registry.add::<owner::RunSeenSetParams>();
    registry.add::<owner::RunSeenGetParams>();
    registry.add::<owner::RunSeenResult>();
    registry.add::<owner::RunSeenChanged>();
    registry.add::<owner::BoardEventWire>();
    registry.add::<owner::EventPostParams>();
    registry.add::<owner::EventListParams>();
    registry.add::<owner::EventListResult>();
    registry.add::<owner::GroupTaskWire>();
    registry.add::<owner::GroupStartParams>();
    registry.add::<owner::GroupItemStateWire>();
    registry.add::<owner::GroupSummaryWire>();
    registry.add::<owner::GroupListParams>();
    registry.add::<owner::GroupListResult>();
    registry.add::<owner::RecordedEgressWire>();
    registry.add::<owner::RunResourceSampleWire>();
    registry.add::<owner::DaemonHostSampleParams>();
    registry.add::<owner::DaemonHostSampleResult>();
    registry.add::<owner::DaemonLogParams>();
    registry.add::<owner::DaemonLogResult>();
    registry.add::<owner::BoardBranchWire>();
    registry.add::<owner::WorkflowStepWire>();
    registry.add::<owner::WorkflowTemplateWire>();
    registry.add::<owner::WorkflowSaveTemplateParams>();
    registry.add::<owner::WorkflowListTemplatesParams>();
    registry.add::<owner::WorkflowListTemplatesResult>();
    registry.add::<owner::WorkflowCheckRequestParams>();
    registry.add::<owner::WorkflowCheckRequestResult>();
    registry.add::<owner::PhaseModelSetParams>();
    registry.add::<owner::PhaseModelGetParams>();
    registry.add::<owner::PhaseModelPrefsResult>();
    registry.add::<owner::ExternalEffectWire>();
    registry.add::<owner::ExternalGrantWire>();
    registry.add::<owner::GrantCheckRecordWire>();
    registry.add::<owner::GrantAuthorizeParams>();
    registry.add::<owner::GrantAuthorizeResult>();
    registry.add::<owner::GrantLaunchParams>();
    registry.add::<owner::GrantRecordsResult>();
    registry.add::<owner::TaskApplyParams>();
    registry.add::<owner::TaskApplyResult>();
    registry.add::<owner::TaskChangesParams>();
    registry.add::<owner::TaskChangesResult>();
    registry.add::<owner::TaskCreateParams>();
    registry.add::<owner::TaskDiffParams>();
    registry.add::<owner::TaskDiffResult>();
    registry.add::<owner::TaskUnrecordedParams>();
    registry.add::<owner::TaskUnrecordedResult>();
    registry.add::<owner::TaskRecordParams>();
    registry.add::<owner::TaskRecordResult>();
    registry.add::<owner::TaskGetParams>();
    registry.add::<owner::TaskGetResult>();
    registry.add::<owner::TaskBodiesParams>();
    registry.add::<owner::TaskBodiesResult>();
    registry.add::<owner::TaskListParams>();
    registry.add::<owner::TaskListResult>();
    registry.add::<owner::TaskPreviewParams>();
    registry.add::<owner::TaskReidParams>();
    registry.add::<owner::TaskReidResult>();
    registry.add::<owner::TaskSaveViewParams>();
    registry.add::<owner::TaskSaveViewResult>();
    registry.add::<owner::TaskSaveSnapshotParams>();
    registry.add::<owner::TaskSaveSnapshotResult>();
    registry.add::<owner::TaskSnapshotsParams>();
    registry.add::<owner::TaskSnapshotsResult>();
    registry.add::<owner::TaskSnapshotParams>();
    registry.add::<owner::TaskSnapshotResult>();
    registry.add::<owner::TaskDeleteSnapshotParams>();
    registry.add::<owner::TaskSectionsParams>();
    registry.add::<owner::TaskViewsParams>();
    registry.add::<owner::TaskViewsResult>();
    registry.add::<owner::WorkspaceListParams>();
    registry.add::<owner::WorkspaceListResult>();
    registry.add::<owner::WorkspaceRemoveParams>();
    registry.add::<owner::WorkspaceRemoveResult>();
    registry.add::<owner::WorkspaceDiskParams>();
    registry.add::<owner::WorkspaceDiskResult>();
    registry.add::<owner::WorkspaceClearParams>();
    registry.add::<owner::WorkspaceClearResult>();
    registry.add::<owner::WorkspaceResumeParams>();
    registry.add::<owner::WorkspaceResumeResult>();
    // The ask contract (ts-0034-hh): the window's and the daemon's shape of each method, the events and the outcome.
    registry.add::<ask::AskStartParams>();
    registry.add::<ask::AskStartDaemonParams>();
    registry.add::<ask::AskStartResult>();
    registry.add::<ask::AskCancelParams>();
    registry.add::<ask::AskTestParams>();
    registry.add::<ask::AskTestDaemonParams>();
    registry.add::<ask::AskTestResult>();
    registry.add::<ask::AskUsageParams>();
    registry.add::<ask::AskUsageResult>();
    registry.add::<ask::AskOutcome>();
    registry.add::<ask::AskNotice>();
    // The shell's `ui_tools.*` contract (ts-0035-re): the window's four methods, the request event and the manifest.
    registry.add::<ui_tools::UiToolsReplyParams>();
    registry.add::<ui_tools::UiToolsTokenParams>();
    registry.add::<ui_tools::UiToolsTokenResult>();
    registry.add::<ui_tools::UiToolsRotateParams>();
    registry.add::<ui_tools::UiToolsRotateResult>();
    registry.add::<ui_tools::UiToolsStatusParams>();
    registry.add::<ui_tools::UiToolsStatusResult>();
    registry.add::<ui_tools::UiToolsRequest>();
    registry.add::<ui_tools::ToolDefinition>();
    registry.add::<ui_tools::ToolManifest>();
    registry
}
