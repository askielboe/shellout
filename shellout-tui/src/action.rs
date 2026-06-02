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
    SetNote {
        transaction_id: String,
        old_notes: Option<String>,
    },
    SetBudget {
        category: String,
        month: String,
        old_amount: Option<rust_decimal::Decimal>,
    },
    Batch(Vec<UndoAction>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Noop,
    Quit,
    Undo,
    Redo,
    Repeat,
    JumpBack,
    JumpForward,

    NavigateLeft,
    NavigateRight,

    FocusLeft,
    FocusRight,

    MoveUp,
    MoveDown,

    ClosePanel,
    SwitchFocus,
    SelectItem,

    OpenCategoryPicker,
    OpenCategoryPickerBulk,
    ToggleCleared,
    ToggleClearedBulk,
    ToggleNextMonth,
    ToggleNextMonthBulk,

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
    ToggleInflowCategory,
    ToggleCategoryPanel,
    ToggleFold,
    ApproveCategoryTransactions,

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

    OpenSimilarTransactions,
    NavigateToTransaction(String),
    OpenHelp,
    OpenBudgetHelp,

    OpenCategoryPickerForTransaction(usize),
    ToggleClearedForTransaction(usize),
    ToggleNextMonthForTransaction(usize),

    /// Approve the inline category suggestion at the given zero-based rank
    /// (0/1/2 for the top three) for the selected uncategorized transaction.
    ApproveSuggestion(usize),

    ApplyCategory(String),
    ApplyCategoryBulk(String),
    SetBudget(String, rust_decimal::Decimal),
    ClearBudget(String),
    SetTarget(
        String,
        rust_decimal::Decimal,
        String,
        Option<crate::models::Recurrence>,
    ),
    DeleteTarget(String),
    SaveSchedule,
    MatchTransaction(String, String),

    SaveBudgetStartDate(Option<String>),
    SaveBufferTarget(Option<String>),
    SaveSynciToken(Option<String>),

    OpenEditNote(String),
    SetNote(String, Option<String>),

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
