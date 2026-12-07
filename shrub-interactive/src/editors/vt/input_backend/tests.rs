use std::pin::pin;
use std::sync;
use std::sync::PoisonError;
use std::task::{Context, Waker};

use shrub_core::interfaces::{Key, KeyAction, KeyBindings as _, KeySequence, KeyStroke};
use tokio::sync::Mutex;

use super::*;

async fn shell() -> crate::ShellRef {
    let shell = shrub_core::Shell::builder()
        .profile(shrub_core::ProfileLoadBehavior::Skip)
        .rc(shrub_core::RcLoadBehavior::Skip)
        .build()
        .await
        .unwrap();
    Arc::new(Mutex::new(shell))
}

/// A terminal that sends the given input, and logs how its mode is
/// switched.
struct LoggingTerminal {
    input: Vec<u8>,
    log: Arc<sync::Mutex<Vec<&'static str>>>,
}

impl Terminal for LoggingTerminal {
    fn enable_raw_mode(&mut self) -> io::Result<()> {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push("enable");
        Ok(())
    }

    fn disable_raw_mode(&mut self) -> io::Result<()> {
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push("disable");
        Ok(())
    }

    fn columns(&self) -> Option<usize> {
        Some(80)
    }

    fn is_terminal(&self) -> bool {
        true
    }

    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let count = self.input.len().min(buf.len());
        buf[..count].copy_from_slice(&self.input[..count]);
        self.input.drain(..count);
        Ok(count)
    }
}

#[tokio::test]
async fn restores_the_terminal_when_reading_is_cancelled() {
    let shell = shell().await;
    let log = Arc::default();
    let mut backend = VtInputBackend::new(LoggingTerminal {
        input: b"\x01".to_vec(),
        log: Arc::clone(&log),
    });

    // With the shell held, reading stops at Ctrl-A, which reads the
    // history; then it's cancelled.
    {
        let _locked = shell.lock().await;
        let read = pin!(backend.read_line(&shell, InteractivePrompt::default()));
        let mut context = Context::from_waker(Waker::noop());
        assert!(read.poll(&mut context).is_pending());
    }
    assert_eq!(*log.lock().unwrap(), ["enable", "disable"]);

    // The backend reads as usual afterwards.
    backend.terminal.input = b"x\r".to_vec();
    let result = backend
        .read_line(&shell, InteractivePrompt::default())
        .await
        .unwrap();
    assert!(matches!(result, ReadResult::Input(text) if text == "x\n"));
    assert_eq!(
        *log.lock().unwrap(),
        ["enable", "disable", "enable", "disable"]
    );
}

#[test]
fn edits_the_terminal_by_default() {
    let backend = VtInputBackend::default();
    assert_eq!(backend.reader.style, Style::Vt);
    assert_eq!(backend.with_basic_style().reader.style, Style::Basic);
}

#[test]
fn hands_the_line_to_and_from_bound_commands() {
    let mut backend = VtInputBackend::default();
    assert_eq!(backend.get_read_buffer(), None);
    backend.reader.bound_line = Some(("ab".to_owned(), 1));
    assert_eq!(backend.get_read_buffer(), Some(("ab".to_owned(), 1)));
    backend.set_read_buffer("cd".to_owned(), 2);
    assert_eq!(backend.reader.next_line, Some(("cd".to_owned(), 2)));
}

#[tokio::test]
async fn keeps_the_shell_key_bindings() {
    let shell = shell().await;
    let backend = VtInputBackend::default();
    backend.install_key_bindings(&mut *shell.lock().await);

    let ctrl_x = KeySequence::Strokes(vec![KeyStroke {
        control: true,
        ..Key::Character('x').into()
    }]);
    let bindings = shell.lock().await.key_bindings().cloned().unwrap();
    bindings
        .lock()
        .await
        .bind(ctrl_x.clone(), KeyAction::ShellCommand("cmd".to_owned()))
        .unwrap();
    assert_eq!(
        backend
            .reader
            .bindings
            .lock()
            .await
            .get_current()
            .get(&ctrl_x),
        Some(&KeyAction::ShellCommand("cmd".to_owned()))
    );
}
