// The methods the window may call over `rpc`, with the type of each one's params and result. The params are the
// generated `<Name>Input` (what a caller may send) and the result the generated `<Name>Output` (what comes back), so
// a method is written once, and a name that is not a generated type fails the typecheck. `test/owner-methods.test.ts`
// keeps `OWNER_METHODS` equal to the `Method` list of `core/src/owner.rs`, less `initialize`.
//
// Left out on purpose:
// - `initialize`: it carries the per-client token. The shell makes the handshake, so the window has no way to send it.
// - `ask.start` and `ask.test` in the daemon's shape: that holds the ask token and the endpoint, which the shell adds.
//   The window's shape is `ASK_METHODS`.
import type * as G from './generated.ts'

/** The types of one method, carried by a value so that a table of these is both a list of names and a table of types. */
export interface Call<Params, Result> {
  readonly params: Params
  readonly result: Result
}

const call = <Params, Result>(): Call<Params, Result> => null as never

export const OWNER_METHODS = {
  'daemon.status': call<G.DaemonStatusParamsInput, G.DaemonStatusResultOutput>(),
  'daemon.host_sample': call<G.DaemonHostSampleParamsInput, G.DaemonHostSampleResultOutput>(),
  'daemon.recapture_environment': call<G.DaemonRecaptureEnvironmentParamsInput, G.DaemonRecaptureEnvironmentResultOutput>(),
  'daemon.agent_versions': call<G.DaemonAgentVersionsParamsInput, G.DaemonAgentVersionsResultOutput>(),
  'daemon.subscribe': call<G.DaemonSubscribeParamsInput, G.DaemonSubscribeResultOutput>(),
  'daemon.log': call<G.DaemonLogParamsInput, G.DaemonLogResultOutput>(),
  'board.list': call<G.BoardListParamsInput, G.BoardListResultOutput>(),
  'board.open': call<G.BoardOpenParamsInput, G.BoardOpenResultOutput>(),
  'board.ecosystems': call<G.BoardEcosystemsParamsInput, G.BoardEcosystemsResultOutput>(),
  'board.set_ecosystems': call<G.BoardSetEcosystemsParamsInput, G.BoardEcosystemsResultOutput>(),
  'board.imports': call<G.BoardImportsParamsInput, G.BoardImportsResultOutput>(),
  'board.import_sessions': call<G.BoardImportSessionsParamsInput, G.BoardImportsResultOutput>(),
  'board.remove_imports': call<G.BoardRemoveImportsParamsInput, G.BoardImportsResultOutput>(),
  'board.pick': call<G.BoardPickParamsInput, G.AckOutput>(),
  'board.remove': call<G.BoardRemoveParamsInput, G.AckOutput>(),
  'board.checks': call<G.BoardChecksParamsInput, G.BoardChecksResultOutput>(),
  'board.stack_presets': call<G.BoardStackPresetsParamsInput, G.BoardStackPresetsResultOutput>(),
  'board.promote_ruling': call<G.BoardPromoteRulingParamsInput, G.BoardPromoteRulingResultOutput>(),
  'board.locate': call<G.BoardLocateParamsInput, G.BoardLocateResultOutput>(),
  'board.init': call<G.BoardInitParamsInput, G.BoardInitResultOutput>(),
  'board.trust': call<G.BoardTrustParamsInput, G.BoardTrustResultOutput>(),
  'board.trust_review': call<G.BoardTrustReviewParamsInput, G.BoardTrustReviewResultOutput>(),
  'task.list': call<G.TaskListParamsInput, G.TaskListResultOutput>(),
  'task.get': call<G.TaskGetParamsInput, G.TaskGetResultOutput>(),
  'task.bodies': call<G.TaskBodiesParamsInput, G.TaskBodiesResultOutput>(),
  'task.apply': call<G.TaskApplyParamsInput, G.TaskApplyResultOutput>(),
  'task.create': call<G.TaskCreateParamsInput, G.TaskApplyResultOutput>(),
  'task.reid': call<G.TaskReidParamsInput, G.TaskReidResultOutput>(),
  'task.preview': call<G.TaskPreviewParamsInput, G.PreviewResultOutput>(),
  'task.views': call<G.TaskViewsParamsInput, G.TaskViewsResultOutput>(),
  'task.save_view': call<G.TaskSaveViewParamsInput, G.TaskSaveViewResultOutput>(),
  'task.save_snapshot': call<G.TaskSaveSnapshotParamsInput, G.TaskSaveSnapshotResultOutput>(),
  'task.snapshots': call<G.TaskSnapshotsParamsInput, G.TaskSnapshotsResultOutput>(),
  'task.snapshot': call<G.TaskSnapshotParamsInput, G.TaskSnapshotResultOutput>(),
  'task.delete_snapshot': call<G.TaskDeleteSnapshotParamsInput, G.AckOutput>(),
  'task.sections': call<G.TaskSectionsParamsInput, G.SectionsOutput>(),
  'task.changes': call<G.TaskChangesParamsInput, G.TaskChangesResultOutput>(),
  'task.diff': call<G.TaskDiffParamsInput, G.TaskDiffResultOutput>(),
  'task.unrecorded': call<G.TaskUnrecordedParamsInput, G.TaskUnrecordedResultOutput>(),
  'task.record': call<G.TaskRecordParamsInput, G.TaskRecordResultOutput>(),
  'run.start': call<G.RunStartParamsInput, G.RunStartResultOutput>(),
  // `RunPreviewParams` is a type alias of `RunStartParams` in `core`, so it has no schema of its own.
  'run.preview': call<G.RunStartParamsInput, G.RunPreviewResultOutput>(),
  'run.start_file': call<G.RunStartFileParamsInput, G.RunStartResultOutput>(),
  'run.list': call<G.RunListParamsInput, G.RunListResultOutput>(),
  'run.get': call<G.RunGetParamsInput, G.RunGetResultOutput>(),
  'run.guard': call<G.RunGuardParamsInput, G.RunGuardResultOutput>(),
  'run.record': call<G.RunRecordParamsInput, G.RunRecordResultOutput>(),
  'run.usage': call<G.UsageQueryParamsInput, G.UsageQueryResultOutput>(),
  'run.stop': call<G.RunStopParamsInput, G.RunStopResultOutput>(),
  'run.revoke_host': call<G.RunRevokeHostParamsInput, G.RunRevokeHostResultOutput>(),
  'run.rewind': call<G.RunRewindParamsInput, G.RunRewindResultOutput>(),
  'run.diff': call<G.RunDiffParamsInput, G.RunDiffResultOutput>(),
  'run.output': call<G.RunOutputParamsInput, G.RunOutputResultOutput>(),
  'run.calls': call<G.RunCallsParamsInput, G.RunCallsResultOutput>(),
  'run.optimize': call<G.RunOptimizeParamsInput, G.RunOptimizeResultOutput>(),
  'run.optimize_cancel': call<G.RunOptimizeCancelParamsInput, G.AckOutput>(),
  'run.pause': call<G.RunPauseParamsInput, G.AckOutput>(),
  'run.resume': call<G.RunResumeParamsInput, G.AckOutput>(),
  'run.intervene': call<G.RunIntervenParamsInput, G.AckOutput>(),
  'run.take_over': call<G.RunTakeOverParamsInput, G.RunTakeOverResultOutput>(),
  'run.terminal_input': call<G.RunTerminalInputParamsInput, G.AckOutput>(),
  'run.terminal_resize': call<G.RunTerminalResizeParamsInput, G.AckOutput>(),
  'run.detach': call<G.RunDetachParamsInput, G.AckOutput>(),
  'desk.open': call<G.DeskOpenParamsInput, G.DeskOpenResultOutput>(),
  'desk.sync': call<G.DeskSyncParamsInput, G.DeskSyncResultOutput>(),
  'desk.screen': call<G.DeskScreenParamsInput, G.DeskScreenResultOutput>(),
  'desk.focus': call<G.DeskFocusParamsInput, G.AckOutput>(),
  'desk.plan': call<G.PlanOpenParamsInput, G.DeskOpenResultOutput>(),
  'run.ask_accept': call<G.RunAskAcceptParamsInput, G.RunAskAcceptResultOutput>(),
  'run.end_take_over': call<G.RunEndTakeOverParamsInput, G.AckOutput>(),
  'run.seen_set': call<G.RunSeenSetParamsInput, G.RunSeenResultOutput>(),
  'run.seen_get': call<G.RunSeenGetParamsInput, G.RunSeenResultOutput>(),
  'event.post': call<G.EventPostParamsInput, G.BoardEventWireOutput>(),
  'event.list': call<G.EventListParamsInput, G.EventListResultOutput>(),
  'group.start': call<G.GroupStartParamsInput, G.GroupSummaryWireOutput>(),
  'group.list': call<G.GroupListParamsInput, G.GroupListResultOutput>(),
  'group.advance': call<G.GroupListParamsInput, G.GroupListResultOutput>(),
  'workflow.save_template': call<G.WorkflowSaveTemplateParamsInput, G.WorkflowTemplateWireOutput>(),
  'workflow.list_templates': call<G.WorkflowListTemplatesParamsInput, G.WorkflowListTemplatesResultOutput>(),
  'workflow.check_request': call<G.WorkflowCheckRequestParamsInput, G.WorkflowCheckRequestResultOutput>(),
  'workflow.set_phase_model': call<G.PhaseModelSetParamsInput, G.PhaseModelPrefsResultOutput>(),
  'workflow.get_phase_models': call<G.PhaseModelGetParamsInput, G.PhaseModelPrefsResultOutput>(),
  'grant.authorize': call<G.GrantAuthorizeParamsInput, G.GrantAuthorizeResultOutput>(),
  'grant.close': call<G.GrantLaunchParamsInput, G.AckOutput>(),
  'grant.records': call<G.GrantLaunchParamsInput, G.GrantRecordsResultOutput>(),
  'queue.list': call<G.QueueListParamsInput, G.QueueListResultOutput>(),
  'queue.context': call<G.QueueContextParamsInput, G.ContextRecordOutput>(),
  'queue.answer': call<G.QueueAnswerParamsInput, G.QueueAnswerResultOutput>(),
  'session_queue.add': call<G.SessionQueueAddParamsInput, G.SessionQueueEntryResultOutput>(),
  'session_queue.next': call<G.SessionQueueNextParamsInput, G.SessionQueueNextResultOutput>(),
  'session_queue.done': call<G.SessionQueueDoneParamsInput, G.SessionQueueEntryResultOutput>(),
  'session_queue.list': call<G.SessionQueueListParamsInput, G.SessionQueueListResultOutput>(),
  'up_next.add': call<G.UpNextAddParamsInput, G.UpNextEntryResultOutput>(),
  'up_next.list': call<G.UpNextListParamsInput, G.UpNextListResultOutput>(),
  'up_next.move': call<G.UpNextMoveParamsInput, G.UpNextListResultOutput>(),
  'up_next.remove': call<G.UpNextRemoveParamsInput, G.UpNextListResultOutput>(),
  'up_next.set_options': call<G.UpNextSetOptionsParamsInput, G.UpNextListResultOutput>(),
  'up_next.resume': call<G.UpNextResumeParamsInput, G.UpNextListResultOutput>(),
  'up_next.skip': call<G.UpNextSkipParamsInput, G.UpNextListResultOutput>(),
  'up_next.advance': call<G.UpNextAdvanceParamsInput, G.UpNextListResultOutput>(),
  'workspace.list': call<G.WorkspaceListParamsInput, G.WorkspaceListResultOutput>(),
  'workspace.remove': call<G.WorkspaceRemoveParamsInput, G.WorkspaceRemoveResultOutput>(),
  'workspace.resume': call<G.WorkspaceResumeParamsInput, G.WorkspaceResumeResultOutput>(),
  'workspace.disk': call<G.WorkspaceDiskParamsInput, G.WorkspaceDiskResultOutput>(),
  'workspace.clear': call<G.WorkspaceClearParamsInput, G.WorkspaceClearResultOutput>(),
  'config.get': call<G.ConfigGetParamsInput, G.ConfigGetResultOutput>(),
  'config.set': call<G.ConfigSetParamsInput, G.ConfigSetResultOutput>(),
  'config.hosts': call<G.ConfigHostsParamsInput, G.ConfigHostsResultOutput>(),
  'config.pack_list': call<G.ConfigPackListParamsInput, G.ConfigPackListResultOutput>(),
  'config.pack_add': call<G.ConfigPackAddParamsInput, G.ConfigPackResultOutput>(),
  'config.pack_link': call<G.ConfigPackLinkParamsInput, G.ConfigPackResultOutput>(),
  'config.pack_enable': call<G.ConfigPackEnableParamsInput, G.ConfigPackResultOutput>(),
  'config.pack_update': call<G.ConfigPackUpdateParamsInput, G.ConfigPackUpdateResultOutput>(),
  'config.reset': call<G.ConfigResetParamsInput, G.ConfigResetResultOutput>(),
}

