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
    OpenCategoryPickerBulk,
    ToggleCleared,
    ToggleClearedBulk,
    ToggleNextMonth,
    ToggleNextMonthBulk,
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
    OpenSimilarTransactions,
    JumpToTransaction(usize),
    NavigateToTransaction(String),
    OpenCategorySearch,
    JumpToCategory(usize),
    OpenHelp,

    OpenCategoryPickerForTransaction(usize),
    ToggleClearedForTransaction(usize),
    ToggleNextMonthForTransaction(usize),

    ApplyCategory(String),
    ApplyCategoryBulk(String),
    SetAllowance(String, rust_decimal::Decimal),
    SetTarget(String, rust_decimal::Decimal, String),
    DeleteTarget(String),
    SaveSchedule,
    MatchTransaction(String, String),
    StartReconciliation(String),
}
