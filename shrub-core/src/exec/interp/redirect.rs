//! Redirections: opening the files and descriptors they name.

use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use shrub_parser::ast;

use super::ExecutionParameters;
use super::substitution::setup_process_substitution;
use crate::openfiles::{OpenFile, OpenFiles, WriteMode};
use crate::shell::Shell;
use crate::{ShellFd, error, expansion, extensions, sys};

#[expect(clippy::too_many_lines, reason = "one arm per kind of redirection")]
pub(crate) async fn setup_redirect(
    shell: &mut Shell<impl extensions::ShellExtensions>,
    params: &'_ mut ExecutionParameters,
    redirect: &ast::IoRedirect,
) -> Result<(), error::Error> {
    match redirect {
        ast::IoRedirect::OutputAndError(f, append) => {
            let mut expanded_fields =
                expansion::full_expand_and_split_word(shell, params, f).await?;
            if expanded_fields.len() != 1 {
                return Err(error::Failure::InvalidRedirection.into());
            }

            let expanded_file_path = expanded_fields.remove(0);
            let mode = if *append { WriteMode::Append } else { WriteMode::Truncate };
            setup_redirect_output_and_error_to(shell, params, &expanded_file_path, mode)?;
        }

        ast::IoRedirect::File(specified_fd_num, kind, target) => {
            match target {
                ast::IoFileRedirectTarget::Filename(f) => {
                    let mut options = File::options();

                    let mut expanded_fields =
                        expansion::full_expand_and_split_word(shell, params, f).await?;

                    if expanded_fields.len() != 1 {
                        return Err(error::Failure::InvalidRedirection.into());
                    }

                    let expanded_file_path: PathBuf =
                        shell.absolute_path(Path::new(expanded_fields.remove(0).as_str()));

                    let default_fd_if_unspecified = default_fd_for(kind);
                    match kind {
                        ast::IoFileRedirectOperator::Read
                        | ast::IoFileRedirectOperator::DuplicateInput => {
                            options.read(true);
                        }
                        ast::IoFileRedirectOperator::Write => {
                            if shell
                                .options()
                                .disallow_overwriting_regular_files_via_output_redirection
                            {
                                // First check to see if the path points to an
                                // existing regular
                                // file.
                                if expanded_file_path.is_file() {
                                    options.create_new(true);
                                } else {
                                    options.create(true);
                                }
                                options.write(true);
                            } else {
                                options.create(true);
                                options.write(true);
                                options.truncate(true);
                            }
                        }
                        ast::IoFileRedirectOperator::Append => {
                            options.create(true);
                            options.append(true);
                        }
                        ast::IoFileRedirectOperator::ReadAndWrite => {
                            options.create(true);
                            options.read(true);
                            options.write(true);
                        }
                        ast::IoFileRedirectOperator::Clobber => {
                            options.create(true);
                            options.write(true);
                            options.truncate(true);
                        }
                        ast::IoFileRedirectOperator::DuplicateOutput => {
                            options.create(true);
                            options.write(true);
                        }
                    }

                    let fd_num = specified_fd_num.unwrap_or(default_fd_if_unspecified);

                    let opened_file = shell
                        .open_file(&options, &expanded_file_path, params)
                        .map_err(|err| {
                            error::Failure::FailedRedirection(
                                expanded_file_path.to_string_lossy().to_string(),
                                err.to_string(),
                            )
                        })?;

                    params.open_files.set_fd(fd_num, opened_file);
                }

                ast::IoFileRedirectTarget::Fd(fd) => {
                    let default_fd_if_unspecified = match kind {
                        ast::IoFileRedirectOperator::DuplicateInput => 0,
                        ast::IoFileRedirectOperator::DuplicateOutput => 1,
                        ast::IoFileRedirectOperator::Read
                        | ast::IoFileRedirectOperator::Write
                        | ast::IoFileRedirectOperator::Append
                        | ast::IoFileRedirectOperator::ReadAndWrite
                        | ast::IoFileRedirectOperator::Clobber => {
                            return error::unimp("unexpected redirect kind");
                        }
                    };

                    let fd_num = specified_fd_num.unwrap_or(default_fd_if_unspecified);

                    if let Some(target_file) = params.try_fd(shell, *fd) {
                        params.open_files.set_fd(fd_num, target_file);
                    } else {
                        return Err(error::Failure::BadFileDescriptor(*fd).into());
                    }
                }

                ast::IoFileRedirectTarget::Duplicate(word) => {
                    let default_fd_if_unspecified = match kind {
                        ast::IoFileRedirectOperator::DuplicateInput => 0,
                        ast::IoFileRedirectOperator::DuplicateOutput => 1,
                        ast::IoFileRedirectOperator::Read
                        | ast::IoFileRedirectOperator::Write
                        | ast::IoFileRedirectOperator::Append
                        | ast::IoFileRedirectOperator::ReadAndWrite
                        | ast::IoFileRedirectOperator::Clobber => {
                            return error::unimp("unexpected redirect kind");
                        }
                    };

                    let fd_num = specified_fd_num.unwrap_or(default_fd_if_unspecified);

                    let mut expanded_fields =
                        expansion::full_expand_and_split_word(shell, params, word).await?;

                    if expanded_fields.len() != 1 {
                        return Err(error::Failure::InvalidRedirection.into());
                    }

                    let mut expanded = expanded_fields.remove(0);

                    let dash = if expanded.ends_with('-') {
                        expanded.pop();
                        true
                    } else {
                        false
                    };

                    if expanded.is_empty() {
                        // Nothing to do
                    } else if expanded.chars().all(|c: char| c.is_ascii_digit()) {
                        #[expect(
                            clippy::map_err_ignore,
                            reason = "`Failure::InvalidRedirection` has no place for a source"
                        )]
                        let source_fd_num = expanded
                            .parse::<ShellFd>()
                            .map_err(|_| error::Failure::InvalidRedirection)?;

                        // Reference the same open file as the source fd (shared
                        // handle; no OS-level duplication).
                        let Some(target_file) = params.try_fd(shell, source_fd_num) else {
                            return Err(error::Failure::BadFileDescriptor(source_fd_num).into());
                        };

                        params.open_files.set_fd(fd_num, target_file);
                    } else if fd_num == 1 && !dash {
                        // Special case for compatibility: redirect stdout and
                        // stderr to the file
                        // given by `expanded`.
                        setup_redirect_output_and_error_to(
                            shell,
                            params,
                            &expanded,
                            WriteMode::Truncate,
                        )?;
                    } else {
                        return Err(error::Failure::InvalidRedirection.into());
                    }

                    if dash {
                        // Close the specified fd. Ignore it if it's not valid.
                        params.open_files.remove_fd(fd_num);
                    }
                }

                ast::IoFileRedirectTarget::ProcessSubstitution(substitution_kind, subshell_cmd) => {
                    match kind {
                        ast::IoFileRedirectOperator::Read
                        | ast::IoFileRedirectOperator::Write
                        | ast::IoFileRedirectOperator::Append
                        | ast::IoFileRedirectOperator::ReadAndWrite
                        | ast::IoFileRedirectOperator::Clobber => {
                            let (substitution_fd, substitution_file) = setup_process_substitution(
                                shell,
                                params,
                                substitution_kind,
                                subshell_cmd,
                            )?;

                            let target_file = substitution_file.clone();
                            params.open_files.set_fd(substitution_fd, substitution_file);

                            let fd_num = specified_fd_num.unwrap_or_else(|| default_fd_for(kind));

                            params.open_files.set_fd(fd_num, target_file);
                        }
                        ast::IoFileRedirectOperator::DuplicateInput
                        | ast::IoFileRedirectOperator::DuplicateOutput => {
                            return error::unimp("invalid process substitution");
                        }
                    }
                }
            }
        }

        ast::IoRedirect::HereDocument(fd_num, io_here) => {
            // If not specified, default to stdin (fd 0).
            let fd_num = fd_num.unwrap_or(0);

            // Expand if required.
            let io_here_doc = if io_here.requires_expansion {
                expansion::basic_expand_heredoc_word(shell, params, &io_here.doc).await?
            } else {
                io_here.doc.flatten()
            };

            let f = setup_open_file_with_contents(io_here_doc.as_str())?;

            params.open_files.set_fd(fd_num, f);
        }

        ast::IoRedirect::HereString(fd_num, word) => {
            // If not specified, default to stdin (fd 0).
            let fd_num = fd_num.unwrap_or(0);

            let mut expanded_word = expansion::basic_expand_word(shell, params, word).await?;
            expanded_word.push('\n');

            let f = setup_open_file_with_contents(expanded_word.as_str())?;

            params.open_files.set_fd(fd_num, f);
        }
    }

    Ok(())
}

