//! A job: the tasks the shell runs and tracks as one unit.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::fmt;
use std::fmt::{Display, Formatter};

use super::{JobAnnotation, JobState, JobTask, JobTaskWaitResult};
use crate::{ExecutionResult, error, sys, trace_categories, traps};

/// Encapsulates a set of processes managed by the shell as a single unit.
#[derive(Debug)]
pub struct Job {
    /// The tasks that make up the job.
    pub(super) tasks: VecDeque<JobTask>,

    /// The annotation of the job (e.g., current, previous).
    pub(super) annotation: JobAnnotation,

    /// The shell-internal ID of the job.
    pub id: usize,

    /// The command line of the job.
    pub command_line: String,

    /// The current operational state of the job.
    pub state: JobState,
}

impl Display for Job {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}]{:3}{}\t{}",
            self.id, self.annotation, self.state, self.command_line
        )
    }
}

impl Job {
    /// Returns a new job object.
    ///
    /// # Arguments
    ///
    /// * `children` - The job's known child processes.
    /// * `command_line` - The command line of the job.
    /// * `state` - The current operational state of the job.
    pub(crate) fn new<I>(tasks: I, command_line: String, state: JobState) -> Self
    where
        I: IntoIterator<Item = JobTask>,
    {
        Self {
            id: 0,
            tasks: tasks.into_iter().collect(),
            annotation: JobAnnotation::None,
            command_line,
            state,
        }
    }

    /// Returns a pid-style string for the job.
    #[must_use]
    pub fn to_pid_style_string(&self) -> String {
        let display_pid = self
            .representative_pid()
            .map_or(Cow::Borrowed("<pid unknown>"), |pid| {
                Cow::Owned(pid.to_string())
            });
        std::format!("[{}]{}\t{}", self.id, self.annotation, display_pid)
    }

    /// Returns the annotation of the job.
    #[must_use]
    pub fn annotation(&self) -> JobAnnotation {
        self.annotation.clone()
    }

    /// Returns the command name of the job.
    #[must_use]
    pub fn command_name(&self) -> &str {
        self.command_line
            .split_ascii_whitespace()
            .next()
            .unwrap_or_default()
    }

    /// Returns whether the job is the current job.
    #[must_use]
    pub const fn is_current(&self) -> bool {
        matches!(self.annotation, JobAnnotation::Current)
    }

    /// Returns whether the job is the previous job.
    #[must_use]
    pub const fn is_prev(&self) -> bool {
        matches!(self.annotation, JobAnnotation::Previous)
    }

    /// Polls whether the job has completed. Returns the result of its last task
    /// once all its tasks are done, or `None` while one still runs or if it
    /// had none.
    pub fn poll_done(&mut self) -> Option<Result<ExecutionResult, error::Error>> {
        let mut result: Option<Result<ExecutionResult, error::Error>> = None;

        tracing::debug!(target: trace_categories::JOBS, "Polling job {} for completion...", self.id);

        while !self.tasks.is_empty() {
            let task = &mut self.tasks[0];
            match task.poll() {
                Some(r) => {
                    self.tasks.remove(0);
                    result = Some(r);
                }
                None => {
                    return None;
                }
            }
        }

        tracing::debug!(target: trace_categories::JOBS, "Job {} has completed.", self.id);

        self.state = JobState::Done;

        result
    }

    /// Waits for the job to complete.
    ///
    /// # Errors
    ///
    /// Returns an error if waiting on any of the job's tasks fails; see
    /// [`JobTask::wait`].
    pub async fn wait(&mut self) -> Result<ExecutionResult, error::Error> {
        let mut result = ExecutionResult::success();

        while let Some(task) = self.tasks.back_mut() {
            match task.wait().await? {
                JobTaskWaitResult::Completed(execution_result) => {
                    result = execution_result;
                    self.tasks.pop_back();
                }
                JobTaskWaitResult::Stopped => {
                    self.state = JobState::Stopped;
                    return Ok(ExecutionResult::stopped());
                }
            }
        }

        self.state = JobState::Done;

        Ok(result)
    }

    /// Moves the job to execute in the background.
    ///
    /// # Errors
    ///
    /// Returns [`error::Failure::FailedToSendSignal`] if the job has no
    /// process to continue, or a platform error if the continue signal
    /// cannot be sent to a stopped job.
    pub fn move_to_background(&mut self) -> Result<(), error::Error> {
        self.continue_job()
    }

