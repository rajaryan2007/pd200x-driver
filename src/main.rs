mod app;
mod meter;
mod picture;
mod ui;

use std::io;
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event};

use crate::app::App;

/// Redraw interval, fast enough for the meter animation to look smooth.
const FRAME: Duration = Duration::from_millis(33);

fn main() -> io::Result<()> {
    let mut terminal = ratatui::init();
    let result = run(&mut terminal);
    ratatui::restore();
    result
}

fn run(terminal: &mut DefaultTerminal) -> io::Result<()> {
    let mut app = App::new(Instant::now());
    while !app.quit {
        app.tick(Instant::now());
        terminal.draw(|f| ui::draw(f, &app))?;
        if event::poll(FRAME)?
            && let Event::Key(key) = event::read()?
        {
            app.on_key(key);
        }
    }
    Ok(())
}
