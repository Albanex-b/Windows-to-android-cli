//! Compteur TUI minimal (fixture) : flèches pour changer la valeur, q pour quitter.
use crossterm::{
    cursor, event::{self, Event, KeyCode}, execute, style::Print, terminal,
};
use std::io::{stdout, Write};

#[cfg(windows)]
fn enable_vt() {
    // Active le traitement des séquences VT sur les anciennes consoles Windows.
    unsafe {
 let h = winapi::um::processenv::GetStdHandle(winapi::um::winbase::STD_OUTPUT_HANDLE);
        let mut mode = 0;
        winapi::um::consoleapi::GetConsoleMode(h, &mut mode);
        winapi::um::consoleapi::SetConsoleMode(h, mode | 0x0004);
    }
}

#[cfg(not(windows))]
fn enable_vt() {}

fn main() -> std::io::Result<()> {
    enable_vt();
    let mut out = stdout();
    terminal::enable_raw_mode()?;
    execute!(out, terminal::EnterAlternateScreen, cursor::Hide)?;
    let mut value: i64 = 0;
    loop {
 execute!(
     out,
     terminal::Clear(terminal::ClearType::All),
     cursor::MoveTo(2, 1),
     Print(format!("Compteur : {value}   (↑/↓, q pour quitter)"))
        )?;
 out.flush()?;
        if let Event::Key(k) = event::read()? {
     match k.code {
         KeyCode::Up => value += 1,
         KeyCode::Down => value -= 1,
         KeyCode::Char('q') => break,
  _ => {}
     }
        }
    }
    execute!(out, cursor::Show, terminal::LeaveAlternateScreen)?;
    terminal::disable_raw_mode()
}
