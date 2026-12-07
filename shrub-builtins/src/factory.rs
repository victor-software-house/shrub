use std::collections::HashMap;

use shrub_core::builtins;

#[cfg_attr(
    not(test),
    expect(
        clippy::wildcard_imports,
        reason = "the builtin modules are gated by features, so they cannot be named explicitly"
    )
)]
use super::*;

/// Identifies well-known sets of builtins.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BuiltinSet {
    /// Identifies builtins appropriate for POSIX `sh` compatibility.
    ShMode,
    /// Identifies builtins appropriate for a more full-featured
    /// `bash`-compatible shell.
    BashMode,
}

/// Returns the default set of built-in commands.
///
/// # Arguments
///
/// * `set` - The set of built-ins to return.
#[expect(clippy::too_many_lines, reason = "one registration per builtin")]
#[must_use]
pub fn default_builtins<SE: shrub_core::ShellExtensions>(
    set: BuiltinSet,
) -> HashMap<String, builtins::Registration<SE>> {
    let mut m = HashMap::<String, builtins::Registration<SE>>::new();

    //
    // POSIX special builtins
    //
    // N.B. There seems to be some inconsistency as to whether 'times'
    // should be a special built-in.
    //

    #[cfg(feature = "builtin.break")]
    m.insert(
        "break".into(),
        builtins::builtin::<break_::BreakCommand, SE>().special(),
    );
    #[cfg(feature = "builtin.colon")]
    m.insert(
        ":".into(),
        builtins::simple_builtin::<colon::ColonCommand, SE>().special(),
    );
    #[cfg(feature = "builtin.continue")]
    m.insert(
        "continue".into(),
        builtins::builtin::<continue_::ContinueCommand, SE>().special(),
    );
    #[cfg(feature = "builtin.dot")]
    m.insert(
        ".".into(),
        builtins::builtin::<dot::DotCommand, SE>().special(),
    );
    #[cfg(feature = "builtin.eval")]
    m.insert(
        "eval".into(),
        builtins::builtin::<eval::EvalCommand, SE>().special(),
    );
    #[cfg(all(feature = "builtin.exec", unix))]
    m.insert(
        "exec".into(),
        builtins::builtin::<exec::ExecCommand, SE>().special(),
    );
    #[cfg(feature = "builtin.exit")]
    m.insert(
        "exit".into(),
        builtins::builtin::<exit::ExitCommand, SE>().special(),
    );
    #[cfg(feature = "builtin.export")]
    m.insert(
        "export".into(),
        builtins::decl_builtin::<export::ExportCommand, SE>().special(),
    );
    #[cfg(feature = "builtin.return")]
    m.insert(
        "return".into(),
        builtins::builtin::<return_::ReturnCommand, SE>().special(),
    );
    #[cfg(feature = "builtin.set")]
    m.insert(
        "set".into(),
        builtins::builtin::<set::SetCommand, SE>().special(),
    );
    #[cfg(feature = "builtin.shift")]
    m.insert(
        "shift".into(),
        builtins::builtin::<shift::ShiftCommand, SE>().special(),
    );
    #[cfg(feature = "builtin.trap")]
    m.insert(
        "trap".into(),
        builtins::builtin::<trap::TrapCommand, SE>().special(),
    );
    #[cfg(feature = "builtin.unset")]
    m.insert(
        "unset".into(),
        builtins::builtin::<unset::UnsetCommand, SE>().special(),
    );

    #[cfg(feature = "builtin.declare")]
    m.insert(
        "readonly".into(),
        builtins::decl_builtin::<declare::DeclareCommand, SE>().special(),
    );
    #[cfg(feature = "builtin.times")]
    m.insert(
        "times".into(),
        builtins::builtin::<times::TimesCommand, SE>().special(),
    );

    //
    // Non-special builtins
    //

    #[cfg(feature = "builtin.alias")]
    m.insert(
        "alias".into(),
        builtins::builtin::<alias::AliasCommand, SE>(),
    ); // TODO(alias): should be exec_declaration_builtin
    #[cfg(feature = "builtin.bg")]
    m.insert("bg".into(), builtins::builtin::<bg::BgCommand, SE>());
    #[cfg(feature = "builtin.cd")]
    m.insert("cd".into(), builtins::builtin::<cd::CdCommand, SE>());
    #[cfg(feature = "builtin.command")]
    m.insert(
        "command".into(),
        builtins::builtin::<command::CommandCommand, SE>(),
    );
    #[cfg(feature = "builtin.false")]
    m.insert(
        "false".into(),
        builtins::simple_builtin::<false_::FalseCommand, SE>(),
    );
    #[cfg(feature = "builtin.fg")]
    m.insert("fg".into(), builtins::builtin::<fg::FgCommand, SE>());
    #[cfg(feature = "builtin.getopts")]
    m.insert(
        "getopts".into(),
        builtins::builtin::<getopts::GetOptsCommand, SE>(),
    );
    #[cfg(feature = "builtin.hash")]
    m.insert("hash".into(), builtins::builtin::<hash::HashCommand, SE>());
    #[cfg(feature = "builtin.help")]
    m.insert("help".into(), builtins::builtin::<help::HelpCommand, SE>());
    #[cfg(feature = "builtin.jobs")]
    m.insert("jobs".into(), builtins::builtin::<jobs::JobsCommand, SE>());
    #[cfg(all(feature = "builtin.kill", unix))]
    m.insert("kill".into(), builtins::builtin::<kill::KillCommand, SE>());
    #[cfg(feature = "builtin.declare")]
    m.insert(
        "local".into(),
        builtins::decl_builtin::<declare::DeclareCommand, SE>(),
    );
    #[cfg(feature = "builtin.pwd")]
    m.insert("pwd".into(), builtins::builtin::<pwd::PwdCommand, SE>());
    #[cfg(feature = "builtin.read")]
    m.insert("read".into(), builtins::builtin::<read::ReadCommand, SE>());
    #[cfg(feature = "builtin.true")]
    m.insert(
        "true".into(),
        builtins::simple_builtin::<true_::TrueCommand, SE>(),
    );
    #[cfg(feature = "builtin.type")]
    m.insert("type".into(), builtins::builtin::<type_::TypeCommand, SE>());
    #[cfg(all(feature = "builtin.ulimit", unix))]
    m.insert(
        "ulimit".into(),
        builtins::builtin::<ulimit::ULimitCommand, SE>(),
    );
    #[cfg(all(feature = "builtin.umask", unix))]
    m.insert(
        "umask".into(),
        builtins::builtin::<umask::UmaskCommand, SE>(),
    );
    #[cfg(feature = "builtin.unalias")]
    m.insert(
        "unalias".into(),
        builtins::builtin::<unalias::UnaliasCommand, SE>(),
    );
    #[cfg(feature = "builtin.wait")]
    m.insert("wait".into(), builtins::builtin::<wait::WaitCommand, SE>());

    #[cfg(feature = "builtin.fc")]
    m.insert("fc".into(), builtins::builtin::<fc::FcCommand, SE>());

    if matches!(set, BuiltinSet::BashMode) {
        #[cfg(feature = "builtin.builtin")]
        m.insert(
            "builtin".into(),
            builtins::raw_arg_builtin::<builtin_::BuiltinCommand, SE>(),
        );
        #[cfg(feature = "builtin.declare")]
        m.insert(
            "declare".into(),
            builtins::decl_builtin::<declare::DeclareCommand, SE>(),
        );
        #[cfg(feature = "builtin.echo")]
        m.insert("echo".into(), builtins::builtin::<echo::EchoCommand, SE>());
        #[cfg(feature = "builtin.enable")]
        m.insert(
            "enable".into(),
            builtins::builtin::<enable::EnableCommand, SE>(),
        );
        #[cfg(feature = "builtin.let")]
        m.insert("let".into(), builtins::builtin::<let_::LetCommand, SE>());
        #[cfg(feature = "builtin.mapfile")]
        m.insert(
            "mapfile".into(),
            builtins::builtin::<mapfile::MapFileCommand, SE>(),
        );
        #[cfg(feature = "builtin.mapfile")]
        m.insert(
            "readarray".into(),
            builtins::builtin::<mapfile::MapFileCommand, SE>(),
        );
        #[cfg(all(feature = "builtin.printf", any(unix, windows)))]
        m.insert(
            "printf".into(),
            builtins::builtin::<printf::PrintfCommand, SE>(),
        );
        #[cfg(feature = "builtin.shopt")]
        m.insert(
            "shopt".into(),
            builtins::builtin::<shopt::ShoptCommand, SE>(),
        );
        #[cfg(feature = "builtin.dot")]
        m.insert(
            "source".into(),
            builtins::builtin::<dot::DotCommand, SE>().special(),
        );
        #[cfg(all(feature = "builtin.suspend", unix))]
        m.insert(
            "suspend".into(),
            builtins::builtin::<suspend::SuspendCommand, SE>(),
        );
        #[cfg(feature = "builtin.test")]
        m.insert("test".into(), builtins::builtin::<test::TestCommand, SE>());
        #[cfg(feature = "builtin.test")]
        m.insert("[".into(), builtins::builtin::<test::TestCommand, SE>());
        #[cfg(feature = "builtin.declare")]
        m.insert(
            "typeset".into(),
            builtins::decl_builtin::<declare::DeclareCommand, SE>(),
        );

        // Completion builtins
        #[cfg(feature = "builtin.complete")]
        m.insert(
            "complete".into(),
            builtins::builtin::<complete::CompleteCommand, SE>(),
        );
        #[cfg(feature = "builtin.compgen")]
        m.insert(
            "compgen".into(),
            builtins::builtin::<complete::CompGenCommand, SE>(),
        );
        #[cfg(feature = "builtin.compopt")]
        m.insert(
            "compopt".into(),
            builtins::builtin::<complete::CompOptCommand, SE>(),
        );

        // Dir stack builtins
        #[cfg(feature = "builtin.dirs")]
        m.insert("dirs".into(), builtins::builtin::<dirs::DirsCommand, SE>());
        #[cfg(feature = "builtin.popd")]
        m.insert("popd".into(), builtins::builtin::<popd::PopdCommand, SE>());
        #[cfg(feature = "builtin.pushd")]
        m.insert(
            "pushd".into(),
            builtins::builtin::<pushd::PushdCommand, SE>(),
        );

        // Input configuration builtins
        #[cfg(feature = "builtin.bind")]
        m.insert("bind".into(), builtins::builtin::<bind::BindCommand, SE>());

        // History
        #[cfg(feature = "builtin.history")]
        m.insert(
            "history".into(),
            builtins::builtin::<history::HistoryCommand, SE>(),
        );

        #[cfg(feature = "builtin.caller")]
        m.insert(
            "caller".into(),
            builtins::builtin::<caller::CallerCommand, SE>(),
        );

        // TODO(disown): implement disown builtin
        m.insert(
            "disown".into(),
            builtins::builtin::<unimp::UnimplementedCommand, SE>(),
        );

        // TODO(logout): implement logout builtin
        m.insert(
            "logout".into(),
            builtins::builtin::<unimp::UnimplementedCommand, SE>(),
        );
    }

    m
}
