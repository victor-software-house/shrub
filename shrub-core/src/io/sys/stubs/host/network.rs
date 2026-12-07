use std::ffi::OsString;
use std::io;

#[expect(
    clippy::unnecessary_wraps,
    reason = "matches the signature of the unix implementation"
)]
pub(crate) fn get_hostname() -> io::Result<OsString> {
    Ok("".into())
}
