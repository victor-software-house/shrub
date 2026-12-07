//! Reading `read`'s input a character at a time, up to a delimiter or limit.

use std::collections::VecDeque;
use std::io::{self, BufReader, Read};
use std::time::{Duration, Instant};

use shrub_core::openfiles::OpenFile;
use shrub_core::sys::poll;
use shrub_core::terminal::AutoModeGuard;
use utf8_chars::BufReadCharsExt;

/// ASCII control character for Ctrl+C (ETX - End of Text).
const CTRL_C: char = '\x03';
/// ASCII control character for Ctrl+D (EOT - End of Transmission).
const CTRL_D: char = '\x04';
/// Backslash character used for escape processing.
const BACKSLASH: char = '\\';

/// Result of a `read` operation.
///
/// This enum clearly represents all possible outcomes of `read_line()`,
/// making the contract with callers explicit.
pub(super) enum ReadResult {
    /// Successfully read a complete line (delimiter or char limit reached).
    Line(String),
    /// Reached end of input. Contains any partial content read before EOF.
    Eof(Option<String>),
    /// Input was interrupted (e.g., Ctrl+C). No content is returned.
    Interrupted,
    /// The operation timed out. Contains any partial content read before
    /// timeout.
    TimedOut(Option<String>),
    /// For `-t 0`: input is immediately available (exit 0).
    InputReady,
    /// For `-t 0`: no input immediately available (exit 1).
    InputNotReady,
}

/// Helper struct that encapsulates the state for reading input character by
/// character.
///
/// This separates the concerns of character-level I/O with timeout handling
/// from the higher-level logic of line building and escape processing.
pub(super) struct InputReader {
    /// The input source.
    input: BufReader<PolledInput>,
    /// Bytes from a malformed UTF-8 sequence, still owed to the caller one at a
    /// time.
    pending: VecDeque<char>,
    /// Terminal mode guard - kept alive for RAII cleanup on drop.
    /// The guard restores original terminal settings when dropped, even though
    /// we don't access the field directly after construction.
    ///
    /// The leading underscore suppresses the "unused field" warning while
    /// making it explicit this field exists solely for its `Drop`
    /// implementation.
    _term_mode: Option<AutoModeGuard>,
}

/// Events that can occur when reading input.
enum InputEvent {
    /// A regular character was read.
    Char(char),
    /// End of file was reached.
    Eof,
    /// The read operation timed out.
    Timeout,
    /// Ctrl+C was pressed.
    CtrlC,
    /// Ctrl+D was pressed.
    CtrlD,
}

impl InputReader {
    /// Creates a new input reader with optional timeout.
    pub(super) fn new(
        input: OpenFile,
        timeout: Option<Duration>,
        term_mode: Option<AutoModeGuard>,
    ) -> Self {
        Self {
            input: BufReader::with_capacity(
                1,
                PolledInput {
                    input,
                    deadline: timeout.map(|t| Instant::now() + t),
                },
            ),
            pending: VecDeque::new(),
            _term_mode: term_mode,
        }
    }

    /// Checks if input is immediately available (for `-t 0`). Returns `false`
    /// if an error occurs while checking for available input.
    pub(super) fn check_input_available(&self) -> bool {
        poll::poll_for_input(&self.input.get_ref().input, Duration::ZERO).unwrap_or(false)
    }

    /// Reads the next input event, handling timeout and control characters.
    fn read_event(&mut self) -> Result<InputEvent, shrub_core::Error> {
        let ch = loop {
            if let Some(ch) = self.pending.pop_front() {
                break ch;
            }

            match self.input.read_char_raw() {
                Ok(Some(ch)) => break ch,
                Ok(None) => return Ok(InputEvent::Eof),
                Err(e) => {
                    // Hand back the bytes it consumed, one at a time; the byte
                    // that broke the sequence was left
                    // unconsumed, for the next call to re-read.
                    //
                    // TODO(utf-8): `line` is a `String`, so an invalid byte
                    // can't round-trip; bash preserves it
                    // verbatim, we re-encode it.
                    if e.as_bytes().is_empty() {
                        if e.as_io_error().kind() == io::ErrorKind::TimedOut {
                            return Ok(InputEvent::Timeout);
                        }
                        return Err(e.into_io_error().into());
                    }
                    self.pending
                        .extend(e.as_bytes().iter().copied().map(char::from));
                }
            }
        };

        // Map control characters to events.
        Ok(match ch {
            CTRL_C => InputEvent::CtrlC,
            CTRL_D => InputEvent::CtrlD,
            _ => InputEvent::Char(ch),
        })
    }
}

