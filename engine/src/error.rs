//! What a failure tells: the function that failed and what it returned.

use std::{
    cell::Cell,
    fmt,
    panic::{AssertUnwindSafe, catch_unwind},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// The function that failed.
    pub function: String,
    /// Everything it returned.
    pub returned: String,
}

impl Error {
    pub fn new(function: impl Into<String>, returned: impl fmt::Display) -> Self {
        Self { function: function.into(), returned: returned.to_string() }
    }

    /// For `map_err`.
    pub fn of<E: fmt::Display>(function: &'static str) -> impl Fn(E) -> Self {
        move |error| Self::new(function, error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:\n{}", self.function, self.returned)
    }
}

impl std::error::Error for Error {}

thread_local! {
    static IS_CAUGHT: Cell<bool> = const { Cell::new(false) };
}

/// Whether a crash of this thread would only become an error.
pub fn is_caught() -> bool {
    IS_CAUGHT.get()
}

/// Runs what may crash on a damaged file: that is a failure of the file, not of the player. `function` is what failed
/// then.
pub fn catch<T>(function: &str, run: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    let before = IS_CAUGHT.replace(true);
    let result = catch_unwind(AssertUnwindSafe(run));
    IS_CAUGHT.set(before);
    result.unwrap_or_else(|crash| {
        let text = crash.downcast_ref::<String>().map(String::as_str).or(crash.downcast_ref::<&str>().copied());
        Err(Error::new(function, format!("crash: {}", text.unwrap_or("the reason is unknown"))))
    })
}
