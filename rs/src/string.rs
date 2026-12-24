use crate::*;

fn test_char<'a>(input: &'a str, test: impl FnOnce(char) -> bool) -> ParseResult<&'a str, char> {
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
