#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub enum Action {
    Noop,
    Quit,

    NavigateLeft,
    NavigateRight,

    FocusLeft,
    FocusRight,

    MoveUp,
    MoveDown,

    TogglePanel,
    ClosePanel,
    SwitchFocus,
    SelectItem,

    OpenCategoryPicker,
    ToggleCleared,
    ToggleNextMonth,
    OpenReconciliation,
    FinishReconciliation,

    ToggleArchive,

    OpenHeaderEditor,
    OpenCategoryEditor,
    ConfirmDeleteHeader,
    DeleteHeader,
    OpenAllowanceEditor,
    ToggleHidden,
    ToggleIgnored,
    ToggleCategoryPanel,
    ToggleFold,

    OpenScheduleEditor,
    OpenScheduleEditorFromSuggestion,
    EditSchedule,
    ConfirmDeleteSchedule,
    DeleteSchedule,
    OpenTransactionMatcher,
    IgnoreRecurringSuggestion(String),

    OpenTargetEditor,
    GoToCurrentMonth,

    ToggleHideCleared,

    OpenTransactionSearch,
    JumpToTransaction(usize),
    NavigateToTransaction(String),
    OpenCategorySearch,
    JumpToCategory(usize),
    OpenHelp,

    ApplyCategory(String),
    SetAllowance(String, rust_decimal::Decimal),
    SetTarget(String, rust_decimal::Decimal, String),
    DeleteTarget(String),
    SaveSchedule,
    MatchTransaction(String, String),
    StartReconciliation(String),
}
