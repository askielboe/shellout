#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Quit,
    Noop,

    NavigateUp,
    NavigateDown,
    NavigateLeft,
    NavigateRight,
    PageUp,
    PageDown,
    Home,
    End,

    TogglePanel,
    SwitchFocus,
    CloseModal,
    ConfirmModal,
    SelectAccount,

    ToggleCleared,
    OpenCategoryPicker,
    ApplyCategory,

    ToggleArchive,
    MoveAccountUp,
    MoveAccountDown,

    OpenAllowanceEditor,
    AddHeader(String),
    DeleteHeader,
    ToggleHidden,
    ToggleCategoryPanel,

    OpenScheduleEditor,
    EditSchedule,
    DeleteSchedule,
    OpenMatcher,
    MatchTransaction,

    OpenReconciliation,
    FinishReconciliation,

    InputChar(char),
    InputBackspace,
    InputLeft,
    InputRight,

    PickerHandleKey(crossterm::event::KeyCode),

    AllowanceNext,
    AllowancePrevious,

    ScheduleNextField,
    SchedulePrevField,
    OpenRecurrencePicker,
    SelectRecurrence,
    CloseRecurrencePicker,
    RecurrenceNext,
    RecurrencePrevious,
    ScheduleCategoryUp,
    ScheduleCategoryDown,
    ScheduleConfirmCategory,

    MatcherUp,
    MatcherDown,
}