    /// Moves the job to execute in the foreground.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Job::move_to_background`]. Failing to hand
    /// the terminal to the job is logged and does not fail the call.
    pub fn move_to_foreground(&mut self) -> Result<(), error::Error> {
        // The job gets the terminal before it's continued, so that it doesn't
        // find itself in the background and stop again on reading from
        // the terminal. (Without a terminal, as in a script that
        // enables job control, there's none to give it, and it's continued
        // anyway.)
        if let Some(pgid) = self.own_process_group()
            && let Err(err) = sys::terminal::move_to_foreground(pgid)
        {
            tracing::debug!(target: trace_categories::JOBS, "not giving job {} the terminal: {err}", self.id);
        }

        self.continue_job()
    }

    /// Continues the job, and records it running.
    fn continue_job(&mut self) -> Result<(), error::Error> {
        if matches!(self.state, JobState::Stopped) {
            self.continue_processes()?;
            self.state = JobState::Running;
        } else {
            // As bash does for `fg`, continue it anyway: it may have been
            // stopped without the shell noticing yet (e.g., by
            // reading from the terminal in the background).
            let _ = self.continue_processes();
        }

        Ok(())
    }

    /// Continues the job's stopped processes: all of its process group, if it
    /// has one.
    fn continue_processes(&self) -> Result<(), error::Error> {
        self.own_process_group().map_or_else(
            || {
                self.representative_pid().map_or_else(
                    || Err(error::Failure::FailedToSendSignal.into()),
                    sys::signal::continue_process,
                )
            },
            sys::signal::continue_process_group,
        )
    }

    /// Checks whether the job can be signaled.
    ///
    /// # Errors
    ///
    /// Returns [`error::Failure::FailedToSendSignal`] if the job has no
    /// process, or a platform error such as
    /// [`error::Failure::NoSuchProcess`] or
    /// [`error::Failure::PermissionDenied`] if the process or group cannot be
    /// signaled.
    pub fn check_signalable(&self) -> Result<(), error::Error> {
        self.own_process_group().map_or_else(
            || {
                self.representative_pid().map_or_else(
                    || Err(error::Failure::FailedToSendSignal.into()),
                    sys::signal::check_signalable,
                )
            },
            sys::signal::check_process_group_signalable,
        )
    }

    /// Kills the job: sends the signal to all of its process group, if it has
    /// one. A job sent SIGTERM or SIGHUP is also continued, so that it acts
    /// on it if it's stopped.
    ///
    /// # Arguments
    ///
    /// * `signal` - The signal to send to the job.
    ///
    /// # Errors
    ///
    /// Returns [`error::Failure::FailedToSendSignal`] if the job has no
    /// process, or a platform error if sending the signal fails. A
    /// subsequent failure to continue a stopped job is also returned.
    pub fn kill(&mut self, signal: traps::TrapSignal) -> Result<(), error::Error> {
        if let Some(pgid) = self.own_process_group() {
            sys::signal::kill_process_group(pgid, signal)?;
        } else if let Some(pid) = self.representative_pid() {
            sys::signal::kill_process(pid, signal)?;
        } else {
            return Err(error::Failure::FailedToSendSignal.into());
        }

        // As bash does, continue a stopped job sent SIGTERM or SIGHUP, so that
        // it acts on it; and one not known to be stopped, which may
        // have stopped without the shell's noticing.
        if sys::signal::continue_stopped_on(signal) {
            self.continue_job()?;
        }

        Ok(())
    }

    /// Tries to retrieve a "representative" pid for the job.
    #[must_use]
    pub fn representative_pid(&self) -> Option<sys::process::ProcessId> {
        for task in &self.tasks {
            match task {
                JobTask::External(p) => {
                    if let Some(pid) = p.pid() {
                        return Some(pid);
                    }
                }
                JobTask::Internal(_) => (),
            }
        }
        None
    }

    /// Tries to retrieve the process group ID (PGID) of the job: that of its
    /// own process group, if it has one, or else its representative pid.
    #[must_use]
    pub fn process_group_id(&self) -> Option<sys::process::ProcessId> {
        self.own_process_group()
            .or_else(|| self.representative_pid())
    }

    /// Returns the job's own process group, if it has one: under job control,
    /// its processes run in a group of their own, which needn't be led by
    /// the first of them.
    fn own_process_group(&self) -> Option<sys::process::ProcessId> {
        self.tasks.iter().find_map(|task| match task {
            JobTask::External(child) => child.pgid(),
            JobTask::Internal(_) => None,
        })
    }
}
