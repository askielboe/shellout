#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Noop,
    Quit,

    NavigateUp,
    NavigateDown,
    NavigateLeft,
    NavigateRight,
    PageUp,
    PageDown,
    Home,
    End,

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
