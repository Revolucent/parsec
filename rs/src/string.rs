use crate::*;

impl Terminal for &str {
    fn at_end(&self) -> bool {
        self.len() == 0
    }
}

impl<'a> error::Error<&'a str> {
    pub fn error_string(&'a self) -> &'a str {
        &self.start[0..self.length]
    }
}

pub fn test_char<'a>(
    input: &'a str,
    test: impl FnOnce(char) -> bool,
) -> ParseResult<&'a str, char> {
    let mut chars = input.chars();
    if let Some(ch) = chars.next() {
        if test(ch) {
            ok(chars.as_str(), ch)
        } else {
            err!(NoMatch, input, 1)
        }
    } else {
        err!(EOF, input, 0)
    }
}

pub fn satisfy<'a>(test: impl Fn(char) -> bool + Clone) -> impl Parser<&'a str, char> {
    move |input: &'a str| test_char(input, &test)
}

pub fn one_of<'a, S: AsRef<str> + Clone>(s: S) -> impl Parser<&'a str, char> {
    move |input: &'a str| test_char(input, |ch: char| s.as_ref().contains(ch))
}

pub fn char<'a>(model: char, case_insensitive: bool) -> impl Parser<&'a str, char> {
    cond(
        case_insensitive,
        satisfy(move |ch: char| ch.to_ascii_lowercase() == model.to_ascii_lowercase()),
        satisfy(move |ch: char| ch == model),
    )
}

pub fn char_ci<'a>(model: char) -> impl Parser<&'a str, char> {
    satisfy(move |ch: char| ch.to_ascii_lowercase() == model.to_ascii_lowercase())
}

impl<'a> Parser<&'a str, char> for char {
    fn parse(&self, input: &'a str) -> ParseResult<&'a str, char> {
        test_char(input, |ch| ch == *self)
    }
}

pub fn string<'a, S: AsRef<str> + Clone>(
    s: S,
    case_insensitive: bool,
) -> impl Parser<&'a str, &'a str> {
    move |input: &'a str| {
        let s = s.as_ref();
        if s.len() == 0 {
            return ok(input, "");
        }
        if input.len() == 0 {
            return err!(EOF, input, 0);
        }
        let input_chars = input.chars();
        let s_chars = s.chars();
        let mut distance: usize = 0;
        for (i, (ic, sc)) in input_chars.zip(s_chars).enumerate() {
            distance = i;
            if ic == sc {
                continue;
            } else if case_insensitive && ic.to_ascii_lowercase() == sc.to_ascii_lowercase() {
                continue;
            }
            return err!(NoMatch, &input[distance..], 1);
        }
        distance += 1;
        let remainder = &input[distance..];
        if input.len() < s.len() {
            err!(EOF, remainder, 0)
        } else {
            ok(remainder, &input[..distance])
        }
    }
}

pub trait StrOutParser<'a, I>: Parser<I, &'a str> {
    fn to_string(self) -> impl Parser<I, String> {
        self.map(|s| s.to_string())
    }
}

impl<'a, I, P> StrOutParser<'a, I> for P where P: Parser<I, &'a str> {}

pub trait CharVecOutParser<I>: Parser<I, Vec<char>> {
    fn to_string(self) -> impl Parser<I, String> {
        self.map(|vec| vec.into_iter().collect())
    }
}

impl<I, P> CharVecOutParser<I> for P where P: Parser<I, Vec<char>> {}

pub trait StrParser<'a, O>: Parser<&'a str, O> {
    fn braced(self, committed: bool) -> impl Parser<&'a str, O> {
        self.delimited_by('{', '}', committed)
    }

    fn bracketed(self, committed: bool) -> impl Parser<&'a str, O> {
        self.delimited_by('[', ']', committed)
    }

    fn whitespaced(self, required: bool) -> impl Parser<&'a str, O> {
        self.surrounded_by(cond(required, whitespace.many1(), whitespace.many()))
    }
}

impl<'a, O, P> StrParser<'a, O> for P where P: Parser<&'a str, O> {}

#[macro_export]
macro_rules! def_char {
    ($name:ident, $method:ident) => {
        pub fn $name<'a>(input: &'a str) -> $crate::ParseResult<&'a str, char> {
            $crate::string::test_char(input, |ch| ch.$method())
        }
    };
}

def_char!(whitespace, is_whitespace);
def_char!(ascii_digit, is_ascii_digit);

#[cfg(test)]
mod tests {
    use super::*;

    // Characters

    #[test]
    fn char_literal_matches() {
        assert_eq!('a'.parse("abc"), ok("bc", 'a'));
    }

    #[test]
    fn char_literal_mismatch() {
        assert_eq!('a'.parse("xyz"), err!(NoMatch, "xyz", 1));
    }

    #[test]
    fn char_literal_at_eof() {
        assert_eq!('a'.parse(""), err!(EOF, "", 0));
    }

    #[test]
    fn satisfy_applies_the_predicate() {
        let parser = satisfy(|ch| ch.is_ascii_uppercase());
        assert_eq!(parser.parse("Ab"), ok("b", 'A'));
        assert_eq!(parser.parse("ab"), err!(NoMatch, "ab", 1));
    }