// The ask methods, in the window's shape. They are not in `OWNER_METHODS`: the owner protocol answers `method not
// found` to them until Stage 6b, and the window's params differ from the daemon's (they hold no token).
export const ASK_METHODS = {
  'ask.start': call<G.AskStartParamsInput, G.AskStartResultOutput>(),
  'ask.cancel': call<G.AskCancelParamsInput, G.AckOutput>(),
  'ask.test': call<G.AskTestParamsInput, G.AskTestResultOutput>(),
  'ask.usage': call<G.AskUsageParamsInput, G.AskUsageResultOutput>(),
}

// The shell's own methods. It answers them and never forwards them (`ts-0035-re`).
export const UI_TOOLS_METHODS = {
  'ui_tools.reply': call<G.UiToolsReplyParamsInput, G.AckOutput>(),
  'ui_tools.token': call<G.UiToolsTokenParamsInput, G.UiToolsTokenResultOutput>(),
  'ui_tools.rotate': call<G.UiToolsRotateParamsInput, G.UiToolsRotateResultOutput>(),
  'ui_tools.status': call<G.UiToolsStatusParamsInput, G.UiToolsStatusResultOutput>(),
}

// The shell's own methods that are not the UI-tools endpoint's: it answers them and never forwards them
// (`ts-0183-ee`). Their types are written here, not generated, because only the shell has them.
export const SHELL_METHODS = {
  /** Opens a link in the person's browser. The shell opens only `http:`, `https:` and `mailto:`. */
  'shell.open_external': call<{ url: string }, G.AckOutput>(),
  /**
   * Asks the person for a folder with the system's picker (`ts-0191-nv`). `path` is null when they cancel. The bridge
   * and the fake owner have no picker, and the window shows the picker only in the shell.
   */
  'shell.pick_folder': call<Record<never, never>, { path: string | null }>(),
  /**
   * Asks the person where to save a file with the system's dialog and writes its text (`ts-0446-jf`). `path` is null
   * when they cancel. Outside the shell, the window falls back to a browser blob download.
   */
  'shell.save_file': call<{ filename: string; content: string }, { path: string | null }>(),
  /**
   * Tells the shell that this window started with defaults (`true`), or left that mode (`false`) (`ts-0215-gt`). The
   * window cannot send `initialize`, so the shell makes its connection to the daemon with the flag. The bridge's shell
   * and the fake owner answer it too.
   */
  'shell.set_defaults': call<{ defaults: boolean }, G.AckOutput>(),
  /**
   * Reads the shell's persisted opt-in notification preferences (`ts-0415-he`), excluding webhook secrets.
   */
  'shell.get_notifications': call<
    Record<never, never>,
    {
      enabled: boolean
      os_native: boolean
      show_task_titles: boolean
      events: readonly string[]
    }
  >(),
  /**
   * Updates the shell's opt-in notification preferences (`ts-0415-he`). Notifications start off (`enabled: false`),
   * and task titles stay off (`show_task_titles: false`) until the person turns them on.
   */
  'shell.set_notifications': call<
    {
      enabled: boolean
      os_native: boolean
      show_task_titles: boolean
      events: readonly string[]
    },
    G.AckOutput
  >(),
}