/// Reads the input file one byte at a time, enforcing the deadline on every
/// byte.
///
/// Wrapped in a 1-byte `BufReader`, which gives us both the pushback a byte
/// that turns out not to belong to the current UTF-8 sequence needs, and the
/// guarantee that `read` never consumes more of the descriptor than it asked
/// for -- whatever runs next may want the rest.
struct PolledInput {
    /// The input source.
    input: OpenFile,
    /// Optional deadline for timeout.
    deadline: Option<Instant>,
}

impl Read for PolledInput {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(deadline) = self.deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() || !poll::poll_for_input(&self.input, remaining)? {
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
        self.input.read(buf)
    }
}

/// Configuration for line reading behavior.
pub(super) struct LineReaderConfig {
    /// Character that terminates input (None for -N mode).
    pub(super) delimiter: Option<char>,
    /// Maximum characters to read (for -n or -N).
    pub(super) char_limit: Option<usize>,
    /// Whether to process backslash escapes (false for -r mode).
    pub(super) process_escapes: bool,
}

/// Reads a complete line of input using the given reader and configuration.
///
/// Returns a `ReadResult` indicating success, EOF, timeout, or interruption.
///
/// Note on character counting for `-n` limit:
/// Bash counts OUTPUT characters (after escape processing) toward the limit.
/// For example, with `-n 3` and input `a\bc` (4 bytes):
/// - Bash processes: 'a' (output 1), '\b' → 'b' (output 2), 'c' (output 3) →
///   "abc"
/// - The backslash is consumed but doesn't count toward the limit
pub(super) fn read_line_with_reader(
    reader: &mut InputReader,
    config: &LineReaderConfig,
) -> Result<ReadResult, shrub_core::Error> {
    let mut line = String::new();
    // Tracked alongside `line`, which is a `String`: the limit counts
    // characters, and recounting a growing string on every one of them is
    // quadratic.
    let mut output_chars = 0usize;
    let mut pending_backslash = false;

    loop {
        let event = reader.read_event()?;

        match event {
            InputEvent::Eof => {
                // Bash discards pending backslash on EOF.
                return Ok(ReadResult::Eof(if line.is_empty() {
                    None
                } else {
                    Some(line)
                }));
            }

            InputEvent::Timeout => {
                // Include pending backslash on timeout (different from EOF).
                if pending_backslash {
                    line.push(BACKSLASH);
                }
                return Ok(ReadResult::TimedOut(if line.is_empty() {
                    None
                } else {
                    Some(line)
                }));
            }

            InputEvent::CtrlC => {
                return Ok(ReadResult::Interrupted);
            }

            InputEvent::CtrlD => {
                // At line start = EOF, mid-input = flush current input.
                // Bash discards pending backslash here too.
                return Ok(if line.is_empty() && !pending_backslash {
                    ReadResult::Eof(None)
                } else {
                    ReadResult::Line(line)
                });
            }

            InputEvent::Char(ch) => {
                // Handle backslash escape processing (when enabled).
                if config.process_escapes {
                    if pending_backslash {
                        pending_backslash = false;

                        // Backslash-delimiter is line continuation.
                        if let Some(delim) = config.delimiter
                            && ch == delim
                        {
                            continue; // Line continuation.
                        }

                        // For other chars, add char literally (backslash
                        // consumed).
                        line.push(ch);
                        output_chars += 1;

                        // Check character limit (based on output length).
                        if let Some(limit) = config.char_limit
                            && output_chars >= limit
                        {
                            return Ok(ReadResult::Line(line));
                        }
                        continue;
                    }

                    if ch == BACKSLASH {
                        pending_backslash = true;
                        continue;
                    }
                }

                // Check for delimiter.
                if let Some(delim) = config.delimiter
                    && ch == delim
                {
                    return Ok(ReadResult::Line(line));
                }

                // Ignore non-whitespace control characters.
                if ch.is_ascii_control() && !ch.is_ascii_whitespace() {
                    continue;
                }

                line.push(ch);
                output_chars += 1;

                // Check character limit (based on output length).
                if let Some(limit) = config.char_limit
                    && output_chars >= limit
                {
                    return Ok(ReadResult::Line(line));
                }
            }
        }
    }
}