    #[test]
    fn one_of_matches_any_listed_char() {
        let parser = one_of("+-");
        assert_eq!(parser.parse("+1"), ok("1", '+'));
        assert_eq!(parser.parse("-1"), ok("1", '-'));
        assert_eq!(parser.parse("*1"), err!(NoMatch, "*1", 1));
    }

    #[test]
    fn char_case_sensitive() {
        let parser = char('a', false);
        assert_eq!(parser.parse("a"), ok("", 'a'));
        assert_eq!(parser.parse("A"), err!(NoMatch, "A", 1));
    }

    #[test]
    fn char_case_insensitive_returns_the_input_char() {
        assert_eq!(char('a', true).parse("A"), ok("", 'A'));
        assert_eq!(char('A', true).parse("a"), ok("", 'a'));
        assert_eq!(char_ci('a').parse("A"), ok("", 'A'));
        assert_eq!(char_ci('a').parse("b"), err!(NoMatch, "b", 1));
    }

    #[test]
    fn whitespace_and_digit() {
        assert_eq!(whitespace.parse("\t1"), ok("1", '\t'));
        assert_eq!(whitespace.parse("1"), err!(NoMatch, "1", 1));
        assert_eq!(ascii_digit.parse("1a"), ok("a", '1'));
        assert_eq!(ascii_digit.parse("a"), err!(NoMatch, "a", 1));
    }

    // string

    #[test]
    fn string_returns_the_matched_text() {
        assert_eq!(string("null", false).parse("null"), ok("", "null"));
    }

    #[test]
    fn string_leaves_the_remainder() {
        assert_eq!(string("foo", false).parse("foobar"), ok("bar", "foo"));
    }

    #[test]
    fn string_case_insensitive_returns_the_input_text() {
        assert_eq!(string("null", true).parse("NuLl!"), ok("!", "NuLl"));
    }

    #[test]
    fn string_case_sensitive_rejects_other_case() {
        assert_eq!(string("null", false).parse("nUll"), err!(NoMatch, "Ull", 1));
    }

    #[test]
    fn string_mismatch_points_at_the_offending_char() {
        assert_eq!(string("foo", false).parse("xoo"), err!(NoMatch, "xoo", 1));
        assert_eq!(string("foo", false).parse("fox"), err!(NoMatch, "x", 1));
    }

    #[test]
    fn string_mismatch_wins_over_eof() {
        assert_eq!(string("foo", false).parse("fx"), err!(NoMatch, "x", 1));
    }

    #[test]
    fn string_truncated_input_is_eof() {
        assert_eq!(string("foo", false).parse("fo"), err!(EOF, "", 0));
    }

    #[test]
    fn string_empty_input_is_eof() {
        assert_eq!(string("foo", false).parse(""), err!(EOF, "", 0));
    }

    #[test]
    fn string_empty_model_matches_without_consuming() {
        assert_eq!(string("", false).parse("foo"), ok("foo", ""));
    }

    #[test]
    fn error_string_is_the_offending_text() {
        let error = string("foo", false).parse("fox").unwrap_err();
        assert_eq!(error.error_string(), "x");
    }

    // Conversions

    #[test]
    fn str_output_to_string() {
        fn first_two(input: &str) -> ParseResult<&str, &str> {
            ok(&input[2..], &input[..2])
        }
        assert_eq!(first_two.to_string().parse("abc"), ok("c", "ab".into()));
    }

    #[test]
    fn char_vec_output_to_string() {
        let parser = ascii_digit.many1().to_string();
        assert_eq!(parser.parse("123a"), ok("a", "123".into()));
    }

    // Delimiters and whitespace

    #[test]
    fn braced_and_bracketed() {
        assert_eq!('a'.braced(false).parse("{a}!"), ok("!", 'a'));
        assert_eq!('a'.bracketed(false).parse("[a]!"), ok("!", 'a'));
        assert_eq!('a'.braced(false).parse("[a]"), err!(NoMatch, "[a]", 1));
        assert_eq!('a'.bracketed(false).parse("{a}"), err!(NoMatch, "{a}", 1));
    }

    #[test]
    fn whitespaced_optional() {
        let parser = 'a'.whitespaced(false);
        assert_eq!(parser.parse(" \t\na  b"), ok("b", 'a'));
        assert_eq!(parser.parse("ab"), ok("b", 'a'));
    }

    #[test]
    fn whitespaced_required() {
        let parser = 'a'.whitespaced(true);
        assert_eq!(parser.parse(" a b"), ok("b", 'a'));
        assert_eq!(parser.parse("a "), err!(NoMatch, "a ", 1));
        assert_eq!(parser.parse(" ab"), err!(NoMatch, "b", 1));
    }

    // Unicode is currently a non-goal. Skip these with
    // `cargo test -- --skip unicode`.
    mod unicode {
        use super::*;

        #[test]
        fn char_consumes_a_whole_multibyte_char() {
            assert_eq!('é'.parse("éa"), ok("a", 'é'));
        }

        #[test]
        fn string_matches_multibyte_text() {
            assert_eq!(string("né", false).parse("né!"), ok("!", "né"));
        }

        #[test]
        fn string_mismatch_after_a_multibyte_char() {
            assert_eq!(string("éa", false).parse("éb"), err!(NoMatch, "b", 1));
        }

        #[test]
        fn error_string_with_a_multibyte_char() {
            let error = 'a'.parse("é").unwrap_err();
            assert_eq!(error.error_string(), "é");
        }
    }
}
