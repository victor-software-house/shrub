//! How a parameter expansion reads its parameter.

/// Whether an expansion reads its parameter or, as `${!name}` does, the
/// parameter whose name that parameter holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Indirection {
    /// The expansion reads the parameter itself, as `${name}` does.
    Direct,
    /// The expansion reads the parameter named by the parameter's value.
    Indirect,
}

impl From<bool> for Indirection {
    /// Converts the parser's `indirect` flag of a parameter expression.
    fn from(indirect: bool) -> Self {
        if indirect { Self::Indirect } else { Self::Direct }
    }
}

/// Whether a list of names or keys, such as `${!prefix*}` or `${!name[@]}`,
/// joins into one word or keeps each element a word of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ElementJoin {
    /// The elements join into one word, as `*` asks.
    Concatenate,
    /// Each element stays a word of its own, as `@` asks.
    Separate,
}

impl From<bool> for ElementJoin {
    /// Converts the parser's `concatenate` flag of a list expansion.
    fn from(concatenate: bool) -> Self {
        if concatenate { Self::Concatenate } else { Self::Separate }
    }
}

/// What reading an unset parameter does while `set -u` is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnsetParameter {
    /// Reading it is a fatal error, as `set -u` asks.
    Fatal,
    /// Reading it yields nothing, because the operator supplies a value for
    /// an unset parameter, as `${name-default}` does.
    Permitted,
}

/// What a run of values to expand came from, which decides what an empty value
/// turns into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldSource {
    /// The elements of a list, such as an array or `$@`: an empty element is a
    /// field of its own, which a quoted expansion keeps.
    List,
    /// The value of a scalar: an empty value is empty text, which field
    /// splitting drops.
    Scalar,
}
