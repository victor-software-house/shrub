//! How an assignment combines its value with a variable's value.

/// How an assignment combines its value with the variable's present value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignmentMode {
    /// The value replaces the present one, as `name=value` does.
    Replace,
    /// The value is added to the present one, as `name+=value` does.
    Append,
}
