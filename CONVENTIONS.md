# Project Conventions

## Architecture

- Component pattern: each screen in src/components/
- Actions go through the Action enum, no direct state mutation

## Code Style

- Money: always Decimal, never f64
- Errors: use thiserror for library code, color-eyre for app
- Unwrap: never in event handlers, ok in tests

## File Organization

- One component per file
- Widget helpers in src/widgets/
- Database operations in src/db/

## Testing

- Test state transitions, not rendering of built-in widgets
- Use Buffer assertions for custom widgets