/// Sets up redirection of both stdout and stderr to the same file, given by
/// `file_path`.
///
/// # Arguments
///
/// * `shell` - The shell instance.
/// * `params` - The execution parameters to modify.
/// * `file_path` - The path to the file to redirect output and error to.
/// * `mode` - What writing does with the file's contents.
fn setup_redirect_output_and_error_to(
    shell: &Shell<impl extensions::ShellExtensions>,
    params: &mut ExecutionParameters,
    file_path: &str,
    mode: WriteMode,
) -> Result<(), error::Error> {
    let abs_file_path: PathBuf = shell.absolute_path(Path::new(file_path));

    let (truncate, append) = match mode {
        WriteMode::Truncate => (true, false),
        WriteMode::Append => (false, true),
    };
    let mut file_options = File::options();
    file_options
        .create(true)
        .write(true)
        .truncate(truncate)
        .append(append);

    let stdout_file = shell
        .open_file(&file_options, &abs_file_path, params)
        .map_err(|err| {
            error::Failure::FailedRedirection(
                abs_file_path.to_string_lossy().to_string(),
                err.to_string(),
            )
        })?;

    let stderr_file = stdout_file.clone();

    params.open_files.set_fd(OpenFiles::STDOUT_FD, stdout_file);
    params.open_files.set_fd(OpenFiles::STDERR_FD, stderr_file);

    Ok(())
}

const fn default_fd_for(kind: &ast::IoFileRedirectOperator) -> ShellFd {
    match kind {
        ast::IoFileRedirectOperator::Read
        | ast::IoFileRedirectOperator::ReadAndWrite
        | ast::IoFileRedirectOperator::DuplicateInput => 0,
        ast::IoFileRedirectOperator::Write
        | ast::IoFileRedirectOperator::Append
        | ast::IoFileRedirectOperator::Clobber
        | ast::IoFileRedirectOperator::DuplicateOutput => 1,
    }
}

fn setup_open_file_with_contents(contents: &str) -> Result<OpenFile, error::Error> {
    let (reader, mut writer) = sys::pipes::pipe()?;

    let bytes = contents.as_bytes();

    sys::pipes::request_buffer_size(&reader, bytes.len())?;

    writer.write_all(bytes)?;
    drop(writer);

    Ok(reader.into())
}
