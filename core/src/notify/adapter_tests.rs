//! What handing a notification to another program leaves behind: nothing.

use std::{
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use super::start_and_reap;

#[test]
fn a_program_that_has_ended_leaves_the_process_table() {
    // Given / When: a program that ends at once.
    let id = start_and_reap("true", &[]).expect("start a program");

    // Then: an ended child nobody waited for would stay listed for as long as
    // this process runs.
    let entry = PathBuf::from(format!("/proc/{id}"));
    let deadline = Instant::now() + Duration::from_secs(10);
    while entry.exists() {
        assert!(Instant::now() < deadline, "process {id} is still listed");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_program_that_is_missing_is_reported() {
    // Given / When
    let refused = start_and_reap("allesbuien-names-no-program", &[]);

    // Then
    assert_eq!(
        refused.expect_err("nothing to start").kind(),
        std::io::ErrorKind::NotFound
    );
}
