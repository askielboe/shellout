use color_eyre::Result;
use crossterm::event::{
    DisableMouseCapture, EnableMouseCapture, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use ratatui::DefaultTerminal;

pub fn init() -> Result<DefaultTerminal> {
    let panic_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(
            std::io::stdout(),
            DisableMouseCapture,
            PopKeyboardEnhancementFlags
        );
        let _ = ratatui::restore();
        panic_hook(info);
    }));

    let terminal = ratatui::init();
    execute!(std::io::stdout(), EnableMouseCapture)?;

    if matches!(
        crossterm::terminal::supports_keyboard_enhancement(),
        Ok(true)
    ) {
        execute!(
            std::io::stdout(),
            PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
        )?;
    }

    Ok(terminal)
}

pub fn restore() {
    let _ = execute!(
        std::io::stdout(),
        DisableMouseCapture,
        PopKeyboardEnhancementFlags
    );
    ratatui::restore();
}
