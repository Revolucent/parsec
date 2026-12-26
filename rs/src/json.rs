use crate::string::*;
use crate::*;
use std::collections::HashMap;

#[derive(PartialEq, Eq, Debug, Clone)]
pub enum JSON {
    String(String),
    Number(String),
    Bool(bool),
    Array(Vec<JSON>),
    Object(HashMap<String, JSON>),
    Null,
}

// This is *very* crude right now but will be fixed later.
fn unquoted<'a>(input: &'a str) -> ParseResult<&'a str, &'a str> {
    let mut chars = input.chars();
    let mut next = chars.as_str();
    while let Some(ch) = chars.next() {
        if ch == '\"' {
            break;
        }
        next = chars.as_str();
    }
    if next.len() == 0 {
        return err!(EOF, next, 0);
    }
    let offset = unsafe { next.as_ptr().offset_from_unsigned(input.as_ptr()) };
    ok(next, &input[..offset])
}

fn quoted<'a>(input: &'a str) -> ParseResult<&'a str, String> {
    unquoted
        .followed_by('\"')
        .commit()
        .preceded_by('\"')
        .to_string()
        .parse(input)
}

fn jstring<'a>(input: &'a str) -> ParseResult<&'a str, JSON> {
    quoted.map(JSON::String).parse(input)
}

fn jnumber<'a>(input: &'a str) -> ParseResult<&'a str, JSON> {
    ascii_digit
        .many1()
        .to_string()
        .map(JSON::Number)
        .parse(input)
}

fn jnull<'a>(input: &'a str) -> ParseResult<&'a str, JSON> {
    string("null", false).map(|_| JSON::Null).parse(input)
}

fn jtrue<'a>(input: &'a str) -> ParseResult<&'a str, JSON> {
    string("true", false).map(|_| JSON::Bool(true)).parse(input)
}

fn jfalse<'a>(input: &'a str) -> ParseResult<&'a str, JSON> {
    string("false", false)
        .map(|_| JSON::Bool(false))
        .parse(input)
}

fn jbool<'a>(input: &'a str) -> ParseResult<&'a str, JSON> {
    or(jtrue, jfalse).parse(input)
}

fn jarray<'a>(input: &'a str) -> ParseResult<&'a str, JSON> {
    json.whitespaced(false)
        .many_sep_by(',')
        .map(JSON::Array)
        .bracketed(true)
        .parse(input)
}

fn jass<'a>(input: &'a str) -> ParseResult<&'a str, (String, JSON)> {
    tuple(
        quoted.whitespaced(false).followed_by(':'),
        json.commit().whitespaced(false),
    )
    .parse(input)
}

fn jobject<'a>(input: &'a str) -> ParseResult<&'a str, JSON> {
    jass.whitespaced(false)
        .many_sep_by(',')
        .map(|asses| asses.into_iter().collect())
        .map(JSON::Object)
        .braced(true)
        .parse(input)
}

pub fn json<'a>(input: &'a str) -> ParseResult<&'a str, JSON> {
    or!(jbool, jnull, jstring, jnumber, jarray, jobject).parse(input)
}

pub fn js<S: ToString>(s: S) -> JSON {
    JSON::String(s.to_string())
}

#[macro_export]
macro_rules! jo {
    ($($ident:expr => $json:expr),* $(,)?) => {
        $crate::json::JSON::Object(vec![$(($ident.to_string(), $json)),*].into_iter().collect())
    }
}

#[macro_export]
macro_rules! ja {
    ($($json:expr),*) => {
        $crate::json::JSON::Array(vec![$($json),*])
    }
}

#[macro_export]
macro_rules! jtrue {
    () => {
        JSON::Bool(true)
    };
}

#[macro_export]
macro_rules! jfalse {
    () => {
        JSON::Bool(false)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unquoted() {
        let s = "you fargin' bastage\"";
        let output = parse(s, unquoted);
        assert_eq!(output, Ok("you fargin' bastage"))
    }

    #[test]
    fn test_j() {
        use JSON::*;

        let j =
            "  [true , \"bob\", false, [ true, null  , true, false, { \"foo\": \"bar\" }  ] ]  ";
        let output = parse(j, json.whitespaced(false).end());
        assert_eq!(
            output,
            Ok(ja![
                jtrue!(),
                js("bob"),
                jfalse!(),
                ja![jtrue!(), Null, jtrue!(), jfalse!(), jo!("foo" => js("bar"))]
            ])
        );
    }
}
