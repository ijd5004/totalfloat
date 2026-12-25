//! Work done on another thread so an answer comes sooner: two independent
//! parts of it at once, and large values dropped after it has gone.

/// `aside()` on a thread of its own while `here()` runs on this one, or
/// after it when no thread can be had. The two must not depend on each
/// other, so the answer is the same either way.
pub fn beside<A: Send, H>(aside: impl Fn() -> A + Sync, here: impl FnOnce() -> H) -> (A, H) {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().spawn_scoped(scope, &aside);
        let here = here();
        let aside = match thread {
            Ok(thread) => thread
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            // No thread to be had: it runs here instead.
            Err(_) => aside(),
        };
        (aside, here)
    })
}

/// Drops `value` on a thread of its own, so freeing a large schedule or file
/// doesn't hold up an answer. Without a thread, it's dropped here.
pub fn drop_later<T: Send + 'static>(value: T) {
    // The thread is left to finish on its own. One that can't start drops
    // its closure, and so the value, here.
    let _ = std::thread::Builder::new().spawn(move || drop(value));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_parts_run_and_keep_their_answers() {
        let (aside, here) = beside(|| 2 + 2, || "here");
        assert_eq!((aside, here), (4, "here"));
    }

    #[test]
    fn the_part_aside_runs_on_another_thread() {
        let this = std::thread::current().id();
        let (aside, here) = beside(
            || std::thread::current().id(),
            || std::thread::current().id(),
        );
        assert_eq!(here, this);
        assert_ne!(aside, this);
    }

    #[test]
    fn a_value_dropped_later_is_dropped() {
        struct Noisy(std::sync::mpsc::Sender<()>);
        impl Drop for Noisy {
            fn drop(&mut self) {
                let _ = self.0.send(());
            }
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        drop_later(Noisy(sender));
        receiver
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
    }
}
