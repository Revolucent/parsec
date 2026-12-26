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
        $crate::just(|| $value)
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
/// that. But it required so much explicit type evidence that it ended up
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
                        if input == o.input {
                            return ok(input, Vec::new());
                        }
                        outputs.push(o.output);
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

pub fn or<I, O>(lhs: impl Parser<I, O>, rhs: impl Parser<I, O>) -> impl Parser<I, O>
where
    I: Clone,
{
    move |input: I| match lhs.parse(input.clone()) {
        Ok(o) => Ok(o),
        Err(e) if e.committed => Err(e),
        Err(_) => rhs.parse(input),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::string::ascii_digit;

    /// Matches "ab". On "ax" it fails *after* consuming the 'a', which is
    /// what makes it useful for testing backtracking.
    fn ab(input: &str) -> ParseResult<&str, (char, char)> {
        tuple('a', 'b').parse(input)
    }

    /// Like `ab`, but committed once the 'a' has matched.
    fn ab_committed(input: &str) -> ParseResult<&str, (char, char)> {
        tuple('a', 'b'.commit()).parse(input)
    }

    fn committed<O>(reason: error::Reason, start: &str, length: usize) -> ParseResult<&str, O> {
        err(reason, start, length, true, None)
    }

    // Output, ok, err, just, parse

    #[test]
    fn output_map() {
        assert_eq!(Output::new("x", 2).map(|n| n * 2), Output::new("x", 4));
    }

    #[test]
    fn output_filter_map() {
        let output = Output::new("x", 2);
        assert_eq!(
            output.clone().filter_map(|n| Some(n * 2)),
            Some(Output::new("x", 4))
        );
        assert_eq!(output.filter_map(|_| None::<i32>), None);
    }

    #[test]
    fn err_macro_with_message() {
        let actual: ParseResult<&str, ()> = err!(NoMatch, "x", 1, message = "nope");
        assert_eq!(actual, err(NoMatch, "x", 1, false, Some("nope".into())));
    }

    #[test]
    fn just_succeeds_without_consuming() {
        assert_eq!(just(|| 1).parse("abc"), ok("abc", 1));
        assert_eq!(just!(1).parse(""), ok("", 1));
    }

    #[test]
    fn parse_returns_only_the_output() {
        assert_eq!(parse("abc", 'a'), Ok('a'));
        assert_eq!(
            parse("x", 'a'),
            Err(error::Error::new(NoMatch, "x", 1, false, None))
        );
    }

    // end

    #[test]
    fn end_matches_only_at_the_end() {
        assert_eq!(end(""), ok("", ()));
        assert_eq!(end("a"), err!(NoMatch, "a", 0));
    }

    #[test]
    fn end_combinator_rejects_trailing_input() {
        assert_eq!('a'.end().parse("a"), ok("", 'a'));
        assert_eq!('a'.end().parse("ab"), err!(NoMatch, "b", 0));
    }

    // map, filter_map, to_vec, void

    #[test]
    fn map_transforms_the_output() {
        let parser = 'a'.map(|ch| ch.to_ascii_uppercase());
        assert_eq!(parser.parse("ab"), ok("b", 'A'));
        assert_eq!(parser.parse("b"), err!(NoMatch, "b", 1));
    }

    #[test]
    fn filter_map_accepts() {
        let parser = ascii_digit.filter_map(|ch| ch.to_digit(10));
        assert_eq!(parser.parse("7a"), ok("a", 7));
    }

    #[test]
    fn filter_map_rejection_reports_the_original_input() {
        let parser = ascii_digit.filter_map(|ch| ch.to_digit(5));
        assert_eq!(parser.parse("7a"), err!(NoMatch, "7a", 0));
    }

    #[test]
    fn to_vec_wraps_the_output() {
        assert_eq!('a'.to_vec().parse("ab"), ok("b", vec!['a']));
    }

    #[test]
    fn void_discards_the_output() {
        assert_eq!('a'.void().parse("ab"), ok("b", ()));
    }

    #[test]
    fn void_macro_accepts_parsers_of_different_types() {
        let parser = void!('x', ab, ascii_digit);
        assert_eq!(parser.parse("x!"), ok("!", ()));
        assert_eq!(parser.parse("ab!"), ok("!", ()));
        assert_eq!(parser.parse("1!"), ok("!", ()));
    }

    // many, many1

    #[test]
    fn many_collects_matches() {
        assert_eq!('a'.many().parse("aab"), ok("b", vec!['a', 'a']));
    }

    #[test]
    fn many_accepts_zero_matches() {
        assert_eq!('a'.many().parse("b"), ok("b", vec![]));
        assert_eq!('a'.many().parse(""), ok("", vec![]));
    }

    #[test]
    fn many_backtracks_over_a_partial_match() {
        assert_eq!(ab.many().parse("abax"), ok("ax", vec![('a', 'b')]));
    }

    #[test]
    fn many_propagates_a_committed_error() {
        assert_eq!(
            ab_committed.many().parse("abax"),
            committed(NoMatch, "x", 1)
        );
    }

    /// Only checks that this terminates and consumes nothing. How many
    /// outputs to collect is left open.
    #[test]
    fn many_terminates_when_the_parser_does_not_consume() {
        let output = just(|| 1).many().parse("abc").unwrap();
        assert_eq!(output.input, "abc");
    }

    #[test]
    fn many1_requires_one_match() {
        assert_eq!('a'.many1().parse("aab"), ok("b", vec!['a', 'a']));
        assert_eq!('a'.many1().parse("b"), err!(NoMatch, "b", 1));
        assert_eq!('a'.many1().parse(""), err!(EOF, "", 0));
    }

    // many_sep_by, many1_sep_by

    #[test]
    fn many_sep_by_collects_matches() {
        let parser = ascii_digit.many_sep_by(',');
        assert_eq!(parser.parse("1"), ok("", vec!['1']));
        assert_eq!(parser.parse("1,2,3!"), ok("!", vec!['1', '2', '3']));
    }

    #[test]
    fn many_sep_by_accepts_zero_matches() {
        assert_eq!(ascii_digit.many_sep_by(',').parse("a"), ok("a", vec![]));
        assert_eq!(ascii_digit.many_sep_by(',').parse(""), ok("", vec![]));
    }

    #[test]
    fn many_sep_by_leaves_a_trailing_separator() {
        assert_eq!(
            ascii_digit.many_sep_by(',').parse("1,2,"),
            ok(",", vec!['1', '2'])
        );
    }

    #[test]
    fn many_sep_by_backtracks_when_the_first_item_partially_matches() {
        assert_eq!(ab.many_sep_by(',').parse("ax"), ok("ax", vec![]));
    }

    #[test]
    fn many_sep_by_propagates_a_committed_error() {
        let parser = ab_committed.many_sep_by(',');
        assert_eq!(parser.parse("ax"), committed(NoMatch, "x", 1));
        assert_eq!(parser.parse("ab,ax"), committed(NoMatch, "x", 1));
    }

    #[test]
    fn many1_sep_by_requires_one_match() {
        let parser = ascii_digit.many1_sep_by(',');
        assert_eq!(parser.parse("1,2"), ok("", vec!['1', '2']));
        assert_eq!(parser.parse("a"), err!(NoMatch, "a", 1));
    }

    // commit

    #[test]
    fn commit_leaves_success_alone() {
        assert_eq!('a'.commit().parse("ab"), ok("b", 'a'));
    }

    #[test]
    fn commit_marks_the_error() {
        assert_eq!('a'.commit().parse("b"), committed(NoMatch, "b", 1));
    }

    // followed_by, preceded_by, surrounded_by, delimited_by

    #[test]
    fn followed_by_keeps_the_first_output() {
        let parser = 'a'.followed_by(';');
        assert_eq!(parser.parse("a;b"), ok("b", 'a'));
        assert_eq!(parser.parse("ab"), err!(NoMatch, "b", 1));
    }

    #[test]
    fn preceded_by_keeps_the_second_output() {
        let parser = 'a'.preceded_by('$');
        assert_eq!(parser.parse("$ab"), ok("b", 'a'));
        assert_eq!(parser.parse("ab"), err!(NoMatch, "ab", 1));
        assert_eq!(parser.parse("$b"), err!(NoMatch, "b", 1));
    }

    #[test]
    fn surrounded_by_requires_both_sides() {
        let parser = 'a'.surrounded_by('|');
        assert_eq!(parser.parse("|a|b"), ok("b", 'a'));
        assert_eq!(parser.parse("a|"), err!(NoMatch, "a|", 1));
        assert_eq!(parser.parse("|a"), err!(EOF, "", 0));
    }

    #[test]
    fn delimited_by_uncommitted() {
        let parser = 'a'.delimited_by('(', ')', false);
        assert_eq!(parser.parse("(a)b"), ok("b", 'a'));
        assert_eq!(parser.parse("(b)"), err!(NoMatch, "b)", 1));
        assert_eq!(parser.parse("(a"), err!(EOF, "", 0));
    }

    #[test]
    fn delimited_by_commits_only_after_the_opening_delimiter() {
        let parser = 'a'.delimited_by('(', ')', true);
        assert_eq!(parser.parse("(a)b"), ok("b", 'a'));
        assert_eq!(parser.parse("a)"), err!(NoMatch, "a)", 1));
        assert_eq!(parser.parse("(b)"), committed(NoMatch, "b)", 1));
        assert_eq!(parser.parse("(a"), committed(EOF, "", 0));
    }

    // peek, not

    #[test]
    fn peek_does_not_consume() {
        assert_eq!(ab.peek().parse("abc"), ok("abc", ('a', 'b')));
        assert_eq!('a'.peek().parse("b"), err!(NoMatch, "b", 1));
    }

    #[test]
    fn not_inverts_without_consuming() {
        assert_eq!('a'.not().parse("b"), ok("b", ()));
        assert_eq!('a'.not().parse(""), ok("", ()));
        assert_eq!('a'.not().parse("a"), err!(NoMatch, "a", 0));
    }

    #[test]
    fn not_backtracks_over_a_partial_match() {
        assert_eq!(ab.not().parse("ax"), ok("ax", ()));
    }

    #[test]
    fn not_propagates_a_committed_error() {
        assert_eq!(ab_committed.not().parse("ax"), committed(NoMatch, "x", 1));
    }

    // or, cond

    #[test]
    fn or_tries_each_alternative() {
        let parser = or('a', 'b');
        assert_eq!(parser.parse("a!"), ok("!", 'a'));
        assert_eq!(parser.parse("b!"), ok("!", 'b'));
        assert_eq!(parser.parse("c!"), err!(NoMatch, "c!", 1));
    }

    #[test]
    fn or_prefers_the_first_match() {
        let parser = or('a'.map(|_| 1), 'a'.map(|_| 2));
        assert_eq!(parser.parse("a"), ok("", 1));
    }

    #[test]
    fn or_backtracks_over_a_partial_match() {
        let parser = or(ab, tuple('a', 'c'));
        assert_eq!(parser.parse("ac!"), ok("!", ('a', 'c')));
    }

    /// The second alternative must start where the first one started, not
    /// where it failed.
    #[test]
    fn or_does_not_skip_input() {
        let parser = or(ab.void(), 'x'.void());
        assert!(parser.parse("ax").is_err());
    }

    #[test]
    fn or_does_not_backtrack_over_a_committed_error() {
        let parser = or(ab_committed, tuple('a', 'c'));
        assert_eq!(parser.parse("ac"), committed(NoMatch, "c", 1));
    }

    #[test]
    fn or_macro_tries_each_alternative() {
        let parser = or!('a', 'b', 'c');
        assert_eq!(parser.parse("a"), ok("", 'a'));
        assert_eq!(parser.parse("b"), ok("", 'b'));
        assert_eq!(parser.parse("c"), ok("", 'c'));
        assert_eq!(parser.parse("d"), err!(NoMatch, "d", 1));
    }

    #[test]
    fn cond_selects_a_parser() {
        assert_eq!(cond(true, 'a', 'b').parse("a"), ok("", 'a'));
        assert_eq!(cond(false, 'a', 'b').parse("b"), ok("", 'b'));
        assert_eq!(cond(true, 'a', 'b').parse("b"), err!(NoMatch, "b", 1));
    }

    // join, cons, tuple

    #[test]
    fn join_concatenates_in_order() {
        let parser = join('a'.many(), 'b'.many());
        assert_eq!(parser.parse("aabc"), ok("c", vec!['a', 'a', 'b']));
    }

    #[test]
    fn join_macro_concatenates_in_order() {
        let parser = join!('a'.many(), 'b'.many(), 'c'.many());
        assert_eq!(parser.parse("abcd"), ok("d", vec!['a', 'b', 'c']));
    }

    #[test]
    fn cons_prepends() {
        assert_eq!(
            cons('a', 'b'.many()).parse("abb"),
            ok("", vec!['a', 'b', 'b'])
        );
    }

    #[test]
    fn tuple_pairs_the_outputs() {
        assert_eq!(tuple('a', ascii_digit).parse("a1b"), ok("b", ('a', '1')));
        assert_eq!(tuple('a', ascii_digit).parse("ab"), err!(NoMatch, "b", 1));
    }
}
