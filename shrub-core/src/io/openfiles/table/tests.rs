use super::OpenFiles;
use crate::openfiles::null;

#[test]
fn add_reuses_a_closed_descriptor() {
    let mut files = OpenFiles::new();
    let fd = files
        .add(null().expect("the null device opens"))
        .expect("a descriptor is free");
    assert!(files.remove_fd(fd).is_some(), "the descriptor was open");

    let reused = files
        .add(null().expect("the null device opens"))
        .expect("a descriptor is free");
    assert_eq!(reused, fd);
}
