//! Every visible operation is a real GPUI action, shared by mouse, keyboard and scripted checks.
use gpui::Action;
gpui::actions!(
    remotif,
    [
        OpenFontPicker,
        AgentOpen,
        AgentToggle,
        AgentToggleExternal,
        AgentHome,
        AgentGuided,
        AgentFreeform,
        AgentCancel,
        AgentReset,
        AgentCheckRecovery,
        AgentRetryResult,
        AgentCopy,
        AgentSetupCopy,
        ComposerRun,
        ComposerLatest,
        ComposerToggleRun,
        ComposerOpenRun,
        ComposerRefresh,
        ComposerStop,
        ComposerNew,
        ComposerToggleThreads,
        ComposerSettleThread,
        ComposerReopenThread,
        ComposerOpenModels,
        ComposerToggleModels,
        HomeConfirm,
        HomeCancel,
        VisualPermissionPrepare,
        VisualPermissionEnable,
        VisualPermissionDisable,
        VisualPermissionCancel,
        GoogleCalendarConnect,
        GoogleCalendarDisconnect,
        GoogleCalendarSync,
        GoogleCalendarRefresh,
        SoundPreviewConfirm,
        SoundPreviewCancel,
        DesignConfirm,
        DesignCancel,
        RefreshDesignReview,
        DismissExpiredDesignReview,
        DismissExpiredOptionsReview,
        OpenNativeReview,
        OptionsConfirm,
        SavedConfirm,
        HomeReviewUndo,
        OpenTvHome,
        ConfirmOpenTvHome,
        CancelOpenTvHome,
        MirrorDiagnostics,
        AgentReviewCleanupUndo,
        MirrorOpen,
        MirrorRequest,
        MirrorConfirm,
        MirrorStop,
        MirrorClose,
        Detect,
        Apply,
        ConfirmApply,
        ReviewChanges,
        OpenStyles,
        ReviewCommunityHome,
        Restore,
        MainAction,
        Customize,
        BrowseApps,
        Debloat,
        DebloatRefresh,
        DebloatPreview,
        DebloatApplyNow,
        DebloatReview,
        DebloatConfirm,
        DebloatUndo,
        DebloatBack,
        CustomizeBack,
        ManualConnection,
        Commands,
        DesignSystem,
        Settings,
        PhoneBridgeStart,
        PhoneBridgeStop,
        PhoneBridgeCopy,
        ToggleIp,
        CleanupOpen,
        CleanupRead,
        CleanupPreview,
        CleanupApplyNow,
        CleanupConfirm,
        CleanupApply,
        CleanupUndo,
        CleanupEdit,
        AdvancedMode,
        SetupNext,
        CloseCommands,
        ConnectAddress,
        PairTv,
        CopyForX,
        CopyCaption,
        SaveVideo,
        DemoSearching,
        DemoFound,
        DemoApplying,
        DemoDone,
        DemoRestoring,
        DemoOff,
        ToggleSwitcher,
        HistoryBack,
        HistoryForward,
        ToggleInspector,
        ToggleSidebar,
        ToggleTray,
        RemotePopover,
        ReviewQueue,
        DiscardAll,
        CloseRun,
        UndoLast,
        AddTv,
        Disconnect,
        FinishOnboarding,
        PushHome,
        UndoHome,
        SaveBackup,
        SaveRestorePoint,
        Snappier,
        UndoSnappier,
        ReadAnimations,
        ReadHealth,
        ReadApps,
        TrimCaches,
        CaptureClip,
        RunRoutine,
        ArmRoutineClock,
        DisarmRoutineClock,
        InstallQueuedApk,
        ConfirmApkInstall,
        CancelApkInstall,
        UndoApk
    ]
);
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct SetAnimationScale {
    pub scale: String,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct DebloatToggle {
    pub id: String,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct ComposerApproval {
    pub approval_id: String,
    pub allow: bool,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct ComposerSelectModel {
    pub index: usize,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct ComposerFilterModels {
    pub query: String,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct ComposerChooseThread {
    pub id: String,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct CleanupProvider {
    pub index: usize,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct CleanupTarget {
    pub package: String,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct ToggleCategory {
    pub id: String,
    pub enabled: bool,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct ToggleEntry {
    pub id: String,
    pub enabled: bool,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct ChoosePreset {
    pub index: usize,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct ApplyCommunityHome {
    pub index: usize,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct PreviewCommunityHome {
    pub index: usize,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct ChooseDevice {
    pub index: usize,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct ChooseBrand {
    pub index: usize,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct Compare {
    pub fraction: f32,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct ExpandCategory {
    pub id: String,
}
/// Switch the desktop shell appearance (Settings › Appearance). `index` is a
/// `shell_theme::Choice` index: 0 System, 1 Light, 2 Dark, 3+ custom palettes.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct SetShellTheme {
    pub index: usize,
}
/// Back to the default: follow the system appearance.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct ResetShellTheme;
/// Window surface alpha; text stays opaque. Index into the supported transparency steps.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct SetWindowTransparency {
    pub index: usize,
}
/// Compositor blur behind the window, only where the backend implements it.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct SetWindowBlur {
    pub on: bool,
}
/// One TV d-pad press from the Live TV keyboard. `key` is a remote label
/// ("Up", "Down", "Left", "Right", "OK", "Back").
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct MirrorPadKey {
    pub key: String,
}

#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct PreviewState {
    pub name: String,
}

/// Sidebar, palette and tray navigation between shell pages.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct Navigate {
    pub page: crate::studio::Page,
}
/// Palette and quick-action shortcuts for preview flows.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct QuickAction {
    pub id: String,
}
/// Remove one queued change from the pending tray.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct Discard {
    pub key: String,
}
/// Restore one exact saved backup, rejected unless it still matches.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct RestoreBackup {
    pub device: String,
    pub session: String,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct AgentConfirm {
    pub plan_id: String,
}
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = remotif, no_json)]
pub struct AgentUndo {
    pub snapshot_id: String,
}
