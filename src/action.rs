#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub enum Action {
    Noop,
    Quit,

    NavigateLeft,
    NavigateRight,

    MoveUp,
    MoveDown,

    TogglePanel,
    ClosePanel,
    SwitchFocus,
    SelectItem,

    OpenCategoryPicker,
    ToggleCleared,
    OpenReconciliation,
    FinishReconciliation,

    ToggleArchive,

    OpenHeaderEditor,
    DeleteHeader,
    OpenAllowanceEditor,
    ToggleHidden,
    ToggleCategoryPanel,

    OpenScheduleEditor,
    EditSchedule,
    DeleteSchedule,
    OpenTransactionMatcher,

    ApplyCategory(String),
    SetAllowance(String, rust_decimal::Decimal),
    SaveSchedule,
    MatchTransaction(String, String),
    StartReconciliation(String),
}
