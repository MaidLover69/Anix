//! Downloads › Pause all: the flag the queue reads before it starts another download.

use anix_lib::downloads;

#[test]
fn pausing_the_queue_is_remembered_until_it_is_resumed() {
    downloads::set_queue_paused(true);
    assert!(downloads::queue_paused());
    downloads::set_queue_paused(false);
    assert!(!downloads::queue_paused());
}
