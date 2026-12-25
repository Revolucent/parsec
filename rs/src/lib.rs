pub mod json;
pub mod slice;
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

pub fn just<I, O>(f: impl Fn() -> O + Clone) -> impl Parser<I, O> {
    move |input: I| ok(input, f())
}

#[macro_export]
macro_rules! just {
    ($value:expr) => {
        just(|| $value)
    };
}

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

pub trait Terminal {
    fn at_end(&self) -> bool;
}

pub fn end<I: Terminal>(input: I) -> ParseResult<I, ()> {
    if input.at_end() {
        ok(input, ())
    } else {
        err!(NoMatch, input, 0)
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

    fn many(self) -> impl Parser<I, Vec<O>>
    where
        I: Clone + PartialEq,
    {
        move |mut input: I| {
            let mut outputs = Vec::new();
            loop {
                match self.parse(input.clone()) {
                    Ok(o) => {
                        outputs.push(o.output);
                        if input == o.input {
                            break;
                        }
                        input = o.input;
                    }
                    Err(e) if e.committed => return Err(e),
                    _ => break,
                }
            }
            ok(input, outputs)
        }
    }

    fn many_sep_by<S>(self, sep: impl Parser<I, S>) -> impl Parser<I, Vec<O>>
    where
        I: Clone + PartialEq,
    {
        or(self.many1_sep_by(sep), just(Vec::new))
    }

    fn many1(self) -> impl Parser<I, Vec<O>>
    where
        I: Clone + PartialEq,
    {
        cons(self.clone(), self.many())
    }

    fn many1_sep_by<S>(self, sep: impl Parser<I, S>) -> impl Parser<I, Vec<O>>
    where
        I: Clone + PartialEq,
    {
        cons(self.clone(), self.preceded_by(sep).many())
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

    fn surrounded_by<S>(self, surrounder: impl Parser<I, S>) -> impl Parser<I, O> {
        self.preceded_by(surrounder.clone()).followed_by(surrounder)
    }

    fn delimited_by<P, F>(
        self,
        precedent: impl Parser<I, P>,
        follower: impl Parser<I, F>,
        committed: bool,
    ) -> impl Parser<I, O> {
        let parser = self.followed_by(follower);
        cond(committed, parser.clone().commit(), parser).preceded_by(precedent)
    }

    fn end(self) -> impl Parser<I, O>
    where
        I: Terminal,
    {
        self.followed_by(end)
    }

    fn void(self) -> impl Parser<I, ()> {
        self.map(|_| ())
    }

    fn peek(self) -> impl Parser<I, O>
    where
        I: Clone,
    {
        move |input: I| {
            let output = self.parse(input.clone())?;
            ok(input, output.output)
        }
    }

    fn not(self) -> impl Parser<I, ()>
    where
        I: Clone,
    {
        move |input: I| match self.parse(input.clone()) {
            Ok(_) => err!(NoMatch, input, 0),
            Err(e) if e.committed => Err(e),
            _ => ok(input, ()),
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

pub fn join<I, O>(
    lhs: impl Parser<I, Vec<O>>,
    rhs: impl Parser<I, Vec<O>>,
) -> impl Parser<I, Vec<O>> {
    move |input: I| {
        let mut lhs_output = lhs.parse(input)?;
        let mut rhs_output = rhs.parse(lhs_output.input)?;
        lhs_output.output.append(&mut rhs_output.output);
        ok(rhs_output.input, lhs_output.output)
    }
}

#[macro_export]
macro_rules! join {
    ($parser:expr) => { $parser };
    ($parser:expr, $($rest:expr),+) => {
        $crate::join($parser, $crate::join!($($rest),+))
    };
}

pub fn cons<I, O>(lhs: impl Parser<I, O>, rhs: impl Parser<I, Vec<O>>) -> impl Parser<I, Vec<O>> {
    join(lhs.to_vec(), rhs)
}

#[macro_export]
macro_rules! void {
    ($parser:expr) => { $parser.void() };
    ($parser:expr, $($rest:expr),+) => {
        $crate::or($parser.void(), $crate::void!($($rest),+))
    }
}

pub fn tuple<I, O1, O2>(
    parser1: impl Parser<I, O1>,
    parser2: impl Parser<I, O2>,
) -> impl Parser<I, (O1, O2)> {
    move |input: I| {
        let output1 = parser1.parse(input)?;
        let output2 = parser2.parse(output1.input)?;
        ok(output2.input, (output1.output, output2.output))
    }
}

pub fn parse<I, O>(input: I, parser: impl Parser<I, O>) -> Result<O, error::Error<I>> {
    Ok(parser.parse(input)?.output)
}
