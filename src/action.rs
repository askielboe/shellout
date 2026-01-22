#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BulkBudgetOption {
    AssignedLastMonth,
    AverageAssigned,
    Needed,
    Net,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UndoAction {
    SetCategory {
        transaction_id: String,
        old_category: Option<String>,
    },
    SetCleared {
        transaction_id: String,
        old_cleared: bool,
    },
    SetNextMonth {
        transaction_id: String,
        old_next_month: bool,
    },
    SetBudget {
        category: String,
        month: String,
        old_amount: Option<rust_decimal::Decimal>,
    },
    Batch(Vec<UndoAction>),
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub enum Action {
    Noop,
    Quit,
    Undo,
    Redo,
    JumpBack,
    JumpForward,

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
    ConfirmDeleteCategory,
    OpenCategoryPickerForReassign(String),
    DeleteCategoryReassign(String, String),
    DeleteCategoryUnassign(String),
    OpenBudgetEditor,
    ToggleHidden,
    ToggleIgnored,
    ToggleRollover,
    ToggleCategoryPanel,
    ToggleFold,

    OpenScheduleEditor,
    OpenScheduleEditorFromSuggestion,
    OpenScheduleEditorFromTransaction,
    EditSchedule,
    ConfirmDeleteSchedule,
    DeleteSchedule,
    OpenTransactionMatcher,
    IgnoreRecurringSuggestion(String),

    OpenTargetEditor,
    OpenBulkBudgetPicker,
    ApplyBulkBudget(BulkBudgetOption),
    GoToCurrentMonth,

    ToggleHideCleared,

    OpenTransactionSearch,
    OpenSimilarTransactions,
    JumpToTransaction(usize),
    NavigateToTransaction(String),
    OpenCategorySearch,
    JumpToCategory(usize),
    OpenHelp,
    OpenBudgetHelp,

    OpenCategoryPickerForTransaction(usize),
    ToggleClearedForTransaction(usize),
    ToggleNextMonthForTransaction(usize),

    ApplyCategory(String),
    ApplyCategoryBulk(String),
    SetBudget(String, rust_decimal::Decimal),
    ClearBudget(String),
    SetTarget(String, rust_decimal::Decimal, String),
    DeleteTarget(String),
    SaveSchedule,
    MatchTransaction(String, String),
    StartReconciliation(String),

    SaveBudgetStartDate(Option<String>),
    SaveSyncSetting(String, Option<String>),

    OpenRenameHeader(String),
    RenameHeader(String, String),
    OpenRenameCategory(String),
    RenameCategory(String, String),
    OpenRenamePayee(String),
    RenamePayee(String, String),
    OpenRenameSchedulePayee(String),
    RenameSchedulePayee(String, String),

    CycleTransactionSort(crate::components::transactions::TransactionSortColumn),
    CycleScheduleSort(crate::components::schedule::ScheduleSortColumn),
}
