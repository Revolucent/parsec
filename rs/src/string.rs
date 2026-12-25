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
            ok(remainder, "bob")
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

    #[test]
    fn test_string() {
        let parser = string("bob", false);
        let ret = parser.parse("bob");
        assert_eq!(ret, ok("", "bob"))
    }

    #[test]
    fn test_string_nomatch() {
        let parser = string("bob", false).whitespaced(false).end();
        let ret = parser.parse("  ack  ");
        assert_eq!(ret.expect_err("Expected an error").error_string(), "a");
    }
}
