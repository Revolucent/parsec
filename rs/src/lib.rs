pub mod string;

pub mod error {
    #[derive(PartialEq, Eq, PartialOrd, Ord, Debug, Clone, Copy)]
    pub enum Reason {
        EOF,
        NoMatch,
    }

    #[derive(PartialEq, Eq, Debug, Clone)]
    pub struct Error<I> {
        pub reason: Reason,
        pub start: I,
        pub length: usize,
        pub committed: bool,
        pub message: Option<String>,
    }

    impl<I> Error<I> {
        pub fn new(
            reason: Reason,
            start: I,
            length: usize,
            committed: bool,
            message: Option<String>,
        ) -> Error<I> {
            Error {
                reason,
                start,
                length,
                committed,
                message,
            }
        }
    }
}

pub use error::Reason::*;

#[derive(PartialEq, Eq, Debug, Clone)]
pub struct Output<I, O> {
    pub input: I,
    pub output: O,
}

impl<I, O> Output<I, O> {
    pub fn new(input: I, output: O) -> Output<I, O> {
        Output { input, output }
    }

    pub fn filter_map<N>(self, f: impl FnOnce(O) -> Option<N>) -> Option<Output<I, N>> {
        Some(Output::new(self.input, f(self.output)?))
    }

    pub fn map<N>(self, f: impl FnOnce(O) -> N) -> Output<I, N> {
        Output::new(self.input, f(self.output))
    }
}

pub type ParseResult<I, O> = Result<Output<I, O>, error::Error<I>>;

pub fn ok<I, O>(input: I, output: O) -> ParseResult<I, O> {
    Ok(Output::new(input, output))
}

pub fn err<I, O>(
    reason: error::Reason,
    start: I,
    length: usize,
    committed: bool,
    message: Option<String>,
) -> ParseResult<I, O> {
    Err(error::Error::new(reason, start, length, committed, message))
}

#[macro_export]
macro_rules! err {
    ($reason:expr, $start:expr, $length:expr) => {
        $crate::err($reason, $start, $length, false, None)
    };
    ($reason:expr, $start:expr, $length:expr, message = $message:expr) => {
        $crate::err($reason, $start, $length, false, Some($message.to_string()))
    };
}

/// The `Clone` conformance is intentional. Implementers of this trait
/// are very cheap to clone. They are almost all functions. Without `Clone`,
/// the ergonomics of this crate are poor and it violates one of the design
/// goals: to prioritize ergonomics over performance.
///
/// Similarly, it may appear that the `O` type parameter would be better
/// as an associated type. This can be done and an early attempt did exactly
/// that. But it reqquired so much explicit type evidence that it ended up
/// being more verbose than just specifying the parameter.
///
/// The downside of my approach is that a single type could implement this
/// trait more than once, causing potentially odd results. Well, don't do
/// that.
pub trait Parser<I, O>: Clone {
    fn parse(&self, input: I) -> ParseResult<I, O>;
}

impl<I, O, F: Clone> Parser<I, O> for F
where
    F: Fn(I) -> ParseResult<I, O>,
{
    fn parse(&self, input: I) -> ParseResult<I, O> {
        self(input)
    }
}

pub trait ExtParser<I, O>: Parser<I, O> {
    fn filter_map<N>(self, f: impl Fn(O) -> Option<N> + Clone) -> impl Parser<I, N>
    where
        I: Clone,
    {
        move |input: I| {
            let output = self.parse(input.clone())?;
            match f(output.output) {
                Some(n) => ok(output.input, n),
                _ => err!(NoMatch, input, 0),
            }
        }
    }

    fn map<N>(self, f: impl Fn(O) -> N + Clone) -> impl Parser<I, N> {
        move |input: I| Ok(self.parse(input)?.map(&f))
    }

    fn to_vec(self) -> impl Parser<I, Vec<O>> {
        self.map(move |o| vec![o])
    }

    fn commit(self) -> impl Parser<I, O> {
        move |input: I| match self.parse(input) {
            Ok(o) => Ok(o),
            Err(mut e) => {
                e.committed = true;
                Err(e)
            }
        }
    }

    fn followed_by<F>(self, follower: impl Parser<I, F>) -> impl Parser<I, O> {
        move |input: I| {
            let output = self.parse(input)?;
            let following_output = follower.parse(output.input)?;
            ok(following_output.input, output.output)
        }
    }

    fn preceded_by<P>(self, precedent: impl Parser<I, P>) -> impl Parser<I, O> {
        move |input: I| {
            let preceding_output = precedent.parse(input)?;
            self.parse(preceding_output.input)
        }
    }
}

impl<I, O, P> ExtParser<I, O> for P where P: Parser<I, O> {}

pub fn or<I, O>(lhs: impl Parser<I, O>, rhs: impl Parser<I, O>) -> impl Parser<I, O> {
    move |input: I| match lhs.parse(input) {
        Ok(o) => Ok(o),
        Err(e) if e.committed => Err(e),
        Err(e) => rhs.parse(e.start),
    }
}

#[macro_export]
macro_rules! or {
    ($parser:expr) => { $parser };
    ($parser:expr, $($rest:expr),+) => { $crate::or($parser, $crate::or!($($rest),+)) }
}

pub fn cond<I, O>(
    condition: bool,
    lhs: impl Parser<I, O>,
    rhs: impl Parser<I, O>,
) -> impl Parser<I, O> {
    move |input: I| {
        if condition {
            lhs.parse(input)
        } else {
            rhs.parse(input)
        }
    }
}
